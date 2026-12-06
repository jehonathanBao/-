"""Compare a fixed, predeclared research protocol without external access.

Inputs and protocol registration are caller assertions, not independent proof.
No positions, venue liquidity, partial fills, statistical independence or P&L
are verified. This file cannot promote a model or change production state.
"""
import hashlib
import json
import math
import sys

from rating_cost_research import estimate_trade, parse_research_json

MAX_INPUT = 4 * 1024 * 1024
MAX_SAMPLES = 10_000
MAX_OBSERVATIONS = 65_536
MAX_TIME = (1 << 53) - 1
EXTRA_DELAY_MS = 15_000
COHORT_FIELDS = ('symbol', 'venue', 'side', 'costVersion', 'sizeBtc',
                 'feeBpsPerSide', 'slippageBpsPerSide', 'reactionDelayMs', 'maxQuoteAgeMs')
VERSION_FIELDS = ('sourcePolicy', 'gradeVersion', 'modelVersion', 'labelVersion', 'clusterVersion')


def _identity(value):
    return isinstance(value, str) and value == value.strip() and bool(value) and len(value.encode('utf8')) <= 256


def _time(value):
    return type(value) is int and 0 < value <= MAX_TIME


def _number(value, lower, upper):
    return type(value) in (int, float) and math.isfinite(value) and lower <= value <= upper


def _quantile(values, fraction):
    if not values:
        return None
    ordered = sorted(values)
    index = (len(ordered) - 1) * fraction
    lo = math.floor(index)
    hi = math.ceil(index)
    return ordered[lo] + (ordered[hi] - ordered[lo]) * (index - lo)


def _stats(values, total):
    return {'modeledCount': len(values), 'unavailableCount': total - len(values),
            'meanNetBps': sum(values) / len(values) if values else None,
            'medianNetBps': _quantile(values, 0.5), 'p05NetBps': _quantile(values, 0.05),
            'positiveFraction': sum(v > 0 for v in values) / len(values) if values else None}


def _valid_protocol(protocol):
    if not isinstance(protocol, dict):
        return False
    if not all(_identity(protocol.get(k)) for k in ('protocolId', 'entryRuleId', 'exitRuleId', *VERSION_FIELDS)):
        return False
    if protocol.get('selectionPolicy') != 'first_qualified_per_cluster_v1':
        return False
    if (protocol.get('symbol'), protocol.get('venue'), protocol.get('side'), protocol.get('costVersion')) not in (
            ('BTCUSDT', 'binance', 'long', 'research_cost_v1'),
            ('BTCUSDT', 'binance', 'short', 'research_cost_v1')):
        return False
    return (type(protocol.get('holdingMs')) is int and 0 < protocol['holdingMs'] <= 31 * 86_400_000
            and type(protocol.get('reactionDelayMs')) is int and 0 <= protocol['reactionDelayMs'] <= 86_400_000 - EXTRA_DELAY_MS
            and type(protocol.get('maxQuoteAgeMs')) is int and 0 <= protocol['maxQuoteAgeMs'] <= 60_000
            and _number(protocol.get('sizeBtc'), 1e-12, 1e6)
            and _number(protocol.get('feeBpsPerSide'), 0, 5_000)
            and _number(protocol.get('slippageBpsPerSide'), 0, 4_999))


def _matches_protocol(base, protocol):
    return (isinstance(base, dict) and all(base.get(k) == protocol[k] and type(base.get(k)) is not bool for k in COHORT_FIELDS)
            and base.get('fillModel') == 'full_size_at_quote_assumed'
            and base.get('overlapPolicy') == 'independent_hypothetical'
            and _time(base.get('decisionAtMs')) and _time(base.get('entryAtMs')) and _time(base.get('exitAtMs'))
            and base['exitAtMs'] - base['entryAtMs'] == protocol['holdingMs'])


