use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
    time::Duration,
};

use btc_toxic_flow_monitor_rs::{
    api::{
        contract_flow_ws_routes::{
            contract_flow_window, parse_contract_flow_symbol, ContractFlowBatcher,
        },
        server::router,
    },
    app::AppState,
    config::{
        venues::{VenueConfig, VenueConfigs},
        AppConfig,
    },
    normalizers::trade::now_ms,
    types::{
        flow::{DataQuality, FlowState, FlowWindow, VenueFlowBreakdown},
        market::{AggressorSide, NormalizedTrade, Venue},
        toxic::ToxicSeverity,
    },
};
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{self, client::IntoClientRequest, Message},
};

const NOW: i64 = 1_780_000_000_000;

fn sources() -> BTreeSet<String> {
    ["binance".into(), "okx".into()].into_iter().collect()
}

fn trade(
    symbol: &str,
    venue: Venue,
    side: AggressorSide,
    quantity: f64,
    id: &str,
) -> NormalizedTrade {
    NormalizedTrade {
        symbol: format!("{symbol}-PERP"),
        venue,
        ts: NOW,
        price: 2500.0,
        size_btc: quantity,
        size_usd: quantity * 2500.0,
        aggressor_side: side,
        trade_id: Some(id.to_string()),
    }
}

#[test]
fn symbol_selection_is_exact_allowlist() {
    for (value, expected) in [
        ("BTC", Some("BTC")),
        ("eth", Some("ETH")),
        (" ETH ", Some("ETH")),
        ("BTC-PERP", None),
        ("BTCUSDT", None),
        ("BTCEVIL", None),
        ("SOL", None),
        ("", None),
    ] {
        assert_eq!(parse_contract_flow_symbol(value), expected);
    }
}

#[test]
fn batches_real_trades_by_side_and_exchange_and_resets_after_delivery() {
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    assert!(batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 1.25, "1"),
        NOW
    ));
    assert!(batcher.accept_trade(
        &trade("BTC", Venue::Okx, AggressorSide::Sell, 0.5, "1"),
        NOW
    ));
    assert!(batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 0.75, "2"),
        NOW
    ));
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.batch.buy_volume, 2.0);
    assert_eq!(snapshot.batch.sell_volume, 0.5);
    assert_eq!(snapshot.batch.buy_count, 2);
    assert_eq!(snapshot.batch.sell_count, 1);
    assert_eq!(snapshot.batch.venues, vec!["binance", "okx"]);
    assert_eq!(snapshot.status, "fresh");
    assert_eq!(snapshot.source_time_ms, Some(NOW));
    assert!(snapshot.read_only);
    assert!(batcher.snapshot_if_due(NOW + 100, None).is_none());
    let heartbeat = batcher.snapshot_if_due(NOW + 1000, None).unwrap();
    assert_eq!(heartbeat.batch.buy_volume, 0.0);
    assert_eq!(heartbeat.batch.sell_volume, 0.0);
    assert_eq!(heartbeat.source_time_ms, Some(NOW));
    assert_eq!(heartbeat.sequence, 2);
}

#[test]
fn eth_quantity_remains_native_eth_and_btc_isolated() {
    let mut batcher = ContractFlowBatcher::new("ETH", sources());
    assert!(!batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 500.0, "btc"),
        NOW
    ));
    assert!(batcher.accept_trade(
        &trade("ETH", Venue::Binance, AggressorSide::Buy, 25.0, "eth"),
        NOW
    ));
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.symbol, "ETH");
    assert_eq!(snapshot.batch.buy_volume, 25.0);
    assert_eq!(snapshot.batch.sell_volume, 0.0);
}

