use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        behavior_evaluation,
        behavior_evaluation_runtime::BehaviorEvaluationRuntime,
        behavior_process::BehaviorProcessState,
        execution_process::{
            build_execution_processes, evaluate_source_admission, ExecutionProcess,
        },
        passive_execution::PassiveExecutionEvidence,
        raw_execution_observer::{self, RawExecutionObserver},
        sustained_flow::sampled_sustained_candidates,
        types::{
            ContractFlowBucket, ContractWhaleMarketType, ContractWhaleSignal,
            ContractWhaleSourceRole,
        },
    },
    storage::{contract_whale_repo::ContractWhaleRepo, SqliteStore},
    types::flow::FlowState,
};
use std::collections::BTreeMap;

const END: i64 = 1_791_234_000_000;

fn store() -> SqliteStore {
    let dir = std::env::temp_dir().join(format!("raw-execution-test-{}", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(dir.join("test.sqlite").to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    store
}

fn raw_history() -> Vec<ContractFlowBucket> {
    (0..10_800)
        .map(|second| {
            let active = second >= 10_740;
            let price = if active {
                80_000.0 * (1.0 + (second - 10_740) as f64 / 60.0 * 0.002)
            } else {
                80_000.0
            };
            let buy = if active { 0.012 } else { 0.0101 };
            let sell = if active { 0.008 } else { 0.01 };
            ContractFlowBucket {
                ts_bucket: END - (10_800 - second) * 1_000,
                exchange: "binance".into(),
                symbol: "BTC".into(),
                market_type: ContractWhaleMarketType::Perp,
                source_role: ContractWhaleSourceRole::Primary,
                buy_volume_btc: buy,
                sell_volume_btc: sell,
                buy_notional_usd: buy * price,
                sell_notional_usd: sell * price,
                trade_count: 40,
                max_single_trade_btc: 0.0005,
                vwap: Some(price),
                ..Default::default()
            }
        })
        .collect()
}

fn flow(at: i64) -> FlowState {
    FlowState {
        symbol: "BTC".into(),
        updated_at: at,
        windows: BTreeMap::new(),
    }
}

#[tokio::test]
async fn raw_worker_observes_small_persistent_flow_without_classified_history() {
    let store = store();
    store.upsert_contract_flow_buckets(&raw_history()).unwrap();
    let worker = BehaviorEvaluationRuntime::default();
    worker
        .tick(
            Some(store.clone()),
            flow(END + 20_000),
            END + 20_000,
            END - 120_000,
        )
        .await
        .unwrap();
    let counts = store.with_connection(|conn| {
        let raw: i64 = conn.query_row(
            "SELECT COUNT(*) FROM contract_execution_shadow_sources WHERE source_event_id GLOB 'cwm-raw-sustained:BTC:*'", [], |row| row.get(0))?;
        let formal: i64 = conn.query_row("SELECT COUNT(*) FROM contract_whale_signals_history", [], |row| row.get(0))?;
        Ok((raw, formal))
    }).unwrap();
    assert_eq!(
        counts,
        (1, 0),
        "raw execution must not depend on, or create, a classified formal event"
    );
}

#[tokio::test]
async fn raw_source_retry_freezes_one_source_and_first_observation() {
    let store = store();
    store.upsert_contract_flow_buckets(&raw_history()).unwrap();
    let worker = BehaviorEvaluationRuntime::default();
    for offset in [20_000, 25_000, 29_000] {
        worker
            .tick(
                Some(store.clone()),
                flow(END + offset),
                END + offset,
                END - 120_000,
            )
            .await
            .unwrap();
    }
    let (count, anchors) = store.with_connection(|conn| {
        let raw: i64 = conn.query_row("SELECT COUNT(*) FROM contract_execution_shadow_sources WHERE source_event_id GLOB 'cwm-raw-sustained:BTC:*'", [], |r| r.get(0))?;
        let anchors: i64 = conn.query_row("SELECT COUNT(*) FROM contract_behavior_anchors WHERE phase='detected' AND source_event_id GLOB 'cwm-raw-sustained:BTC:*'", [], |r| r.get(0))?;
        Ok((raw, anchors))
    }).unwrap();
    assert_eq!((count, anchors), (1, 1));
}

#[tokio::test]
async fn restart_does_not_generate_raw_sources_from_preboot_window() {
    let store = store();
    store.upsert_contract_flow_buckets(&raw_history()).unwrap();
    BehaviorEvaluationRuntime::default()
        .tick(
            Some(store.clone()),
            flow(END + 20_000),
            END + 20_000,
            END - 30_000,
        )
        .await
        .unwrap();
    let raw = store.with_connection(|conn| Ok(conn.query_row(
        "SELECT COUNT(*) FROM contract_execution_shadow_sources WHERE source_event_id GLOB 'cwm-raw-sustained:BTC:*'", [], |r| r.get::<_, i64>(0))?)).unwrap();
    assert_eq!(raw, 0);
}

fn source() -> ContractWhaleSignal {
    sampled_sustained_candidates(
        &raw_history(),
        "BTC",
        END + 20_000,
        END - 120_000,
        &Default::default(),
        &Default::default(),
    )
    .pop()
    .unwrap()
}

fn observation(
    source: ContractWhaleSignal,
    processes: &[ExecutionProcess],
) -> RawExecutionObserver {
    observation_at(source, processes, END + 25_000)
}

fn observation_at(
    source: ContractWhaleSignal,
    processes: &[ExecutionProcess],
    now: i64,
) -> RawExecutionObserver {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    behavior_evaluation::initialize(&conn).unwrap();
    raw_execution_observer::initialize(&conn).unwrap();
    assert!(raw_execution_observer::record_scan(
        &conn,
        END,
        END + 20_000,
        END - 120_000,
        60,
        &[source]
    )
    .unwrap());
    raw_execution_observer::recent(&conn, now, processes).unwrap()
}

#[tokio::test]
async fn raw_marker_counts_only_unique_valid_seconds_in_current_primary_window() {
    for seconds in [0, 1, 53, 54, 60] {
        let store = store();
        let mut rows = raw_history();
        // Balanced real activity is deliberately not an anomalous candidate.
        for row in &mut rows {
            row.buy_volume_btc = 0.01;
            row.sell_volume_btc = 0.01;
            row.buy_notional_usd = 0.01 * row.vwap.unwrap();
            row.sell_notional_usd = 0.01 * row.vwap.unwrap();
        }
        let other_venue = rows
            .iter()
            .filter(|row| row.ts_bucket >= END - 60_000)
            .cloned()
            .map(|mut row| {
                row.exchange = "bitfinex".into();
                row.source_role = ContractWhaleSourceRole::Confirmation;
                row
            })
            .collect::<Vec<_>>();
        rows.retain(|row| row.ts_bucket < END - 60_000 || row.ts_bucket >= END - seconds * 1_000);
        rows.extend(other_venue);
        store.upsert_contract_flow_buckets(&rows).unwrap();
        BehaviorEvaluationRuntime::default()
            .tick(
                Some(store.clone()),
                flow(END + 20_000),
                END + 20_000,
                END - 120_000,
            )
            .await
            .unwrap();
        let (count, status) = store
            .with_connection(|conn| {
                Ok(conn.query_row(
            "SELECT input_buckets,status FROM contract_execution_raw_scans WHERE window_end_ms=?1",
            [END], |r| Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?)))?)
            })
            .unwrap();
        assert_eq!(
            count, seconds,
            "three-hour history and confirmation venues are not current coverage"
        );
        assert_eq!(
            status,
            match seconds {
                0 => "no_raw_flow",
                1..=53 => "partial_raw_flow",
                _ => "no_candidate",
            }
        );
    }
}

#[tokio::test]
async fn rejected_scan_does_not_seal_raw_minute_or_report_success() {
    let store = store();
    store.upsert_contract_flow_buckets(&raw_history()).unwrap();
    let worker = BehaviorEvaluationRuntime::default();
    // A rejected carrier tests the actual record_scan=false branch without a
    // multi-minute sleep. It must never be written or advance the raw watermark.
    let rejected = worker
        .tick_with_source_enricher(
            Some(store.clone()),
            flow(END + 20_000),
            END + 20_000,
            END - 120_000,
            |sources| {
                sources[0].discord_eligible = true;
            },
        )
        .await;
    assert!(rejected.is_err());
    worker
        .tick(
            Some(store.clone()),
            flow(END + 25_000),
            END + 25_000,
            END - 120_000,
        )
        .await
        .unwrap();
    let count = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_execution_raw_source_observations",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn empty_closed_minute_retries_late_positive_source_before_grace_ends() {
    let store = store();
    let mut partial = raw_history();
    partial.retain(|row| row.ts_bucket < END - 60_000);
    store.upsert_contract_flow_buckets(&partial).unwrap();
    let worker = BehaviorEvaluationRuntime::default();
    worker
        .tick(
            Some(store.clone()),
            flow(END + 10_000),
            END + 10_000,
            END - 120_000,
        )
        .await
        .unwrap();
    store.upsert_contract_flow_buckets(&raw_history()).unwrap();
    worker
        .tick(
            Some(store.clone()),
            flow(END + 15_000),
            END + 15_000,
            END - 120_000,
        )
        .await
        .unwrap();
    let first = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT first_observed_at_ms FROM contract_execution_raw_source_observations",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert!((END + 15_000..END + 20_000).contains(&first));
}

#[test]
fn first_source_payload_and_observation_time_remain_immutable() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    behavior_evaluation::initialize(&conn).unwrap();
    raw_execution_observer::initialize(&conn).unwrap();
    let original = source();
    assert!(raw_execution_observer::record_scan(
        &conn,
        END,
        END + 20_000,
        END - 120_000,
        60,
        std::slice::from_ref(&original)
    )
    .unwrap());
    let mut later = original.clone();
    later.total_volume_btc *= 2.0;
    later.net_volume_btc *= 2.0;
    later.total_notional_usd *= 2.0;
    later.price_move_pct = None;
    assert!(raw_execution_observer::record_scan(
        &conn,
        END,
        END + 25_000,
        END - 120_000,
        60,
        &[later]
    )
    .unwrap());
    let view = raw_execution_observer::recent(&conn, END + 25_000, &[]).unwrap();
    assert_eq!(view.last_scan_at_ms, Some(END + 25_000));
    assert_eq!(view.items.len(), 1);
    assert_eq!(view.items[0].observed_at_ms, END + 20_000);
    assert_eq!(view.items[0].total_volume_btc, original.total_volume_btc);
    assert_eq!(view.items[0].price_move_pct, original.price_move_pct);
}

