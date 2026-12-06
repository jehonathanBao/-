#![recursion_limit = "512"]

mod support;
use support::test_http_get;

use std::collections::BTreeMap;

use btc_toxic_flow_monitor_rs::{
    api::server::router,
    app::AppState,
    config::{
        venues::{VenueConfig, VenueConfigs},
        AppConfig,
    },
    normalizers::trade::now_ms,
    types::{
        flow::{empty_venue_breakdown, DataQuality, FlowState, FlowWindow},
        market::{AggressorSide, NormalizedBook, NormalizedTrade, Venue},
        toxic::ToxicSeverity,
    },
};

#[tokio::test]
async fn flow_state_api_returns_empty_windows() {
    let state = AppState::new(test_config());
    state.start().await;
    state.flow_state();
    let app = router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("server");
    });

    let response = test_http_get(format!("http://{addr}/api/flow-state"))
        .await
        .expect("response");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let payload: serde_json::Value = response.json().await.expect("json");

    assert_eq!(payload["symbol"], "BTC-PERP");

    state.stop().await;
    server.abort();
}

#[tokio::test]
async fn markout_runtime_filters_configured_symbol_and_uses_its_price_index() {
    let mut config = test_config();
    config.markout_horizons_ms = vec![20];
    config.markout_resolve_interval_ms = 5;
    let state = AppState::new(config);
    state.start().await;

    let base_ts = now_ms();
    let flow_service = state.flow_service_for_tests();
    flow_service.add_book_for_tests(book(Venue::Binance, "BTC-PERP", base_ts + 20, 101.0));
    flow_service.add_book_for_tests(book(Venue::Bybit, "ETH-PERP", base_ts + 20, 201.0));

    assert_eq!(
        flow_service.get_mid_at_or_before_for_symbol(base_ts + 20, "BTC-PERP"),
        Some(101.0)
    );
    assert_eq!(
        flow_service.get_mid_at_or_before_for_symbol(base_ts + 20, "ETH-PERP"),
        Some(201.0)
    );

    state.ingest_trade_event_for_tests(trade(Venue::Bybit, "ETH-PERP", base_ts, 200.0, "same"));
    state.ingest_trade_event_for_tests(trade(Venue::Binance, "BTC-PERP", base_ts, 100.0, "same"));
    // Wait for observable completion; a fixed sleep races the runtime under CPU contention.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if state.markout_state().summaries["20"].buy.count == 1 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("configured-symbol markout did not resolve before the deadline");

    let markout = state.markout_state();
    assert_eq!(markout.symbol, "BTC-PERP");
    assert_eq!(markout.summaries["20"].buy.count, 1);
    assert_eq!(
        markout.summaries["20"].buy.volume_weighted_markout_bps,
        Some(100.0)
    );

    state.stop().await;
}

#[tokio::test]
async fn liquidation_cascade_eth_request_does_not_reuse_btc_flow_state() {
    let state = AppState::new(test_config());
    *state.shared_flow_for_tests().write() = strong_buy_flow_state("BTC-PERP");

    let app = router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.expect("server");
    });

    let response = test_http_get(format!(
        "http://{addr}/api/liquidation/cascade?symbol=ETHUSDT"
    ))
    .await
    .expect("response");
    assert_eq!(response.status(), reqwest::StatusCode::OK);
    let payload: serde_json::Value = response.json().await.expect("json");

    assert_eq!(payload["symbol"], "ETH");
    assert_eq!(payload["direction"], "NEUTRAL");
    assert!(payload["components"]["liquidityGap"].is_null());
    assert_eq!(payload["components"]["triggerProximity"], 0.0);

    server.abort();
}