def _delayed_matches(base, delayed, protocol):
    if not isinstance(delayed, dict):
        return False
    stable = ('symbol', 'venue', 'side', 'costVersion', 'sizeBtc', 'feeBpsPerSide',
              'slippageBpsPerSide', 'maxQuoteAgeMs', 'decisionAtMs', 'fillModel', 'overlapPolicy')
    if any(delayed.get(k) != base.get(k) or type(delayed.get(k)) is bool for k in stable):
        return False
    if (delayed.get('entryAtMs') != base['entryAtMs'] + EXTRA_DELAY_MS
            or delayed.get('exitAtMs') != base['exitAtMs'] + EXTRA_DELAY_MS
            or delayed.get('reactionDelayMs') != protocol['reactionDelayMs'] + EXTRA_DELAY_MS):
        return False
    quotes = {}
    for row in (base, delayed):
        for key in ('entryQuote', 'exitQuote'):
            quote = row.get(key)
            if not isinstance(quote, dict) or not _time(quote.get('eventAtMs')) or not _time(quote.get('receivedAtMs')):
                return False
            identity = (quote['eventAtMs'], quote['receivedAtMs'])
            prices = (quote.get('bid'), quote.get('ask'))
            if identity in quotes and quotes[identity] != prices:
                return False
            quotes[identity] = prices
    baseline_funding, delayed_funding = base.get('funding'), delayed.get('funding')
    if (not isinstance(baseline_funding, dict) or not isinstance(delayed_funding, dict)
            or any(baseline_funding.get(k) != delayed_funding.get(k)
                   for k in ('scheduleAnchorMs', 'intervalMs'))):
        return False
    original, later = baseline_funding.get('settlements'), delayed_funding.get('settlements')
    if not isinstance(original, list) or not isinstance(later, list) or len(original) > 1000 or len(later) > 1000:
        return False
    def by_time(items):
        result = {}
        for item in items:
            if not isinstance(item, dict) or not _time(item.get('atMs')) or item['atMs'] in result:
                return None
            result[item['atMs']] = (item.get('rate'), item.get('markPrice'))
        return result
    original, later = by_time(original), by_time(later)
    return original is not None and later is not None and all(
        original[at] == later[at] for at in original.keys() & later.keys())


def _check_observations(row, quotes, settlements):
    """Conservatively reject conflicts; equal timestamps are not unique feed IDs."""
    for name in ('entryQuote', 'exitQuote'):
        quote = row[name]
        key = (quote['symbol'], quote['venue'], quote['eventAtMs'], quote['receivedAtMs'])
        prices = (quote['bid'], quote['ask'])
        if key in quotes and quotes[key] != prices:
            raise ValueError('cross_candidate_quote_timestamp_conflict')
        quotes[key] = prices
    for observation in row['funding']['settlements']:
        at = observation['atMs']
        value = (observation['rate'], observation['markPrice'])
        if at in settlements and settlements[at] != value:
            raise ValueError('cross_candidate_settlement_conflict')
        settlements[at] = value
        if len(quotes) + len(settlements) > MAX_OBSERVATIONS:
            raise ValueError('observation_evidence_limit')
    if len(quotes) + len(settlements) > MAX_OBSERVATIONS:
        raise ValueError('observation_evidence_limit')


