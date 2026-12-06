import copy
import hashlib
import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

from rating_cost_scenarios import summarize_scenarios
from test_rating_cost_research import sample


def payload():
    base = sample()
    delayed = copy.deepcopy(base)
    for key in ('entryAtMs', 'exitAtMs', 'reactionDelayMs'):
        delayed[key] += 15_000
    for quote in ('entryQuote', 'exitQuote'):
        delayed[quote]['eventAtMs'] += 15_000
        delayed[quote]['receivedAtMs'] += 15_000
    # The delayed trade crosses the next settlement, not the baseline one.
    delayed['funding']['settlements'][0]['atMs'] += 20_000
    return {
        'scenarioSetVersion': 'rating_cost_scenarios_v2', 'truncated': False,
        'protocol': {'protocolId': 'fixed-15m-observation', 'entryRuleId': 'first-quote-after-delay',
                     'exitRuleId': 'fixed-hold', 'holdingMs': 20_000,
                     'symbol': 'BTCUSDT', 'venue': 'binance', 'side': 'long', 'costVersion': 'research_cost_v1',
                     'sourcePolicy': 'binance_btc_perp_v1', 'gradeVersion': 'volume_v1', 'modelVersion': 'model_v1',
                     'labelVersion': 'outcome_v1', 'clusterVersion': 'cluster_v1',
                     'selectionPolicy': 'first_qualified_per_cluster_v1',
                     'sizeBtc': 1.0, 'feeBpsPerSide': 2.0, 'slippageBpsPerSide': 1.0,
                     'reactionDelayMs': 5_000, 'maxQuoteAgeMs': 1_000},
        'samples': [{'eventId': 'event-1', 'clusterId': 'cluster-1',
                     'sourcePolicy': 'binance_btc_perp_v1', 'gradeVersion': 'volume_v1', 'modelVersion': 'model_v1',
                     'labelVersion': 'outcome_v1', 'clusterVersion': 'cluster_v1',
                     'qualified': True,
                     'clusterKnownAtMs': base['decisionAtMs'], 'qualificationKnownAtMs': base['decisionAtMs'],
                     'baseline': base, 'delayed': delayed}],
    }


def shift_sample(row, offset):
    for key in ('clusterKnownAtMs', 'qualificationKnownAtMs'):
        row[key] += offset
    for name in ('baseline', 'delayed'):
        trade = row[name]
        for key in ('decisionAtMs', 'entryAtMs', 'exitAtMs'):
            trade[key] += offset
        for name in ('entryQuote', 'exitQuote'):
            for key in ('eventAtMs', 'receivedAtMs'):
                trade[name][key] += offset
        for settlement in trade['funding']['settlements']:
            settlement['atMs'] += offset


