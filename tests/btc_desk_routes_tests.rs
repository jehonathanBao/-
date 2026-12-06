//! Local HTTP contract tests. No collector or notification runtime is started.
use btc_toxic_flow_monitor_rs::{api::server::router, app::AppState, config::AppConfig};

#[tokio::test]
async fn btc_desk_get_is_cache_only_and_rejects_unsupported_queries() {
    let mut config = AppConfig::from_env().expect("test config");
    config.sqlite_enabled = false;
    config.contract_whale_monitor.enabled = false;
    config.spot_whale_monitor.enabled = false;
    config.telegram_enabled = false;
    config.venues.binance.enabled = false;
    config.venues.bybit.enabled = false;
    config.venues.okx.enabled = false;
    let state = AppState::new(config);
    let before = state.runtime_control_summary();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = router(state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for suffix in ["", "?symbol=BTC", "?symbol=BTCUSDT", "?symbol=BTC-PERP"] {
        let response = client
            .get(format!(
                "http://{address}/api/contract-whale/btc-desk{suffix}"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body: serde_json::Value = response.json().await.unwrap();
        assert_eq!(body["version"], "btc_desk_v1");
        assert_eq!(body["symbol"], "BTCUSDT");
        assert_eq!(body["quantityBasis"], "aggregate_total_q_including_rpi");
        assert_eq!(body["enabled"], false);
        assert_eq!(body["readOnly"], true);
        assert_eq!(body["analysisOnly"], true);
        assert_eq!(body["executionEnabled"], false);
        assert_eq!(body["windows"][0]["status"], "unavailable");
        assert!(body["quote"]["mid"].is_null());
        assert!(body["tape"].as_array().unwrap().is_empty());
        assert!(body["toxicGate"]["minScore"].is_number());
    }
    for suffix in ["?symbol=ETH", "?symbol=BTCUSD", "?limit=1", "?enabled=true"] {
        let response = client
            .get(format!(
                "http://{address}/api/contract-whale/btc-desk{suffix}"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
    }
    let key = "SHORT_TOXIC_ALERT_MIN_SCORE";
    let previous = std::env::var(key).ok();
    for expected in [87, 91] {
        std::env::set_var(key, expected.to_string());
        let response = client
            .get(format!("http://{address}/api/contract-whale/btc-desk"))
            .send()
            .await
            .unwrap();
        let body: serde_json::Value = response.json().await.unwrap();
        assert_eq!(body["toxicGate"]["minScore"], expected);
    }
    if let Some(previous) = previous {
        std::env::set_var(key, previous);
    } else {
        std::env::remove_var(key);
    }
    assert!(!state.runtime_started());
    assert!(state.contract_whale_store().is_none());
    assert_eq!(
        state.runtime_control_summary().start_attempt_count,
        before.start_attempt_count
    );
    server.abort();
    let _ = server.await;
}
