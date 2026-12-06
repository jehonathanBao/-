"""Counterexamples for chronological, read-only behavior research."""
import importlib.util
import hashlib
import json
from contextlib import closing
from pathlib import Path
import sys
import tempfile
import sqlite3
import unittest

spec = importlib.util.spec_from_file_location("behavior_comparison", Path(__file__).with_name("behavior_comparison.py"))
module = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = module
spec.loader.exec_module(module)
T0 = 1_800_000_000_000
VERSION = "cwm_execution_process_v2"

def row(key, at, phase="confirmed", behavior="persistent_buy_pressure", **extra):
    return dict(processId=key, anchorAtMs=at, sourceAtMs=at-1000, phase=phase, behaviorVersion=VERSION,
        evaluationVersion="cwm_observation_path_v2", horizonSec=900, status="complete", direction="bullish",
        referenceSource="monitor_btc_composite_mid", quoteCurrency="mixed_usd_usdt", coverage=1.0,
        referencePrice=100000.0,referenceSourceTsMs=at-1000,maxGapMs=5000,
        oneSided500=True, signedReturnBps=10.0, directionalApplicable=True, directionalMfe=600.0,
        directionalMae=20.0, behavior=behavior, features=dict(volumeBtc=700.0, netParticipation=0.2, precedingMoveBps=5.0,lookbackSec=60,asOfMs=at-1000), **extra)