#[test]
fn empty_visible_book_keeps_quantities_and_source_basis_unknown() {
    let mut row = source();
    row.passive_execution = Some(PassiveExecutionEvidence {
            discovery: None,
        version: "binance_passive_visible_v2".into(),
        status: "insufficient_evidence".into(),
        side: "unknown".into(),
        assessed_at_ms: row.ts,
        window_sec: row.window_sec,
        reasons: vec!["visible_normal_quantity_transaction_clock".into()],
        ..Default::default()
    });
    let view = observation(row, &[]);
    assert_eq!(view.items[0].matched_notional_usd, None);
    assert_eq!(view.items[0].replenished_notional_usd, None);
    assert_eq!(view.items[0].passive_source_basis, "unavailable");
}

#[test]
fn partial_visible_measurements_remain_available_without_claiming_support() {
    let mut row = source();
    row.passive_execution = Some(PassiveExecutionEvidence {
            discovery: None,
        version: "binance_passive_visible_v2".into(),
        status: "insufficient_evidence".into(),
        side: "unknown".into(),
        assessed_at_ms: row.ts,
        window_sec: row.window_sec,
        coverage: 0.2,
        independent_bins: 1,
        coverage_semantics: "activity_slot_coverage_not_feed_completeness".into(),
        matched_notional_usd: 250_000.0,
        replenished_notional_usd: 50_000.0,
        reasons: vec!["visible_normal_quantity_transaction_clock".into()],
    });
    let view = observation(row, &[]);
    assert_eq!(view.items[0].matched_notional_usd, Some(250_000.0));
    assert_eq!(view.items[0].replenished_notional_usd, Some(50_000.0));
    assert_eq!(
        view.items[0].passive_source_basis,
        "visible_normal_quantity_transaction_clock"
    );
    assert_eq!(view.items[0].passive_status, "insufficient_evidence");
    assert_eq!(view.items[0].passive_side, "unknown");
}