#[test]
fn rejects_unsupported_venue_missing_id_bad_values_stale_and_future() {
    let baseline = trade("BTC", Venue::Binance, AggressorSide::Buy, 1.0, "id");
    let mut malformed = Vec::new();
    let mut row = baseline.clone();
    row.venue = Venue::Bybit;
    malformed.push(row);
    let mut row = baseline.clone();
    row.symbol = "BTC-SPOT".into();
    malformed.push(row);
    let mut row = baseline.clone();
    row.symbol = "BTCEVIL-PERP".into();
    malformed.push(row);
    let mut row = baseline.clone();
    row.trade_id = None;
    malformed.push(row);
    let mut row = baseline.clone();
    row.trade_id = Some(" ".into());
    malformed.push(row);
    let mut row = baseline.clone();
    row.trade_id = Some("x".repeat(129));
    malformed.push(row);
    for value in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
        let mut row = baseline.clone();
        row.size_btc = value;
        malformed.push(row);
        let mut row = baseline.clone();
        row.size_usd = value;
        malformed.push(row);
        let mut row = baseline.clone();
        row.price = value;
        malformed.push(row);
    }
    for ts in [0, NOW - 5001, NOW + 1] {
        let mut row = baseline.clone();
        row.ts = ts;
        malformed.push(row);
    }
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    for row in malformed {
        assert!(!batcher.accept_trade(&row, NOW));
    }
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.status, "waiting");
    assert_eq!(snapshot.source_time_ms, None);
    assert_eq!(snapshot.batch.buy_count, 0);
    assert_eq!(snapshot.batch.buy_volume, 0.0);
}

#[test]
fn duplicate_and_rest_resend_do_not_restart_impulse() {
    let row = trade("BTC", Venue::Binance, AggressorSide::Buy, 1.0, "123");
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    assert!(batcher.accept_trade(&row, NOW));
    assert!(!batcher.accept_trade(&row, NOW));
    let first = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(first.batch.buy_count, 1);
    assert!(!batcher.accept_trade(&row, NOW + 5000));
    let heartbeat = batcher.snapshot_if_due(NOW + 5000, None).unwrap();
    assert_eq!(heartbeat.batch.buy_count, 0);
    assert_eq!(heartbeat.batch.buy_volume, 0.0);
    assert_eq!(heartbeat.source_time_ms, first.source_time_ms);
    assert!(!batcher.accept_trade(&row, NOW + 6001));
}

#[test]
fn reconnect_baseline_has_no_pulse_and_accepts_new_ids_with_equal_timestamps() {
    let old = trade("BTC", Venue::Binance, AggressorSide::Buy, 10.0, "old");
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    batcher.seed_recent_trades(&[old.clone(), old.clone()], NOW);
    let baseline = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(baseline.status, "waiting");
    assert_eq!(baseline.source_time_ms, None);
    assert_eq!(baseline.batch.buy_count, 0);
    assert_eq!(baseline.batch.buy_volume, 0.0);
    assert!(!batcher.accept_trade(&old, NOW));
    let new = trade(
        "BTC",
        Venue::Binance,
        AggressorSide::Buy,
        2.0,
        "new-same-time",
    );
    assert!(batcher.accept_trade(&new, NOW));
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.batch.buy_volume, 2.0);
    assert_eq!(snapshot.batch.buy_count, 1);
    assert_eq!(snapshot.source_time_ms, Some(NOW));
}

#[test]
fn reconnect_baseline_remains_bounded_and_overflow_fails_closed_without_volume() {
    let rows = (0..32_769)
        .map(|index| {
            trade(
                "BTC",
                Venue::Binance,
                AggressorSide::Buy,
                1.0,
                &index.to_string(),
            )
        })
        .collect::<Vec<_>>();
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    batcher.seed_recent_trades(&rows, NOW);
    let baseline = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(baseline.status, "degraded");
    assert_eq!(baseline.source_time_ms, None);
    assert_eq!(baseline.batch.buy_volume, 0.0);
    assert_eq!(baseline.batch.buy_count, 0);
    assert!(!batcher.accept_trade(&rows[0], NOW));
    assert!(!batcher.accept_trade(&rows[32_768], NOW));
    let mut new = trade(
        "BTC",
        Venue::Binance,
        AggressorSide::Buy,
        1.0,
        "after-expiry",
    );
    new.ts = NOW + 6001;
    assert!(batcher.accept_trade(&new, NOW + 6001));
}