#[tokio::test]
async fn liquidation_cascade_does_not_promote_side_fraction_or_imbalance_to_measured_features() {
    let state = AppState::new(test_config());
    *state.shared_flow_for_tests().write() = strong_buy_flow_state("BTC-PERP");
    let app = router(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server = tokio::spawn(async move { axum::serve(listener, app).await.expect("server") });

    let response = test_http_get(format!(
        "http://{addr}/api/liquidation/cascade?symbol=BTCUSDT"
    ))
    .await
    .expect("response");
    let payload: serde_json::Value = response.json().await.expect("json");
    assert!(payload["components"]["liquidityGap"].is_null());
    assert_eq!(payload["featureBasis"]["volumeSpike"], "unavailable");
    assert_eq!(payload["featureBasis"]["liquidityGap"], "unavailable");
    assert_eq!(payload["forecastSupported"], false);
    assert!(payload["estimatedMove"].is_null());
    assert!(payload["timeWindow"].is_null());
    server.abort();
}

fn trade(venue: Venue, symbol: &str, ts: i64, price: f64, trade_id: &str) -> NormalizedTrade {
    NormalizedTrade {
        venue,
        symbol: symbol.to_string(),
        ts,
        price,
        size_btc: 1.0,
        size_usd: price,
        aggressor_side: AggressorSide::Buy,
        trade_id: Some(trade_id.to_string()),
    }
}

fn book(venue: Venue, symbol: &str, ts: i64, mid: f64) -> NormalizedBook {
    NormalizedBook {
        venue,
        symbol: symbol.to_string(),
        ts,
        best_bid: mid - 0.5,
        best_ask: mid + 0.5,
        bids: vec![(mid - 0.5, 1.0)],
        asks: vec![(mid + 0.5, 1.0)],
        mid,
        spread_bps: 1.0,
        bid_depth_btc_10bps: 1.0,
        ask_depth_btc_10bps: 1.0,
        bid_depth_usd_10bps: mid,
        ask_depth_usd_10bps: mid,
        imbalance_10bps: 0.0,
    }
}

fn strong_buy_flow_state(symbol: &str) -> FlowState {
    FlowState {
        symbol: symbol.to_string(),
        updated_at: 5_000,
        windows: BTreeMap::from([(
            "5000".to_string(),
            FlowWindow {
                symbol: symbol.to_string(),
                window_ms: 5_000,
                now_ts: 5_000,
                aggressive_buy_btc: 100.0,
                aggressive_sell_btc: 0.0,
                aggressive_buy_usd: 10_000_000.0,
                aggressive_sell_usd: 0.0,
                net_aggressive_btc: 100.0,
                abs_aggressive_btc: 100.0,
                trade_count: 10,
                buy_trade_count: 10,
                sell_trade_count: 0,
                avg_trade_size_btc: 10.0,
                max_trade_size_btc: 20.0,
                venue_breakdown: empty_venue_breakdown(),
                mid_start: Some(100_000.0),
                mid_end: Some(100_100.0),
                price_move_bps: Some(10.0),
                spread_bps_median: Some(1.0),
                imbalance_10bps_median: Some(1.0),
                data_quality: DataQuality {
                    has_trades: true,
                    has_books: true,
                    active_venues: vec!["binance".to_string()],
                    stale_venues: Vec::new(),
                },
            },
        )]),
    }
}

fn test_config() -> AppConfig {
    AppConfig {
        app_env: "test".to_string(),
        read_only: true,
        api_host: "127.0.0.1".parse().expect("valid ip"),
        api_port: 0,
        symbol: "BTC-PERP".to_string(),
        toxic_volume_alert_btc: 1000.0,
        windows_ms: vec![1000, 5000, 15000, 60000],
        markout_horizons_ms: vec![1000, 5000, 15000],
        sweep_windows_ms: vec![1000, 5000, 15000],
        venues: VenueConfigs {
            binance: VenueConfig {
                venue: Venue::Binance,
                enabled: false,
            },
            bybit: VenueConfig {
                venue: Venue::Bybit,
                enabled: false,
            },
            okx: VenueConfig {
                venue: Venue::Okx,
                enabled: false,
            },
        },
        flow_compute_interval_ms: 50,
        markout_resolve_interval_ms: 50,
        sweep_compute_interval_ms: 50,
        toxic_compute_interval_ms: 50,
        telegram_enabled: false,
        telegram_bot_token: String::new(),
        telegram_chat_id: String::new(),
        alert_dedup_window_ms: 30_000,
        alert_min_severity: ToxicSeverity::Alert,
        alert_require_cross_venue: true,
        alert_require_markout: true,
        alert_require_liquidity_drain: false,
        sqlite_enabled: false,
        sqlite_path: ".runtime/test.sqlite".to_string(),
        snapshot_persist_interval_ms: 1000,
        raw_snapshot_enabled: false,
        raw_snapshot_sample_rate_ms: 1000,
        replay_enabled: false,
        replay_report_dir: ".runtime/reports".to_string(),
        vpin_enabled: true,
        vpin_bucket_size_btc: 100.0,
        vpin_lookback_buckets: 50,
        vpin_min_buckets: 10,
        vpin_spike_zscore: 2.5,
        vpin_high_threshold: 0.70,
        vpin_extreme_threshold: 0.85,
        vpin_persist_buckets: true,
        liquidation_enabled: true,
        liquidation_lookback_ms: 120_000,
        liquidation_cluster_band_bps: 6.0,
        liquidation_min_cluster_distance_bps: 5.0,
        liquidation_max_cluster_distance_bps: 150.0,
        liquidation_proximity_threshold_bps: 25.0,
        liquidation_min_cluster_touches: 3,
        liquidation_pressure_threshold: 0.65,
        liq_hunt_cluster_large_notional_usd: 50_000_000.0,
        liq_hunt_near_distance_bps: 25.0,
        liq_hunt_active_score: 75.0,
        liq_hunt_likely_score: 50.0,
        liq_hunt_watch_score: 30.0,
        book_stale_ms: 5000,
        max_buffer_age_ms: 120000,
        system_mode: Default::default(),
        contract_whale_monitor:
            btc_toxic_flow_monitor_rs::config::env::ContractWhaleMonitorConfig {
                enabled: false,
                dry_run: true,
            },
        spot_whale_monitor: btc_toxic_flow_monitor_rs::config::env::SpotWhaleMonitorConfig {
            enabled: false,
            dry_run: true,
        },
    }
}

async fn monitor_usefulness_get(
    state: AppState,
    path: &str,
) -> (reqwest::StatusCode, serde_json::Value) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    let server =
        tokio::spawn(async move { axum::serve(listener, router(state)).await.expect("server") });
    let response = test_http_get(format!("http://{addr}{path}"))
        .await
        .expect("response");
    let status = response.status();
    let value = response.json().await.expect("json");
    server.abort();
    (status, value)
}

