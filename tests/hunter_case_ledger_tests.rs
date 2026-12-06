#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_process::BehaviorProcessState,
    execution_process::{build_execution_processes, ExecutionPricePoint, ExecutionProcess},
    hunter_case_ledger::{initialize, observe, recent, VERSION},
    types::ContractWhaleSignal,
};
use rusqlite::Connection;

const END: i64 = 1_791_234_000_000;
const NOW: i64 = END + 30_000;
const BOOT: i64 = END - 600_000;

fn process() -> ExecutionProcess {
    let source = |id: &str, end: i64| -> ContractWhaleSignal {
        serde_json::from_value(serde_json::json!({
            "id":id,"ts":end-1,"symbol":"BTC","windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
            "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,
            "dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,
            "priceResponseType":"no_clear_response","flowDirection":"balanced",
            "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},
            "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
            "dataQuality":95,"discordEligible":false,"discordSent":false,
            "discordReason":"candidate","finalResult":"candidate",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,
            "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
              "direction":"buy","score":80,"latestSignalAt":end-1},
            "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
              "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
              "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
              "admissionReason":"concentrated_directional_flow","status":"candidate",
              "attribution":"persistent_buy_pressure_unattributed"}
        })).unwrap()
    };
    let sources = vec![source("a", END - 60_000), source("b", END)];
    let prices = (END - 180_000..=NOW)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < END - 120_000 { 100.0 } else { 100.4 },
        })
        .collect::<Vec<_>>();
    build_execution_processes(&sources, &prices, NOW).remove(0)
}

fn database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    initialize(&conn).unwrap();
    conn
}

#[test]
fn actual_first_seen_and_repeated_observation_are_immutable_and_idempotent() {
    let conn = database();
    let p = process();
    observe(&conn, &[p.clone()], NOW, BOOT).unwrap();
    observe(&conn, &[p], NOW + 5_000, BOOT).unwrap();
    let snapshot = recent(&conn, NOW + 5_000).unwrap();
    assert_eq!(snapshot.version, VERSION);
    assert!(snapshot.read_only && snapshot.analysis_only && snapshot.forecast_shadow_only);
    assert!(!snapshot.execution_enabled);
    let case = &snapshot.items[0];
    assert_eq!(case.first_seen_at_ms, NOW);
    assert_eq!(case.last_seen_at_ms, NOW + 5_000);
    assert_eq!(case.transitions.len(), 1);
    assert_eq!(case.transitions[0].observed_at_ms, NOW);
    assert_eq!(case.direction, "bullish");
}

#[test]
fn hunter_reliability_unchanged_expired_cases_do_not_rewrite_the_ledger() {
    let conn = database();
    observe(&conn, &[process()], NOW, BOOT).unwrap();
    observe(&conn, &[], END + 180_001, BOOT).unwrap();
    let before = conn.total_changes();
    let prior = serde_json::to_value(recent(&conn, END + 180_001).unwrap().items).unwrap();
    assert_eq!(observe(&conn, &[], END + 185_001, BOOT).unwrap(), 0);
    assert_eq!(
        conn.total_changes(),
        before,
        "unchanged inactive cases must not contend with the price sampler on every poll"
    );
    assert_eq!(
        serde_json::to_value(recent(&conn, END + 185_001).unwrap().items).unwrap(),
        prior
    );
}

