import datetime as dt
import unittest
from complete_memory_observer_window import REVISION, validate

class WindowTailTests(unittest.TestCase):
    def setUp(self):
        self.start = dt.datetime(2026, 11, 10, 18, 36, 5, tzinfo=dt.timezone.utc)
        base = {'containerId':'x', 'startedAt':'start', 'restart':0,
                'sameGeneration':True, 'revisionMatches':True}
        self.rows = [dict(base, index=i, at=(self.start+dt.timedelta(minutes=i)).isoformat()) for i in range(1440)]
        self.sample = dict(base, at=(self.start+dt.timedelta(hours=24)).isoformat(),
                           healthz={'sourceRevision':REVISION})

    def test_boundary_completes_same_generation(self):
        self.assertEqual(validate(self.rows, self.sample)['index'], 1440)

    def test_early_or_changed_generation_is_rejected(self):
        for patch in ({'at':(self.start+dt.timedelta(hours=24, seconds=-1)).isoformat()},
                      {'containerId':'new'}, {'healthz':{'sourceRevision':'changed'}}):
            with self.subTest(patch=patch), self.assertRaises(ValueError):
                validate(self.rows, dict(self.sample, **patch))

    def test_missing_minute_or_old_generation_is_rejected(self):
        with self.assertRaises(ValueError):
            validate(self.rows[:-1], self.sample)
        rows = list(self.rows)
        rows[42] = dict(rows[42], sameGeneration=False)
        with self.assertRaises(ValueError):
            validate(rows, self.sample)

if __name__ == '__main__':
    unittest.main()