#[test]
fn process_confirmation_cannot_override_unqualified_source_projection() {
    let row = source();
    let mut processes = build_execution_processes(std::slice::from_ref(&row), &[], END + 25_000);
    assert_eq!(processes.len(), 1);
    // Contradictory caller input must not turn missing spot/source evidence into
    // confirmation merely because a process object says confirmed.
    processes[0].process.state = BehaviorProcessState::Confirmed;
    processes[0].market_validation.status = "accepted".into();
    processes[0].market_validation.current_direction = "bullish".into();
    processes[0].market_validation.validated_at_ms = END + 24_000;
    processes[0].market_validation.valid_until_ms = Some(END + 45_000);
    let view = observation(row, &processes);
    assert!(!view.items[0].source_qualified);
    assert_eq!(view.items[0].validated_direction, "unknown");
    assert_ne!(view.items[0].stage, "confirmed");
}

#[test]
fn recent_projection_is_readonly_and_does_not_backfill_schema() {
    let store = store();
    store
        .with_write_connection(|conn| {
            behavior_evaluation::initialize(conn)?;
            raw_execution_observer::initialize(conn)?;
            assert!(raw_execution_observer::record_scan(
                conn,
                END,
                END + 20_000,
                END - 120_000,
                60,
                &[source()]
            )?);
            Ok(())
        })
        .unwrap();
    let conn = rusqlite::Connection::open_with_flags(
        store.path(),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .unwrap();
    let before: i64 = conn
        .query_row("SELECT total_changes()", [], |r| r.get(0))
        .unwrap();
    let view = raw_execution_observer::recent(&conn, END + 25_000, &[]).unwrap();
    assert_eq!(view.items.len(), 1);
    let after: i64 = conn
        .query_row("SELECT total_changes()", [], |r| r.get(0))
        .unwrap();
    assert_eq!(before, after);
    let empty = rusqlite::Connection::open_in_memory().unwrap();
    assert!(
        !raw_execution_observer::recent(&empty, END + 25_000, &[])
            .unwrap()
            .available
    );
    let tables: i64 = empty
        .query_row("SELECT COUNT(*) FROM sqlite_master", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 0);
}

#[test]
fn failed_metadata_insert_rolls_back_source_and_scan_together() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    behavior_evaluation::initialize(&conn).unwrap();
    raw_execution_observer::initialize(&conn).unwrap();
    conn.execute_batch("CREATE TRIGGER reject_raw_metadata BEFORE INSERT ON contract_execution_raw_source_observations
        BEGIN SELECT RAISE(ABORT,'forced public metadata write failure'); END;").unwrap();
    assert!(raw_execution_observer::record_scan(
        &conn,
        END,
        END + 20_000,
        END - 120_000,
        60,
        &[source()]
    )
    .is_err());
    for table in [
        "contract_execution_shadow_sources",
        "contract_execution_raw_source_observations",
        "contract_execution_raw_scans",
    ] {
        let count: i64 = conn
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
}

#[test]
fn partial_visible_coverage_cannot_claim_support_from_status_string() {
    let mut row = source();
    row.classification_v2.structure_interpretation =
        btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleStructureInterpretation::UpsideSuppression;
    row.passive_execution = Some(PassiveExecutionEvidence {
            discovery: None,
        version: "binance_passive_visible_v2".into(),
        status: "supported".into(),
        side: "sell".into(),
        assessed_at_ms: row.ts,
        window_sec: row.window_sec,
        coverage: 0.2,
        independent_bins: 3,
        coverage_semantics: "activity_slot_coverage_not_feed_completeness".into(),
        matched_notional_usd: 2_000_000.0,
        replenished_notional_usd: 600_000.0,
        reasons: vec!["visible_normal_quantity_transaction_clock".into()],
    });
    assert!(!row
        .passive_execution
        .as_ref()
        .unwrap()
        .supports_visible(&row));
    let view = observation(row, &[]);
    assert_eq!(view.items[0].passive_status, "insufficient_evidence");
    assert_eq!(view.items[0].passive_side, "unknown");
    assert_eq!(view.items[0].matched_notional_usd, Some(2_000_000.0));
}

#[test]
fn stale_price_validation_cannot_be_extended_by_far_future_valid_until() {
    let mut row = source();
    row.spot_confirmation.status = "confirmed".into();
    row.spot_confirmation.confirmation_type = "confirms_contract_direction".into();
    row.spot_confirmation.direction = "buy".into();
    row.spot_confirmation.score = 80;
    row.spot_confirmation.latest_signal_at = Some(row.ts);
    assert!(evaluate_source_admission(&row).source_qualified);
    let now = END + 70_000;
    let mut processes = build_execution_processes(&[row.clone()], &[], now);
    assert_eq!(processes.len(), 1);
    processes[0].process.state = BehaviorProcessState::Confirmed;
    processes[0].market_validation.status = "accepted".into();
    processes[0].market_validation.current_direction = "bullish".into();
    processes[0].market_validation.validated_at_ms = END + 25_000;
    processes[0].market_validation.valid_until_ms = Some(END + 180_000);
    let view = observation_at(row, &processes, now);
    assert_eq!(view.items[0].validated_direction, "unknown");
    assert_ne!(view.items[0].stage, "confirmed");
}
