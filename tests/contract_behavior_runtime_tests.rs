#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        behavior_evaluation, behavior_evaluation_runtime::BehaviorEvaluationRuntime,
    },
    storage::SqliteStore,
    toxicity::tof_alert_outcome::{self as prices, PriceObservation},
    types::flow::FlowState,
};
use std::collections::BTreeMap;
const T0: i64 = 1_800_000_000_000;
fn store() -> SqliteStore {
    let dir = std::env::temp_dir().join(format!("cwm-observation-test-{}", uuid::Uuid::new_v4()));
    let store = SqliteStore::open(dir.join("test.sqlite").to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    store
        .with_write_connection(|conn| {
            prices::initialize(conn)?;
            prices::observe_price(
                conn,
                &PriceObservation {
                    reference_source: prices::COMPOSITE_REFERENCE_SOURCE.into(),
                    source_ts_ms: T0 - 100,
                    received_at_ms: T0 - 100,
                    price: 80_000.0,
                },
                T0,
            )?;
            Ok(())
        })
        .unwrap();
    store
}
fn flow(at: i64) -> FlowState {
    let window=serde_json::from_value(serde_json::json!({
        "symbol":"BTC","windowMs":60000,"nowTs":at,"aggressiveBuyBtc":450.0,"aggressiveSellBtc":250.0,
        "aggressiveBuyUsd":36000000.0,"aggressiveSellUsd":20000000.0,
        "netAggressiveBtc":200.0,"absAggressiveBtc":700.0,"tradeCount":1000,
        "buyTradeCount":600,"sellTradeCount":400,"avgTradeSizeBtc":0.7,"maxTradeSizeBtc":10.0,
        "venueBreakdown":{},"midStart":80000.0,"midEnd":80040.0,"priceMoveBps":5.0,
        "spreadBpsMedian":1.0,"imbalance10bpsMedian":0.2,
        "dataQuality":{"hasTrades":true,"hasBooks":true,"activeVenues":["binance"],"staleVenues":[]}
    })).unwrap();
    FlowState {
        symbol: "BTC".into(),
        updated_at: at,
        windows: BTreeMap::from([("60000".into(), window)]),
    }
}

fn empty_flow() -> FlowState {
    FlowState {
        symbol: "BTC".into(),
        updated_at: 0,
        windows: BTreeMap::new(),
    }
}
#[tokio::test]
async fn shadow_worker_uses_real_tick_for_controls_and_restart_does_not_shift_anchors() {
    let store = store();
    let worker = BehaviorEvaluationRuntime::default();
    worker
        .tick(Some(store.clone()), flow(T0), T0, T0 - 60000)
        .await
        .unwrap();
    let first = store
        .with_connection(|conn| Ok(behavior_evaluation::recent(conn, 100)?))
        .unwrap();
    assert_eq!(first.len(), 9);
    let first_anchor = first[0].anchor_at_ms;
    assert!(first_anchor >= T0 && first_anchor < T0 + 5000);
    assert!(first
        .iter()
        .all(|row| row.anchor_at_ms == first_anchor && row.phase == "control"));
    let restarted = BehaviorEvaluationRuntime::default();
    restarted
        .tick(Some(store.clone()), flow(T0 + 10000), T0 + 10000, T0 + 5000)
        .await
        .unwrap();
    let second = store
        .with_connection(|conn| Ok(behavior_evaluation::recent(conn, 100)?))
        .unwrap();
    assert_eq!(second.len(), 9);
    assert!(second.iter().all(|row| row.anchor_at_ms == first_anchor));
}
#[tokio::test]
async fn stale_flow_cannot_manufacture_baseline_observations() {
    let store = store();
    let worker = BehaviorEvaluationRuntime::default();
    worker
        .tick(Some(store.clone()), flow(T0 - 30000), T0, T0 - 60000)
        .await
        .unwrap();
    let summary = store
        .with_connection(|conn| Ok(behavior_evaluation::summary(conn)?))
        .unwrap();
    assert_eq!(summary.anchors, 0);
}

#[tokio::test]
async fn other_symbol_flow_cannot_become_btc_controls() {
    let store = store();
    let mut other = flow(T0);
    other.symbol = "ETH".into();
    BehaviorEvaluationRuntime::default()
        .tick(Some(store.clone()), other, T0, T0 - 60000)
        .await
        .unwrap();
    assert_eq!(
        store
            .with_connection(|conn| Ok(behavior_evaluation::summary(conn)?.anchors))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn production_perp_rolling_flow_reaches_observation_ledger() {
    use btc_toxic_flow_monitor_rs::{
        market_data::{
            book_state::BookState, price_index::PriceIndex, rolling_windows::RollingWindows,
            trade_ring_buffer::TradeRingBuffer,
        },
        types::market::{AggressorSide, NormalizedTrade, Venue},
    };
    let store = store();
    let mut trades = TradeRingBuffer::new(120_000);
    for (id, side, quantity) in [
        ("buy", AggressorSide::Buy, 450.0),
        ("sell", AggressorSide::Sell, 250.0),
    ] {
        trades.add_trade(NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts: T0 - 100,
            trade_id: Some(id.into()),
            aggressor_side: side,
            price: 80_000.0,
            size_btc: quantity,
            size_usd: quantity * 80_000.0,
        });
    }
    let books = BookState::default();
    let index = PriceIndex::new(120_000, 5_000);
    let actual =
        RollingWindows::new_for_symbol(&trades, &books, &index, &[60_000], 5_000, "BTC-PERP")
            .compute_all(T0);
    assert_eq!(actual.symbol, "BTC-PERP");
    assert!(actual
        .windows
        .values()
        .all(|window| window.symbol == "BTC-PERP"));
    BehaviorEvaluationRuntime::default()
        .tick(Some(store.clone()), actual, T0, T0 - 60_000)
        .await
        .unwrap();
    let rows = store
        .with_connection(|conn| Ok(behavior_evaluation::recent(conn, 100)?))
        .unwrap();
    assert_eq!(
        rows.len(),
        6,
        "real BTC-PERP flow must produce clock and large-volume controls"
    );
    assert!(rows.iter().all(|row| row.reference_price == Some(80_000.0)
        && row.features.volume_btc == Some(700.0)
        && row.features.as_of_ms == Some(T0)));
}

#[tokio::test]
async fn foreign_window_cannot_hide_under_btc_flow_header() {
    let store = store();
    let mut mismatched = flow(T0);
    mismatched.symbol = "BTC-PERP".into();
    for window in mismatched.windows.values_mut() {
        window.symbol = "ETH-PERP".into();
    }
    BehaviorEvaluationRuntime::default()
        .tick(Some(store.clone()), mismatched, T0, T0 - 60_000)
        .await
        .unwrap();
    assert_eq!(
        store
            .with_connection(|conn| Ok(behavior_evaluation::summary(conn)?.anchors))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn actual_worker_produces_sampled_forced_evidence_without_writing_v1_history() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::{
            behavior_evaluation_runtime::load_shadow_sources,
            types::{ContractFlowBucket, ContractLiquidationBucket},
        },
        storage::contract_whale_repo::ContractWhaleRepo,
    };
    let store = store();
    let worker = BehaviorEvaluationRuntime::default();
    worker
        .tick(Some(store.clone()), empty_flow(), T0, T0 - 3600000)
        .await
        .unwrap();
    let flow = (T0 - 120000..T0)
        .step_by(1000)
        .map(|ts| ContractFlowBucket {
            ts_bucket: ts,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            buy_volume_btc: 0.6,
            sell_volume_btc: 0.4,
            buy_notional_usd: 48_000.0,
            sell_notional_usd: 32_000.0,
            trade_count: 10,
            vwap: Some(80_000.0 + (ts - (T0 - 60000)) as f64 / 60000.0 * 160.0),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let liqs = (T0 - 60000..T0)
        .step_by(1000)
        .map(|ts| ContractLiquidationBucket {
            ts_bucket: ts,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            short_liq_btc: 0.3,
            liq_notional_usd: 24000.0,
            order_count: 1,
            ..Default::default()
        })
        .collect::<Vec<_>>();
    store.upsert_contract_flow_buckets(&flow).unwrap();
    store.upsert_contract_liquidation_buckets(&liqs).unwrap();
    worker
        .tick(Some(store.clone()), empty_flow(), T0 + 5000, T0 - 3600000)
        .await
        .unwrap();
    store
        .with_connection(|conn| {
            let shadow = load_shadow_sources(conn, T0 - 60000, T0 + 1)?;
            assert_eq!(shadow.len(), 1);
            assert!(shadow[0].liquidation_ratio.unwrap() >= 0.25);
            assert!(!shadow[0].discord_eligible && !shadow[0].discord_sent);
            let legacy: usize = conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_signals_history",
                [],
                |r| r.get(0),
            )?;
            assert_eq!(
                legacy, 0,
                "V2 evidence cannot alter canonical grading/Discord inputs"
            );
            assert!(
                behavior_evaluation::summary(conn)?.anchors > 0,
                "actual worker must observe its new evidence"
            );
            Ok(())
        })
        .unwrap();
}

#[tokio::test]
async fn blocked_writer_cannot_backdate_observation_before_the_worker_knew_the_hypothesis() {
    let store = store();
    let held = store.clone();
    let (ready, wait) = std::sync::mpsc::channel();
    let thread = std::thread::spawn(move || {
        held.with_write_connection(|conn| {
            prices::observe_price(
                conn,
                &PriceObservation {
                    reference_source: prices::COMPOSITE_REFERENCE_SOURCE.into(),
                    source_ts_ms: T0 + 50,
                    received_at_ms: T0 + 50,
                    price: 81_000.0,
                },
                T0 + 50,
            )?;
            ready.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            Ok(())
        })
        .unwrap()
    });
    wait.recv().unwrap();
    BehaviorEvaluationRuntime::default()
        .tick(Some(store.clone()), flow(T0), T0, T0 - 60000)
        .await
        .unwrap();
    thread.join().unwrap();
    let rows = store
        .with_connection(|conn| Ok(behavior_evaluation::recent(conn, 100)?))
        .unwrap();
    assert!(!rows.is_empty());
    assert!(rows
        .iter()
        .all(|r| r.anchor_at_ms >= T0 + 150 && r.reference_price == Some(81_000.0)));
    assert!(rows
        .iter()
        .all(|r| r.features.lookback_sec == Some(60) && r.features.as_of_ms == Some(T0)));
}

fn hunter_reliability_source(
    id: &str,
    at: i64,
) -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":at,"symbol":"BTC","windowSec":60,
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
          "direction":"buy","score":80,"latestSignalAt":at},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
          "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
          "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
          "admissionReason":"concentrated_directional_flow","status":"candidate",
          "attribution":"persistent_buy_pressure_unattributed"}
    }))
    .unwrap()
}