class RatingCostScenarioTests(unittest.TestCase):
    def test_three_scenarios_use_same_candidate_and_cost_stress(self):
        result = summarize_scenarios(payload())
        self.assertEqual(result['state'], 'modeled')
        self.assertEqual(result['candidates'], 1)
        for name in ('standard', 'doubleCosts', 'extraDelay'):
            self.assertEqual(result['scenarios'][name]['modeledCount'], 1)
            self.assertEqual(result['scenarios'][name]['unavailableCount'], 0)
        self.assertLess(result['scenarios']['doubleCosts']['meanNetBps'], result['scenarios']['standard']['meanNetBps'])
        self.assertFalse(result['promotionEligible'])
        self.assertEqual(result['capacityState'], 'unverified')
        self.assertEqual(result['cohort']['gradeVersion'], 'volume_v1')
        self.assertEqual(result['uniqueDeclaredClusters'], 1)
        self.assertEqual(result['selectionProvenance'], 'caller_asserted_unverified')

    def test_missing_quote_remains_in_denominator_and_pair_counts(self):
        data = payload(); data['samples'][0]['delayed']['entryQuote'] = None
        result = summarize_scenarios(data)
        self.assertEqual(result['scenarios']['extraDelay']['unavailableCount'], 1)
        self.assertIsNone(result['scenarios']['extraDelay']['meanNetBps'])
        self.assertEqual(result['pairedStandardVsDelay']['modeledPairs'], 0)
        self.assertEqual(result['candidates'], 1)

    def test_malformed_or_mismatched_delay_cannot_manufacture_comparison(self):
        for key, value in [('side', 'short'), ('entryAtMs', 1_020_001), ('sizeBtc', 2.0), ('exitAtMs', 1_039_999)]:
            data = payload(); data['samples'][0]['delayed'][key] = value
            result = summarize_scenarios(data)
            self.assertEqual(result['scenarios']['extraDelay']['modeledCount'], 0)
            self.assertEqual(result['pairedStandardVsDelay']['modeledPairs'], 0)

    def test_overlapping_settlement_evidence_must_agree(self):
        data = payload(); data['protocol']['holdingMs'] = 40_000
        base, delayed = data['samples'][0]['baseline'], data['samples'][0]['delayed']
        for row in (base, delayed):
            row['exitAtMs'] += 20_000
            row['exitQuote']['eventAtMs'] += 20_000
            row['exitQuote']['receivedAtMs'] += 20_000
            row['funding']['settlements'].append(copy.deepcopy(row['funding']['settlements'][0]))
            row['funding']['settlements'][1]['atMs'] += 20_000
        delayed['funding']['settlements'][0]['rate'] = -0.001
        result = summarize_scenarios(data)
        self.assertEqual(result['scenarios']['standard']['modeledCount'], 1)
        self.assertEqual(result['scenarios']['extraDelay']['modeledCount'], 0)
        self.assertEqual(result['pairedStandardVsDelay']['modeledPairs'], 0)

    def test_same_quote_observation_cannot_have_conflicting_prices(self):
        data = payload(); data['protocol']['maxQuoteAgeMs'] = 30_000
        base, delayed = data['samples'][0]['baseline'], data['samples'][0]['delayed']
        base['maxQuoteAgeMs'] = delayed['maxQuoteAgeMs'] = 30_000
        delayed['entryQuote'] = copy.deepcopy(base['entryQuote'])
        delayed['entryQuote']['ask'] += 1.0
        result = summarize_scenarios(data)
        self.assertEqual(result['scenarios']['extraDelay']['modeledCount'], 0)

    def test_duplicate_truncated_and_mixed_protocol_fail_closed(self):
        data = payload(); data['samples'].append(copy.deepcopy(data['samples'][0]))
        with self.assertRaises(ValueError): summarize_scenarios(data)
        data = payload(); data['truncated'] = True
        with self.assertRaises(ValueError): summarize_scenarios(data)
        data = payload(); data['samples'][0]['baseline']['feeBpsPerSide'] = 4.0
        with self.assertRaises(ValueError): summarize_scenarios(data)

    def test_distribution_preserves_loss_and_counts_missing_baselines(self):
        data = payload()
        bad = copy.deepcopy(data['samples'][0]); bad['eventId'] = 'event-2'; bad['clusterId'] = 'cluster-2'
        shift_sample(bad, 60_000)
        bad['baseline']['exitQuote']['bid'] = 90.0
        bad['delayed']['exitQuote']['bid'] = 90.0
        missing = copy.deepcopy(data['samples'][0]); missing['eventId'] = 'event-3'; missing['clusterId'] = 'cluster-3'
        shift_sample(missing, 120_000)
        missing['baseline']['entryQuote'] = None
        data['samples'].extend([bad, missing])
        result = summarize_scenarios(data)
        standard = result['scenarios']['standard']
        self.assertEqual((standard['modeledCount'], standard['unavailableCount']), (2, 1))
        self.assertLess(standard['p05NetBps'], 0)
        self.assertEqual(standard['positiveFraction'], 0.5)
        self.assertEqual(result['pairedStandardVsDelay']['modeledPairs'], 2)

    def test_cross_candidate_same_timestamp_quote_or_settlement_conflicts_rejected(self):
        for kind in ('quote', 'funding'):
            data = payload(); second = copy.deepcopy(data['samples'][0])
            second['eventId'] = 'event-2'; second['clusterId'] = 'cluster-2'
            if kind == 'quote':
                second['baseline']['exitQuote']['bid'] -= 1
            else:
                second['baseline']['funding']['settlements'][0]['rate'] = -0.001
            data['samples'].append(second)
            with self.subTest(kind=kind), self.assertRaisesRegex(ValueError, 'cross_candidate'):
                summarize_scenarios(data)

    def test_cross_candidate_identical_observations_remain_allowed(self):
        data = payload(); second = copy.deepcopy(data['samples'][0])
        second['eventId'] = 'event-2'; second['clusterId'] = 'cluster-2'
        data['samples'].append(second)
        self.assertEqual(summarize_scenarios(data)['scenarios']['standard']['modeledCount'], 2)

    def test_unavailable_candidate_remains_in_denominator(self):
        data = payload(); second = copy.deepcopy(data['samples'][0])
        second['eventId'] = 'event-2'; second['clusterId'] = 'cluster-2'
        second['baseline']['entryQuote'] = None
        second['baseline']['funding']['settlements'][0]['rate'] = -0.001
        data['samples'].append(second)
        result = summarize_scenarios(data)
        self.assertEqual(result['scenarios']['standard']['modeledCount'], 1)
        self.assertEqual(result['scenarios']['standard']['unavailableCount'], 1)

    def test_evidence_capacity_fails_closed(self):
        with patch('rating_cost_scenarios.MAX_OBSERVATIONS', 1):
            with self.assertRaisesRegex(ValueError, 'observation_evidence_limit'):
                summarize_scenarios(payload())

    def test_rejects_unversioned_mixed_and_duplicate_clusters(self):
        for field in ('sourcePolicy', 'gradeVersion', 'modelVersion', 'labelVersion', 'clusterVersion'):
            data = payload(); data['samples'][0][field] = 'different'
            with self.subTest(field=field), self.assertRaises(ValueError): summarize_scenarios(data)
            data = payload(); del data['protocol'][field]
            with self.subTest(missing=field), self.assertRaises(ValueError): summarize_scenarios(data)
        data = payload(); second = copy.deepcopy(data['samples'][0]); second['eventId'] = 'event-2'
        data['samples'].append(second)
        with self.assertRaises(ValueError): summarize_scenarios(data)
        data = payload(); data['scenarioSetVersion'] = 'rating_cost_scenarios_v1'
        with self.assertRaises(ValueError): summarize_scenarios(data)

    def test_rejects_future_or_missing_selection_evidence(self):
        for field in ('clusterKnownAtMs', 'qualificationKnownAtMs'):
            data = payload(); data['samples'][0][field] = data['samples'][0]['baseline']['decisionAtMs'] + 1
            with self.subTest(field=field), self.assertRaises(ValueError): summarize_scenarios(data)
            data = payload(); del data['samples'][0][field]
            with self.subTest(missing=field), self.assertRaises(ValueError): summarize_scenarios(data)
        data = payload(); data['protocol']['selectionPolicy'] = 'highest_return'
        with self.assertRaises(ValueError): summarize_scenarios(data)
        data = payload(); data['samples'][0]['qualified'] = False
        with self.assertRaises(ValueError): summarize_scenarios(data)

    def test_cli_invalid_input_and_size_bound(self):
        path = Path(__file__).with_name('rating_cost_scenarios.py')
        for raw in (b'{', b' ' * (4 * 1024 * 1024 + 1)):
            result = subprocess.run([sys.executable, str(path)], input=raw, capture_output=True)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(json.loads(result.stdout)['state'], 'unavailable')

    def test_cli_reports_digest_of_exact_unverified_input(self):
        path = Path(__file__).with_name('rating_cost_scenarios.py')
        raw = json.dumps(payload()).encode()
        result = subprocess.run([sys.executable, str(path)], input=raw, capture_output=True)
        self.assertEqual(result.returncode, 0)
        value = json.loads(result.stdout)
        self.assertEqual(value['inputSha256'], hashlib.sha256(raw).hexdigest())
        self.assertEqual(value['inputBytes'], len(raw))
        self.assertEqual(value['inputDigestScope'], 'exact_input_bytes_not_provenance_or_coverage')

    def test_cli_rejects_ambiguous_keys_and_overflow_numbers(self):
        path = Path(__file__).with_name('rating_cost_scenarios.py')
        raw = json.dumps(payload())
        for data in (raw.replace('{', '{"truncated":true,', 1),
                     raw.replace('"bid": 99.0', '"bid": 98.0, "bid": 99.0', 1),
                     raw.replace('{', '{"unrelated":1e999,', 1)):
            with self.subTest(data=data[:40]):
                result = subprocess.run([sys.executable, str(path)], input=data.encode(), capture_output=True)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(json.loads(result.stdout)['state'], 'unavailable')


if __name__ == '__main__':
    unittest.main()
