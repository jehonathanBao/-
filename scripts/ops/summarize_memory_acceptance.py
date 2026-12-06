"""Summarize read-only server samples without claiming full acceptance.

Input is newline-delimited JSON from the bounded production observer. No
network requests, server mutations, or raw payloads are made or emitted.
"""

import argparse
import json
import math
import statistics
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


def _nonnegative_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _sample(value: Any) -> dict[str, Any] | None:
    if not isinstance(value, dict):
        return None
    try:
        at = datetime.fromisoformat(value["at"].replace("Z", "+00:00"))
        if at.tzinfo is None or at.utcoffset() is None:
            return None
        memory = value["memory"]
        events = memory["memoryEvents"]
        current, working, limit = (memory[k] for k in ("currentBytes", "workingSetBytes", "limitBytes"))
        counters = tuple(events[k] for k in ("max", "oom", "oom_kill"))
        identity = (value["containerId"], value["startedAt"], value["restart"], value["healthz"]["sourceRevision"])
        if not all(_nonnegative_int(v) for v in (current, working, limit, *counters, identity[2])):
            return None
        if not limit or working > current or not all(isinstance(v, str) and v for v in (identity[0], identity[1], identity[3])):
            return None
        return {"at": at.astimezone(timezone.utc), "current": current, "working": working,
                "limit": limit, "events": counters, "identity": identity,
                "healthy": value.get("health") == "healthy"}
    except (KeyError, TypeError, ValueError, AttributeError):
        return None


def _p99(values: list[float]) -> float | None:
    if not values:
        return None
    return round(sorted(values)[math.ceil(len(values) * 0.99) - 1], 3)


def _slope(points: list[tuple[float, float]]) -> float | None:
    if len(points) < 2:
        return None
    mean_x = statistics.mean(x for x, _ in points)
    mean_y = statistics.mean(y for _, y in points)
    denominator = sum((x - mean_x) ** 2 for x, _ in points)
    if denominator == 0:
        return None
    return round(sum((x - mean_x) * (y - mean_y) for x, y in points) / denominator, 3)


def summarize(rows: list[Any], malformed_lines: int = 0) -> dict[str, Any]:
    """Evaluate sample completeness and resource signals; never declare overall acceptance."""
    valid = [parsed for row in rows if (parsed := _sample(row)) is not None]
    valid.sort(key=lambda row: row["at"])
    minutes: dict[datetime, tuple[float, float, int]] = {}
    for row in valid:
        minute = row["at"].replace(second=0, microsecond=0)
        current = row["current"] * 100 / row["limit"]
        working = row["working"] * 100 / row["limit"]
        prior = minutes.get(minute, (0.0, 0.0, 0))
        minutes[minute] = (max(current, prior[0]), max(working, prior[1]), max(row["current"], prior[2]))

    if valid:
        first, last = valid[0]["at"], valid[-1]["at"]
        span = (last - first).total_seconds()
        expected = int((last.replace(second=0, microsecond=0) - first.replace(second=0, microsecond=0)).total_seconds() // 60) + 1
        same_generation = len({row["identity"] for row in valid}) == 1
        limits = {row["limit"] for row in valid}
        same_limit = len(limits) == 1
        changed = any(previous["identity"] == current["identity"] and previous["events"] != current["events"]
                      for previous, current in zip(valid, valid[1:]))
        no_events = False if changed else (True if len(valid) >= 2 and same_generation else None)
    else:
        first = last = None
        span = 0.0
        expected = 0
        same_generation = same_limit = no_events = None
        limits = set()

    missing = max(0, expected - len(minutes))
    invalid = len(rows) - len(valid)
    complete = same_generation is True and same_limit is True and missing == 0 and invalid == 0 and malformed_lines == 0
    hourly: dict[datetime, list[int]] = {}
    for minute, values in minutes.items():
        hourly.setdefault(minute.replace(minute=0), []).append(values[2])
    complete_hours = sorted((hour, values) for hour, values in hourly.items() if len(values) == 60)
    if same_generation is True and same_limit is True and complete_hours:
        origin = complete_hours[0][0]
        low_points = [((hour-origin).total_seconds()/3600, min(values)/1024**2) for hour, values in complete_hours]
        median_points = [((hour-origin).total_seconds()/3600, statistics.median(values)/1024**2) for hour, values in complete_hours]
    else:
        low_points = []
        median_points = []
    return {
        "firstUtc": first.isoformat() if first else None,
        "lastUtc": last.isoformat() if last else None,
        "spanSeconds": round(span, 3),
        "validSamples": len(valid),
        "validMinutes": len(minutes),
        "missingMinutes": missing,
        "duplicateSamples": len(valid) - len(minutes),
        "invalidSamples": invalid,
        "malformedLines": malformed_lines,
        "sameGeneration": same_generation,
        "sameLimit": same_limit,
        "limitBytes": next(iter(limits)) if same_limit else None,
        "noNewLimitOrOomEvents": no_events,
        "nonHealthySamples": sum(not row["healthy"] for row in valid),
        "currentP99Percent": _p99([values[0] for values in minutes.values()]),
        "workingSetP99Percent": _p99([values[1] for values in minutes.values()]),
        "completeHours": len(complete_hours),
        "hourlyLowSlopeMiBPerHour": _slope(low_points),
        "hourlyMedianSlopeMiBPerHour": _slope(median_points),
        "sixHourEvidenceComplete": bool(complete and span >= 6 * 3600 and len(minutes) >= 360),
        "twentyFourHourEvidenceComplete": bool(complete and span >= 24 * 3600 and len(minutes) >= 1440),
        "overallAcceptance": None,
        "remainingChecks": "Compare thresholds, growth, backlog, source freshness, gaps, latency and other services separately.",
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("samples", type=Path, help="JSONL samples from the read-only observer")
    args = parser.parse_args()
    rows: list[Any] = []
    malformed = 0
    try:
        with args.samples.open(encoding="utf-8") as source:
            for line in source:
                try:
                    rows.append(json.loads(line))
                except json.JSONDecodeError:
                    malformed += 1
    except (OSError, UnicodeError) as error:
        print(f"Cannot read sample file: {type(error).__name__}", file=sys.stderr)
        return 2
    print(json.dumps(summarize(rows, malformed), ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
