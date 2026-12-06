import importlib.util
from pathlib import Path
import unittest

MODULE_PATH = Path(__file__).with_name('rating_cohort_summary.py')
spec = importlib.util.spec_from_file_location('rating_cohort_summary', MODULE_PATH) if MODULE_PATH.exists() else None
module = importlib.util.module_from_spec(spec) if spec else None
if spec:
    spec.loader.exec_module(module)


class RatingCohortSummaryTest(unittest.TestCase):
    def summary(self, rows, truncated=False):
        self.assertIsNotNone(module, 'rating cohort summarizer is missing')
        return module.summarize(rows, truncated=truncated)

    def test_noncanonical_identifiers_fail_instead_of_splitting_counts(self):
        row={"eventId":"e1","gradeVersion":"v1","grade":"A","state":"confirmed","episodeId":"p1"}
        for key in ("eventId","gradeVersion","episodeId"):
            with self.subTest(key=key):
                with self.assertRaises(ValueError): self.summary([{**row,key:row[key]+" "}])
        with self.assertRaises(ValueError): self.summary([row,{**row,"eventId":"e1 "}])

    def test_missing_evidence_is_not_confirmed_c(self):
        result = self.summary([
            {'eventId':'e1','gradeVersion':'v1','grade':'C','state':'evidence_insufficient','episodeId':'p1'},
            {'eventId':'e2','gradeVersion':'v1','grade':'C','state':'confirmed','episodeId':'p2'},
        ])
        self.assertEqual(result['versions']['v1']['confirmedGrades'], {'C':1})
        self.assertEqual(result['versions']['v1']['unrated'], 1)

    def test_versions_and_unknown_episode_are_kept_separate(self):
        result = self.summary([
            {'eventId':'e1','gradeVersion':'v1','grade':'A','state':'confirmed','episodeId':'p1'},
            {'eventId':'e1','gradeVersion':'v2','grade':'S','state':'confirmed','episodeId':None},
        ], truncated=True)
        self.assertEqual(set(result['versions']), {'v1','v2'})
        self.assertTrue(result['truncated'])
        self.assertFalse(result['populationComplete'])
        self.assertIsNone(result['versions']['v2']['independentEpisodes'])

    def test_episode_count_is_not_declared_independent(self):
        result = self.summary([
            {'eventId':'e1','gradeVersion':'v1','grade':'B','state':'confirmed','episodeId':'p'},
            {'eventId':'e2','gradeVersion':'v1','grade':'B','state':'confirmed','episodeId':'p'},
        ])
        self.assertEqual(result['versions']['v1']['uniqueEpisodeIds'], 1)
        self.assertIsNone(result['versions']['v1']['independentEpisodes'])

    def test_duplicate_or_unknown_rows_fail_closed(self):
        row={'eventId':'e','gradeVersion':'v1','grade':'C','state':'confirmed','episodeId':'p'}
        with self.assertRaises(ValueError): self.summary([row,row])
        with self.assertRaises(ValueError): self.summary([{**row,'state':'mystery'}])
        with self.assertRaises(ValueError): self.summary([{**row,'gradeVersion':''}])


if __name__ == '__main__':
    unittest.main()