#[test]
fn source_watermark_does_not_move_backwards_for_out_of_order_real_trades() {
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    assert!(batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 1.0, "new"),
        NOW
    ));
    let mut older = trade("BTC", Venue::Okx, AggressorSide::Sell, 2.0, "older");
    older.ts -= 20;
    assert!(batcher.accept_trade(&older, NOW));
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.source_time_ms, Some(NOW));
    assert_eq!(snapshot.batch.sell_volume, 2.0);
}

#[test]
fn quiet_stream_has_zero_batches_and_delayed_quality_without_fake_time() {
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    let initial = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(initial.status, "waiting");
    assert_eq!(initial.source_time_ms, None);
    assert!(batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 1.0, "id"),
        NOW
    ));
    batcher.snapshot_if_due(NOW, None).unwrap();
    let delayed = batcher.snapshot_if_due(NOW + 5001, None).unwrap();
    assert_eq!(delayed.status, "delayed");
    assert_eq!(delayed.source_time_ms, Some(NOW));
    assert_eq!(delayed.batch.buy_volume, 0.0);
    assert!(delayed.batch.venues.is_empty());
}

#[test]
fn subscriber_lag_discards_partial_batch_and_reports_loss() {
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 1.0, "id"),
        NOW,
    );
    batcher.record_lag(42, NOW);
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.status, "degraded");
    assert_eq!(snapshot.lagged_events, 42);
    assert_eq!(snapshot.batch.buy_count, 0);
    assert!(snapshot.batch.venues.is_empty());
}

#[test]
fn dedupe_capacity_fails_closed_instead_of_replaying_recent_ids() {
    let mut batcher = ContractFlowBatcher::new("BTC", sources());
    for index in 0..32_768 {
        assert!(batcher.accept_trade(
            &trade(
                "BTC",
                Venue::Binance,
                AggressorSide::Buy,
                0.01,
                &index.to_string()
            ),
            NOW
        ));
    }
    assert!(!batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 0.01, "overflow"),
        NOW
    ));
    assert!(!batcher.accept_trade(
        &trade("BTC", Venue::Binance, AggressorSide::Buy, 0.01, "0"),
        NOW
    ));
    let snapshot = batcher.snapshot_if_due(NOW, None).unwrap();
    assert_eq!(snapshot.status, "degraded");
    assert_eq!(snapshot.batch.buy_count, 32_768);
    let mut fresh = trade("BTC", Venue::Binance, AggressorSide::Buy, 1.0, "fresh");
    fresh.ts = NOW + 6001;
    assert!(batcher.accept_trade(&fresh, NOW + 6001));
}

fn flow(symbol: &str) -> FlowState {
    let row = VenueFlowBreakdown {
        aggressive_buy_btc: 25.0,
        aggressive_sell_btc: 10.0,
        aggressive_buy_usd: 62_500.0,
        aggressive_sell_usd: 25_000.0,
        net_aggressive_btc: 15.0,
        abs_aggressive_btc: 35.0,
        trade_count: 3,
        buy_trade_count: 2,
        sell_trade_count: 1,
        last_trade_ts: Some(NOW),
    };
    FlowState {
        symbol: format!("{symbol}-PERP"),
        updated_at: NOW,
        windows: BTreeMap::from([(
            "60000".into(),
            FlowWindow {
                symbol: format!("{symbol}-PERP"),
                window_ms: 60000,
                now_ts: NOW,
                aggressive_buy_btc: 1025.0,
                aggressive_sell_btc: 10.0,
                aggressive_buy_usd: 0.0,
                aggressive_sell_usd: 0.0,
                net_aggressive_btc: 0.0,
                abs_aggressive_btc: 0.0,
                trade_count: 3,
                buy_trade_count: 2,
                sell_trade_count: 1,
                avg_trade_size_btc: 0.0,
                max_trade_size_btc: 0.0,
                venue_breakdown: BTreeMap::from([
                    ("binance".into(), row.clone()),
                    (
                        "bybit".into(),
                        VenueFlowBreakdown {
                            aggressive_buy_btc: 1000.0,
                            ..row
                        },
                    ),
                ]),
                mid_start: None,
                mid_end: None,
                price_move_bps: None,
                spread_bps_median: None,
                imbalance_10bps_median: None,
                data_quality: DataQuality {
                    has_trades: true,
                    has_books: false,
                    active_venues: vec!["binance".into()],
                    stale_venues: vec![],
                },
            },
        )]),
    }
}