#[test]
fn hunter_reliability_dense_history_keeps_the_original_process_start() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        behavior_evaluation_runtime::load_shadow_sources,
        execution_process::build_execution_processes,
    };
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    behavior_evaluation::initialize(&conn).unwrap();
    let mut expected = Vec::new();
    for minute in 0..100 {
        for side in 0..3 {
            let source = hunter_reliability_source(
                &format!("dense-{minute:03}-{side}"),
                T0 - (100 - minute) * 60_000 - 1,
            );
            conn.execute(
                "INSERT INTO contract_execution_shadow_sources VALUES(?1,?2,?3)",
                rusqlite::params![
                    source.id,
                    source.ts,
                    serde_json::to_string(&source).unwrap()
                ],
            )
            .unwrap();
            expected.push(source);
        }
    }
    let changes = conn.total_changes();
    let loaded = load_shadow_sources(&conn, T0 - 14_400_000, T0).unwrap();
    assert_eq!(
        loaded.len(),
        300,
        "a four-hour query must not silently mean only the latest240 carriers"
    );
    let baseline = build_execution_processes(&expected, &[], T0);
    let actual = build_execution_processes(&loaded, &[], T0);
    assert!(!baseline.is_empty());
    assert_eq!(actual[0].process.process_id, baseline[0].process.process_id);
    assert_eq!(
        actual[0].process.started_at_ms,
        baseline[0].process.started_at_ms
    );
    assert_eq!(
        conn.total_changes(),
        changes,
        "reading sources cannot create observations"
    );
}

