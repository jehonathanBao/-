use btc_toxic_flow_monitor_rs::{
    market_data::price_index::PriceSnapshot,
    storage::SqliteStore,
    toxicity::{tof_alert_outcome as ledger, tof_outcome_runtime::TofOutcomeRuntime},
};
const NOW: i64 = 1_800_000_000_000;
fn price(ts: i64) -> PriceSnapshot {
    PriceSnapshot {
        ts,
        index_mid: 80_000.0,
        spread_bps_median: None,
        imbalance_10bps_median: None,
        bid_depth_btc_10bps_median: None,
        ask_depth_btc_10bps_median: None,
    }
}
fn store() -> (SqliteStore, std::path::PathBuf) {
    let path = std::env::temp_dir().join(format!(
        "tof-outcome-runtime-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    (SqliteStore::open(path.to_str().unwrap()).unwrap(), path)
}
fn receipt() -> ledger::DeliveryReceipt {
    ledger::DeliveryReceipt {
        signal_id: "tof-anomaly:BTC-PERP:123".into(),
        rule_version: "test-v1".into(),
        direction: "unconfirmed".into(),
        source_timestamps: Default::default(),
        detected_at_ms: NOW - 1_000,
        send_started_at_ms: NOW - 100,
        ack_at_ms: NOW,
        message_id: "123456789012345678".into(),
        reference_source: ledger::COMPOSITE_REFERENCE_SOURCE.into(),
        trigger_features: None,
        reference_price: Some(ledger::ReferencePrice {
            price: 80_000.0,
            source_ts_ms: NOW - 10,
            received_at_ms: NOW - 1,
        }),
    }
}
fn remove(path: std::path::PathBuf) {
    std::fs::remove_file(&path).unwrap();
    for suffix in ["-wal", "-shm"] {
        let sibling = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
        if sibling.exists() {
            std::fs::remove_file(sibling).unwrap();
        }
    }
}
#[test]
fn sampling_snapshot_serializes_established_camel_case_api_fields() {
    let runtime = TofOutcomeRuntime::default();
    runtime.sample_price(Some(price(NOW)), NOW);
    let value = serde_json::to_value(runtime.sampling_snapshot()).unwrap();
    assert_eq!(value["pendingObservations"], 1);
    assert_eq!(value["capturedObservations"], 1);
    assert_eq!(value["samplingIntervalMs"], 2_500);
    assert_eq!(value["lastCapturedReceivedAtMs"], NOW);
    assert_eq!(value["droppedOverflowObservations"], 0);
    assert_eq!(value["writeInFlight"], false);
    assert!(value.get("pending_observations").is_none());
}
#[tokio::test]
async fn no_store_is_noop_and_does_not_advance_available_store_tick() {
    let runtime = TofOutcomeRuntime::default();
    runtime.tick(None, Some(price(NOW)), NOW).await.unwrap();
    let (store, path) = store();
    runtime
        .tick(Some(store.clone()), Some(price(NOW)), NOW)
        .await
        .unwrap();
    let count = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM tof_alert_price_observations",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 1);
    remove(path);
}
#[tokio::test]
async fn first_tick_initializes_without_read_migration_and_old_snapshot_never_extends_path() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    assert!(store
        .with_connection(|conn| Ok(ledger::summary(conn)?))
        .is_err());
    runtime
        .tick(Some(store.clone()), Some(price(NOW)), NOW)
        .await
        .unwrap();
    runtime
        .tick(Some(store.clone()), Some(price(NOW)), NOW + 5_000)
        .await
        .unwrap();
    runtime
        .tick(Some(store.clone()), Some(price(NOW)), NOW + 20_000)
        .await
        .unwrap();
    let stats = store
        .with_connection(|conn| {
            Ok((
                ledger::summary(conn)?,
                conn.query_row(
                    "SELECT COUNT(*),MAX(source_ts_ms) FROM tof_alert_price_observations",
                    [],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
                )?,
            ))
        })
        .unwrap();
    assert_eq!(stats.0.delivered, 0);
    assert_eq!(stats.1, (1, NOW));
    remove(path);
}
#[tokio::test]
async fn same_sampling_slot_performs_no_sql_even_after_underlying_file_becomes_unavailable() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    runtime
        .tick(Some(store.clone()), Some(price(NOW)), NOW)
        .await
        .unwrap();
    remove(path.clone());
    runtime
        .tick(Some(store), Some(price(NOW + 1_000)), NOW + 1_000)
        .await
        .unwrap();
    assert!(!path.exists());
}
#[tokio::test]
async fn successful_receipts_initialize_on_write_and_retry_cannot_move_anchor() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    let mut input = receipt();
    assert!(runtime
        .record_delivery(Some(store.clone()), input.clone())
        .await
        .unwrap());
    input.ack_at_ms += 10_000;
    assert!(!runtime
        .record_delivery(Some(store.clone()), input)
        .await
        .unwrap());
    let row = store
        .with_connection(|conn| Ok(ledger::recent(conn, 10, 0)?))
        .unwrap()
        .items
        .remove(0);
    assert_eq!(row.ack_at_ms, NOW);
    assert_eq!(row.quote_currency, "mixed_usd_usdt");
    remove(path);
}
#[tokio::test]
async fn missing_store_never_confirms_recorded_delivery_or_suppression() {
    let runtime = TofOutcomeRuntime::default();
    assert!(!runtime.record_delivery(None, receipt()).await.unwrap());
    assert!(!runtime
        .record_suppressed(
            None,
            ledger::SuppressedCandidate {
                signal_id: "signal-1".into(),
                rule_version: "v1".into(),
                observed_at_ms: NOW,
                reason_code: "cooldown".into(),
                trigger_features: None,
            }
        )
        .await
        .unwrap());
}
#[tokio::test]
async fn one_runtime_can_safely_initialize_a_different_store_path() {
    let runtime = TofOutcomeRuntime::default();
    let (a, path_a) = store();
    let (b, path_b) = store();
    runtime.tick(Some(a), Some(price(NOW)), NOW).await.unwrap();
    assert!(runtime
        .record_delivery(Some(b.clone()), receipt())
        .await
        .unwrap());
    assert_eq!(
        b.with_connection(|conn| Ok(ledger::summary(conn)?))
            .unwrap()
            .delivered,
        1
    );
    remove(path_a);
    remove(path_b);
}
#[tokio::test]
async fn mature_tick_evaluates_receipt_even_when_current_price_is_missing() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    runtime
        .record_delivery(Some(store.clone()), receipt())
        .await
        .unwrap();
    runtime
        .tick(Some(store.clone()), None, NOW + ledger::HORIZON_MS)
        .await
        .unwrap();
    let row = store
        .with_connection(|conn| Ok(ledger::recent(conn, 10, 0)?))
        .unwrap()
        .items
        .remove(0);
    assert_eq!(row.status, "unknown");
    assert_eq!(row.reason_code.as_deref(), Some("incomplete_price_path"));
    remove(path);
}