class ComparisonTests(unittest.TestCase):
    def compare(self, rows):
        return module.compare(rows, T0-3600000, T0, T0+86400000, VERSION, "confirmed")

    def test_cross_boundary_and_overlap_are_purged_before_metrics(self):
        result=self.compare([row("cross",T0-1000),row("one",T0+1000),row("overlap",T0+2000)])
        self.assertEqual(result["purgedAcrossSplit"],1)
        self.assertEqual(result["holdout"]["selectedCandidates"],1)
        self.assertEqual(result["holdout"]["overlappingCandidatesRemoved"],1)
        self.assertEqual(result["equalAlertBudgetScope"],"matched_independent_anchor_subset")

    def test_unknown_pending_and_no_direction_remain_in_denominators(self):
        a=row("a",T0+1000); a.update(status="unknown",oneSided500=None,signedReturnBps=None)
        b=row("b",T0+1800000);b.update(status="pending",oneSided500=None,signedReturnBps=None)
        c=row("c",T0+3600000);c.update(direction="unknown",directionalApplicable=False,signedReturnBps=None)
        result=self.compare([a,b,c])["holdout"]
        self.assertEqual((result["selectedCandidates"],result["unknown"],result["pending"],result["directionalEvaluable"]),(3,1,1,0))

    def test_control_overlap_with_any_signal_is_not_a_no_signal_control(self):
        control=row("ctrl",T0+1000,phase="control",behavior="clock_baseline")
        result=self.compare([row("sig",T0+1000),control])
        self.assertEqual(result["holdout"]["controls"]["clock_baseline"]["matchedPairs"],0)
        self.assertEqual(result["predictiveStatus"],"unvalidated")

    def test_future_and_other_versions_do_not_supply_evidence(self):
        old=row("old",T0+1000);old["behaviorVersion"]="legacy_v1"
        future=row("future",T0+86400001)
        result=self.compare([old,future])
        self.assertEqual(result["holdout"]["selectedCandidates"],0)
        self.assertEqual(result["predictiveStatus"],"unvalidated")

    def test_matched_controls_are_equal_budget_and_clustered_by_utc_day(self):
        values=[]
        for day in range(3):
            at=T0+day*86400000+1000
            values += [row(f"s{day}",at+1800000),row(f"c{day}",at,phase="control",behavior="large_volume_baseline")]
        result=module.compare(values,T0-3600000,T0,T0+4*86400000,VERSION,"confirmed")
        stats=result["holdout"]["controls"]["large_volume_baseline"]
        self.assertEqual(stats["matchedPairs"],3)
        self.assertEqual(stats["pairedUtcDays"],3)
        self.assertEqual(result["holdoutSufficiency"],"insufficient_matched_days_or_pairs")

    def test_readonly_missing_database_never_creates_file(self):
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"missing.sqlite"
            with self.assertRaises(Exception):module.load_outcomes(path,VERSION)
            self.assertFalse(path.exists())

    def test_unknown_or_incompatible_feature_window_cannot_match_controls(self):
        signal=row("long-execution",T0+1800000);signal["sourceWindowSec"]=900
        control=row("minute-control",T0+1000,phase="control",behavior="large_volume_baseline")
        valid=self.compare([signal,control])["holdout"]["controls"]["large_volume_baseline"]
        self.assertEqual(valid["matchedPairs"],1,"both populations use the same60s background despite source duration")
        signal["features"]["lookbackSec"]=900
        invalid=self.compare([signal,control])["holdout"]["controls"]["large_volume_baseline"]
        self.assertEqual(invalid["matchedPairs"],0)

    def test_existing_ledger_roundtrip_is_readonly_and_preserves_file(self):
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"ledger.sqlite"
            with closing(sqlite3.connect(path)) as conn:
                conn.execute("CREATE TABLE contract_behavior_phase_outcomes (payload_json TEXT, behavior_version TEXT, evaluation_version TEXT, horizon_sec INTEGER, anchor_at_ms INTEGER, process_id TEXT)")
                value=row("natural-shape-fixture",T0+1000)
                conn.execute("INSERT INTO contract_behavior_phase_outcomes VALUES(?,?,?,?,?,?)",
                    (json.dumps(value),VERSION,"cwm_observation_path_v2",900,T0+1000,value["processId"]))
                conn.commit()
            before=hashlib.sha256(path.read_bytes()).hexdigest()
            values=module.load_outcomes(path,VERSION)
            self.assertEqual(self.compare(values)["holdout"]["selectedCandidates"],1)
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),before)

    def test_future_controls_are_not_selected_and_budget_shortage_is_explicit(self):
        signal=row("s",T0+1000)
        control=row("future",T0+1800000,phase="control",behavior="large_volume_baseline")
        stats=self.compare([signal,control])["holdout"]["controls"]["large_volume_baseline"]
        self.assertEqual(stats["matchedPairs"],0)
        self.assertFalse(stats["equalFullAlertBudget"])
        self.assertEqual(stats["requestedAlertBudget"],1)

    def test_pair_selection_ignores_outcomes_and_does_not_reuse_control(self):
        controls=[row("c",T0+1000,phase="control",behavior="large_volume_baseline")]
        signals=[row("a",T0+1800000),row("b",T0+3600000,behavior="short_squeeze")]
        first=self.compare(signals+controls)["holdout"]
        signals[0].update(status="unknown",oneSided500=None)
        second=self.compare(signals+controls)["holdout"]
        a=first["controls"]["large_volume_baseline"]
        b=second["controls"]["large_volume_baseline"]
        self.assertEqual(a["pairAssignments"],b["pairAssignments"])
        self.assertEqual(a["matchedPairs"],1)
        self.assertEqual(sum(v["controls"]["large_volume_baseline"]["matchedPairs"] for v in first["byBehavior"].values()),1)

    def test_delivered_requires_anchor_receipt_not_a_payload_claim(self):
        delivered=row("delivery",T0+1000,phase="delivered")
        stats=module.compare([delivered],T0-3600000,T0,T0+86400000,VERSION,"delivered")
        self.assertEqual(stats["holdout"]["selectedCandidates"],0)
        self.assertEqual(stats["unverifiedDeliveryRows"],1)

    def test_directional_first_touch_is_observed_after_anchor_and_preserves_suppression(self):
        signal=row("s",T0+1800000)
        signal.update(observedFirstTouch="up",observedFirstTouchAfterMs=50000,suppressionReason="shadow_only")
        control=row("c",T0+1000,phase="control",behavior="large_volume_baseline")
        control.update(observedFirstTouch="down",observedFirstTouchAfterMs=10000)
        result=self.compare([signal,control])["holdout"]
        self.assertEqual(result["suppressedCandidates"],1)
        self.assertEqual(result["observedFavorableFirstTouch"],1)
        self.assertEqual(result["meanObservedFavorableCrossingLeadMs"],50000)
        self.assertEqual(result["controls"]["large_volume_baseline"]["directionalMaeDifference"]["pairs"],1)
        signal["observedFirstTouchAfterMs"]=-1
        self.assertEqual(self.compare([signal])["holdout"]["observedFavorableFirstTouch"],0)

    def test_delivered_loader_joins_receipt_and_anchor_identity(self):
        with tempfile.TemporaryDirectory() as temp:
            path=Path(temp)/"delivered.sqlite"
            with closing(sqlite3.connect(path)) as conn:
                conn.execute("CREATE TABLE contract_behavior_phase_outcomes (payload_json TEXT, behavior_version TEXT, evaluation_version TEXT, horizon_sec INTEGER, anchor_at_ms INTEGER, process_id TEXT, phase TEXT)")
                conn.execute("CREATE TABLE contract_behavior_anchors (process_id TEXT, phase TEXT, behavior_version TEXT, anchor_at_ms INTEGER, message_id TEXT)")
                for key,receipt,offset in (("valid","123456789012345678",0),("dry","dry-run",0),("mismatch","123456789012345679",1)):
                    value=row(key,T0+1000,phase="delivered")
                    conn.execute("INSERT INTO contract_behavior_phase_outcomes VALUES(?,?,?,?,?,?,?)",(json.dumps(value),VERSION,"cwm_observation_path_v2",900,T0+1000,key,"delivered"))
                    conn.execute("INSERT INTO contract_behavior_anchors VALUES(?,?,?,?,?)",(key,"delivered",VERSION,T0+1000+offset,receipt))
                conn.commit()
            values=module.load_outcomes(path,VERSION)
            result=module.compare(values,T0-3600000,T0,T0+86400000,VERSION,"delivered")
            self.assertEqual(result["holdout"]["selectedCandidates"],1)
            self.assertEqual(result["unverifiedDeliveryRows"],2)

    def test_explicit_control_version_does_not_relabel_shadow_as_delivery(self):
        signal=row("receipt",T0+1800000,phase="delivered")
        signal.update(behaviorVersion="cwm_behavior_process_v2",actualDeliveryVerified=True)
        control=row("c",T0+1000,phase="control",behavior="large_volume_baseline")
        result=module.compare([signal,control],T0-3600000,T0,T0+86400000,
            "cwm_behavior_process_v2","delivered",control_version=VERSION)
        self.assertEqual(result["controlBehaviorVersion"],VERSION)
        self.assertEqual(result["behaviorVersion"],"cwm_behavior_process_v2")
        self.assertEqual(result["holdout"]["controls"]["large_volume_baseline"]["matchedPairs"],1)

    def test_complete_payload_without_causal_price_or_with_large_gap_cannot_supply_metrics(self):
        no_price=row("no-price",T0+1000);no_price["referencePrice"]=None
        future_price=row("future-price",T0+1800000);future_price["referenceSourceTsMs"]=T0+1800001
        gap=row("gap",T0+3600000);gap["maxGapMs"]=60000
        result=self.compare([no_price,future_price,gap])["holdout"]
        self.assertEqual(result["complete"],0)
        self.assertEqual(result["malformedComplete"],3)

    def test_negative_directional_excursions_do_not_supply_directional_metrics(self):
        value=row("invalid",T0+1000);value["directionalMae"]=-1.0
        result=self.compare([value])["holdout"]
        self.assertEqual(result["directionalEvaluable"],0)

    def test_zero_signals_do_not_assert_full_equal_alert_budget_evidence(self):
        result=self.compare([])["holdout"]["controls"]["large_volume_baseline"]
        self.assertFalse(result["equalFullAlertBudget"])

    def test_matched_pending_controls_and_unmatched_unknown_signals_are_counted(self):
        signal=row("s",T0+1800000)
        unknown=row("u",T0+3600000);unknown.update(status="unknown",oneSided500=None)
        control=row("c",T0+1000,phase="control",behavior="large_volume_baseline")
        control.update(status="pending",oneSided500=None)
        stats=self.compare([signal,unknown,control])["holdout"]["controls"]["large_volume_baseline"]
        self.assertEqual(stats["matchedControlStates"],{"pending":1})
        self.assertEqual(stats["unmatchedSignalStates"],{"unknown":1})
        self.assertEqual(stats["sampledOneSided500Difference"]["pairs"],0)

    def test_later_signal_cannot_retroactively_cancel_a_baseline_opportunity(self):
        control=row("c",T0+1000,phase="control",behavior="large_volume_baseline")
        later=row("later-phase",T0+500000,phase="detected")
        signal=row("s",T0+1800000)
        stats=self.compare([control,later,signal])["holdout"]["controls"]["large_volume_baseline"]
        self.assertEqual(stats["matchedPairs"],1)

    def test_current_manifest_after_snapshot_requires_explicit_retrospective_mode(self):
        with self.assertRaises(ValueError):
            module.compare([],T0+2*86400000,T0,T0+86400000,VERSION,"delivered")
        result=module.compare([],T0+2*86400000,T0,T0+86400000,VERSION,"delivered",retrospective=True)
        self.assertEqual(result["holdoutInterpretation"],"retrospective_partition_not_prospective_validation")
        self.assertEqual(result["predictiveStatus"],"unvalidated")
        self.assertFalse(result["prospectiveHoldoutAvailable"])

    def test_legacy_receipt_clock_requires_explicit_version_and_is_never_mixed(self):
        legacy=row("legacy",T0+1800000);legacy["evaluationVersion"]="cwm_observation_path_v1"
        strict_control=row("strict",T0+1000,phase="control",behavior="large_volume_baseline")
        result=self.compare([legacy,strict_control])
        self.assertEqual(result["evaluationVersion"],"cwm_observation_path_v2")
        self.assertEqual(result["holdout"]["selectedCandidates"],0)
        result=module.compare([legacy,strict_control],T0-3600000,T0,T0+86400000,VERSION,"confirmed",
            evaluation_version="cwm_observation_path_v1")
        self.assertEqual(result["holdout"]["selectedCandidates"],1)
        self.assertEqual(result["holdout"]["controls"]["large_volume_baseline"]["rawControls"],0)
        self.assertTrue(result["legacyObservationClock"])

    def test_cli_defaults_to_actual_delivery_version_and_explicit_shadow_baseline(self):
        parser=module.build_parser()
        args=parser.parse_args(['--db','public.sqlite','--freeze','2026-10-18T00:00:00Z',
            '--split','2026-10-18T01:00:00Z','--end','2026-10-18T02:00:00Z',
            '--rule-manifest-sha256','a'*64])
        self.assertEqual(args.version,'cwm_behavior_process_v1')
        self.assertEqual(args.control_version,'cwm_execution_process_v2')
        self.assertEqual(args.phase,'delivered')
        self.assertEqual(args.evaluation_version,'cwm_observation_path_v2')
        self.assertIn('default: cwm_behavior_process_v1',' '.join(parser.format_help().split()))

if __name__=="__main__":unittest.main()
