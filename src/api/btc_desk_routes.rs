//! Cache-only read endpoint. Reading the desk cannot start a subscriber/feed,
//! access storage, qualify an alert or enqueue a notification.
use crate::app::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BtcDeskQuery {
    symbol: Option<String>,
}

pub async fn btc_desk_route(
    State(state): State<AppState>,
    Query(query): Query<BtcDeskQuery>,
) -> Response {
    if query
        .symbol
        .as_deref()
        .is_some_and(|symbol| !matches!(symbol, "BTC" | "BTCUSDT" | "BTC-PERP"))
    {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"仅支持 BTCUSDT", "readOnly":true, "analysisOnly":true, "executionEnabled":false}))).into_response();
    }
    let snapshot = state.btc_desk_snapshot(crate::normalizers::trade::now_ms());
    let mut body = serde_json::to_value(snapshot).expect("finite bounded desk snapshot");
    body["toxicGate"] =
        serde_json::to_value(super::discord_notification_routes::short_toxic_alert_gate_metadata())
            .expect("finite configured alert gate");
    Json(body).into_response()
}

#[cfg(test)]
mod tests {
    use crate::storage::contract_whale_repo::ContractWhaleRepo;
    use crate::{api::server::router, app::AppState, config::AppConfig};

    #[tokio::test]
    async fn btc_desk_http_get_opens_no_sql_connections_and_enqueues_nothing() {
        let mut config = AppConfig::from_env_with_config_file("config/default").unwrap();
        let path =
            std::env::temp_dir().join(format!("btc-desk-http-{}.sqlite", uuid::Uuid::new_v4()));
        config.sqlite_enabled = true;
        config.sqlite_path = path.to_string_lossy().into();
        config.contract_whale_monitor.enabled = false;
        config.spot_whale_monitor.enabled = false;
        config.telegram_enabled = false;
        config.venues.binance.enabled = true;
        let state = AppState::new(config);
        let store = state.contract_whale_store().unwrap();
        let now = crate::normalizers::trade::now_ms();
        let outbox_before = store.contract_whale_discord_outbox_stats(now).unwrap();
        let reads = store.read_connection_open_count();
        let opens = store.connection_open_count();
        let starts = state.runtime_control_summary().start_attempt_count;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = router(state.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client
            .get(format!("http://{address}/api/contract-whale/btc-desk"))
            .send()
            .await
            .unwrap();
        assert!(response.status().is_success());
        let v: serde_json::Value = response.json().await.unwrap();
        assert_eq!(
            v["enabled"], false,
            "a configured feed must remain stopped after GET"
        );
        assert_eq!(store.read_connection_open_count(), reads);
        assert_eq!(store.connection_open_count(), opens);
        assert_eq!(state.runtime_control_summary().start_attempt_count, starts);
        assert_eq!(
            store.contract_whale_discord_outbox_stats(now).unwrap(),
            outbox_before
        );
        assert!(!state.runtime_started());
        server.abort();
        let _ = server.await;
    }
}