#[tokio::test]
async fn drifting_outer_ticks_cover_receipt_relative_slots_without_lowering_quality() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    // Receipts need not share the sampler's phase. A five-second wall-slot
    // sampler alone can alias these receipt-relative five-second path bins.
    for phase in [0, 100, 500, 1_000, 2_500, 4_900] {
        let mut input = receipt();
        input.signal_id = format!("tof-anomaly:BTC-PERP:phase-{phase}");
        input.message_id = (123_456_789_012_345_678_i64 + phase).to_string();
        input.detected_at_ms += phase;
        input.send_started_at_ms += phase;
        input.ack_at_ms += phase;
        let reference = input.reference_price.as_mut().unwrap();
        reference.source_ts_ms += phase;
        reference.received_at_ms += phase;
        assert!(runtime
            .record_delivery(Some(store.clone()), input)
            .await
            .unwrap());
    }
    // The healthy source remains 100ms behind the observed clock. All points
    // are actual supplied snapshots; the worker must not synthesize missing ones.
    for elapsed in (0..=ledger::HORIZON_MS + 15_000).step_by(1_100) {
        let now = NOW + elapsed;
        runtime
            .tick(Some(store.clone()), Some(price(now - 100)), now)
            .await
            .unwrap();
    }
    let rows = store
        .with_connection(|conn| Ok(ledger::recent(conn, 10, 0)?))
        .unwrap()
        .items;
    assert_eq!(rows.len(), 6);
    for row in rows {
        assert!(
            row.path_coverage_ratio >= 0.95,
            "ack phase {}: coverage {}",
            row.ack_at_ms - NOW,
            row.path_coverage_ratio
        );
        assert_eq!(row.status, "not_observed");
        assert_eq!(row.one_sided_500, Some(false));
        assert!(row.endpoint_source_ts_ms.unwrap() <= row.ack_at_ms + ledger::HORIZON_MS);
    }
    remove(path);
}

