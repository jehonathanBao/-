import copy
import json
import subprocess
import sys
import unittest

from rating_flow_shadow import evaluate_shadow


def sample(window=300):
    start = 10_000_000
    end = start + window * 1000
    return {
        'symbol': 'BTCUSDT', 'venue': 'binance', 'product': 'usdt_perpetual',
        'sourcePolicy': 'binance_btc_perp_v1', 'unit': 'BTC', 'windowSec': window,
        'startAtMs': start, 'endAtMs': end, 'decisionAtMs': end + 100,
        'flowAvailableAtMs': end + 50, 'coverage': 'complete',
        'totalBtc': 6000.0, 'netBtc': -2500.0, 'session': 'asia', 'volatility': 'quiet',
        'contextAvailableAtMs': start,
        'prices': {
            'start': {'price': 100000.0, 'atMs': start, 'availableAtMs': start},
            'end': {'price': 99900.0, 'atMs': end, 'availableAtMs': end},
            'symbol': 'BTCUSDT', 'venue': 'binance', 'product': 'usdt_perpetual',
            'basis': 'last_trade',
        },
    }


def policy():
    return {'version': 'flow_shadow_research_v1', 'dominanceMin': 0.2, 'responseMinBps': 2.0, 'minTotalBtc': 100.0}


def history(count=20, window=300, total=1000.0, volatility='quiet'):
    event = sample(window)
    rows = []
    for i in range(count):
        end = event['startAtMs'] - i * window * 1000
        rows.append({'id': str(i), 'symbol': 'BTCUSDT', 'venue': 'binance',
            'product': 'usdt_perpetual', 'sourcePolicy': 'binance_btc_perp_v1', 'unit': 'BTC',
            'windowSec': window, 'startAtMs': end - window * 1000, 'endAtMs': end,
            'availableAtMs': end, 'coverage': 'complete', 'totalBtc': total + i,
            'session': 'asia', 'volatility': volatility, 'contextAvailableAtMs': end - window * 1000})
    return rows


