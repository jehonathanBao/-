"""Bounded, offline-only flow/price research; never used for live decisions.

All source, time, completeness, regime and unit fields are caller assertions;
this module cannot verify them. Exact last-trade endpoints are not executable
quotes. Labels are uncalibrated hypotheses, not predictions or trade advice.
"""
import json
import math
import statistics
import sys

from rating_cost_research import parse_research_json

MAX_TIME = (1 << 53) - 1
MAX_INPUT_BYTES = 4 * 1024 * 1024
MAX_BASELINES = 2048
MIN_BASELINES = 20
IDENTITY = {'symbol': 'BTCUSDT', 'venue': 'binance', 'product': 'usdt_perpetual',
            'sourcePolicy': 'binance_btc_perp_v1', 'unit': 'BTC'}
SESSIONS = {'asia', 'europe', 'us'}
VOLATILITIES = {'quiet', 'normal', 'volatile'}


def _number(value, low, high):
    return type(value) in (int, float) and low <= value <= high and math.isfinite(value)


def _time(value):
    return type(value) is int and 0 < value <= MAX_TIME


def _scope(row):
    return isinstance(row, dict) and all(row.get(k) == v for k, v in IDENTITY.items())


def _context(row):
    return (isinstance(row.get('session'), str) and row['session'] in SESSIONS
            and isinstance(row.get('volatility'), str) and row['volatility'] in VOLATILITIES
            and _time(row.get('contextAvailableAtMs'))
            and row['contextAvailableAtMs'] <= row['startAtMs'])


def _nonoverlapping(rows):
    chosen = []
    last_end = 0
    for row in sorted(rows, key=lambda r: (r['endAtMs'], r['startAtMs'], r['id'])):
        if row['startAtMs'] >= last_end:
            chosen.append(row)
            last_end = row['endAtMs']
    return chosen


def _baseline(event, rows):
    empty = {'state': 'insufficient', 'scope': None, 'samples': 0,
             'minSamples': MIN_BASELINES, 'percentile': None, 'robustZ': None}
    if not isinstance(rows, list) or len(rows) > MAX_BASELINES:
        return {**empty, 'state': 'unavailable', 'reason': 'invalid_or_excessive_baselines'}
    seen = set()
    for row in rows:
        if (not isinstance(row, dict) or not isinstance(row.get('id'), str)
                or not 0 < len(row['id']) <= 128 or row['id'] != row['id'].strip()):
            return {**empty, 'state': 'unavailable', 'reason': 'invalid_baseline_identity'}
        if row['id'] in seen:
            return {**empty, 'state': 'unavailable', 'reason': 'duplicate_baseline_identity'}
        seen.add(row['id'])
    eligible = []
    for row in rows:
        start, end, available = (row.get(k) for k in ('startAtMs', 'endAtMs', 'availableAtMs'))
        if (_scope(row) and row.get('windowSec') == event['windowSec']
                and row.get('coverage') == 'complete' and all(_time(v) for v in (start, end, available))
                and end - start == event['windowSec'] * 1000
                and end <= available <= event['startAtMs'] and end <= event['startAtMs']
                and _number(row.get('totalBtc'), 0, 10_000_000)):
            eligible.append(row)
    context = []
    if _context(event):
        context = [r for r in eligible if _context(r) and r['session'] == event['session']
                   and r['volatility'] == event['volatility']]
    selected = _nonoverlapping(context)
    scope = 'context'
    if len(selected) < MIN_BASELINES:
        selected = _nonoverlapping(eligible)
        scope = 'source_window_fallback'
    if len(selected) < MIN_BASELINES:
        return {**empty, 'samples': len(selected)}
    values = sorted(r['totalBtc'] for r in selected)
    median = statistics.median(values)
    mad = statistics.median(abs(x - median) for x in values)
    current = event['totalBtc']
    percentile = (sum(x < current for x in values) + 0.5 * sum(x == current for x in values)) / len(values)
    robust_z = (current - median) / (1.4826 * mad) if mad > 0 else None
    if robust_z is not None and not math.isfinite(robust_z):
        robust_z = None
    return {'state': 'available', 'scope': scope, 'samples': len(values), 'minSamples': MIN_BASELINES,
            'percentile': percentile, 'robustZ': robust_z,
            'provenance': 'caller_asserted_unverified', 'sampleIndependence': 'not_proven'}