#[tokio::test]
async fn current_behavior_endpoint_is_read_only_and_does_not_reuse_btc_for_eth() {
    let state = AppState::new(test_config());
    let (status, btc) = monitor_usefulness_get(
        state.clone(),
        "/api/contract-whale/behavior-process?symbol=BTC",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(btc["dataState"], "disabled");
    assert_eq!(btc["symbol"], "BTC");
    assert_eq!(btc["readOnly"], true);
    assert_eq!(btc["executionEnabled"], false);
    let (status, eth) = monitor_usefulness_get(
        state.clone(),
        "/api/contract-whale/behavior-process?symbol=ETH",
    )
    .await;
    assert_eq!(status, reqwest::StatusCode::OK);
    assert_eq!(eth["symbol"], "ETH");
    assert_eq!(eth["dataState"], "disabled");
    assert_eq!(eth["items"], serde_json::json!([]));
    let (status, invalid) =
        monitor_usefulness_get(state, "/api/contract-whale/behavior-process?symbol=DOGE").await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(invalid["errorCode"], "invalid_symbol");
}

#[tokio::test]
async fn tof_outcome_endpoint_reports_unavailable_storage_instead_of_fake_zero_effectiveness() {
    let (_, value) =
        monitor_usefulness_get(AppState::new(test_config()), "/api/toxicity/tof-outcomes").await;
    assert_eq!(value["dataState"], "storage_unavailable");
    assert!(value["summary"].is_null());
    assert!(value["recent"].is_null());
    assert_eq!(value["readOnly"], true);
    assert_eq!(value["executionEnabled"], false);
    assert!(!value.to_string().contains(".sqlite"));
}

fn usefulness_persistent_state(label: &str, enabled: bool) -> AppState {
    let mut config = test_config();
    config.sqlite_enabled = true;
    config.sqlite_path = std::env::temp_dir()
        .join(format!("{label}-{}.sqlite", uuid::Uuid::new_v4()))
        .to_string_lossy()
        .to_string();
    config.contract_whale_monitor.enabled = enabled;
    AppState::new(config)
}

#[tokio::test]
async fn tof_outcome_get_never_evaluates_pending_receipts_or_creates_missing_tables() {
    use btc_toxic_flow_monitor_rs::toxicity::tof_alert_outcome as ledger;
    let state = usefulness_persistent_state("tof-ledger-get", false);
    let store = state.contract_whale_store().expect("test store");
    let now = now_ms();
    let ack = now - 1_000_000;
    store
        .with_connection(|conn| {
            ledger::initialize(conn)?;
            ledger::record_delivery(
                conn,
                &ledger::DeliveryReceipt {
                    signal_id: "tof-outcome-get-only".into(),
                    rule_version: "tof-current".into(),
                    direction: "unconfirmed".into(),
                    source_timestamps: ledger::SourceTimestamps::default(),
                    trigger_features: None,
                    detected_at_ms: ack - 10,
                    send_started_at_ms: ack - 5,
                    ack_at_ms: ack,
                    message_id: "12345678".into(),
                    reference_source: ledger::COMPOSITE_REFERENCE_SOURCE.into(),
                    reference_price: None,
                },
            )?;
            Ok(())
        })
        .unwrap();
    let (_, value) = monitor_usefulness_get(
        state.clone(),
        "/api/toxicity/tof-outcomes?limit=999&offset=0",
    )
    .await;
    assert_eq!(value["dataState"], "fresh");
    assert_eq!(value["summary"]["pending"], 1);
    assert_eq!(value["summary"]["predictionValidated"], false);
    assert_eq!(value["recent"]["items"][0]["status"], "pending");
    assert_eq!(value["recent"]["limit"], 100);
    store
        .with_connection(|conn| {
            conn.execute_batch("DROP TABLE tof_alert_receipt_outcomes;")?;
            Ok(())
        })
        .unwrap();
    let (_, unavailable) = monitor_usefulness_get(state, "/api/toxicity/tof-outcomes").await;
    assert_eq!(unavailable["dataState"], "storage_unavailable");
    let exists = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name='tof_alert_receipt_outcomes'",
                [],
                |row| row.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(exists, 0);
}

#[tokio::test]
async fn behavior_get_without_background_observation_does_not_compute_a_snapshot() {
    let state=usefulness_persistent_state("behavior-cache-read-only",true);
    let (_,value)=monitor_usefulness_get(state,"/api/contract-whale/behavior-process?symbol=BTC").await;
    assert_eq!(value["dataState"],"unavailable");
    assert_eq!(value["errorCode"],"snapshot_not_observed");
    assert!(value["asOfMs"].is_null());
}

#[tokio::test]
async fn preboot_display_corruption_or_overflow_cannot_stop_postboot_research() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{behavior_evaluation as ledger,types::ContractWhaleSignal};
    use btc_toxic_flow_monitor_rs::storage::contract_whale_repo::ContractWhaleRepo;
    for overflow in [false,true] {
        let state=usefulness_persistent_state("behavior-historical-isolation",true);
        let store=state.contract_whale_store().unwrap();
        let now=now_ms();
        let value=serde_json::json!({"id":"postboot-valid","symbol":"BTC","ts":now,"windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"high","score":90,
            "totalVolumeBtc":500.0,"netVolumeBtc":200.0,"totalNotionalUsd":40_000_000.0,
            "dominance":0.7,"priceMovePct":0.1,"mainExchange":"binance","exchanges":[],"dataQuality":95,
            "discordEligible":false,"discordSent":false,"discordReason":"test","finalResult":"test",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,"flowDirection":"buy_dominant"});
        let row:ContractWhaleSignal=serde_json::from_value(value.clone()).unwrap();
        store.upsert_contract_whale_signal(&row).unwrap();
        store.with_write_connection(|conn|{
            ledger::initialize(conn)?;
            if overflow {
                conn.execute("WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<2049)
                    INSERT INTO contract_execution_shadow_sources(source_event_id,ts,payload_json)
                    SELECT 'preboot-'||i,?1,json_set(?2,'$.id','preboot-'||i,'$.ts',?1) FROM n",
                    rusqlite::params![now-60_000,serde_json::to_string(&value)?])?;
            } else {
                conn.execute("INSERT INTO contract_execution_shadow_sources(source_event_id,ts,payload_json) VALUES('preboot-bad',?1,'{')",[now-60_000])?;
            }
            Ok(())
        }).unwrap();
        let result=state.refresh_behavior_observation().await;
        assert!(result.is_ok(),"historical display failure stopped live research, overflow={overflow}: {result:?}");
        let count=store.with_connection(|conn|Ok(conn.query_row(
            "SELECT COUNT(*) FROM contract_behavior_candidate_audit WHERE source_event_id='postboot-valid'",[],|r|r.get::<_,i64>(0))?)).unwrap();
        assert!(count>0,"postboot decision missing, overflow={overflow}");
    }
}

