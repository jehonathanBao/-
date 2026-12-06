use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    hunter_observer::{self, HunterDiscoveryBatch},
    passive_execution::PassiveExecutionEvidence,
};
use rusqlite::Connection;

const END: i64 = 1_791_234_000_000;

fn measured(side: &str) -> PassiveExecutionEvidence {
    serde_json::from_value(serde_json::json!({
        "version":"binance_passive_side_v3", "status":"insufficient_evidence", "side":side,
        "assessedAtMs":END-1, "windowSec":60, "coverage":0.5,
        "coverageSemantics":"activity_slot_coverage_not_feed_completeness",
        "independentBins":2,"matchedNotionalUsd":400000.0,"replenishedNotionalUsd":100000.0,
        "reasons":["visible_normal_quantity_transaction_clock","side_specific_refill_not_global_taker_dominance"],
        "discovery":{"semantics":"side_specific_refill_not_global_taker_dominance",
            "pairedSideNormalNotionalUsd":500000.0,"pairedTotalNormalNotionalUsd":1000000.0,
            "takerSideShare":0.5,"coveredDurationMs":30000,
            "firstIntervalStartMs":END-60001,"lastIntervalEndMs":END-1}
    })).unwrap()
}

#[test]
fn read_does_not_initialize_or_modify_missing_storage() {
    let conn = Connection::open_in_memory().unwrap();
    assert!(!hunter_observer::recent(&conn, END).unwrap().available);
    let tables: i64 = conn
        .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 0);
}

#[test]
fn diagnostics_exist_even_without_a_candidate_and_keep_both_sides() {
    let conn = Connection::open_in_memory().unwrap();
    hunter_observer::initialize(&conn).unwrap();
    let batch = HunterDiscoveryBatch {
        sources: vec![],
        measurements: vec![measured("buy"), measured("sell")],
    };
    assert!(hunter_observer::record_scan(&conn, END, END + 5000, END - 120000, &batch).unwrap());
    let result = hunter_observer::recent(&conn, END + 10000).unwrap();
    assert!(result.available);
    assert_eq!(result.status, "fresh");
    assert_eq!(result.items.len(), 2);
    assert_eq!(result.items[0].matched_notional_usd, 400000.0);
    assert_eq!(result.items[1].side, "sell");
    assert_eq!(result.observed_at_ms, Some(END + 5000));
}

#[test]
fn old_diagnostics_are_marked_stale_without_refresh_writes() {
    let conn = Connection::open_in_memory().unwrap();
    hunter_observer::initialize(&conn).unwrap();
    let batch = HunterDiscoveryBatch {
        sources: vec![],
        measurements: vec![measured("buy")],
    };
    hunter_observer::record_scan(&conn, END, END + 5000, END - 120000, &batch).unwrap();
    let before = conn.total_changes();
    assert_eq!(
        hunter_observer::recent(&conn, END + 96000).unwrap().status,
        "stale"
    );
    assert_eq!(conn.total_changes(), before);
}

#[test]
fn future_open_and_mismatched_window_evidence_cannot_be_recorded() {
    let conn = Connection::open_in_memory().unwrap();
    hunter_observer::initialize(&conn).unwrap();
    let mut batch = HunterDiscoveryBatch {
        sources: vec![],
        measurements: vec![measured("buy")],
    };
    assert!(!hunter_observer::record_scan(&conn, END, END - 1, END - 120000, &batch).unwrap());
    assert!(
        !hunter_observer::record_scan(&conn, END + 1, END + 5000, END - 120000, &batch).unwrap()
    );
    batch.measurements[0].assessed_at_ms = END + 1;
    assert!(!hunter_observer::record_scan(&conn, END, END + 5000, END - 120000, &batch).unwrap());
    assert!(hunter_observer::recent(&conn, END + 10000)
        .unwrap()
        .items
        .is_empty());
}

#[test]
fn warmup_is_visible_instead_of_minting_a_complete_window() {
    let conn = Connection::open_in_memory().unwrap();
    hunter_observer::initialize(&conn).unwrap();
    let batch = HunterDiscoveryBatch {
        sources: vec![],
        measurements: vec![measured("buy")],
    };
    hunter_observer::record_scan(&conn, END, END + 5000, END - 20000, &batch).unwrap();
    assert_eq!(
        hunter_observer::recent(&conn, END + 10000).unwrap().status,
        "warming_up"
    );
}

#[tokio::test]
async fn passive_scans_retry_independently_and_stop_after_their_minute_grace() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::behavior_evaluation_runtime::BehaviorEvaluationRuntime,
        storage::SqliteStore, types::flow::FlowState,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    let path =
        std::env::temp_dir().join(format!("hunter-observer-{}.sqlite", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let worker = BehaviorEvaluationRuntime::default();
    let called = Arc::new(AtomicUsize::new(0));
    for offset in [5_000, 10_000, 35_000, 45_000] {
        let called = called.clone();
        worker
            .tick_with_discovery(
                Some(store.clone()),
                FlowState {
                    symbol: "BTC".into(),
                    updated_at: END + offset,
                    windows: Default::default(),
                },
                END + offset,
                END - 120_000,
                |_| {},
                move |_, _, _| {
                    called.fetch_add(1, Ordering::SeqCst);
                    HunterDiscoveryBatch {
                        sources: vec![],
                        measurements: vec![measured("buy"), measured("sell")],
                    }
                },
            )
            .await
            .unwrap();
    }
    assert_eq!(called.load(Ordering::SeqCst), 3);
    let conn = Connection::open(&path).unwrap();
    let scan = hunter_observer::recent(&conn, END + 50_000).unwrap();
    assert_eq!(scan.items.len(), 2);
    assert_eq!(scan.observed_at_ms.unwrap() / 1000, (END + 35_000) / 1000);
    let formal: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM contract_whale_signals_history",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(formal, 0);
}
