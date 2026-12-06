#[path = "support/trader_context.rs"]
mod context_support;
mod support;
use btc_toxic_flow_monitor_rs::{api::server::router, app::AppState};
use serde_json::Value;

async fn get(path: &str) -> (reqwest::StatusCode, Value) {
    let app = router(AppState::new(context_support::config()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let response = support::test_http_get(format!("http://{address}{path}"))
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.bytes().await.unwrap();
    server.abort();
    let value = serde_json::from_slice(&bytes)
        .expect("context errors must also have a bounded JSON contract");
    (status, value)
}

#[tokio::test]
async fn missing_case_is_explicit_and_does_not_fall_back_to_another_case() {
    let (status, value) =
        get("/api/contract-whale/trader-context/cases/execution:missing?symbol=BTC").await;
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
    assert_eq!(value["errorCode"], "case_not_observed");
    assert_eq!(value["executionEnabled"], false);
    assert!(value["case"].is_null());
}

#[tokio::test]
async fn detail_rejects_unsupported_symbol_and_malformed_case_identity() {
    let (status, value) =
        get("/api/contract-whale/trader-context/cases/execution:missing?symbol=ETH").await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(value["errorCode"], "unsupported_symbol");
    let (status, value) =
        get("/api/contract-whale/trader-context/cases/not%20a%20case?symbol=BTC").await;
    assert_eq!(status, reqwest::StatusCode::BAD_REQUEST);
    assert_eq!(value["errorCode"], "invalid_case_id");
}

#[tokio::test]
async fn btc_aliases_share_version_and_never_expose_private_source_payloads() {
    for symbol in ["BTC", "BTCUSDT", "BTC-PERP"] {
        let (status, value) = get(&format!(
            "/api/contract-whale/trader-context?symbol={symbol}"
        ))
        .await;
        assert_eq!(status, reqwest::StatusCode::OK);
        assert_eq!(value["version"], "trader_context_v1");
        assert_eq!(value["symbol"], "BTC");
        assert!(value.get("rawPayload").is_none());
        assert!(value.get("webhookUrl").is_none());
        assert!(value["publishedAtMs"].is_null());
    }
}