#[test]
fn canonical_window_uses_same_source_filter_and_eth_units() {
    let snapshot = contract_flow_window(&flow("ETH"), "ETH", &sources(), NOW).unwrap();
    assert_eq!(snapshot.symbol, "ETH");
    assert_eq!(snapshot.quantity_unit, "ETH");
    assert_eq!(snapshot.buy_volume, 25.0);
    assert_eq!(snapshot.sell_volume, 10.0);
    assert_eq!(snapshot.updated_at_ms, NOW);
    assert!(contract_flow_window(&flow("BTC"), "ETH", &sources(), NOW).is_none());
    assert!(contract_flow_window(&flow("BTC"), "BTC", &sources(), NOW - 1).is_none());
    assert!(contract_flow_window(&flow("BTC"), "BTC", &sources(), NOW + 5001).is_none());
}

#[test]
fn canonical_window_does_not_turn_missing_or_malformed_observation_into_zero() {
    let mut state = flow("BTC");
    state
        .windows
        .get_mut("60000")
        .unwrap()
        .venue_breakdown
        .clear();
    assert!(contract_flow_window(&state, "BTC", &sources(), NOW).is_none());
    let mut state = flow("BTC");
    state
        .windows
        .get_mut("60000")
        .unwrap()
        .venue_breakdown
        .get_mut("binance")
        .unwrap()
        .aggressive_buy_btc = f64::NAN;
    assert!(contract_flow_window(&state, "BTC", &sources(), NOW).is_none());
    let mut state = flow("BTC");
    state
        .windows
        .get_mut("60000")
        .unwrap()
        .venue_breakdown
        .get_mut("binance")
        .unwrap()
        .last_trade_ts = Some(NOW + 1);
    assert!(contract_flow_window(&state, "BTC", &sources(), NOW).is_none());
}

#[tokio::test]
async fn websocket_observes_existing_bus_and_never_starts_runtime_or_alerts() {
    let _guard = websocket_test_guard().lock().await;
    let state = AppState::new(test_config());
    let initial_logs = serde_json::to_value(state.recent_scan_logs(100)).unwrap();
    assert!(!state.runtime_started());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let (mut socket, _) = connect_async(format!("ws://{addr}/ws/contract-flow?symbol=BTC"))
        .await
        .unwrap();
    let initial = read_snapshot(&mut socket).await;
    assert_eq!(initial["type"], "contract_flow");
    assert_eq!(initial["status"], "waiting");
    assert_eq!(initial["readOnly"], true);
    assert!(initial["sourceTimeMs"].is_null());
    assert!(initial["window60s"].is_null());
    let mut row = trade("BTC", Venue::Binance, AggressorSide::Buy, 1.25, "wire-1");
    row.ts = now_ms();
    state.ingest_trade_event_for_tests(row.clone());
    state.ingest_trade_event_for_tests(row);
    let snapshot = read_snapshot(&mut socket).await;
    assert_eq!(snapshot["batch"]["buyCount"], 1);
    assert_eq!(snapshot["batch"]["buyVolume"], 1.25);
    assert!(!state.runtime_started());
    assert_eq!(
        serde_json::to_value(state.recent_scan_logs(100)).unwrap(),
        initial_logs
    );
    socket.send(Message::Close(None)).await.unwrap();
    server.abort();
}

