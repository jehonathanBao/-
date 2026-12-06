"""Causal counterexamples for independent, ex-post large-move case review."""
from contextlib import closing
import hashlib
import importlib.util
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest

spec=importlib.util.spec_from_file_location("behavior_case_review",Path(__file__).with_name("behavior_case_review.py"))
module=importlib.util.module_from_spec(spec)
sys.modules[spec.name]=module
spec.loader.exec_module(module)
T0=1_800_000_000_000


def prices(direction=1):
    return [dict(sourceAtMs=T0+i*5000,receivedAtMs=T0+i*5000,price=100000+direction*i*5) for i in range(181)]


def full_prices(direction=1):
    return [dict(sourceAtMs=T0+i*5000,receivedAtMs=T0+i*5000,price=100000.0)
        for i in range(-80,0)]+prices(direction)


def audit(key,at,decision="rejected",**extra):
    value=dict(candidateId=key,sourceAtMs=at-1000,asOfMs=at,processId=key,
        behaviorVersion="v2",behavior="persistent_buy_pressure",direction="unknown",decision=decision,
        reasons=["insufficient_repeats"],supportingEvidence=["raw_buy_pressure"],
        missingEvidence=["independent_window"],sourceAdmitted=True,sourceQualified=False)
    value.update(extra)
    return value