#[tokio::test]
async fn slot_ticks_never_catch_up_with_fake_prices_or_repeat_a_slot() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    for (elapsed, source_offset) in [(0, 0), (30_000, 1), (60_000, 0), (60_100, 0), (40_000, 0)] {
        let now = NOW + elapsed;
        runtime
            .tick(Some(store.clone()), Some(price(now + source_offset)), now)
            .await
            .unwrap();
    }
    let points = store
        .with_connection(|conn| {
            let mut query = conn.prepare(
                "SELECT source_ts_ms FROM tof_alert_price_observations ORDER BY source_ts_ms",
            )?;
            let values = query
                .query_map([], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(values)
        })
        .unwrap();
    assert_eq!(points, vec![NOW, NOW + 60_000]);
    remove(path);
}

#[tokio::test]
async fn an_inflight_write_retains_distinct_actual_observations_without_queuing_writers() {
    use std::sync::{mpsc, Arc};
    let runtime = Arc::new(TofOutcomeRuntime::default());
    let (store, path) = store();
    let (held_tx, held_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let held_store = store.clone();
    let blocker = tokio::task::spawn_blocking(move || {
        held_store.with_write_connection(|_| {
            let _ = held_tx.send(());
            release_rx
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap();
            Ok(())
        })
    });
    held_rx.await.unwrap();
    let first_runtime = runtime.clone();
    let first_store = store.clone();
    let (started_tx, started_rx) = tokio::sync::oneshot::channel();
    let first = tokio::spawn(async move {
        let _ = started_tx.send(());
        first_runtime
            .tick(Some(first_store), Some(price(NOW)), NOW)
            .await
    });
    started_rx.await.unwrap();
    runtime
        .tick(Some(store.clone()), Some(price(NOW + 5_000)), NOW + 5_000)
        .await
        .unwrap();
    release_tx.send(()).unwrap();
    blocker.await.unwrap().unwrap();
    first.await.unwrap().unwrap();
    let count = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM tof_alert_price_observations",
                [],
                |row| row.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(
        count, 2,
        "an in-flight writer must retain the separately observed price without queuing SQL workers"
    );
    runtime
        .tick(Some(store.clone()), Some(price(NOW + 5_000)), NOW + 5_000)
        .await
        .unwrap();
    let count = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM tof_alert_price_observations",
                [],
                |row| row.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(count, 2);
    remove(path);
}

fn persisted_prices(store: &SqliteStore) -> Vec<(i64, i64)> {
    store
        .with_connection(|conn| {
            let mut query = conn.prepare(
                "SELECT source_ts_ms,received_at_ms FROM tof_alert_price_observations ORDER BY source_ts_ms",
            )?;
            let rows = query
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap()
}

#[tokio::test]
async fn independently_captured_path_survives_slow_persistence_with_original_receipt_times() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    runtime
        .record_delivery(Some(store.clone()), receipt())
        .await
        .unwrap();
    // The timer keeps observing real supplied snapshots while the slower worker
    // does no work for the whole horizon. No old PriceIndex history is imported.
    for elapsed in (0..=ledger::HORIZON_MS + 5_000).step_by(1_000) {
        let now = NOW + elapsed;
        runtime.sample_price(Some(price(now - 100)), now);
    }
    let captured = runtime.sampling_snapshot();
    assert!(captured.pending_observations > 300);
    assert_eq!(captured.dropped_overflow_observations, 0);
    runtime
        .flush(Some(store.clone()), NOW + ledger::HORIZON_MS + 5_000)
        .await
        .unwrap();
    let points = persisted_prices(&store);
    assert_eq!(points.len() as u64, captured.captured_observations);
    assert_eq!(points[0], (NOW - 100, NOW));
    assert!(points
        .iter()
        .all(|(source, received)| received - source == 100));
    assert_eq!(runtime.sampling_snapshot().pending_observations, 0);
    let row = store
        .with_connection(|conn| Ok(ledger::recent(conn, 1, 0)?))
        .unwrap()
        .items
        .remove(0);
    assert!(row.path_coverage_ratio >= 0.95);
    assert_eq!(row.status, "not_observed");
    assert_eq!(row.one_sided_500, Some(false));
    remove(path);
}

#[tokio::test]
async fn a_stalled_sampler_remains_an_explicit_gap_instead_of_backfilled_prices() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    runtime
        .record_delivery(Some(store.clone()), receipt())
        .await
        .unwrap();
    assert!(runtime.sample_price(Some(price(NOW)), NOW));
    assert!(runtime.sample_price(Some(price(NOW + 66_000)), NOW + 66_000));
    runtime
        .flush(Some(store.clone()), NOW + ledger::HORIZON_MS)
        .await
        .unwrap();
    assert_eq!(
        persisted_prices(&store),
        vec![(NOW, NOW), (NOW + 66_000, NOW + 66_000)]
    );
    assert_eq!(runtime.sampling_snapshot().max_capture_gap_ms, 66_000);
    let row = store
        .with_connection(|conn| Ok(ledger::recent(conn, 1, 0)?))
        .unwrap()
        .items
        .remove(0);
    assert_eq!(row.status, "unknown");
    assert_eq!(row.reason_code.as_deref(), Some("incomplete_price_path"));
    assert_eq!(row.one_sided_500, None);
    remove(path);
}

#[tokio::test]
async fn sampler_rejects_future_stale_invalid_and_repeated_prices_at_the_actual_capture_time() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    assert!(!runtime.sample_price(Some(price(NOW + 1)), NOW));
    assert!(!runtime.sample_price(Some(price(NOW - 10_001)), NOW + 2_500));
    let mut invalid = price(NOW + 5_000);
    invalid.index_mid = f64::NAN;
    assert!(!runtime.sample_price(Some(invalid), NOW + 5_000));
    assert!(runtime.sample_price(Some(price(NOW - 2_500)), NOW + 7_500));
    assert!(!runtime.sample_price(Some(price(NOW - 2_500)), NOW + 10_000));
    assert!(runtime.sample_price(Some(price(NOW + 12_000)), NOW + 12_500));
    assert!(!runtime.sample_price(Some(price(NOW + 12_000)), NOW + 15_000));
    assert!(!runtime.sample_price(None, NOW + 17_500));
    runtime
        .flush(Some(store.clone()), NOW + 30_000)
        .await
        .unwrap();
    assert_eq!(
        persisted_prices(&store),
        vec![(NOW - 2_500, NOW + 7_500), (NOW + 12_000, NOW + 12_500)]
    );
    let stats = runtime.sampling_snapshot();
    assert_eq!(stats.captured_observations, 2);
    assert_eq!(stats.rejected_invalid_observations, 4);
    assert_eq!(stats.duplicate_observations, 1);
    assert_eq!(stats.missing_snapshot_slots, 1);
    remove(path);
}

