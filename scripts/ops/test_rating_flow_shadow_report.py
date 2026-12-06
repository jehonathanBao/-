import copy
import json
import subprocess
import sys
import unittest

from rating_flow_shadow_report import summarize_shadow
from test_rating_flow_shadow import history, policy, sample


class RatingFlowShadowReportTests(unittest.TestCase):
    def test_noncanonical_sample_ids_cannot_inflate_report_counts(self):
        for bad in (" ", " a", "a "):
            with self.subTest(bad=bad):
                with self.assertRaises(ValueError):
                    summarize_shadow([{"id":"a","event":sample()},{"id":bad,"event":sample()}],[],policy())

    def test_report_counts_observed_and_unknown_without_promotion(self):
        event = sample()
        missing = copy.deepcopy(event); missing['prices'] = None
        partial = copy.deepcopy(event); partial['coverage'] = 'partial'
        report = summarize_shadow([{'id': 'a', 'event': event}, {'id': 'b', 'event': missing},
                                   {'id': 'c', 'event': partial}], history(), policy())
        self.assertEqual(report['state'], 'research_only')
        self.assertEqual(report['observationCounts'], {'observed': 2, 'unavailable': 1})
        self.assertEqual(report['responseCounts']['aligned_push_hypothesis'], 1)
        self.assertEqual(report['responseCounts']['unknown'], 2)
        self.assertFalse(report['promotionEligible'])
        self.assertEqual(report['sampleIndependence'], 'not_proven')

    def test_windows_are_separated_and_sample_ids_are_not_echoed(self):
        rows = [{'id': 'private-id-a', 'event': sample(300)}, {'id': 'private-id-b', 'event': sample(900)}]
        report = summarize_shadow(rows, history(), policy())
        self.assertEqual(report['byWindowSec']['300']['samples'], 1)
        self.assertEqual(report['byWindowSec']['900']['samples'], 1)
        self.assertNotIn('private-id', json.dumps(report))
        self.assertEqual(report['selectionCoverage'], 'caller_unknown')

    def test_duplicate_or_empty_samples_and_excessive_inputs_are_rejected(self):
        item = {'id': 'one', 'event': sample()}
        for rows in ([], [item, copy.deepcopy(item)], [item] * 129):
            with self.assertRaises(ValueError): summarize_shadow(rows, [], policy())
        with self.assertRaises(ValueError): summarize_shadow([item], history(513), policy())

    def test_baseline_unavailable_does_not_become_zero_or_complete(self):
        rows = history(); rows.append(copy.deepcopy(rows[0]))
        report = summarize_shadow([{'id':'one','event':sample()}], rows, policy())
        self.assertEqual(report['baselineCounts']['unavailable'], 1)
        self.assertFalse(report['promotionEligible'])
        self.assertEqual(report['provenance'], 'caller_asserted_unverified')

    def test_cli_is_bounded_rejects_duplicate_keys_and_fingerprints_input(self):
        payload = {'samples':[{'id':'x','event':sample()}], 'baselines':history(), 'policy':policy()}
        raw = json.dumps(payload)
        run = subprocess.run([sys.executable,'rating_flow_shadow_report.py'], input=raw, text=True, capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr)
        value = json.loads(run.stdout)
        import hashlib
        self.assertEqual(value['inputSha256'], hashlib.sha256(raw.encode()).hexdigest())
        self.assertEqual(value['inputBytes'], len(raw.encode()))
        self.assertFalse(value['promotionEligible'])
        for raw in ('{"samples":[],"samples":[]}', '{"x":NaN}', '{"x":1e999}'):
            run = subprocess.run([sys.executable,'rating_flow_shadow_report.py'], input=raw, text=True, capture_output=True)
            self.assertNotEqual(run.returncode, 0)
            self.assertEqual(run.stdout, '')


if __name__ == '__main__':
    unittest.main()