#[tokio::test]
async fn legacy_cache_must_keep_the_original_shared_evidence_cutoff() {
    let state=usefulness_persistent_state("behavior-cache-cutoff",true);
    state.refresh_behavior_observation().await.unwrap();
    let deadline=tokio::time::Instant::now()+std::time::Duration::from_secs(3);
    while (state.behavior_read_model_snapshot(now_ms()).is_none() || state.trader_context_snapshot(now_ms()).evidence_cutoff_ms.is_none()) && tokio::time::Instant::now()<deadline {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let cutoff=state.trader_context_snapshot(now_ms()).evidence_cutoff_ms.unwrap();
    let cached=state.behavior_read_model_snapshot(now_ms()).unwrap();
    assert_eq!(cached["asOfMs"].as_i64(),Some(cutoff),"calculation must not extend source evidence time");
    assert_eq!(cached["expiresAtMs"].as_i64(),Some(cutoff+15_000));
}

#[tokio::test]
async fn current_behavior_get_uses_recent_raw_symbol_owned_events_and_does_not_enqueue() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::types::ContractWhaleSignal,
        storage::contract_whale_repo::ContractWhaleRepo,
    };
    let state = usefulness_persistent_state("behavior-get", true);
    let store = state.contract_whale_store().expect("test store");
    let now = now_ms();
    for (id, symbol, ts) in [
        ("current-btc", "BTC", now - 5_000),
        ("old-btc", "BTC", now - 20_000_000),
        ("current-eth", "ETH", now - 5_000),
    ] {
        let row: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id":id,"symbol":symbol,"ts":ts,"windowSec":60,"signalType":"aggressive_buy","direction":"buy",
            "severity":"high","score":90,"totalVolumeBtc":500.0,"netVolumeBtc":200.0,"totalNotionalUsd":40_000_000.0,
            "dominance":0.7,"priceMovePct":0.1,"mainExchange":"binance","exchanges":[],"dataQuality":95,
            "discordEligible":false,"discordSent":false,"discordReason":"test","finalResult":"test",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,"flowDirection":"buy_dominant"
        })).unwrap();
        store.upsert_contract_whale_signal(&row).unwrap();
    }
    state.refresh_behavior_observation().await.unwrap();
    let deadline=tokio::time::Instant::now()+std::time::Duration::from_secs(3);
    while state.behavior_read_model_snapshot(now_ms()).is_none() && tokio::time::Instant::now()<deadline {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let before = store.contract_whale_discord_outbox_stats(now).unwrap();
    let request_at=now_ms();
    let (_, value) =
        monitor_usefulness_get(state, "/api/contract-whale/behavior-process?symbol=BTC").await;
    assert_eq!(value["dataState"], "fresh");
    assert!(value["serverTime"].as_i64().unwrap()>=request_at,"request clock must not become the cached evidence clock");
    assert_eq!(value["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        value["items"][0]["sourceEventIds"],
        serde_json::json!(["current-btc"])
    );
    assert_eq!(value["items"][0]["state"], "observed");
    let after = store.contract_whale_discord_outbox_stats(now).unwrap();
    assert_eq!(before, after);
}

#[tokio::test]
async fn markout_ignores_trades_far_in_the_future_without_blocking_valid_trades() {
    let mut config = test_config();
    config.markout_horizons_ms = vec![1_000, 5_000, 15_000];
    let state = AppState::new(config);
    state.start().await;
    let base_ts = now_ms();
    state.ingest_trade_event_for_tests(trade(Venue::Binance, "BTC-PERP", base_ts, 100.0, "valid-before"));
    state.ingest_trade_event_for_tests(trade(Venue::Binance, "BTC-PERP", base_ts + 600_000, 100.0, "far-future"));
    state.ingest_trade_event_for_tests(trade(Venue::Binance, "BTC-PERP", base_ts, 100.0, "valid-after"));
    let engine = state.shared_markout_engine_for_tests();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let quality = state.markout_state().quality;
            if quality.pending_samples + quality.resolved_samples + quality.expired_samples >= 6 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }).await.expect("valid trades were not processed before the deadline");
    assert_eq!(engine.read().sample_count(), 6, "far-future trade must not enter markout retention");
    state.stop().await;
}