class CaseReviewTests(unittest.TestCase):
    def test_finds_moves_without_any_signal_or_candidate_rules(self):
        result=module.review(full_prices(),[],[],T0-400000,T0+900000,price_available=True,audit_available=True)
        self.assertEqual(result["episodesFound"],1)
        episode=result["episodes"][0]
        self.assertEqual(episode["direction"],"up")
        self.assertEqual(episode["sourceCrossedAtMs"],T0+500000)
        self.assertEqual(episode["classification"],"no_recorded_pre_crossing_delivery")
        self.assertEqual(result["discoveryMode"],"ex_post_sampled_price_crossing_runs_not_alerts")
        self.assertEqual(result["predictiveStatus"],"unvalidated")
        self.assertEqual(result["computedOutcomeEvaluationVersion"],"cwm_observation_path_v2")

    def test_candidate_rejections_preserved_and_future_states_not_prediction(self):
        candidates=[audit("early",T0+50000),audit("late",T0+600000,decision="confirmed")]
        result=module.review(prices(),candidates,[],T0,T0+900000,price_available=True,audit_available=True)
        episode=result["episodes"][0]
        self.assertEqual([r["candidateId"] for r in episode["preCrossingCandidates"]],["early"])
        self.assertEqual(episode["preCrossingCandidates"][0]["missingEvidence"],["independent_window"])
        self.assertEqual(episode["laterCandidatesCount"],1)
        self.assertEqual(episode["phaseCounts"]["confirmed"],0)

    def test_only_real_receipts_count_as_delivery_with_positive_observed_lead(self):
        anchors=[dict(processId="p",phase="detected",behaviorVersion="v1",anchorAtMs=T0+50000,direction="bullish"),
            dict(processId="p",phase="delivered",behaviorVersion="v1",anchorAtMs=T0+100000,direction="bullish",actualDeliveryVerified=False),
            dict(processId="q",phase="delivered",behaviorVersion="v1",anchorAtMs=T0+150000,direction="bearish",actualDeliveryVerified=True)]
        result=module.review(full_prices(),[],anchors,T0-400000,T0+900000,price_available=True,audit_available=True)
        episode=result["episodes"][0]
        self.assertEqual(episode["phaseCounts"],dict(detected=1,confirmed=0,delivered=1))
        self.assertEqual(episode["phaseCountsByBehaviorVersion"]["v1"],dict(detected=1,confirmed=0,delivered=1))
        self.assertEqual(episode["directionallyAlignedDelivered"],0)
        self.assertEqual(episode["preCrossingPhases"][-1]["observedCrossingLeadMs"],350000)
        self.assertEqual(episode["classification"],"pre_crossing_delivery_opposed_or_undirected")

    def test_price_gaps_preserve_unknown_and_never_become_confident_miss(self):
        samples=[p for i,p in enumerate(prices()) if not 10<i<50]
        result=module.review(samples,[],[],T0,T0+900000,price_available=True,audit_available=False)
        episode=result["episodes"][0]
        self.assertEqual(episode["classification"],"unknown_price_coverage")
        self.assertLess(episode["pathCoverage"],0.95)
        self.assertEqual(result["auditCoverage"],"unavailable")
        self.assertEqual(result["windowPriceCoverageStatus"],"unknown_sampled_price_gaps")
        self.assertEqual(result["priceGapCount"],1)
        self.assertGreater(result["priceGapIntervals"][0]["gapMs"],30000)

    def test_episode_detection_covers_downside_and_nonqualifying_gaps_reset_runs(self):
        values=prices(-1)
        result=module.review(values,[],[],T0,T0+900000,price_available=True,audit_available=True)
        self.assertEqual(result["episodes"][0]["direction"],"down")
        self.assertEqual(result["episodesFound"],1)

    def test_output_limit_preserves_full_episode_count_and_marks_truncation(self):
        values=[dict(sourceAtMs=T0+i*5000,receivedAtMs=T0+i*5000,price=p)
            for i,p in enumerate([100000,100500,100000,100500,100000])]
        result=module.review(values,[],[],T0,T0+20000,price_available=True,audit_available=True,max_cases=1)
        self.assertGreater(result["episodesFound"],1)
        self.assertEqual(len(result["episodes"]),1)
        self.assertTrue(result["episodesTruncated"])

    def test_late_arriving_price_is_labelled_not_backdated_as_observed(self):
        values=prices()
        values[100]["receivedAtMs"]+=20000
        result=module.review(values,[],[],T0,T0+900000,price_available=True,audit_available=True)
        episode=result["episodes"][0]
        self.assertEqual(episode["crossingObservedAtMs"],T0+520000)
        self.assertEqual(episode["sourceCrossedAtMs"],T0+500000)

    def test_readonly_loader_missing_tables_is_explicit_and_preserves_database(self):
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"snapshot.sqlite"
            with closing(sqlite3.connect(path)) as conn:
                conn.execute("CREATE TABLE unrelated (id INTEGER)")
                conn.commit()
            before=hashlib.sha256(path.read_bytes()).hexdigest()
            result=module.load_snapshot(path,T0,T0+900000)
            self.assertFalse(result["price_available"])
            self.assertFalse(result["audit_available"])
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),before)

    def test_missing_database_never_created(self):
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"absent.sqlite"
            with self.assertRaises(sqlite3.Error):module.load_snapshot(path,T0,T0+900000)
            self.assertFalse(path.exists())

    def test_delivered_anchor_15m_uses_immutable_price_and_directional_path(self):
        anchor=dict(anchorAtMs=T0,referencePrice=100000.0,referenceSourceTsMs=T0,direction="bearish")
        outcome=module.anchor_outcome(prices(-1),anchor,T0+900000)
        self.assertEqual(outcome["status"],"complete")
        self.assertEqual(outcome["directionalMfe"],900)
        self.assertEqual(outcome["directionalMae"],0)
        self.assertEqual(outcome["observedFavorableCrossingLeadMs"],500000)
        anchor["referencePrice"]=None
        self.assertEqual(module.anchor_outcome(prices(-1),anchor,T0+900000)["reason"],"anchor_price_unavailable_no_backfill")

    def test_partial_opportunity_window_is_visible_and_is_not_confident_no_delivery(self):
        result=module.review(prices(),[],[],T0,T0+900000,price_available=True,audit_available=True)
        episode=result["episodes"][0]
        self.assertTrue(episode["opportunityLeftCensored"])
        self.assertEqual(episode["opportunityCoverageStatus"],"partial_snapshot_window")
        self.assertEqual(episode["classification"],"unknown_opportunity_window")

    def test_horizon_outcome_does_not_use_prices_received_after_horizon_deadline(self):
        values=prices()
        for value in values[130:]:value["receivedAtMs"]=T0+950000
        anchor=dict(anchorAtMs=T0,referencePrice=100000.0,referenceSourceTsMs=T0,direction="bullish")
        outcome=module.anchor_outcome(values,anchor,T0+1000000)
        self.assertEqual(outcome["status"],"unknown")
        self.assertEqual(outcome["lateArrivingPathSamplesExcluded"],51)

    def test_gap_in_full_opportunity_window_cannot_become_a_confident_miss(self):
        values=[p for p in full_prices() if not T0-350000<p["sourceAtMs"]<T0-250000]
        for value in values:
            if value["sourceAtMs"]<T0:value["price"]=100100.0
        result=module.review(values,[],[],T0-400000,T0+900000,price_available=True,audit_available=True)
        episode=result["episodes"][0]
        self.assertGreaterEqual(episode["pathCoverage"],0.95)
        self.assertEqual(episode["classification"],"unknown_opportunity_window")
        self.assertGreater(episode["opportunityMaxGapMs"],30000)

    def test_source_qualified_future_feature_state_is_not_early_candidate_support(self):
        candidate=audit("future",T0+50000)
        candidate["sourceAtMs"]=T0+100000
        result=module.review(prices(),[candidate],[],T0,T0+900000,price_available=True,audit_available=True)
        self.assertEqual(result["malformedCandidateRows"],1)
        self.assertEqual(result["episodes"][0]["preCrossingCandidatesCount"],0)

    def test_candidate_cases_exist_even_when_no_500_move_happens(self):
        values=prices()
        for value in values:value["price"]=100000.0
        result=module.review(values,[audit("rejected",T0+50000)],[],T0,T0+900000,
            price_available=True,audit_available=True)
        self.assertEqual(result["episodesFound"],0)
        self.assertEqual(result["candidateCases"][0]["decision"],"rejected")
        self.assertEqual(result["candidateCases"][0]["reasons"],["insufficient_repeats"])

    def test_source_owned_loader_uses_first_observation_and_real_receipt_only(self):
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"snapshot.sqlite"
            with closing(sqlite3.connect(path)) as conn:
                conn.execute("CREATE TABLE tof_alert_price_observations (reference_source TEXT,source_ts_ms INTEGER,received_at_ms INTEGER,price REAL)")
                conn.executemany("INSERT INTO tof_alert_price_observations VALUES(?,?,?,?)",
                    [("monitor_btc_composite_mid",r["sourceAtMs"],r["receivedAtMs"],r["price"]) for r in prices()])
                conn.execute("CREATE TABLE contract_behavior_candidate_audit (process_id TEXT,source_event_id TEXT,decision_key TEXT,first_observed_at_ms INTEGER,payload_json TEXT)")
                value=audit("candidate",T0+100000)
                value["asOfMs"]=T0+1000
                conn.execute("INSERT INTO contract_behavior_candidate_audit VALUES(?,?,?,?,?)",("candidate","source","rejected",T0+100000,json.dumps(value)))
                conn.execute("CREATE TABLE contract_behavior_anchors (process_id TEXT,phase TEXT,behavior_version TEXT,behavior TEXT,direction TEXT,anchor_at_ms INTEGER,source_at_ms INTEGER,reference_price REAL,reference_source_ts_ms INTEGER,suppression_reason TEXT,message_id TEXT)")
                for key,receipt in (("real","123456789012345678"),("shadow",None)):
                    conn.execute("INSERT INTO contract_behavior_anchors VALUES(?,?,?,?,?,?,?,?,?,?,?)",
                        (key,"delivered","v1","persistent_buy_pressure","bullish",T0+150000,T0+140000,100150.0,T0+150000,None,receipt))
                conn.commit()
            before=hashlib.sha256(path.read_bytes()).hexdigest()
            snapshot=module.load_snapshot(path,T0,T0+900000)
            result=module.review(**snapshot,start_ms=T0,end_ms=T0+900000)
            self.assertEqual(result["candidateCases"][0]["asOfMs"],T0+100000)
            self.assertEqual(result["episodes"][0]["phaseCounts"]["delivered"],1)
            self.assertEqual(result["unverifiedDeliveryRows"],1)
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),before)

    def test_source_metrics_are_bounded_whitelisted_and_unknowns_are_null(self):
        candidate=audit("metrics",T0+50000,sourceMetrics=dict(windowSec=900,totalVolumeBtc=1000.0,
            netVolumeBtc=-200.0,dataQuality=95,priceMovePct=-0.1,netParticipation=0.2,
            anomalyPercentile=99.0,baselineBins=720,coverage=0.99,alignedBinFraction=0.8,
            spotScore=90,followThresholdPct=0.1,spotStatus="confirmed",apiSecret="never_export"))
        result=module.review(prices(),[candidate],[],T0,T0+900000,price_available=True,audit_available=True)
        case=result["candidateCases"][0]
        self.assertEqual(case["sourceMetrics"]["netVolumeBtc"],-200.0)
        self.assertEqual(case["sourceMetrics"]["spotStatus"],"confirmed")
        self.assertNotIn("apiSecret",case["sourceMetrics"])
        self.assertEqual(result["episodes"][0]["preCrossingCandidates"][0]["sourceMetrics"],case["sourceMetrics"])
        candidate["sourceMetrics"].update(netVolumeBtc=1001.0,coverage=float('nan'),priceMovePct=float('inf'),spotStatus="unexpected secret text")
        case=module.review(prices(),[candidate],[],T0,T0+900000,price_available=True,audit_available=True)["candidateCases"][0]
        self.assertIsNone(case["sourceMetrics"]["netVolumeBtc"])
        self.assertIsNone(case["sourceMetrics"]["coverage"])
        self.assertIsNone(case["sourceMetrics"]["priceMovePct"])
        self.assertIsNone(case["sourceMetrics"]["spotStatus"])
        candidate["sourceMetrics"]["spotStatus"]={"unexpected":"object"}
        self.assertIsNone(module.candidate_case(candidate)["sourceMetrics"]["spotStatus"])
        candidate["sourceMetrics"]["followThresholdPct"]=0.01
        clamped=module.candidate_case(candidate)["sourceMetrics"]
        self.assertEqual(clamped["followThresholdPct"],0.01)
        self.assertEqual(clamped["effectiveFollowThresholdPct"],0.02)
        candidate["sourceMetrics"]["followThresholdPct"]=0.8
        clamped=module.candidate_case(candidate)["sourceMetrics"]
        self.assertEqual(clamped["followThresholdPct"],0.8)
        self.assertEqual(clamped["effectiveFollowThresholdPct"],0.5)
        candidate["sourceMetrics"]["spotStatus"]="missing"
        self.assertEqual(module.candidate_case(candidate)["sourceMetrics"]["spotStatus"],"missing")
        del candidate["sourceMetrics"]
        case=module.review(prices(),[candidate],[],T0,T0+900000,price_available=True,audit_available=True)["candidateCases"][0]
        self.assertIsNone(case["sourceMetrics"])
        self.assertEqual(case["sourceMetricsStatus"],"unavailable")


if __name__=="__main__":unittest.main()
