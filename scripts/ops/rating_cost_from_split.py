"""Offline binding of a recomputed test split to a hypothetical cost report.

All source identities, timestamps, prices, cohort membership and registration
remain caller assertions. This verifies consistency, not real-world provenance,
population completeness, data independence or profitability. It never opens a
database, sends notifications, places orders, or promotes a model.
"""
import base64
import copy
import hashlib
import json
import sys

from rating_cost_research import parse_research_json
from rating_cost_scenarios import MAX_SAMPLES, summarize_scenarios
from rating_research_split import MAX_INPUT_BYTES as MAX_SPLIT_BYTES, _canonical, _parse_json, _split_input

MAX_INPUT_BYTES = 16 * 1024 * 1024
FIELDS = ('sourcePolicy', 'gradeVersion', 'labelVersion', 'clusterVersion')


def evaluate_bundle(document):
    if not isinstance(document, dict) or set(document) != {'artifactType', 'bundle', 'scenarios'}:
        raise ValueError('invalid_document')
    if document['artifactType'] != 'rating_cost_from_split_v1':
        raise ValueError('invalid_artifact')
    bundle = document['bundle']
    if (not isinstance(bundle, dict)
            or set(bundle) != {'artifactType', 'rawInputBase64', 'split', 'trainingFeatureEligible', 'provenance'}
            or bundle['artifactType'] != 'rating_research_input_bundle_v1'
            or bundle['trainingFeatureEligible'] is not False
            or bundle['provenance'] != 'caller_asserted_unverified'):
        raise ValueError('invalid_bundle')
    encoded = bundle['rawInputBase64']
    if not isinstance(encoded, str) or len(encoded) > 4 * ((MAX_SPLIT_BYTES + 2) // 3):
        raise ValueError('invalid_bundle_input')
    raw = base64.b64decode(encoded, validate=True)
    split = _split_input(raw)
    if _canonical(split) != _canonical(bundle['split']):
        raise ValueError('bundle_mismatch')
    original = _parse_json(raw)
    selected = {row['decisionId']: row for row in split['test']}
    source = {row['decisionId']: row for row in original['rows']}
    scenarios = document['scenarios']
    if not isinstance(scenarios, dict) or not isinstance(scenarios.get('protocol'), dict):
        raise ValueError('invalid_scenarios')
    protocol, samples, cohort = scenarios['protocol'], scenarios.get('samples'), split['cohort']
    if (not isinstance(samples, list) or len(samples) > MAX_SAMPLES or cohort is None
            or cohort.get('symbol') != 'BTC' or protocol.get('symbol') != 'BTCUSDT'
            or protocol.get('venue') != 'binance' or cohort.get('sourcePolicy') != 'binance_btc_perp_v1'
            or any(protocol.get(field) != cohort.get(field) for field in FIELDS)):
        raise ValueError('unmatched_cohort')
    decision_ids = [item.get('decisionId') if isinstance(item, dict) else None for item in samples]
    if (any(not isinstance(value, str) for value in decision_ids)
            or len(decision_ids) != len(set(decision_ids)) or set(decision_ids) != set(selected)):
        raise ValueError('test_selection_mismatch')
    masked = copy.deepcopy(scenarios)
    outcomes_unavailable = 0
    future_masks = {'standard': 0, 'extraDelay': 0}
    as_of = split['asOfMs']
    for item in masked['samples']:
        chosen, original_row = selected[item['decisionId']], source[item['decisionId']]
        if (item.get('eventId') != chosen['eventId'] or item.get('clusterId') != chosen['clusterId']
                or any(item.get(field) != cohort[field] for field in FIELDS)
                or any(item.get(field) != original_row[field] for field in ('qualified', 'clusterKnownAtMs', 'qualificationKnownAtMs'))):
            raise ValueError('candidate_mismatch')
        base, delayed = item.get('baseline'), item.get('delayed')
        if (not isinstance(base, dict) or base.get('decisionAtMs') != chosen['decisionAtMs']
                or type(base.get('exitAtMs')) is not int):
            raise ValueError('decision_mismatch')
        available = chosen['outcomeAvailable'] is True
        if not available:
            outcomes_unavailable += 1
        if base['exitAtMs'] > as_of:
            future_masks['standard'] += 1
        if not available or base['exitAtMs'] > as_of:
            base['entryQuote'] = None
        if isinstance(delayed, dict):
            if type(delayed.get('exitAtMs')) is not int:
                raise ValueError('invalid_delayed_exit')
            if delayed['exitAtMs'] > as_of:
                future_masks['extraDelay'] += 1
            if not available or delayed['exitAtMs'] > as_of:
                delayed['entryQuote'] = None
    report = summarize_scenarios(masked)
    return {'state': 'research_only', 'splitInputSha256': split['inputSha256'],
            'testCandidates': len(selected), 'outcomeUnavailableCandidates': outcomes_unavailable,
            'futureExitMasks': future_masks, 'report': report,
            'selectionEvidence': 'recomputed_from_caller_input_not_independently_verified',
            'modelIdentityState': 'caller_asserted_not_bound_to_split',
            'dataProvenance': 'caller_asserted_unverified', 'promotionEligible': False}


def main():
    raw = sys.stdin.buffer.read(MAX_INPUT_BYTES + 1)
    if len(raw) > MAX_INPUT_BYTES:
        raise ValueError('input_limit_exceeded')
    result = evaluate_bundle(parse_research_json(raw))
    result.update(inputSha256=hashlib.sha256(raw).hexdigest(), inputBytes=len(raw),
                  inputDigestScope='exact_input_bytes_not_provenance_or_coverage')
    print(json.dumps(result, allow_nan=False, separators=(',', ':')))


if __name__ == '__main__':
    try:
        main()
    except (ValueError, TypeError, KeyError, OverflowError, UnicodeError, RecursionError):
        print('{"state":"unavailable","reason":"invalid_or_unmatched_research_input","promotionEligible":false}')
        sys.exit(2)