def _price_response(event):
    prices = event.get('prices')
    if not isinstance(prices, dict):
        return None
    if any(prices.get(k) != event[k] for k in ('symbol', 'venue', 'product')) or prices.get('basis') != 'last_trade':
        return None
    points = [prices.get('start'), prices.get('end')]
    for point, at in zip(points, (event['startAtMs'], event['endAtMs'])):
        if (not isinstance(point, dict) or not _time(point.get('atMs')) or point['atMs'] != at
                or not _time(point.get('availableAtMs')) or not at <= point['availableAtMs'] <= event['decisionAtMs']
                or not _number(point.get('price'), 1e-9, 1e9)):
            return None
    return (points[1]['price'] / points[0]['price'] - 1.0) * 10_000


def evaluate_shadow(event, baselines, policy):
    unavailable = {'state': 'unavailable', 'totalBtcPerSec': None, 'netBtcPerSec': None,
                   'netRatio': None, 'priceResponseBps': None, 'responseLabel': 'unknown',
                   'promotionEligible': False, 'provenance': 'caller_asserted_unverified'}
    if not _scope(event) or not isinstance(policy, dict) or policy.get('version') != 'flow_shadow_research_v1':
        return {**unavailable, 'reason': 'unsupported_scope_or_policy'}
    dominance, threshold, minimum = (policy.get(k) for k in ('dominanceMin', 'responseMinBps', 'minTotalBtc'))
    window = event.get('windowSec')
    start, end, decision, flow_at = (event.get(k) for k in ('startAtMs', 'endAtMs', 'decisionAtMs', 'flowAvailableAtMs'))
    total, net = event.get('totalBtc'), event.get('netBtc')
    if (not _number(dominance, 0.000001, 1.0) or not _number(threshold, 0.000001, 10_000)
            or not _number(minimum, 1e-12, 10_000_000)
            or type(window) is not int or window not in (300, 900)
            or not all(_time(v) for v in (start, end, decision, flow_at))
            or end - start != window * 1000 or not end <= flow_at <= decision
            or event.get('coverage') != 'complete'
            or not _number(total, 1e-12, 10_000_000) or not _number(net, -10_000_000, 10_000_000)
            or abs(net) > total):
        return {**unavailable, 'reason': 'invalid_or_unavailable_observation'}
    response = _price_response(event)
    ratio = net / total
    label = 'unknown'
    if response is not None and total >= minimum:
        if abs(ratio) < dominance:
            label = 'two_sided_activity'
        else:
            aligned = response if ratio > 0 else -response
            if aligned >= threshold:
                label = 'aligned_push_hypothesis'
            elif aligned <= -threshold:
                label = 'direction_divergence'
            else:
                label = 'absorption_hypothesis'
    return {'state': 'observed', 'totalBtcPerSec': total / window, 'netBtcPerSec': net / window,
            'netRatio': ratio, 'priceResponseBps': response, 'responseLabel': label,
            'baseline': _baseline(event, baselines),
            'policy': {'version': 'flow_shadow_research_v1', 'dominanceMin': dominance,
                       'responseMinBps': threshold, 'minTotalBtc': minimum},
            'promotionEligible': False, 'provenance': 'caller_asserted_unverified',
            'coverageAssertion': 'unverified', 'labelCalibration': 'unvalidated_hypothesis',
            'priceBasis': 'last_trade_not_executable_quote'}


def main():
    try:
        raw = sys.stdin.buffer.read(MAX_INPUT_BYTES + 1)
        if len(raw) > MAX_INPUT_BYTES:
            raise ValueError('input_too_large')
        data = parse_research_json(raw)
        if not isinstance(data, dict) or set(data) != {'event', 'baselines', 'policy'}:
            raise ValueError('invalid_input_shape')
        result = evaluate_shadow(data['event'], data['baselines'], data['policy'])
        print(json.dumps(result, allow_nan=False, separators=(',', ':')))
    except (ValueError, TypeError, RecursionError, OverflowError):
        print('invalid_research_input', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
