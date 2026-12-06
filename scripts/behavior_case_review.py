"""Read-only ex-post review of sampled $500 price crossings and recorded decisions.

Crossing discovery does not use signal rules. It is hindsight analysis, never an
alert generator, execution path, strategy validation, or notification sender.
"""
from __future__ import annotations

import argparse
from bisect import bisect_left
from collections import Counter, deque
from contextlib import closing
from datetime import datetime, timezone
import json
import math
from pathlib import Path
import sqlite3
from typing import Any

REFERENCE = "monitor_btc_composite_mid"
HORIZON = 900_000
MAX_ROWS = 500_000
SLOT = 5_000
CANDIDATE_FIELDS = ("candidateId","processId","sourceAtMs","asOfMs","behaviorVersion","behavior",
    "direction","decision","reasons","supportingEvidence","missingEvidence","hypothesisDirection",
    "priceValidationStatus","sourceAdmitted","sourceQualified")


def finite(value: Any) -> bool:
    return isinstance(value,(int,float)) and not isinstance(value,bool) and math.isfinite(value)


def candidate_case(row: dict[str, Any]) -> dict[str, Any]:
    """Export the public typed source evidence, never arbitrary payload keys."""
    result={key:row.get(key) for key in CANDIDATE_FIELDS}
    source=row.get("sourceMetrics")
    if not isinstance(source,dict):
        return dict(result,sourceMetrics=None,sourceMetricsStatus="unavailable")
    bounds={"windowSec":(0,3600),"totalVolumeBtc":(0,10_000_000),"dataQuality":(0,100),
        "priceMovePct":(-1_000_000,1_000_000),"netParticipation":(0,1),"anomalyPercentile":(0,100),
        "baselineBins":(0,1_000_000),"coverage":(0,1),"alignedBinFraction":(0,1),
        "spotScore":(0,100),"followThresholdPct":(0,1_000_000)}
    metrics={key:source.get(key) if finite(source.get(key)) and lo<=source[key]<=hi else None
        for key,(lo,hi) in bounds.items()}
    for key in ("windowSec","baselineBins"):
        if type(metrics[key]) is not int:
            metrics[key]=None
    volume,net=metrics["totalVolumeBtc"],source.get("netVolumeBtc")
    metrics["netVolumeBtc"]=net if finite(net) and volume is not None and abs(net)<=volume else None
    if metrics["followThresholdPct"]==0:
        metrics["followThresholdPct"]=None
    declared=metrics["followThresholdPct"]
    metrics["effectiveFollowThresholdPct"]=min(0.5,max(0.02,declared)) if declared is not None else None
    status=source.get("spotStatus")
    metrics["spotStatus"]=status if isinstance(status,str) and status in {"confirmed","divergent","unknown","unavailable","missing",
        "not_applicable","not_confirmed","pending","neutral","insufficient_evidence","insufficient_data"} else None
    return dict(result,sourceMetrics=metrics,sourceMetricsStatus="recorded_bounded_values"
        if all(value is not None for value in metrics.values()) else "partial_or_invalid_values_retained_as_null")


