use crate::app::AppState;
use axum::{extract::{Query, State}, http::StatusCode, response::{IntoResponse, Response}, Json};
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WallQuery { pub limit: Option<usize>, pub symbol: Option<String> }

pub async fn btc_orderbook_wall_route(State(state): State<AppState>, Query(query): Query<WallQuery>) -> Response {
    let limit = query.limit.unwrap_or(30);
    if !(1..=100).contains(&limit) || query.symbol.as_deref().is_some_and(|s| s != "BTCUSDT") {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({"error":"仅支持 BTCUSDT，limit 为 1 至 100","readOnly":true}))).into_response();
    }
    match state.btc_orderbook_wall_service().read(limit).await {
        Ok(response) => Json(response).into_response(),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({"error":"盘口大单记录暂不可用","readOnly":true,"executionEnabled":false}))).into_response(),
    }
}