async fn read_snapshot(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> serde_json::Value {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let message = socket
                .next()
                .await
                .expect("stream closed before snapshot")
                .expect("socket read");
            if let Message::Text(payload) = message {
                break serde_json::from_str(&payload).unwrap();
            }
        }
    })
    .await
    .expect("snapshot deadline")
}

#[tokio::test]
async fn websocket_rejects_symbols_and_inherits_nonloopback_operator_guard() {
    let _guard = websocket_test_guard().lock().await;
    for (symbol, non_loopback, expected) in [
        ("BTC-PERP", false, 400),
        ("SOL", false, 400),
        ("BTC", true, 403),
    ] {
        let mut config = test_config();
        if non_loopback {
            config.api_host = "0.0.0.0".parse().unwrap();
        }
        let state = AppState::new(config);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = router(state);
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let error = connect_async(format!("ws://{addr}/ws/contract-flow?symbol={symbol}"))
            .await
            .unwrap_err();
        match error {
            tungstenite::Error::Http(response) => {
                if non_loopback {
                    assert!([401, expected].contains(&response.status().as_u16()));
                } else {
                    assert_eq!(response.status().as_u16(), expected);
                }
            }
            other => panic!("expected HTTP rejection: {other}"),
        }
        server.abort();
    }
}

#[tokio::test]
async fn websocket_rejects_unrelated_page_origin_before_subscription() {
    let _guard = websocket_test_guard().lock().await;
    let state = AppState::new(test_config());
    let initial_logs = serde_json::to_value(state.recent_scan_logs(100)).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let mut request = format!("ws://{addr}/ws/contract-flow?symbol=BTC")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("origin", "https://unrelated.invalid".parse().unwrap());
    let error = connect_async(request).await.unwrap_err();
    match error {
        tungstenite::Error::Http(response) => assert_eq!(response.status().as_u16(), 403),
        other => panic!("expected origin rejection: {other}"),
    }
    assert!(!state.runtime_started());
    assert_eq!(
        serde_json::to_value(state.recent_scan_logs(100)).unwrap(),
        initial_logs
    );
    server.abort();
}

fn websocket_test_guard() -> &'static tokio::sync::Mutex<()> {
    static GUARD: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    GUARD.get_or_init(|| tokio::sync::Mutex::new(()))
}

#[tokio::test]
async fn websocket_capacity_is_bounded_and_disconnect_releases_slot() {
    let _guard = websocket_test_guard().lock().await;
    let state = AppState::new(test_config());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state);
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let url = format!("ws://{addr}/ws/contract-flow?symbol=BTC");
    let mut clients = Vec::new();
    for _ in 0..16 {
        let (mut socket, _) = connect_async(&url).await.unwrap();
        read_snapshot(&mut socket).await;
        clients.push(socket);
    }
    let error = connect_async(&url).await.unwrap_err();
    match error {
        tungstenite::Error::Http(response) => assert_eq!(response.status().as_u16(), 429),
        other => panic!("expected capacity rejection: {other}"),
    }
    clients.pop().unwrap().close(None).await.unwrap();
    let mut replacement = tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            match connect_async(&url).await {
                Ok((socket, _)) => break socket,
                Err(tungstenite::Error::Http(response)) if response.status().as_u16() == 429 => {
                    tokio::time::sleep(Duration::from_millis(10)).await
                }
                Err(error) => panic!("replacement connection failed: {error}"),
            }
        }
    })
    .await
    .expect("disconnect did not release stream capacity");
    assert_eq!(read_snapshot(&mut replacement).await["readOnly"], true);
    replacement.close(None).await.unwrap();
    for mut socket in clients {
        let _ = socket.close(None).await;
    }
    server.abort();
}

