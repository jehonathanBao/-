import importlib.util
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path


spec = importlib.util.spec_from_file_location(
    "memory_acceptance", Path(__file__).with_name("summarize_memory_acceptance.py")
)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def sample(minute, current=20, working=10, events=None, container="container-a"):
    at = datetime(2026, 11, 10, tzinfo=timezone.utc) + timedelta(minutes=minute)
    return {
        "at": at.isoformat(),
        "containerId": container,
        "startedAt": "2026-11-10T00:00:00Z",
        "restart": 0,
        "health": "healthy",
        "memory": {
            "currentBytes": current,
            "workingSetBytes": working,
            "limitBytes": 100,
            "memoryEvents": events if events is not None else {"max": 0, "oom": 0, "oom_kill": 0},
        },
        "healthz": {"sourceRevision": "a" * 64},
    }


class AcceptanceSummaryTests(unittest.TestCase):
    def test_duplicate_minute_preserves_highest_memory_and_missing_minute(self):
        rows = [sample(0), sample(0, 95, 80), sample(2)]
        result = module.summarize(rows, malformed_lines=0)
        self.assertEqual(result["validMinutes"], 2)
        self.assertEqual(result["missingMinutes"], 1)
        self.assertEqual(result["duplicateSamples"], 1)
        self.assertEqual(result["currentP99Percent"], 95.0)
        self.assertEqual(result["workingSetP99Percent"], 80.0)
        self.assertFalse(result["sixHourEvidenceComplete"])

    def test_missing_memory_or_event_counters_are_not_treated_as_zero(self):
        row = sample(1)
        row["memory"]["memoryEvents"] = {"max": 0, "oom": 0}
        result = module.summarize([sample(0), row, sample(2)], malformed_lines=1)
        self.assertEqual(result["invalidSamples"], 1)
        self.assertEqual(result["malformedLines"], 1)
        self.assertEqual(result["missingMinutes"], 1)
        self.assertFalse(result["sixHourEvidenceComplete"])

    def test_counter_increase_and_generation_change_are_visible(self):
        rows = [sample(0), sample(1, events={"max": 2, "oom": 0, "oom_kill": 0}),
                sample(2, events={"max": 2, "oom": 0, "oom_kill": 0}, container="container-b")]
        result = module.summarize(rows, malformed_lines=0)
        self.assertFalse(result["sameGeneration"])
        self.assertFalse(result["noNewLimitOrOomEvents"])
        self.assertFalse(result["sixHourEvidenceComplete"])

    def test_exact_six_hours_requires_span_and_every_minute(self):
        rows = [sample(i) for i in range(361)]
        result = module.summarize(rows, malformed_lines=0)
        self.assertTrue(result["sixHourEvidenceComplete"])
        self.assertFalse(result["twentyFourHourEvidenceComplete"])
        self.assertIsNone(result["overallAcceptance"])
        del rows[100]
        self.assertFalse(module.summarize(rows, malformed_lines=0)["sixHourEvidenceComplete"])

    def test_twenty_four_hours_requires_the_boundary_sample(self):
        rows = [sample(i) for i in range(1440)]
        self.assertFalse(module.summarize(rows, 0)["twentyFourHourEvidenceComplete"])
        rows.append(sample(1440))
        result = module.summarize(rows, 0)
        self.assertTrue(result["twentyFourHourEvidenceComplete"])
        self.assertIsNone(result["overallAcceptance"])
        rows[-1] = sample(1440, container="container-b")
        self.assertFalse(module.summarize(rows, 0)["twentyFourHourEvidenceComplete"])

    def test_invalid_empty_input_cannot_pass(self):
        result = module.summarize([], malformed_lines=1)
        self.assertEqual(result["validMinutes"], 0)
        self.assertIsNone(result["sameGeneration"])
        self.assertIsNone(result["noNewLimitOrOomEvents"])
        self.assertFalse(result["sixHourEvidenceComplete"])

    def test_one_sample_or_a_generation_change_cannot_prove_no_events(self):
        self.assertIsNone(module.summarize([sample(0)], 0)["noNewLimitOrOomEvents"])
        self.assertIsNone(module.summarize([sample(0), sample(1, container="container-b")], 0)["noNewLimitOrOomEvents"])

    def test_a_limit_change_is_not_a_comparable_continuous_run(self):
        rows = [sample(i) for i in range(361)]
        rows[20]["memory"]["limitBytes"] = 200
        result = module.summarize(rows, 0)
        self.assertFalse(result["sameLimit"])
        self.assertFalse(result["sixHourEvidenceComplete"])

    def test_hourly_growth_uses_only_complete_hours(self):
        mib = 1024 * 1024
        rows = []
        for minute in range(120):
            row = sample(minute, current=(20 + minute // 60) * mib, working=10 * mib)
            row["memory"]["limitBytes"] = 100 * mib
            rows.append(row)
        result = module.summarize(rows, 0)
        self.assertEqual(result["completeHours"], 2)
        self.assertEqual(result["hourlyLowSlopeMiBPerHour"], 1.0)
        self.assertEqual(result["hourlyMedianSlopeMiBPerHour"], 1.0)
        del rows[10]
        result = module.summarize(rows, 0)
        self.assertEqual(result["completeHours"], 1)
        self.assertIsNone(result["hourlyLowSlopeMiBPerHour"])


if __name__ == "__main__":
    unittest.main()