#[tokio::test]
async fn bounded_overflow_drops_counted_observations_without_creating_history() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    let capacity = runtime.sampling_snapshot().queue_capacity;
    for index in 0..capacity + 5 {
        let now = NOW + index as i64 * 2_500;
        assert!(runtime.sample_price(Some(price(now)), now));
    }
    let before = runtime.sampling_snapshot();
    assert_eq!(before.pending_observations, capacity);
    assert_eq!(before.dropped_overflow_observations, 5);
    runtime
        .flush(Some(store.clone()), NOW + (capacity + 5) as i64 * 2_500)
        .await
        .unwrap();
    let points = persisted_prices(&store);
    assert_eq!(points.len(), capacity);
    assert_eq!(points[0], (NOW + 12_500, NOW + 12_500));
    let after = runtime.sampling_snapshot();
    assert_eq!(after.pending_observations, 0);
    assert_eq!(after.persisted_observations, capacity as u64);
    assert_eq!(after.captured_observations, capacity as u64 + 5);
    remove(path);
}

#[tokio::test]
async fn failed_database_write_retains_captured_prices_and_releases_worker_for_retry() {
    let runtime = TofOutcomeRuntime::default();
    let (store, path) = store();
    store
        .with_write_connection(|conn| {
            ledger::initialize(conn)?;
            conn.execute_batch(
                "CREATE TRIGGER reject_price BEFORE INSERT ON tof_alert_price_observations
                 WHEN NEW.price > 80000
                 BEGIN SELECT RAISE(FAIL,'test write rejection'); END;",
            )?;
            Ok(())
        })
        .unwrap();
    assert!(runtime.sample_price(Some(price(NOW)), NOW));
    let mut rejected_price = price(NOW + 2_500);
    rejected_price.index_mid = 81_000.0;
    assert!(runtime.sample_price(Some(rejected_price), NOW + 2_500));
    let error = runtime
        .flush(Some(store.clone()), NOW + 2_500)
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "tof_outcome_write_failed");
    let failed = runtime.sampling_snapshot();
    assert!(!failed.write_in_flight);
    assert_eq!(failed.write_errors, 1);
    assert_eq!(failed.pending_observations, 2);
    assert_eq!(failed.persisted_observations, 0);
    assert!(
        persisted_prices(&store).is_empty(),
        "a partial batch must roll back"
    );
    store
        .with_write_connection(|conn| {
            conn.execute_batch("DROP TRIGGER reject_price")?;
            Ok(())
        })
        .unwrap();
    runtime
        .flush(Some(store.clone()), NOW + 30_000)
        .await
        .unwrap();
    assert_eq!(
        persisted_prices(&store),
        vec![(NOW, NOW), (NOW + 2_500, NOW + 2_500)]
    );
    assert_eq!(runtime.sampling_snapshot().pending_observations, 0);
    remove(path);
}

