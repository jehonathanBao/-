#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_diagnostics::{initialize, recent, record_decisions, summary},
    behavior_process::BehaviorProcessState,
    execution_process::{
        build_execution_processes, evaluate_source_admission, ExecutionPricePoint,
    },
    types::ContractWhaleSignal,
};
use rusqlite::{params, Connection};

const END: i64 = 1_791_234_000_000;
const NOW: i64 = END + 30_000;
const BOOT: i64 = END - 600_000;

fn source(id: &str, end: i64) -> ContractWhaleSignal {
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
    }))
    .unwrap()
}

fn prices() -> Vec<ExecutionPricePoint> {
    (END - 180_000..=NOW)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < END - 120_000 {
                100.0
            } else {
                100.0 + ((ts - (END - 120_000)) as f64 / 120_000.0).min(1.0) * 0.4
            },
        })
        .collect()
}

fn conn() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    initialize(&conn).unwrap();
    conn
}

#[test]
fn rejected_source_without_a_process_is_durable_and_observation_time_is_immutable() {
    let conn = conn();
    let mut row = source("rejected", END);
    row.data_quality = 79;
    row.sustained_flow = None;
    assert_eq!(
        record_decisions(&conn, &[row.clone()], &[], NOW, BOOT).unwrap(),
        1
    );
    let first = recent(&conn, 50).unwrap().remove(0);
    assert_eq!(first.candidate_id, "rejected");
    assert_eq!(first.as_of_ms, NOW);
    assert_eq!(first.first_observed_at_ms, NOW);
    assert_eq!(first.direction, "unknown");
    assert_eq!(first.hypothesis_direction, "bullish");
    assert_eq!(first.decision, "rejected");
    assert!(!first.source_admitted);
    assert!(first
        .reasons
        .contains(&"source_data_quality_outside_80_100".into()));
    assert!(first.reasons.contains(&"sustained_flow_missing".into()));
    assert_eq!(
        record_decisions(&conn, &[row.clone()], &[], NOW + 5_000, BOOT).unwrap(),
        0
    );
    assert_eq!(
        record_decisions(&conn, &[row], &[], NOW + 30_000, BOOT).unwrap(),
        1
    );
    let later = recent(&conn, 50).unwrap().remove(0);
    assert_eq!(later.as_of_ms, NOW);
    assert_eq!(later.first_observed_at_ms, NOW);
    assert_eq!(later.last_observed_at_ms, NOW + 30_000);
    assert_eq!(first.decision_key, later.decision_key);
    assert_eq!(recent(&conn, 50).unwrap().len(), 1);
}

#[test]
fn admission_diagnostic_explains_the_actual_price_and_spot_gates() {
    let mut row = source("gates", END);
    let original = serde_json::to_value(&row).unwrap();
    let admitted = evaluate_source_admission(&row);
    assert!(admitted.source_quality && admitted.source_admitted && admitted.source_qualified);
    assert!(admitted.price_accepted);
    assert_eq!(serde_json::to_value(&row).unwrap(), original);
    row.price_move_pct = None;
    row.spot_confirmation.status = "missing".into();
    let diagnostics = evaluate_source_admission(&row);
    assert!(diagnostics.source_admitted);
    assert!(!diagnostics.source_qualified);
    assert!(!diagnostics.price_accepted);
    assert!(diagnostics
        .reasons
        .contains(&"event_price_move_missing_or_nonfinite".into()));
    assert!(diagnostics
        .reasons
        .contains(&"spot_status_not_confirmed".into()));
    row.price_move_pct = Some(0.001);
    row.classification_v2.dynamic_thresholds.follow_pct = 0.0;
    assert!(evaluate_source_admission(&row)
        .reasons
        .contains(&"event_follow_threshold_missing_or_invalid".into()));
}