#[tokio::test]
async fn websocket_eth_window_computed_on_read_uses_native_units_and_valid_clock() {
    let _guard = websocket_test_guard().lock().await;
    let state = AppState::new(test_config());
    let mut row = trade(
        "ETH",
        Venue::Binance,
        AggressorSide::Buy,
        25.0,
        "eth-window",
    );
    row.ts = now_ms();
    state.flow_service_for_tests().add_trade_for_tests(row);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let (mut socket, _) = connect_async(format!("ws://{addr}/ws/contract-flow?symbol=ETH"))
        .await
        .unwrap();
    let snapshot = read_snapshot(&mut socket).await;
    assert_eq!(snapshot["symbol"], "ETH");
    assert_eq!(snapshot["window60s"]["quantityUnit"], "ETH");
    assert_eq!(snapshot["window60s"]["buyVolume"], 25.0);
    assert!(
        snapshot["window60s"]["updatedAtMs"].as_i64().unwrap()
            <= snapshot["generatedAtMs"].as_i64().unwrap()
    );
    assert!(snapshot["sourceTimeMs"].is_null());
    assert_eq!(snapshot["batch"]["buyCount"], 0);
    assert!(!state.runtime_started());
    socket.close(None).await.unwrap();
    server.abort();
}

#[tokio::test]
async fn websocket_reconnect_ignores_buffered_trade_resends_but_keeps_equal_time_new_ids() {
    let _guard = websocket_test_guard().lock().await;
    let state = AppState::new(test_config());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = router(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let url = format!("ws://{addr}/ws/contract-flow?symbol=BTC");
    let (mut first, _) = connect_async(&url).await.unwrap();
    read_snapshot(&mut first).await;
    let mut old = trade(
        "BTC",
        Venue::Binance,
        AggressorSide::Buy,
        10.0,
        "before-reconnect",
    );
    old.ts = now_ms();
    state.ingest_trade_event_for_tests(old.clone());
    assert_eq!(read_snapshot(&mut first).await["batch"]["buyVolume"], 10.0);
    // Populate the same buffer normally filled by the running FlowWindowService,
    // while preserving this test's no-runtime-start/no-alert boundary.
    state
        .flow_service_for_tests()
        .add_trade_for_tests(old.clone());
    first.close(None).await.unwrap();
    let (mut second, _) = connect_async(&url).await.unwrap();
    let baseline = read_snapshot(&mut second).await;
    assert_eq!(baseline["batch"]["buyCount"], 0);
    assert!(baseline["sourceTimeMs"].is_null());
    state.ingest_trade_event_for_tests(old.clone());
    let after_resend = read_snapshot(&mut second).await;
    assert_eq!(after_resend["status"], "waiting");
    assert_eq!(after_resend["batch"]["buyVolume"], 0.0);
    assert_eq!(after_resend["batch"]["buyCount"], 0);
    assert!(after_resend["sourceTimeMs"].is_null());
    let mut new = old;
    new.trade_id = Some("new-equal-timestamp".into());
    new.size_btc = 2.75;
    new.size_usd = new.price * new.size_btc;
    state.ingest_trade_event_for_tests(new);
    let real = read_snapshot(&mut second).await;
    assert_eq!(real["batch"]["buyVolume"], 2.75);
    assert_eq!(real["batch"]["buyCount"], 1);
    assert!(!state.runtime_started());
    second.close(None).await.unwrap();
    server.abort();
}

fn test_config() -> AppConfig {
    AppConfig {
        app_env: "test".into(),
        read_only: true,
        api_host: "127.0.0.1".parse().unwrap(),
        api_port: 0,
        symbol: "BTC-PERP".into(),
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
        sqlite_path: ".runtime/test.sqlite".into(),
        snapshot_persist_interval_ms: 1000,
        raw_snapshot_enabled: false,
        raw_snapshot_sample_rate_ms: 1000,
        replay_enabled: false,
        replay_report_dir: ".runtime/reports".into(),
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
