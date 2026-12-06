import base64
import copy
import hashlib
import json
import subprocess
import sys
import unittest
from pathlib import Path

from rating_cost_from_split import evaluate_bundle
from rating_research_split import _split_input
from test_rating_cost_scenarios import payload, shift_sample


def case(*, available=True, as_of=1_050_000):
    scenario = payload()
    item = scenario['samples'][0]
    item['decisionId'] = 'decision-1'
    decision = item['baseline']['decisionAtMs']
    source = {'rows': [{
        'eventId': item['eventId'], 'decisionId': item['decisionId'], 'clusterId': item['clusterId'],
        'symbol': 'BTC', 'sourcePolicy': item['sourcePolicy'], 'gradeVersion': item['gradeVersion'],
        'labelVersion': item['labelVersion'], 'clusterVersion': item['clusterVersion'],
        'horizonMs': 20_000, 'decisionAtMs': decision, 'clusterKnownAtMs': decision,
        'qualificationKnownAtMs': decision, 'qualified': True,
        'windows': [{'windowMs': 1000, 'startMs': decision - 1000,
                     'endMs': decision, 'availableAtMs': decision}],
        'labelEndMs': decision + 20_000, 'labelAvailableAtMs': decision + 20_000 if available else None,
    }], 'testStartMs': decision - 1, 'testEndMs': decision + 1,
       'asOfMs': as_of, 'embargoMs': 10, 'truncated': False}
    raw = json.dumps(source, separators=(',', ':')).encode()
    bundle = {'artifactType': 'rating_research_input_bundle_v1',
              'rawInputBase64': base64.b64encode(raw).decode(), 'split': _split_input(raw),
              'trainingFeatureEligible': False, 'provenance': 'caller_asserted_unverified'}
    return {'artifactType': 'rating_cost_from_split_v1', 'bundle': bundle, 'scenarios': scenario}


def replace_source(document, source):
    raw = json.dumps(source, separators=(',', ':')).encode()
    document['bundle']['rawInputBase64'] = base64.b64encode(raw).decode()
    document['bundle']['split'] = _split_input(raw)


class CostFromSplitTests(unittest.TestCase):
    def test_verifies_selection_and_binds_report_without_claiming_truth(self):
        document = case(); result = evaluate_bundle(document)
        self.assertEqual(result['state'], 'research_only')
        self.assertEqual(result['report']['scenarios']['standard']['modeledCount'], 1)
        self.assertEqual(result['report']['scenarios']['extraDelay']['modeledCount'], 1)
        self.assertEqual(result['splitInputSha256'], document['bundle']['split']['inputSha256'])
        self.assertEqual(result['modelIdentityState'], 'caller_asserted_not_bound_to_split')
        self.assertFalse(result['promotionEligible'])

    def test_unavailable_label_or_future_exit_never_creates_modeled_result(self):
        value = evaluate_bundle(case(available=False))
        self.assertEqual(value['report']['scenarios']['standard']['unavailableCount'], 1)
        self.assertEqual(value['report']['scenarios']['extraDelay']['unavailableCount'], 1)
        self.assertEqual(value['outcomeUnavailableCandidates'], 1)
        value = evaluate_bundle(case(as_of=1_030_000))
        self.assertEqual(value['report']['scenarios']['standard']['modeledCount'], 1)
        self.assertEqual(value['report']['scenarios']['extraDelay']['unavailableCount'], 1)
        self.assertEqual(value['futureExitMasks']['extraDelay'], 1)

    def test_selected_missing_label_stays_in_mixed_candidate_denominator(self):
        document = case(); source = json.loads(base64.b64decode(document['bundle']['rawInputBase64']))
        first = document['scenarios']['samples'][0]
        second = copy.deepcopy(first); shift_sample(second, 60_000)
        second['eventId'] = 'event-2'; second['decisionId'] = 'decision-2'; second['clusterId'] = 'cluster-2'
        document['scenarios']['samples'].append(second)
        row = copy.deepcopy(source['rows'][0])
        row.update(eventId='event-2', decisionId='decision-2', clusterId='cluster-2',
                   decisionAtMs=1_060_000, clusterKnownAtMs=1_060_000,
                   qualificationKnownAtMs=1_060_000, labelEndMs=1_080_000, labelAvailableAtMs=None)
        for name in ('startMs', 'endMs', 'availableAtMs'): row['windows'][0][name] += 60_000
        source['rows'].append(row); source['testEndMs'] = 1_070_000; source['asOfMs'] = 1_110_000
        replace_source(document, source)
        result = evaluate_bundle(document)
        self.assertEqual(result['testCandidates'], 2)
        self.assertEqual(result['outcomeUnavailableCandidates'], 1)
        self.assertEqual(result['report']['scenarios']['standard']['modeledCount'], 1)
        self.assertEqual(result['report']['scenarios']['standard']['unavailableCount'], 1)

    def test_does_not_treat_recomputed_input_as_proof_of_origin(self):
        document = case(); source = json.loads(base64.b64decode(document['bundle']['rawInputBase64']))
        source['rows'][0]['labelAvailableAtMs'] = None
        replace_source(document, source)
        value = evaluate_bundle(document)
        self.assertEqual(value['dataProvenance'], 'caller_asserted_unverified')
        self.assertFalse(value['promotionEligible'])
        self.assertEqual(value['report']['scenarios']['standard']['unavailableCount'], 1)

    def test_tampered_bundle_and_mismatched_or_missing_candidates_rejected(self):
        document = case(); document['bundle']['split']['test'][0]['outcomeAvailable'] = False
        with self.assertRaises(ValueError): evaluate_bundle(document)
        for field in ('eventId', 'decisionId', 'clusterId', 'gradeVersion', 'sourcePolicy', 'labelVersion', 'clusterVersion'):
            document = case(); document['scenarios']['samples'][0][field] = 'different'
            with self.subTest(field=field), self.assertRaises(ValueError): evaluate_bundle(document)
        document = case(); document['scenarios']['samples'] = []
        with self.assertRaises(ValueError): evaluate_bundle(document)

    def test_selection_times_and_decision_must_match_snapshot(self):
        for field in ('clusterKnownAtMs', 'qualificationKnownAtMs'):
            document = case(); document['scenarios']['samples'][0][field] -= 1
            with self.subTest(field=field), self.assertRaises(ValueError): evaluate_bundle(document)
        document = case(); shift_sample(document['scenarios']['samples'][0], 20_000)
        with self.assertRaises(ValueError): evaluate_bundle(document)

    def test_cli_binds_exact_document_and_rejects_ambiguous_input(self):
        path = Path(__file__).with_name('rating_cost_from_split.py')
        raw = json.dumps(case()).encode()
        result = subprocess.run([sys.executable, str(path)], input=raw, capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 0, result.stderr)
        value = json.loads(result.stdout)
        self.assertEqual(value['inputSha256'], hashlib.sha256(raw).hexdigest())
        self.assertEqual(value['inputDigestScope'], 'exact_input_bytes_not_provenance_or_coverage')
        result = subprocess.run([sys.executable, str(path)], input=b'{"x":1,"x":2}', capture_output=True, timeout=10)
        self.assertEqual(result.returncode, 2)
        self.assertEqual(json.loads(result.stdout)['state'], 'unavailable')


if __name__ == '__main__':
    unittest.main()
