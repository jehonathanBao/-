use crate::{aggregated_funding::FundingWindow, app::AppState};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingQuery {
    pub symbol: Option<String>,
    pub interval: Option<String>,
    pub limit: Option<u32>,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
}

pub async fn aggregated_funding_route(
    State(state): State<AppState>,
    Query(query): Query<FundingQuery>,
) -> Response {
    let window = match FundingWindow::new(
        query.symbol.as_deref().unwrap_or("BTCUSDT"),
        query.interval.as_deref().unwrap_or("1h"),
        query.limit.unwrap_or(150),
        query.start_time,
        query.end_time,
        chrono::Utc::now().timestamp_millis(),
    ) {
        Ok(window) => window,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error":error.to_string()})),
            )
                .into_response()
        }
    };
    match state.aggregated_funding_service().read(window).await {
        Ok(value) => Json(value).into_response(),
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"error":"资金费率数据暂不可用","readOnly":true})),
        )
            .into_response(),
    }
}