#[test]
fn hunter_reliability_shadow_overflow_is_an_error_not_a_partial_history() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_evaluation_runtime::load_shadow_sources;
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    behavior_evaluation::initialize(&conn).unwrap();
    for i in 0..2049 {
        let source = hunter_reliability_source(&format!("bounded-{i}"), T0 - 1);
        conn.execute(
            "INSERT INTO contract_execution_shadow_sources VALUES(?1,?2,?3)",
            rusqlite::params![
                source.id,
                source.ts,
                serde_json::to_string(&source).unwrap()
            ],
        )
        .unwrap();
    }
    assert!(
        load_shadow_sources(&conn, T0 - 14_400_000, T0).is_err(),
        "bounded input exhaustion must not mint a new apparent process start"
    );
    assert_eq!(
        conn.query_row(
            "SELECT COUNT(*) FROM contract_execution_shadow_sources",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        2049
    );
}

#[test]
fn hunter_reliability_shadow_loader_enforces_time_and_payload_bounds_without_writes() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_evaluation_runtime::load_shadow_sources;
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    behavior_evaluation::initialize(&conn).unwrap();
    for (id, at) in [
        ("old", T0 - 14_400_001),
        ("current", T0 - 1),
        ("future", T0 + 1),
    ] {
        let source = hunter_reliability_source(id, at);
        conn.execute(
            "INSERT INTO contract_execution_shadow_sources VALUES(?1,?2,?3)",
            rusqlite::params![id, at, serde_json::to_string(&source).unwrap()],
        )
        .unwrap();
    }
    conn.execute_batch("PRAGMA query_only=ON").unwrap();
    let sources = load_shadow_sources(&conn, T0 - 86_400_000, T0).unwrap();
    assert_eq!(
        sources.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        vec!["current"]
    );
    conn.execute_batch("PRAGMA query_only=OFF").unwrap();
    let mut oversized =
        serde_json::to_value(hunter_reliability_source("oversized", T0 - 2)).unwrap();
    oversized["unrecognizedPadding"] = serde_json::Value::String("x".repeat(256 * 1024));
    conn.execute(
        "INSERT INTO contract_execution_shadow_sources VALUES(?1,?2,?3)",
        rusqlite::params!["oversized", T0 - 2, oversized.to_string()],
    )
    .unwrap();
    assert!(load_shadow_sources(&conn, T0 - 14_400_000, T0).is_err());
}