#[test]
fn current_direction_requires_qualified_source_and_accepted_continuous_price() {
    let conn = conn();
    let rows = vec![source("earlier", END - 60_000), source("latest", END)];
    let mut processes = build_execution_processes(&rows, &prices(), NOW);
    assert_eq!(processes[0].process.state, BehaviorProcessState::Confirmed);
    record_decisions(&conn, &rows, &processes, NOW, BOOT).unwrap();
    let audit = recent(&conn, 50).unwrap();
    assert!(audit
        .iter()
        .all(|x| x.decision == "confirmed" && x.direction == "bullish"));
    let keys = audit
        .iter()
        .map(|x| x.decision_key.clone())
        .collect::<Vec<_>>();
    processes[0].market_validation.validated_at_ms += 5_000;
    processes[0].market_validation.latest_price_at_ms = Some(NOW + 5_000);
    assert_eq!(
        record_decisions(&conn, &rows, &processes, NOW + 5_000, BOOT).unwrap(),
        0
    );
    assert_eq!(
        keys,
        recent(&conn, 50)
            .unwrap()
            .iter()
            .map(|x| x.decision_key.clone())
            .collect::<Vec<_>>()
    );
    processes[0].market_validation.status = "observe".into();
    processes[0].market_validation.current_direction = "unknown".into();
    record_decisions(&conn, &rows, &processes, NOW + 10_000, BOOT).unwrap();
    let current = recent(&conn, 1).unwrap().remove(0);
    assert_eq!(current.direction, "unknown");
    assert_eq!(current.hypothesis_direction, "bullish");
    assert_eq!(current.decision, "suppressed");
    assert!(current
        .reasons
        .contains(&"continuous_price_not_accepted".into()));
}

#[test]
fn expired_source_and_late_first_observation_do_not_backdate_a_candidate() {
    let conn = conn();
    let row = source("late", END - 180_000);
    record_decisions(&conn, &[row], &[], NOW, BOOT).unwrap();
    let audit = recent(&conn, 50).unwrap().remove(0);
    assert_eq!(audit.as_of_ms, NOW);
    assert_eq!(audit.decision, "expired");
    assert!(audit
        .reasons
        .contains(&"source_first_observed_after_freshness_window".into()));
}

#[test]
fn preboot_future_and_other_symbol_sources_do_not_enter_the_postboot_btc_audit() {
    let conn = conn();
    let preboot = source("preboot", BOOT);
    let future = source("future", NOW + 1_000);
    let mut eth = source("eth", END);
    eth.symbol = "ETH".into();
    assert_eq!(
        record_decisions(&conn, &[preboot, future, eth], &[], NOW, BOOT).unwrap(),
        0
    );
    assert!(recent(&conn, 50).unwrap().is_empty());
}

#[test]
fn read_helpers_work_on_query_only_connections_without_initializing_schema() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA query_only=ON").unwrap();
    assert!(recent(&conn, 50).unwrap().is_empty());
    assert!(!summary(&conn, NOW).unwrap().available);
    let tables: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(tables, 0);
}

#[test]
fn recent_is_bounded_and_read_helpers_cannot_mutate_the_audit() {
    let conn = conn();
    let rows = (0..70)
        .map(|i| source(&format!("source-{i}"), END))
        .collect::<Vec<_>>();
    record_decisions(&conn, &rows, &[], NOW, BOOT).unwrap();
    conn.execute_batch("PRAGMA query_only=ON").unwrap();
    let changes = conn.total_changes();
    assert_eq!(recent(&conn, usize::MAX).unwrap().len(), 50);
    assert_eq!(summary(&conn, NOW).unwrap().audit_rows, 70);
    assert_eq!(changes, conn.total_changes());
}