def load_snapshot(path: Path, start_ms: int, end_ms: int) -> dict[str, Any]:
    """Use explicit read-only SQLite mode; never migrate or create a database."""
    with closing(sqlite3.connect(path.resolve().as_uri()+"?mode=ro",uri=True,timeout=2.0)) as conn:
        conn.execute("PRAGMA query_only=ON")
        conn.execute("BEGIN")
        tables={r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        def bounded(query,parameters):
            rows=conn.execute(query+" LIMIT 500001",parameters).fetchall()
            if len(rows)>MAX_ROWS:
                raise ValueError("input_limit_exceeded_narrow_snapshot_window")
            return rows
        price_available="tof_alert_price_observations" in tables
        prices=[]
        if price_available:
            prices=[dict(sourceAtMs=t,receivedAtMs=r,price=p) for t,r,p in bounded(
                "SELECT source_ts_ms,received_at_ms,price FROM tof_alert_price_observations "
                "WHERE reference_source=? AND source_ts_ms>=? AND source_ts_ms<=? AND received_at_ms<=? "
                "ORDER BY source_ts_ms,received_at_ms",(REFERENCE,start_ms,end_ms,end_ms))]
        audit_available="contract_behavior_candidate_audit" in tables
        candidates=[]
        if audit_available:
            rows=bounded("SELECT first_observed_at_ms,payload_json FROM contract_behavior_candidate_audit "
                "WHERE first_observed_at_ms>=? AND first_observed_at_ms<=? "
                "ORDER BY first_observed_at_ms,process_id,source_event_id,decision_key",(start_ms,end_ms))
            for observed,payload in rows:
                value=json.loads(payload)
                # The first actual source-worker observation owns this time.
                # Later mutable last-observed timestamps cannot backdate it.
                value["asOfMs"]=observed
                candidates.append(value)
        anchors=[]
        anchor_available="contract_behavior_anchors" in tables
        if anchor_available:
            for process,phase,version,behavior,direction,at,source,p0,pts,reason,message in bounded(
                "SELECT process_id,phase,behavior_version,behavior,direction,anchor_at_ms,source_at_ms,"
                "reference_price,reference_source_ts_ms,suppression_reason,message_id "
                "FROM contract_behavior_anchors WHERE anchor_at_ms>=? AND anchor_at_ms<=? "
                "ORDER BY anchor_at_ms,process_id,phase",(start_ms,end_ms)):
                receipt=(isinstance(message,str) and 17<=len(message)<=22 and message.isascii() and message.isdigit())
                anchors.append(dict(processId=process,phase=phase,behaviorVersion=version,behavior=behavior,
                    direction=direction,anchorAtMs=at,sourceAtMs=source,referencePrice=p0,
                    referenceSourceTsMs=pts,suppressionReason=reason,actualDeliveryVerified=phase=="delivered" and receipt))
    return dict(prices=prices,candidates=candidates,anchors=anchors,price_available=price_available,
        audit_available=audit_available,anchor_available=anchor_available)


def valid_prices(values, start, end):
    """Keep source-time ordering and reject malformed or not-yet-received data."""
    result={}
    for value in values:
        at,received,p=value.get("sourceAtMs"),value.get("receivedAtMs"),value.get("price")
        if (type(at) is int and type(received) is int and start<=at<=end
            and at<=received<=end and finite(p) and p>0):
            old=result.get(at)
            if old is None or received<old["receivedAtMs"]:
                result[at]=value
    return [result[at] for at in sorted(result)]


def crossings(prices):
    """Every transition into a rolling-15m up/down-$500 crossing run, O(n).

    Consecutive qualifying samples in one direction form one run. Up and down
    runs may overlap; every observed transition is retained before output caps.
    """
    low,high=deque(),deque()
    active={"up":False,"down":False}
    for index,value in enumerate(prices):
        at,p=value["sourceAtMs"],value["price"]
        for queue in (low,high):
            while queue and prices[queue[0]]["sourceAtMs"]<at-HORIZON:
                queue.popleft()
        for direction,queue in (("up",low),("down",high)):
            extreme=prices[queue[0]] if queue else value
            move=(p-extreme["price"]) if direction=="up" else (extreme["price"]-p)
            qualifies=move>=500
            if qualifies and not active[direction]:
                yield dict(direction=direction,sourceStartAtMs=extreme["sourceAtMs"],
                    sourceCrossedAtMs=at,crossingObservedAtMs=value["receivedAtMs"],
                    startPrice=extreme["price"],crossingPrice=p,sampledMoveUsd=move)
            active[direction]=qualifies
        while low and prices[low[-1]]["price"]>p:
            low.pop()
        while high and prices[high[-1]]["price"]<p:
            high.pop()
        low.append(index)
        high.append(index)


def path_quality(prices,start,end):
    points=[p for p in prices if start<=p["sourceAtMs"]<=end]
    if end<=start or not points:
        return 0.0,end-start
    slots={min((p["sourceAtMs"]-start)//SLOT,(end-start-1)//SLOT) for p in points}
    coverage=min(1.0,len(slots)/math.ceil((end-start)/SLOT))
    times=[start]+[p["sourceAtMs"] for p in points]+[end]
    return coverage,max(b-a for a,b in zip(times,times[1:]))


def anchor_outcome(prices,anchor,end_ms):
    """Independent calculation from the immutable anchor; never backfill p0."""
    at,p0,pts=anchor.get("anchorAtMs"),anchor.get("referencePrice"),anchor.get("referenceSourceTsMs")
    if type(at) is not int:
        return dict(status="unknown",reason="invalid_anchor_time")
    if at+HORIZON>end_ms:
        return dict(status="pending",reason="anchor_15m_not_elapsed")
    if not finite(p0) or p0<=0 or type(pts) is not int or not 0<=at-pts<=10000:
        return dict(status="unknown",reason="anchor_price_unavailable_no_backfill")
    deadline=at+HORIZON
    all_path=[p for p in prices if at<p["sourceAtMs"]<=deadline]
    path=[p for p in all_path if type(p.get("receivedAtMs")) is int and p["sourceAtMs"]<=p["receivedAtMs"]<=deadline]
    late_excluded=len(all_path)-len(path)
    slots={(p["sourceAtMs"]-at-1)//SLOT for p in path}
    coverage=len(slots)/(HORIZON/SLOT)
    times=[at]+[p["sourceAtMs"] for p in path]+[deadline]
    gap=max(b-a for a,b in zip(times,times[1:]))
    if coverage<0.95 or gap>30000 or not path or at+HORIZON-path[-1]["sourceAtMs"]>10000:
        return dict(status="unknown",reason="sampled_path_incomplete",coverage=coverage,maxGapMs=gap,
            lateArrivingPathSamplesExcluded=late_excluded,evaluationClock="received_by_anchor_plus_15m")
    up=max([0.0]+[p["price"]-p0 for p in path])
    down=max([0.0]+[p0-p["price"] for p in path])
    direction=anchor.get("direction")
    first=next((p for p in path if abs(p["price"]-p0)>=500),None)
    side=("up" if first["price"]>p0 else "down") if first else None
    delay=first["sourceAtMs"]-at if first else None
    return dict(status="complete",coverage=coverage,maxGapMs=gap,
        lateArrivingPathSamplesExcluded=late_excluded,evaluationClock="received_by_anchor_plus_15m",
        oneSided500=max(up,down)>=500,directionalApplicable=direction in {"bullish","bearish"},
        directionalMfe=(up if direction=="bullish" else down) if direction in {"bullish","bearish"} else None,
        directionalMae=(down if direction=="bullish" else up) if direction in {"bullish","bearish"} else None,
        observedFirstTouch=side,observedFirstTouchAfterMs=delay,
        observedFavorableCrossingLeadMs=delay if side=={"bullish":"up","bearish":"down"}.get(direction) else None)


def review(prices,candidates,anchors,start_ms,end_ms,*,price_available,audit_available,
        anchor_available=True,max_cases=200):
    if not (0<start_ms<end_ms) or not 1<=max_cases<=10000:
        raise ValueError("invalid_window_or_case_limit")
    samples=valid_prices(prices,start_ms,end_ms)
    malformed_candidates=sum(type(r.get("asOfMs")) is not int or type(r.get("sourceAtMs")) is not int
        or not 0<r["sourceAtMs"]<=r["asOfMs"] for r in candidates)
    candidates=sorted([r for r in candidates if type(r.get("asOfMs")) is int and type(r.get("sourceAtMs")) is int
        and 0<r["sourceAtMs"]<=r["asOfMs"] and start_ms<=r["asOfMs"]<=end_ms],key=lambda r:r["asOfMs"])
    anchors=sorted([r for r in anchors if type(r.get("anchorAtMs")) is int
        and start_ms<=r["anchorAtMs"]<=end_ms],key=lambda r:r["anchorAtMs"])
    candidate_times=[r["asOfMs"] for r in candidates]
    anchor_times=[r["anchorAtMs"] for r in anchors]
    source_times=[r["sourceAtMs"] for r in samples]
    episodes=[]
    classifications=Counter()
    found=0
    for episode in crossings(samples):
        found+=1
        cross=episode["sourceCrossedAtMs"]
        opportunity=max(start_ms,cross-HORIZON)
        start=episode["sourceStartAtMs"]
        scope=[p for p in samples[bisect_left(source_times,start):bisect_left(source_times,cross+1)]
            if p["receivedAtMs"]<=episode["crossingObservedAtMs"]]
        coverage,gap=path_quality(scope,start,cross)
        opportunity_samples=samples[bisect_left(source_times,opportunity):bisect_left(source_times,cross+1)]
        available_opportunity=[p for p in opportunity_samples if p["receivedAtMs"]<=episode["crossingObservedAtMs"]]
        opportunity_coverage,opportunity_gap=path_quality(available_opportunity,opportunity,cross)
        pre_candidates=candidates[bisect_left(candidate_times,opportunity):bisect_left(candidate_times,cross)]
        phases=[]
        for anchor in anchors[bisect_left(anchor_times,opportunity):bisect_left(anchor_times,cross)]:
            phase=anchor.get("phase")
            if phase not in {"detected","confirmed","delivered"}:
                continue
            if phase=="delivered" and anchor.get("actualDeliveryVerified") is not True:
                continue
            phases.append({k:anchor.get(k) for k in ("processId","phase","behaviorVersion","behavior","direction","anchorAtMs","suppressionReason")})
            phases[-1]["observedCrossingLeadMs"]=cross-anchor["anchorAtMs"]
            if len(episodes)<max_cases:
                phases[-1]["anchor15m"]=anchor_outcome(samples,anchor,end_ms)
        counts={phase:sum(r["phase"]==phase for r in phases) for phase in ("detected","confirmed","delivered")}
        versions={r.get("behaviorVersion","unknown") for r in phases}
        version_counts={version:{phase:sum(r["phase"]==phase and r.get("behaviorVersion")==version for r in phases)
            for phase in ("detected","confirmed","delivered")} for version in sorted(versions)}
        aligned=sum(r["phase"]=="delivered" and r.get("direction")=={"up":"bullish","down":"bearish"}[episode["direction"]] for r in phases)
        if coverage<0.95 or gap>30000:
            classification="unknown_price_coverage"
        elif cross-HORIZON<start_ms or opportunity_coverage<0.95 or opportunity_gap>30000:
            classification="unknown_opportunity_window"
        elif not anchor_available:
            classification="unknown_phase_ledger_coverage"
        elif aligned:
            classification="directionally_aligned_pre_crossing_delivery"
        elif counts["delivered"]:
            classification="pre_crossing_delivery_opposed_or_undirected"
        else:
            classification="no_recorded_pre_crossing_delivery"
        classifications[classification]+=1
        if len(episodes)<max_cases:
            episode.update(opportunityStartAtMs=opportunity,opportunityEndExclusiveAtMs=cross,
                opportunityLeftCensored=cross-HORIZON<start_ms,
                opportunityCoverageStatus="partial_snapshot_window" if cross-HORIZON<start_ms else "full_time_window_record_coverage_unknown",
                opportunityPriceCoverage=opportunity_coverage,opportunityMaxGapMs=opportunity_gap,
                lateArrivingOpportunitySamplesExcluded=len(opportunity_samples)-len(available_opportunity),
                pathCoverage=coverage,maxGapMs=gap,classification=classification,
                candidateAuditCoverage="available_recorded_rows_only" if audit_available else "unavailable",
                phaseCounts=counts,directionallyAlignedDelivered=aligned,preCrossingPhases=phases[:200],
                phaseCountsByBehaviorVersion=version_counts,
                preCrossingPhasesCount=len(phases),preCrossingPhasesTruncated=len(phases)>200,
                preCrossingCandidates=[candidate_case(r) for r in pre_candidates[:200]],
                preCrossingCandidatesCount=len(pre_candidates),preCrossingCandidatesTruncated=len(pre_candidates)>200,
                laterCandidatesCount=bisect_left(candidate_times,min(end_ms+1,cross+HORIZON))-bisect_left(candidate_times,cross))
            episodes.append(episode)
    coverage,gap=path_quality(samples,start_ms,end_ms)
    boundaries=[start_ms]+source_times+[end_ms]
    gaps=[dict(fromSourceAtMs=a,toSourceAtMs=b,gapMs=b-a) for a,b in zip(boundaries,boundaries[1:]) if b-a>30000]
    return dict(reportVersion="cwm_case_review_v1",referenceSource=REFERENCE,quoteCurrency="mixed_usd_usdt",
        computedOutcomeEvaluationVersion="cwm_observation_path_v2",persistedLedgerOutcomesReused=False,
        evaluationSemantics="source_and_received_at_or_before_each_anchor_horizon_end",
        startMs=start_ms,endMs=end_ms,horizonSec=900,thresholdUsd=500,
        discoveryMode="ex_post_sampled_price_crossing_runs_not_alerts",
        episodeDefinition="transition_into_rolling_15m_500_USD_up_or_down_crossing_run",
        opportunityDefinition="fixed_prior_15m_source_time_window_excludes_crossing_and_later_records",
        rawPriceRows=len(prices),validPriceSamples=len(samples),priceTableAvailable=price_available,
        sampledWindowCoverage=coverage,maxWindowGapMs=gap,
        windowPriceCoverageStatus="unavailable" if not price_available else "complete_sampled_window"
            if coverage>=0.95 and gap<=30000 else "unknown_sampled_price_gaps",
        priceGapThresholdMs=30000,priceGapCount=len(gaps),priceGapIntervals=gaps[:200],priceGapIntervalsTruncated=len(gaps)>200,
        auditCoverage="available_recorded_rows_only" if audit_available else "unavailable",
        phaseLedgerCoverage="available_recorded_rows_only" if anchor_available else "unavailable",
        candidateRows=len(candidates),malformedCandidateRows=malformed_candidates,
        candidateDecisionCounts=dict(Counter(r.get("decision","unknown") for r in candidates)),
        candidateCases=[candidate_case(r) for r in candidates[:max_cases]],
        candidateCasesTruncated=len(candidates)>max_cases,
        phaseRows=len(anchors),unverifiedDeliveryRows=sum(r.get("phase")=="delivered" and r.get("actualDeliveryVerified") is not True for r in anchors),
        episodesFound=found,episodesReturned=len(episodes),episodesTruncated=found>len(episodes),
        classificationCounts=dict(classifications),episodes=episodes,predictiveStatus="unvalidated",
        readOnly=True,executionEnabled=False,
        limitations=["ex_post_discovery_not_predictive_signal", "sampled_mid_not_trades_or_pnl",
            "missing_rows_are_not_proof_no_signal_existed", "pre_crossing_overlap_does_not_prove_causation",
            "no_backfilled_anchor_price", "crossing_lead_is_observed_not_prediction", "no_automatic_promotion"])


def utc_ms(value):
    parsed=datetime.fromisoformat(value.replace("Z","+00:00"))
    if parsed.utcoffset() is None or parsed.utcoffset().total_seconds()!=0:
        raise argparse.ArgumentTypeError("explicit_UTC_timestamp_required")
    return int(parsed.timestamp()*1000)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db",type=Path,required=True)
    parser.add_argument("--start",type=utc_ms,required=True)
    parser.add_argument("--end",type=utc_ms,required=True)
    parser.add_argument("--max-cases",type=int,default=200)
    args=parser.parse_args()
    if args.end>int(datetime.now(timezone.utc).timestamp()*1000):
        parser.error("end_must_not_be_in_the_future")
    try:
        result=review(**load_snapshot(args.db,args.start,args.end),start_ms=args.start,end_ms=args.end,max_cases=args.max_cases)
    except (sqlite3.Error,ValueError,OSError,TypeError,KeyError):
        parser.exit(2,"case_review_unavailable_check_snapshot_schema_and_arguments\n")
    print(json.dumps(result,ensure_ascii=False,allow_nan=False,indent=2))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
