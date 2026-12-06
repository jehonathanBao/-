"""Read-only, chronological comparison of naturally recorded behavior phases.

No orders, network, parameter search, migration, or prediction promotion. The
manifest hash/freeze date are researcher attestations, not proof of a holdout.
"""
from __future__ import annotations

import argparse
from bisect import bisect_left
from collections import Counter, defaultdict
from contextlib import closing
from datetime import datetime, timezone
import json
import math
from pathlib import Path
import random
import sqlite3
from statistics import fmean
from typing import Any

VERSION = "cwm_execution_process_v2"
DELIVERY_VERSION = "cwm_behavior_process_v1"
EVALUATION = "cwm_observation_path_v2"
REFERENCE = "monitor_btc_composite_mid"
HORIZON = 900_000
DAY = 86_400_000
CONTROLS = ("clock_baseline", "large_volume_baseline", "volume_momentum_baseline")


def receipt_valid(value: Any) -> bool:
    return isinstance(value, str) and 17 <= len(value) <= 22 and value.isascii() and value.isdigit()


def load_outcomes(path: Path, version: str, control_version: str | None = None,
        evaluation_version: str = EVALUATION) -> list[dict[str, Any]]:
    """A missing database is an error; never create it or apply migrations."""
    uri = path.resolve().as_uri() + "?mode=ro"
    with closing(sqlite3.connect(uri, uri=True, timeout=2.0)) as conn:
        conn.execute("PRAGMA query_only=ON")
        conn.execute("BEGIN")
        rows = conn.execute(
            "SELECT payload_json FROM contract_behavior_phase_outcomes "
            "WHERE behavior_version IN (?,?) AND evaluation_version=? AND horizon_sec=900 "
            "ORDER BY anchor_at_ms,process_id LIMIT 500001", (version, control_version or version, evaluation_version)
        ).fetchall()
        exists = conn.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='contract_behavior_anchors'").fetchone()
        receipts = set()
        if exists:
            for process, phase, ver, at, message in conn.execute(
                "SELECT process_id,phase,behavior_version,anchor_at_ms,message_id FROM contract_behavior_anchors "
                "WHERE phase='delivered' AND behavior_version=? LIMIT 500001", (version,)
            ):
                if receipt_valid(message):
                    receipts.add((process, phase, ver, at))
    if len(rows) > 500_000:
        raise ValueError("input_limit_exceeded_narrow_the_snapshot")
    result = [json.loads(value) for (value,) in rows]
    for value in result:
        # Never trust a receipt/proof flag embedded in an outcome payload.
        value["actualDeliveryVerified"] = (value.get("processId"), value.get("phase"),
            value.get("behaviorVersion"), value.get("anchorAtMs")) in receipts
    return result