#[test]
fn price_quality_counts_observed_source_slots_and_excludes_future_receipts() {
    let conn = conn();
    conn.execute_batch("CREATE TABLE tof_alert_price_observations(reference_source TEXT,source_ts_ms INTEGER,received_at_ms INTEGER,price REAL)").unwrap();
    let reference =
        btc_toxic_flow_monitor_rs::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE;
    for (source_at, received_at) in [
        (NOW - 20_000, NOW - 19_000),
        (NOW - 5_000, NOW - 4_000),
        (NOW - 2_000, NOW + 1),
    ] {
        conn.execute(
            "INSERT INTO tof_alert_price_observations VALUES(?1,?2,?3,100.0)",
            params![reference, source_at, received_at],
        )
        .unwrap();
    }
    conn.execute_batch("PRAGMA query_only=ON").unwrap();
    let quality = summary(&conn, NOW).unwrap().price_quality_last_15m;
    assert_eq!(quality.sample_count, 2);
    assert_eq!(quality.latest_source_at_ms, Some(NOW - 5_000));
    assert_eq!(quality.latest_received_at_ms, Some(NOW - 4_000));
    assert_eq!(quality.max_gap_ms, Some(880_000));
    assert_eq!(quality.observed_slots, 2);
    assert_eq!(quality.expected_slots, 180);
}

#[test]
fn fifteen_second_only_prices_cannot_claim_a_complete_five_second_outcome_path() {
    let conn = conn();
    conn.execute_batch("CREATE TABLE tof_alert_price_observations(reference_source TEXT,source_ts_ms INTEGER,received_at_ms INTEGER,price REAL)").unwrap();
    let reference =
        btc_toxic_flow_monitor_rs::toxicity::tof_alert_outcome::COMPOSITE_REFERENCE_SOURCE;
    for at in (NOW - 900_000..=NOW).step_by(15_000) {
        conn.execute(
            "INSERT INTO tof_alert_price_observations VALUES(?1,?2,?2,100.0)",
            params![reference, at],
        )
        .unwrap();
    }
    let quality = summary(&conn, NOW).unwrap().price_quality_last_15m;
    assert_eq!(quality.expected_slots, 180);
    assert_eq!(quality.observed_slots, 60);
    assert!((quality.coverage - 1.0 / 3.0).abs() < 0.001);
    assert!(!quality.complete);
    assert_eq!(
        quality.coverage_semantics,
        "received_public_price_5s_slots_not_exchange_feed_completeness"
    );
}

#[test]
fn later_decision_retains_source_first_seen_without_claiming_it_arrived_late() {
    let conn = conn();
    let rows = vec![source("a", END - 60_000), source("b", END)];
    record_decisions(&conn, &rows, &[], NOW, BOOT).unwrap();
    let processes = build_execution_processes(&rows, &prices(), NOW);
    record_decisions(&conn, &rows, &processes, NOW + 5_000, BOOT).unwrap();
    let confirmed = recent(&conn, 1).unwrap().remove(0);
    assert_eq!(confirmed.source_first_observed_at_ms, NOW);
    assert_eq!(confirmed.as_of_ms, NOW + 5_000);
    assert_eq!(
        confirmed.source_metrics.unwrap().total_volume_btc,
        Some(100.0)
    );
    record_decisions(&conn, &rows, &[], NOW + 181_000, BOOT).unwrap();
    let expired = recent(&conn, 1).unwrap().remove(0);
    assert_eq!(expired.decision, "expired");
    assert!(!expired
        .reasons
        .contains(&"source_first_observed_after_freshness_window".into()));
}

#[test]
fn conflicting_source_identity_is_rejected_without_echoing_untrusted_details() {
    let conn = conn();
    let mut a = source("conflicting", END);
    a.classification_v2.evidence.evidence_degraded = true;
    a.classification_v2.evidence.degradation_reasons =
        vec!["secret-webhook-token-do-not-echo".into()];
    a.spot_confirmation.status = "secret-webhook-token-do-not-echo".into();
    let mut b = a.clone();
    b.net_volume_btc = 30.0;
    record_decisions(&conn, &[a, b], &[], NOW, BOOT).unwrap();
    let audit = recent(&conn, 50).unwrap().remove(0);
    assert_eq!(audit.decision, "rejected");
    assert!(audit
        .reasons
        .contains(&"source_conflicting_immutable_evidence".into()));
    assert!(!serde_json::to_string(&audit)
        .unwrap()
        .contains("secret-webhook-token-do-not-echo"));
}