#[test]
fn returning_to_an_earlier_stage_appends_a_new_sequence_with_residence_time() {
    let conn = database();
    let mut p = process();
    observe(&conn, &[p.clone()], NOW, BOOT).unwrap();
    p.process.state = BehaviorProcessState::Waiting;
    p.process.direction_bias = "unknown".into();
    p.market_validation.status = "observe".into();
    p.market_validation.current_direction = "unknown".into();
    observe(&conn, &[p], NOW + 5_000, BOOT).unwrap();
    observe(&conn, &[process()], NOW + 10_000, BOOT).unwrap();
    let case = recent(&conn, NOW + 10_000).unwrap().items.remove(0);
    assert_eq!(
        case.transitions.iter().map(|t| t.seq).collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert_eq!(
        case.transitions
            .iter()
            .map(|t| t.stage.as_str())
            .collect::<Vec<_>>(),
        vec!["confirmed", "waiting", "confirmed"]
    );
    assert_eq!(case.transitions[2].previous_residence_ms, Some(5_000));
    assert_eq!(case.first_seen_at_ms, NOW);
}

#[test]
fn new_source_with_the_same_state_updates_context_without_manufacturing_confirmation() {
    let conn = database();
    let mut p = process();
    observe(&conn, &[p.clone()], NOW, BOOT).unwrap();
    p.process.latest_source_event_id = "next-source".into();
    p.process.source_event_ids.push("next-source".into());
    p.process.last_observed_at_ms += 5_000;
    p.process.expires_at_ms += 5_000;
    observe(&conn, &[p], NOW + 5_000, BOOT).unwrap();
    let case = recent(&conn, NOW + 5_000).unwrap().items.remove(0);
    assert_eq!(case.source_event_id, "next-source");
    assert_eq!(case.transitions.len(), 1);
}

#[test]
fn missing_process_is_explicit_unknown_then_expired_without_new_source() {
    let conn = database();
    observe(&conn, &[process()], NOW, BOOT).unwrap();
    observe(&conn, &[], NOW + 5_000, BOOT).unwrap();
    let unknown = recent(&conn, NOW + 5_000).unwrap().items.remove(0);
    assert_eq!(unknown.stage, "unknown");
    assert_eq!(unknown.direction, "unknown");
    assert_eq!(unknown.last_seen_at_ms, NOW);
    assert!(unknown
        .reasons
        .iter()
        .any(|r| r == "process_not_observed_in_current_scan"));
    observe(&conn, &[], END + 180_001, BOOT).unwrap();
    let expired = recent(&conn, END + 180_001).unwrap().items.remove(0);
    assert_eq!(expired.stage, "expired");
    assert_eq!(expired.transitions.len(), 3);
}

#[test]
fn stale_or_unqualified_price_cannot_publish_validated_direction() {
    for mode in [
        "stale",
        "future",
        "expiry",
        "old_source_price",
        "unqualified",
        "waiting",
    ] {
        let conn = database();
        let mut p = process();
        match mode {
            "stale" => p.market_validation.validated_at_ms = NOW - 30_001,
            "future" => p.market_validation.validated_at_ms = NOW + 1,
            "expiry" => p.market_validation.valid_until_ms = Some(NOW),
            "old_source_price" => {
                p.market_validation.latest_price_at_ms = Some(NOW - 30_001);
                p.market_validation.valid_until_ms = Some(NOW + 1_000_000);
            }
            "unqualified" => p.process.latest_window_qualified = false,
            _ => p.process.state = BehaviorProcessState::Waiting,
        }
        observe(&conn, &[p], NOW, BOOT).unwrap();
        let case = recent(&conn, NOW).unwrap().items.remove(0);
        assert_eq!(case.direction, "unknown", "{mode}");
        assert!(
            !matches!(case.stage.as_str(), "confirmed" | "strengthened"),
            "{mode}"
        );
    }
}

#[test]
fn readonly_snapshot_never_initializes_or_writes_and_revokes_stale_display_direction() {
    let absent = Connection::open_in_memory().unwrap();
    absent.pragma_update(None, "query_only", true).unwrap();
    assert!(!recent(&absent, NOW).unwrap().available);
    let conn = database();
    observe(&conn, &[process()], NOW, BOOT).unwrap();
    let changed = conn.total_changes();
    conn.pragma_update(None, "query_only", true).unwrap();
    let snapshot = recent(&conn, NOW + 30_001).unwrap();
    assert_eq!(conn.total_changes(), changed);
    assert_eq!(snapshot.items[0].direction, "unknown");
    assert_eq!(snapshot.items[0].stage, "unknown");
    assert_eq!(snapshot.items[0].transitions.len(), 1);
}

#[test]
fn preboot_and_future_evidence_cannot_create_or_resurrect_a_case() {
    let conn = database();
    let mut future = process();
    future.process.last_observed_at_ms = NOW + 1;
    observe(&conn, &[future], NOW, BOOT).unwrap();
    observe(&conn, &[process()], NOW, END + 1).unwrap();
    assert!(recent(&conn, NOW).unwrap().items.is_empty());
    observe(&conn, &[process()], NOW, BOOT).unwrap();
    observe(&conn, &[process()], NOW + 5_000, NOW + 1).unwrap();
    let old = recent(&conn, NOW + 5_000).unwrap().items.remove(0);
    assert_eq!(old.stage, "unknown");
    assert_eq!(old.first_seen_at_ms, NOW);
}

#[test]
fn snapshots_are_bounded_without_losing_transition_sequence_numbers() {
    let conn = database();
    for i in 0..9 {
        let mut p = process();
        p.process.process_id = format!("cwm-execution-v2:case-{i}");
        observe(&conn, &[p], NOW + i, BOOT).unwrap();
    }
    assert_eq!(recent(&conn, NOW + 9).unwrap().items.len(), 6);
    let conn = database();
    for i in 0..12 {
        let mut p = process();
        if i % 2 == 1 {
            p.process.state = BehaviorProcessState::Waiting;
            p.market_validation.status = "observe".into();
        }
        observe(&conn, &[p], NOW + i, BOOT).unwrap();
    }
    let case = recent(&conn, NOW + 12).unwrap().items.remove(0);
    assert_eq!(case.transitions.len(), 8);
    assert_eq!(case.transitions[0].seq, 5);
    assert_eq!(case.transitions[7].seq, 12);
}

#[test]
fn retention_is_writer_owned_and_removes_old_cases() {
    let conn = database();
    observe(&conn, &[process()], NOW, BOOT).unwrap();
    observe(&conn, &[], NOW + 7 * 24 * 3_600_000 + 1, BOOT).unwrap();
    assert!(recent(&conn, NOW + 7 * 24 * 3_600_000 + 1)
        .unwrap()
        .items
        .is_empty());
}

#[test]
fn out_of_order_worker_observations_cannot_rewrite_later_case_state() {
    let conn = database();
    observe(&conn, &[process()], NOW, BOOT).unwrap();
    let mut waiting = process();
    waiting.process.state = BehaviorProcessState::Waiting;
    waiting.market_validation.status = "observe".into();
    observe(&conn, &[waiting], NOW + 10_000, BOOT).unwrap();
    observe(&conn, &[process()], NOW + 5_000, BOOT).unwrap();
    let case = recent(&conn, NOW + 10_000).unwrap().items.remove(0);
    assert_eq!(case.stage, "waiting");
    assert_eq!(case.transitions.len(), 2);
    assert_eq!(case.last_seen_at_ms, NOW + 10_000);
}

#[test]
fn unsafe_or_unbounded_process_metadata_never_enters_public_cases() {
    for mode in ["execution", "version", "identity", "behavior"] {
        let conn = database();
        let mut p = process();
        match mode {
            "execution" => p.process.execution_enabled = true,
            "version" => p.process.behavior_version = "untrusted-version".into(),
            "identity" => p.process.process_id = "untrusted-identity-'token".into(),
            _ => p.process.behavior = "untrusted-private-material".into(),
        }
        observe(&conn, &[p], NOW, BOOT).unwrap();
        assert!(recent(&conn, NOW).unwrap().items.is_empty(), "{mode}");
    }
}

#[test]
fn distinct_same_family_processes_remain_separate_anonymous_cases() {
    let conn = database();
    let first = process();
    let mut second = first.clone();
    second.process.process_id = "cwm-execution-v2:separate-pressure".into();
    observe(&conn, &[first.clone(), second.clone()], NOW, BOOT).unwrap();
    let cases = recent(&conn, NOW).unwrap().items;
    assert_eq!(cases.len(), 2);
    assert!(cases.iter().any(|c| c.case_id == first.process.process_id));
    assert!(cases.iter().any(|c| c.case_id == second.process.process_id));
    assert!(cases.iter().all(|c| c.transitions.len() == 1));
}

#[test]
fn first_observation_at_exact_source_expiry_does_not_create_an_expired_case() {
    let conn = database();
    let p = process();
    let expiry = p.process.expires_at_ms;
    assert_eq!(expiry, END + 180_000);
    observe(&conn, &[p], expiry, BOOT).unwrap();
    assert!(recent(&conn, expiry).unwrap().items.is_empty());
    let transitions: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM contract_hunter_case_transitions",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(transitions, 0);
}