#[tokio::test]
async fn timeout_keeps_single_writer_owned_until_sql_finishes_and_capture_stays_available() {
    use std::{sync::mpsc, time::Duration};
    let runtime = std::sync::Arc::new(TofOutcomeRuntime::default());
    let (store, path) = store();
    let (held_tx, held_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let held_store = store.clone();
    let blocker = tokio::task::spawn_blocking(move || {
        held_store.with_write_connection(|_| {
            let _ = held_tx.send(());
            release_rx.recv_timeout(Duration::from_secs(8)).unwrap();
            Ok(())
        })
    });
    held_rx.await.unwrap();
    assert!(runtime.sample_price(Some(price(NOW)), NOW));
    let error = runtime.flush(Some(store.clone()), NOW).await.unwrap_err();
    assert_eq!(error.to_string(), "tof_outcome_write_timeout");
    assert!(runtime.sample_price(Some(price(NOW + 5_000)), NOW + 5_000));
    runtime
        .flush(Some(store.clone()), NOW + 5_000)
        .await
        .unwrap();
    let blocked = runtime.sampling_snapshot();
    assert!(blocked.write_in_flight);
    assert_eq!(blocked.pending_observations, 2);
    assert_eq!(blocked.write_timeouts, 1);
    assert_eq!(blocked.in_flight_skips, 1);
    release_tx.send(()).unwrap();
    blocker.await.unwrap().unwrap();
    tokio::time::timeout(Duration::from_secs(3), async {
        while runtime.sampling_snapshot().write_in_flight {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        persisted_prices(&store),
        vec![(NOW, NOW), (NOW + 5_000, NOW + 5_000)]
    );
    assert_eq!(runtime.sampling_snapshot().pending_observations, 0);
    assert!(runtime.sample_price(Some(price(NOW + 7_500)), NOW + 7_500));
    runtime
        .flush(Some(store.clone()), NOW + 7_500)
        .await
        .unwrap();
    assert_eq!(persisted_prices(&store).len(), 3);
    remove(path);
}

#[tokio::test]
async fn hunter_reliability_sampler_reports_queue_wait_separately_from_write_work() {
    use std::{sync::mpsc, time::Duration};
    let runtime = std::sync::Arc::new(TofOutcomeRuntime::default());
    let (store, path) = store();
    let held = store.clone();
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let blocker = tokio::task::spawn_blocking(move || {
        held.with_write_connection(|_| {
            ready_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(())
        })
    });
    ready_rx.await.unwrap();
    assert!(runtime.sample_price(Some(price(NOW)), NOW));
    let copying = runtime.clone();
    let writable = store.clone();
    let flush = tokio::spawn(async move { copying.flush(Some(writable), NOW).await });
    tokio::time::timeout(Duration::from_secs(1), async {
        while !runtime.sampling_snapshot().write_in_flight {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(150)).await;
    release_tx.send(()).unwrap();
    blocker.await.unwrap().unwrap();
    flush.await.unwrap().unwrap();
    let snapshot = serde_json::to_value(runtime.sampling_snapshot()).unwrap();
    assert!(snapshot["lastWriteQueueWaitMs"].as_u64().unwrap_or(0) >= 100);
    assert!(snapshot["lastWriteWorkMs"].as_u64().is_some());
    assert!(snapshot["lastWriteCommittedAtMs"].as_i64().unwrap_or(0) >= NOW + 100);
    assert_eq!(snapshot["writeTimeouts"], 0);
    assert_eq!(persisted_prices(&store), vec![(NOW, NOW)]);
    remove(path);
}