class RatingFlowShadowTests(unittest.TestCase):
    def test_baseline_noncanonical_identity_is_not_treated_as_unique(self):
        for bad in (" ", " 0", "0 "):
            with self.subTest(bad=bad):
                rows=history();rows[0]["id"]=bad
                result=evaluate_shadow(sample(),rows,policy())
                self.assertEqual(result["baseline"]["state"],"unavailable")
                self.assertEqual(result["baseline"]["reason"],"invalid_baseline_identity")
                self.assertIsNone(result["baseline"]["percentile"])

    def test_computes_window_velocity_without_claiming_live_readiness(self):
        result = evaluate_shadow(sample(), [], policy())
        self.assertEqual(result['state'], 'observed')
        self.assertEqual(result['totalBtcPerSec'], 20.0)
        self.assertAlmostEqual(result['netBtcPerSec'], -2500 / 300)
        self.assertFalse(result['promotionEligible'])

    def test_identical_flow_has_different_speed_in_five_and_fifteen_minutes(self):
        five = evaluate_shadow(sample(300), [], policy())
        fifteen = evaluate_shadow(sample(900), [], policy())
        self.assertAlmostEqual(five['totalBtcPerSec'], 3 * fifteen['totalBtcPerSec'])
        self.assertAlmostEqual(five['netBtcPerSec'], 3 * fifteen['netBtcPerSec'])

    def test_direction_and_price_response_are_hypotheses(self):
        row = sample()
        pushed = evaluate_shadow(row, [], policy())
        self.assertEqual(pushed['responseLabel'], 'aligned_push_hypothesis')
        self.assertAlmostEqual(pushed['priceResponseBps'], -10.0)
        row['prices']['end']['price'] = 100000.0
        self.assertEqual(evaluate_shadow(row, [], policy())['responseLabel'], 'absorption_hypothesis')
        row['prices']['end']['price'] = 100100.0
        self.assertEqual(evaluate_shadow(row, [], policy())['responseLabel'], 'direction_divergence')
        row['netBtc'] = 0.0
        self.assertEqual(evaluate_shadow(row, [], policy())['responseLabel'], 'two_sided_activity')
        self.assertEqual(pushed['provenance'], 'caller_asserted_unverified')

    def test_missing_stale_mixed_or_future_price_never_creates_response(self):
        for kind in ('missing', 'wrong_venue', 'late', 'wrong_time', 'float_time', 'bad_price'):
            row = sample()
            if kind == 'missing': row['prices'] = None
            elif kind == 'wrong_venue': row['prices']['venue'] = 'bitfinex'
            elif kind == 'late': row['prices']['end']['availableAtMs'] = row['decisionAtMs'] + 1
            elif kind == 'wrong_time': row['prices']['end']['atMs'] -= 1
            elif kind == 'float_time': row['prices']['end']['atMs'] = float(row['endAtMs'])
            else: row['prices']['start']['price'] = 0
            value = evaluate_shadow(row, [], policy())
            self.assertEqual(value['responseLabel'], 'unknown', kind)
            self.assertIsNone(value['priceResponseBps'], kind)
            self.assertFalse(value['promotionEligible'])

    def test_tiny_total_cannot_be_misread_as_two_sided_activity(self):
        row = sample(); row['totalBtc'] = 1.0; row['netBtc'] = 0.0
        result = evaluate_shadow(row, [], policy())
        self.assertEqual(result['responseLabel'], 'unknown')
        self.assertEqual(result['policy']['minTotalBtc'], 100.0)
        config = policy(); del config['minTotalBtc']
        self.assertEqual(evaluate_shadow(row, [], config)['state'], 'unavailable')

    def test_unknown_coverage_invalid_units_and_lookahead_are_unavailable(self):
        for kind in ('partial', 'mixed_venue', 'contract_units', 'lookahead', 'over_net', 'nan', 'zero', 'bad_policy'):
            row = sample(); config = policy()
            if kind == 'partial': row['coverage'] = 'partial'
            elif kind == 'mixed_venue': row['venue'] = 'bitfinex'
            elif kind == 'contract_units': row['unit'] = 'contracts'
            elif kind == 'lookahead': row['flowAvailableAtMs'] = row['decisionAtMs'] + 1
            elif kind == 'over_net': row['netBtc'] = -6001
            elif kind == 'nan': row['totalBtc'] = float('nan')
            elif kind == 'zero': row['totalBtc'] = 0.0
            else: config['responseMinBps'] = float('inf')
            value = evaluate_shadow(row, [], config)
            self.assertEqual(value['state'], 'unavailable', kind)
            self.assertFalse(value['promotionEligible'], kind)
            self.assertIsNone(value['totalBtcPerSec'], kind)

    def test_context_baselines_are_causal_and_version_matched(self):
        row = sample(); rows = history()
        value = evaluate_shadow(row, rows, policy())
        self.assertEqual(value['baseline']['state'], 'available')
        self.assertEqual(value['baseline']['scope'], 'context')
        self.assertEqual(value['baseline']['samples'], 20)
        extended = copy.deepcopy(rows)
        future = copy.deepcopy(rows[0]); future['id'] = 'future'; future['totalBtc'] = 100000.0
        future['availableAtMs'] = row['startAtMs'] + 1
        extended.append(future)
        other = copy.deepcopy(rows[1]); other['id'] = 'other'; other['sourcePolicy'] = 'different'; other['totalBtc'] = 999999
        extended.append(other)
        self.assertEqual(evaluate_shadow(row, extended, policy())['baseline'], value['baseline'])

    def test_sparse_context_falls_back_without_cross_source_mixing(self):
        row = sample(); rows = history(10) + history(10, volatility='volatile')
        for i, r in enumerate(rows):
            r['id'] = str(i)
            if i >= 10:
                shift = 10 * 300 * 1000
                for key in ('startAtMs', 'endAtMs', 'availableAtMs', 'contextAvailableAtMs'): r[key] -= shift
        baseline = evaluate_shadow(row, rows, policy())['baseline']
        self.assertEqual(baseline['state'], 'available')
        self.assertEqual(baseline['scope'], 'source_window_fallback')
        self.assertEqual(baseline['samples'], 20)
        rows[0]['sourcePolicy'] = 'different'
        self.assertEqual(evaluate_shadow(row, rows, policy())['baseline']['state'], 'insufficient')

    def test_overlapping_or_duplicate_history_cannot_inflate_independence(self):
        rows = history(20)
        duplicate = copy.deepcopy(rows[0]); rows.append(duplicate)
        self.assertEqual(evaluate_shadow(sample(), rows, policy())['baseline']['state'], 'unavailable')
        rows = history(20)
        rows[1]['startAtMs'] = rows[0]['startAtMs']; rows[1]['endAtMs'] = rows[0]['endAtMs']
        rows[1]['availableAtMs'] = rows[0]['availableAtMs']; rows[1]['contextAvailableAtMs'] = rows[0]['contextAvailableAtMs']
        self.assertEqual(evaluate_shadow(sample(), rows, policy())['baseline']['state'], 'insufficient')

    def test_context_never_uses_values_available_after_window_start(self):
        row = sample(); row['contextAvailableAtMs'] = row['startAtMs'] + 1
        baseline = evaluate_shadow(row, history(), policy())['baseline']
        self.assertEqual(baseline['scope'], 'source_window_fallback')
        row['session'] = ['invalid']
        self.assertEqual(evaluate_shadow(row, history(), policy())['baseline']['scope'], 'source_window_fallback')

    def test_flat_or_near_flat_history_never_emits_infinite_standard_score(self):
        rows = history()
        for row in rows: row['totalBtc'] = 0.0
        rows[-1]['totalBtc'] = 5e-324
        self.assertIsNone(evaluate_shadow(sample(), rows, policy())['baseline']['robustZ'])
        for i, row in enumerate(rows): row['totalBtc'] = 5e-324 * (i + 1)
        self.assertIsNone(evaluate_shadow(sample(), rows, policy())['baseline']['robustZ'])

    def test_policy_output_does_not_echo_unvalidated_fields(self):
        config = policy(); config['unused'] = float('nan')
        value = evaluate_shadow(sample(), [], config)
        self.assertNotIn('unused', value['policy'])
        json.dumps(value, allow_nan=False)

    def test_identical_event_uses_different_regime_specific_baselines(self):
        rows = history(20, total=1000.0) + history(20, total=9000.0, volatility='volatile')
        for i, row in enumerate(rows):
            row['id'] = str(i)
            shift = 10_000_000 - (20 * 300 * 1000 if i >= 20 else 0)
            for key in ('startAtMs', 'endAtMs', 'availableAtMs', 'contextAvailableAtMs'): row[key] += shift
        row = sample()
        for key in ('startAtMs', 'endAtMs', 'decisionAtMs', 'flowAvailableAtMs', 'contextAvailableAtMs'): row[key] += 10_000_000
        for point in row['prices']['start'], row['prices']['end']:
            point['atMs'] += 10_000_000; point['availableAtMs'] += 10_000_000
        calm = evaluate_shadow(row, rows, policy())['baseline']
        row['volatility'] = 'volatile'
        volatile = evaluate_shadow(row, rows, policy())['baseline']
        self.assertEqual(calm['scope'], 'context')
        self.assertEqual(volatile['scope'], 'context')
        self.assertGreater(calm['percentile'], volatile['percentile'])

    def test_baseline_limit_and_malformed_values_remain_untrusted(self):
        value = evaluate_shadow(sample(), [history(1)[0]] * 2049, policy())
        self.assertEqual(value['baseline']['state'], 'unavailable')
        self.assertFalse(value['promotionEligible'])
        row = sample(); row['totalBtc'] = 10 ** 400
        self.assertEqual(evaluate_shadow(row, [], policy())['state'], 'unavailable')
        rows = history(); rows[0]['session'] = {}; rows[0]['volatility'] = []
        self.assertEqual(evaluate_shadow(sample(), rows, policy())['baseline']['scope'], 'source_window_fallback')

    def test_cli_produces_versioned_research_only_output(self):
        payload = {'event': sample(), 'baselines': history(), 'policy': policy()}
        r = subprocess.run([sys.executable, 'rating_flow_shadow.py'], input=json.dumps(payload), text=True, capture_output=True)
        self.assertEqual(r.returncode, 0, r.stderr)
        value = json.loads(r.stdout)
        self.assertEqual(value['baseline']['scope'], 'context')
        self.assertEqual(value['labelCalibration'], 'unvalidated_hypothesis')
        self.assertFalse(value['promotionEligible'])

    def test_cli_rejects_duplicate_json_keys_and_nonfinite_values(self):
        for data in ('{"event":{},"event":{}}', '{"x":NaN}', '{"x":1e999}'):
            r = subprocess.run([sys.executable, 'rating_flow_shadow.py'], input=data, text=True, capture_output=True)
            self.assertNotEqual(r.returncode, 0)
            self.assertEqual(r.stdout, '')


if __name__ == '__main__':
    unittest.main()