def finite(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def eligible(row: dict[str, Any], version: str, evaluation_version: str = EVALUATION) -> bool:
    if not isinstance(row, dict):
        return False
    at = row.get("anchorAtMs")
    return (row.get("behaviorVersion") == version and row.get("evaluationVersion") == evaluation_version
        and row.get("horizonSec") == 900 and row.get("referenceSource") == REFERENCE
        and row.get("quoteCurrency") == "mixed_usd_usdt"
        and type(at) is int and at > 0 and isinstance(row.get("processId"), str)
        and row.get("status") in {"pending", "unknown", "complete"}
        and row.get("direction") in {"bullish", "bearish", "unknown", "neutral"})


def independent(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Greedy clock selection precedes knowledge of outcomes; no cherry picking."""
    result, seen, end = [], set(), -1
    for row in sorted(rows, key=lambda r: (r["anchorAtMs"], r["processId"])):
        key = (row["processId"], row["phase"], row["behaviorVersion"])
        if key in seen:
            continue
        seen.add(key)
        if row["anchorAtMs"] < end:
            continue
        result.append(row)
        end = row["anchorAtMs"] + HORIZON
    return result


def complete(row: dict[str, Any]) -> bool:
    price, price_at = row.get("referencePrice"), row.get("referenceSourceTsMs")
    return (row["status"] == "complete" and type(row.get("oneSided500")) is bool
        and finite(row.get("coverage")) and 0.95 <= row["coverage"] <= 1.0
        and finite(price) and price>0 and type(price_at) is int and 0<=row["anchorAtMs"]-price_at<=10000
        and type(row.get("maxGapMs")) is int and 0<=row["maxGapMs"]<=30000)


def directional(row: dict[str, Any]) -> bool:
    return (complete(row) and row.get("directionalApplicable") is True
        and row["direction"] in {"bullish", "bearish"}
        and all(finite(row.get(k)) for k in ("signedReturnBps", "directionalMfe", "directionalMae"))
        and row["directionalMfe"]>=0 and row["directionalMae"]>=0)


def favorable_first_touch(row: dict[str, Any]) -> bool:
    delay = row.get("observedFirstTouchAfterMs")
    return (directional(row) and type(delay) is int and 0 < delay <= HORIZON
        and row.get("observedFirstTouch") == {"bullish": "up", "bearish": "down"}[row["direction"]])


def feature_bin(row: dict[str, Any]) -> tuple[int, int] | None:
    """Only pre-observation features; never match on later excursions/returns."""
    features = row.get("features")
    if not isinstance(features, dict):
        return None
    at=features.get("asOfMs")
    if (features.get("lookbackSec") != 60 or type(at) is not int
        or not 0 <= row["anchorAtMs"]-at <= 10_000):
        return None
    volume, movement = features.get("volumeBtc"), features.get("precedingMoveBps")
    if not finite(volume) or volume <= 0 or not finite(movement):
        return None
    # Predeclared broad bins; these are matching strata, not optimized triggers.
    return bisect_left((100, 500, 1500, 5000), volume), bisect_left((-10, -2, 2, 10), movement)


def stratum(row: dict[str, Any], directional_control: bool) -> tuple[Any, ...] | None:
    features = feature_bin(row)
    if features is None:
        return None
    at = row["anchorAtMs"]
    return (at // DAY, at % DAY // 14_400_000, features,
        row["direction"] if directional_control else None)


def no_signal_control(row: dict[str, Any], signal_times: list[int]) -> bool:
    at = row["anchorAtMs"]
    index = bisect_left(signal_times, at)
    # A future signal cannot retroactively withdraw an opportunity that was
    # available at this anchor. Only already-observed phases can exclude it.
    return not any(0 <= at-signal_times[i] < HORIZON
        for i in (index-1, index) if 0 <= i < len(signal_times))


def day_interval(pairs: list[tuple[dict[str, Any], dict[str, Any]]], metric) -> dict[str, Any]:
    """Resample whole UTC days, preserving within-day dependence."""
    days: dict[int, list[float]] = defaultdict(list)
    for signal, control in pairs:
        value = metric(signal, control)
        if value is not None:
            days[signal["anchorAtMs"] // DAY].append(value)
    if not days:
        return dict(pairs=0, utcDays=0, meanDayDifference=None, dayBootstrap95=None)
    effects = [fmean(values) for _, values in sorted(days.items())]
    interval = None
    if len(effects) >= 2:
        rng = random.Random(20261018)
        draws = sorted(fmean(rng.choices(effects, k=len(effects))) for _ in range(2000))
        interval = [draws[49], draws[1949]]
    return dict(pairs=sum(map(len, days.values())), utcDays=len(days),
        meanDayDifference=fmean(effects), dayBootstrap95=interval)


def select_pairs(signals, controls, all_signals, cohort):
    signal_times = sorted(r["anchorAtMs"] for r in all_signals)
    raw = [r for r in controls if r.get("behavior") == cohort]
    candidates = independent([r for r in raw if no_signal_control(r, signal_times)])
    pools = defaultdict(list)
    for row in candidates:
        key = stratum(row, cohort != "clock_baseline")
        if key is not None:
            pools[key].append(row)
    pairs = []
    for signal in signals:
        key = stratum(signal, cohort != "clock_baseline")
        pool = pools.get(key, []) if key is not None else []
        # Selection uses only features and earlier timestamps, before reading
        # any future path/outcome. A later baseline is not a live opportunity.
        available = [i for i, r in enumerate(pool) if r["anchorAtMs"] + HORIZON <= signal["anchorAtMs"]]
        if not available:
            continue
        selected = max(available, key=lambda i: (pool[i]["anchorAtMs"], pool[i]["processId"]))
        pairs.append((signal, pool.pop(selected)))
    return raw, candidates, pairs


def pair_controls(signals, controls, all_signals, cohort, allocation=None) -> dict[str, Any]:
    raw, candidates, all_pairs = allocation or select_pairs(signals, controls, all_signals, cohort)
    keys = {(r["processId"],r["phase"],r["behaviorVersion"]) for r in signals}
    pairs = [(s,c) for s,c in all_pairs if (s["processId"],s["phase"],s["behaviorVersion"]) in keys]
    paired_keys = {(s["processId"],s["phase"],s["behaviorVersion"]) for s,_ in pairs}
    unmatched = [r for r in signals if (r["processId"],r["phase"],r["behaviorVersion"]) not in paired_keys]
    volatility = day_interval(pairs, lambda s, c:
        float(s["oneSided500"])-float(c["oneSided500"]) if complete(s) and complete(c) else None)
    signed = day_interval(pairs, lambda s, c:
        s["signedReturnBps"]-c["signedReturnBps"] if directional(s) and directional(c) else None)
    favorable = day_interval(pairs, lambda s, c:
        float(s["directionalMfe"] >= 500)-float(c["directionalMfe"] >= 500)
        if directional(s) and directional(c) else None)
    mfe = day_interval(pairs, lambda s,c: s["directionalMfe"]-c["directionalMfe"] if directional(s) and directional(c) else None)
    mae = day_interval(pairs, lambda s,c: s["directionalMae"]-c["directionalMae"] if directional(s) and directional(c) else None)
    first = day_interval(pairs, lambda s,c: float(favorable_first_touch(s))-float(favorable_first_touch(c))
        if directional(s) and directional(c) else None)
    lead = day_interval(pairs, lambda s,c: s["observedFirstTouchAfterMs"]-c["observedFirstTouchAfterMs"]
        if favorable_first_touch(s) and favorable_first_touch(c) else None)
    return dict(rawControls=len(raw), independentNoSignalControls=len(candidates), matchedPairs=len(pairs),
        unmatchedSignals=len(signals)-len(pairs), pairedUtcDays=volatility["utcDays"],
        sampledOneSided500Difference=volatility, signedEndpointBpsDifference=signed,
        favorable500Difference=favorable, directionalMfeDifference=mfe, directionalMaeDifference=mae,
        favorableFirstTouchDifference=first, observedFavorableCrossingLeadMsDifference=lead,
        requestedAlertBudget=len(signals), matchedAlertBudget=len(pairs), equalFullAlertBudget=bool(signals) and len(pairs)==len(signals),
        rawControlStates=dict(Counter(r["status"] for r in raw)),
        matchedSignalStates=dict(Counter(s["status"] for s,_ in pairs)),
        matchedControlStates=dict(Counter(c["status"] for _,c in pairs)),
        unmatchedSignalStates=dict(Counter(r["status"] for r in unmatched)),
        unmatchedReasonCounts=dict(Counter("missing_or_noncausal_60s_features" if feature_bin(r) is None
            else "no_unused_earlier_control_in_matching_stratum" for r in unmatched)),
        equalObservationBudget=True, selectionPolicy="latest_earlier_nonoverlapping_same_UTC_day_4h_and_preanchor_bins_without_reuse",
        controlExclusionPolicy="only_already_observed_signal_phases_in_previous_15m",
        pairAssignments=[dict(signalProcessId=s["processId"], controlProcessId=c["processId"],
            signalAnchorAtMs=s["anchorAtMs"],controlAnchorAtMs=c["anchorAtMs"]) for s,c in pairs])


def cohort_report(signals, controls, all_signals, selected=None, allocations=None, include_groups=True) -> dict[str, Any]:
    selected = independent(signals) if selected is None else selected
    allocations = allocations or {name: select_pairs(selected,controls,all_signals,name) for name in CONTROLS}
    states = Counter(r["status"] for r in selected)
    valid = [r for r in selected if complete(r)]
    signed = [r for r in selected if directional(r)]
    return dict(rawCandidates=len(signals), selectedCandidates=len(selected),
        overlappingCandidatesRemoved=len(signals)-len(selected),
        complete=len(valid), pending=states["pending"], unknown=states["unknown"],
        malformedComplete=sum(r["status"] == "complete" and not complete(r) for r in selected),
        noDirection=sum(r["direction"] in {"unknown", "neutral"} for r in selected),
        suppressedCandidates=sum(bool(r.get("suppressionReason")) for r in selected),
        suppressionReasonCounts=dict(Counter(r["suppressionReason"] for r in selected if r.get("suppressionReason"))),
        directionalEvaluable=len(signed), sampledOneSided500=sum(r["oneSided500"] for r in valid),
        meanSignedEndpointBps=fmean(r["signedReturnBps"] for r in signed) if signed else None,
        meanDirectionalMfe=fmean(r["directionalMfe"] for r in signed) if signed else None,
        meanDirectionalMae=fmean(r["directionalMae"] for r in signed) if signed else None,
        observedFavorableFirstTouch=sum(favorable_first_touch(r) for r in signed),
        meanObservedFavorableCrossingLeadMs=fmean(r["observedFirstTouchAfterMs"] for r in signed if favorable_first_touch(r))
            if any(favorable_first_touch(r) for r in signed) else None,
        behaviorDirectionCounts=dict(Counter(f'{r["behavior"]}:{r["direction"]}' for r in selected)),
        controls={name: pair_controls(selected, controls, all_signals, name, allocations[name]) for name in CONTROLS},
        byBehavior={name: cohort_report([r for r in signals if r.get("behavior")==name],controls,all_signals,
            [r for r in selected if r.get("behavior")==name],allocations,False)
            for name in sorted({r.get("behavior", "unknown") for r in signals})} if include_groups else {})


def compare(rows, freeze_ms: int, split_ms: int, end_ms: int, version: str, phase: str,
        control_version: str | None = None, retrospective: bool = False,
        evaluation_version: str = EVALUATION) -> dict[str, Any]:
    if (not (0 < freeze_ms and 0 < split_ms < end_ms) or (not retrospective and freeze_ms>split_ms)
        or phase not in {"detected", "confirmed", "delivered"}):
        raise ValueError("invalid_explicit_time_split_or_phase")
    control_version = control_version or version
    values = [r for r in rows if eligible(r, version,evaluation_version) or eligible(r, control_version,evaluation_version)]
    unverified = [r for r in values if r.get("behaviorVersion")==version and r.get("phase")=="delivered"
        and r.get("actualDeliveryVerified") is not True]
    signals = [r for r in values if r.get("phase") == phase and r.get("behaviorVersion")==version
        and (phase!="delivered" or r.get("actualDeliveryVerified") is True)]
    controls = [r for r in values if r.get("phase") == "control" and r.get("behaviorVersion")==control_version]
    def interval(start, end):
        candidates = [r for r in signals if start <= r["anchorAtMs"] and r["anchorAtMs"]+HORIZON <= end]
        baseline = [r for r in controls if start <= r["anchorAtMs"] and r["anchorAtMs"]+HORIZON <= end]
        # Exclusion includes all observed behavior phases, including suppressed
        # candidates, rather than only the selected or successful signal rows.
        all_signals = [r for r in values if r.get("phase") in {"detected", "confirmed", "delivered"}]
        return cohort_report(candidates, baseline, all_signals)
    development, holdout = interval(0, split_ms), interval(split_ms, end_ms)
    enough = all(v["pairedUtcDays"] >= 20 and v["matchedPairs"] >= 100 for v in holdout["controls"].values())
    return dict(evaluationVersion=evaluation_version, behaviorVersion=version, controlBehaviorVersion=control_version, phase=phase,
        legacyObservationClock=evaluation_version=="cwm_observation_path_v1",
        evaluationSemantics="legacy_source_horizon_received_before_evaluation_now" if evaluation_version=="cwm_observation_path_v1"
            else "source_and_received_at_or_before_each_anchor_horizon_end",
        referenceSource=REFERENCE, quoteCurrency="mixed_usd_usdt", horizonSec=900,
        freezeMs=freeze_ms, splitMs=split_ms, endMs=end_ms,
        unverifiedDeliveryRows=len(unverified),
        analysisDesign="retrospective_matched_observational_no_randomization",
        equalAlertBudgetScope="matched_independent_anchor_subset",
        prospectiveHoldoutAvailable=False,
        holdoutInterpretation="retrospective_partition_not_prospective_validation" if retrospective
            else "time_partition_with_researcher_freeze_attestation_not_independent_proof",
        freezeMeaning="current_source_manifest_timestamp_not_prior_rule_freeze" if retrospective
            else "researcher_rule_freeze_attestation_not_independent_proof",
        purgedAcrossSplit=sum(r["anchorAtMs"] < split_ms < r["anchorAtMs"]+HORIZON for r in signals),
        excludedAfterEnd=sum(r["anchorAtMs"]+HORIZON > end_ms for r in signals),
        development=development, holdout=holdout, predictiveStatus="unvalidated",
        holdoutSufficiency=("retrospective_comparison_samples_available" if retrospective else "comparison_samples_available")
            if enough else "insufficient_matched_days_or_pairs",
        limitations=["sampled_composite_mid_not_executable_price_or_pnl", "freeze_attestation_not_independent_proof",
            "day_clustering_does_not_prove_all_regime_independence", "no_component_ablation_or_parameter_search",
            "unknown_pending_and_unmatched_are_retained", "later_signals_do_not_retroactively_exclude_controls",
            "no_automatic_promotion"],
        leadTimeMeaning="observed_favorable_500_crossing_after_anchor_not_prediction_or_execution_latency",
        readOnly=True, executionEnabled=False)


def utc_ms(value: str) -> int:
    parsed = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if parsed.utcoffset() is None or parsed.utcoffset().total_seconds() != 0:
        raise argparse.ArgumentTypeError("explicit_UTC_timestamp_required")
    return int(parsed.timestamp()*1000)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", type=Path, required=True, help="Read-only snapshot containing the natural phase ledger")
    parser.add_argument("--freeze", type=utc_ms, required=True)
    parser.add_argument("--split", type=utc_ms, required=True)
    parser.add_argument("--end", type=utc_ms, required=True)
    parser.add_argument("--rule-manifest-sha256", required=True)
    parser.add_argument("--version", default=DELIVERY_VERSION,help="Signal producer version (default: %(default)s)")
    parser.add_argument("--evaluation-version",choices=("cwm_observation_path_v1",EVALUATION),default=EVALUATION,
        help="Evaluation clock version (default: %(default)s); legacy v1 requires explicit selection")
    parser.add_argument("--control-version",default=VERSION,
        help="Baseline producer version (default: %(default)s); never relabels shadow delivery")
    parser.add_argument("--retrospective", action="store_true",help="Current manifest may postdate data; both time partitions remain retrospective")
    parser.add_argument("--phase", choices=("detected", "confirmed", "delivered"), default="delivered",
        help="Signal phase (default: %(default)s)")
    return parser


def main() -> int:
    parser=build_parser()
    args = parser.parse_args()
    if len(args.rule_manifest_sha256) != 64 or any(c not in "0123456789abcdef" for c in args.rule_manifest_sha256):
        parser.error("rule_manifest_sha256_required")
    if args.end > int(datetime.now(timezone.utc).timestamp()*1000):
        parser.error("end_must_not_be_in_the_future")
    try:
        result = compare(load_outcomes(args.db, args.version,args.control_version,args.evaluation_version), args.freeze, args.split, args.end,
            args.version, args.phase, args.control_version,args.retrospective,args.evaluation_version)
    except (sqlite3.Error, ValueError, OSError, TypeError, KeyError):
        parser.exit(2, "comparison_unavailable_check_snapshot_schema_and_arguments\n")
    result["ruleManifestSha256Attestation"] = args.rule_manifest_sha256
    print(json.dumps(result, ensure_ascii=False, allow_nan=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