def summarize_scenarios(document):
    if not isinstance(document, dict) or document.get('scenarioSetVersion') != 'rating_cost_scenarios_v2':
        raise ValueError('invalid_scenario_version')
    if document.get('truncated') is not False:
        raise ValueError('sample_truncated_or_unknown')
    protocol, samples = document.get('protocol'), document.get('samples')
    if not _valid_protocol(protocol) or not isinstance(samples, list) or len(samples) > MAX_SAMPLES:
        raise ValueError('invalid_protocol_or_samples')
    seen, seen_clusters = set(), set()
    values = {'standard': [], 'doubleCosts': [], 'extraDelay': []}
    paired = []
    quote_observations, settlement_observations = {}, {}
    for item in samples:
        if not isinstance(item, dict) or not _identity(item.get('eventId')) or item['eventId'] in seen:
            raise ValueError('invalid_or_duplicate_event')
        seen.add(item['eventId'])
        if (not _identity(item.get('clusterId')) or item['clusterId'] in seen_clusters
                or item.get('qualified') is not True
                or any(item.get(k) != protocol[k] for k in VERSION_FIELDS)):
            raise ValueError('invalid_cluster_or_research_cohort')
        seen_clusters.add(item['clusterId'])
        base = item.get('baseline')
        if not _matches_protocol(base, protocol):
            raise ValueError('mixed_or_invalid_protocol')
        if any(not _time(item.get(k)) or item[k] > base['decisionAtMs']
               for k in ('clusterKnownAtMs', 'qualificationKnownAtMs')):
            raise ValueError('selection_not_known_at_decision')
        standard = estimate_trade(base)
        stress = dict(base, feeBpsPerSide=base['feeBpsPerSide'] * 2,
                      slippageBpsPerSide=base['slippageBpsPerSide'] * 2)
        doubled = estimate_trade(stress)
        delayed = item.get('delayed')
        delayed_result = estimate_trade(delayed) if _delayed_matches(base, delayed, protocol) else {'state': 'unavailable'}
        if standard['state'] == 'modeled':
            _check_observations(base, quote_observations, settlement_observations)
        if delayed_result['state'] == 'modeled':
            _check_observations(delayed, quote_observations, settlement_observations)
        for name, result in (('standard', standard), ('doubleCosts', doubled), ('extraDelay', delayed_result)):
            if result['state'] == 'modeled':
                values[name].append(result['netBps'])
        if standard['state'] == 'modeled' and delayed_result['state'] == 'modeled':
            paired.append(delayed_result['netBps'] - standard['netBps'])
    total = len(samples)
    return {'state': 'modeled' if values['standard'] else 'unavailable',
            'scenarioSetVersion': 'rating_cost_scenarios_v2', 'protocolId': protocol['protocolId'],
            'cohort': {k: protocol[k] for k in VERSION_FIELDS},
            'uniqueDeclaredClusters': len(seen_clusters),
            'selectionPolicy': protocol['selectionPolicy'],
            'selectionProvenance': 'caller_asserted_unverified',
            'crossCandidateCheck': 'conservative_timestamp_consistency_not_unique_identity',
            'candidates': total, 'scenarios': {name: _stats(v, total) for name, v in values.items()},
            'pairedStandardVsDelay': {'modeledPairs': len(paired), 'unavailablePairs': total - len(paired),
                                      'meanDifferenceBps': sum(paired) / len(paired) if paired else None},
            'extraDelayMs': EXTRA_DELAY_MS, 'doubleCostsMeaning': 'fees_and_slippage_only',
            'assumedSizeBtc': protocol['sizeBtc'], 'capacityState': 'unverified',
            'populationComplete': False, 'independenceState': 'unverified',
            'provenance': 'caller_asserted_unverified', 'promotionEligible': False}


def main():
    data = sys.stdin.buffer.read(MAX_INPUT + 1)
    if len(data) > MAX_INPUT:
        raise ValueError('input_too_large')
    document = parse_research_json(data)
    result = summarize_scenarios(document)
    result.update(inputSha256=hashlib.sha256(data).hexdigest(), inputBytes=len(data),
                  inputDigestScope='exact_input_bytes_not_provenance_or_coverage')
    print(json.dumps(result, allow_nan=False, separators=(',', ':')))
    return 0 if result['state'] == 'modeled' else 2


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (ValueError, TypeError, OverflowError, UnicodeError, RecursionError):
        print('{"state":"unavailable","reason":"invalid_input_or_protocol","promotionEligible":false}')
        raise SystemExit(2)
