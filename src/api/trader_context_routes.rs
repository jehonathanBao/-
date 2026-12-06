//! Cache-only GET. No database, replay, notification or account actions.
use crate::app::AppState;
#[path="trader_context_response.rs"]
mod response;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Response,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Default, Deserialize)]
pub struct TraderContextQuery {
    pub symbol: Option<String>,
}

fn valid_symbol(query: &TraderContextQuery) -> bool {
    matches!(
        query
            .symbol
            .as_deref()
            .unwrap_or("BTC")
            .trim()
            .to_ascii_uppercase()
            .as_str(),
        "BTC" | "BTCUSDT" | "BTC-PERP"
    )
}

pub async fn trader_context_route(
    State(state): State<AppState>,
    Query(query): Query<TraderContextQuery>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    if !valid_symbol(&query) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                json!({"errorCode":"unsupported_symbol","readOnly":true,"executionEnabled":false}),
            ),
        ));
    }
    let snapshot = state.trader_context_response_snapshot();
    response::render(snapshot,None,crate::normalizers::trade::now_ms)
}

pub async fn trader_context_case_route(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<TraderContextQuery>,
) -> Result<Response, (StatusCode, Json<Value>)> {
    let error = |status, code| {
        (
            status,
            Json(json!({"version":"trader_context_v1","errorCode":code,
        "case":null,"readOnly":true,"analysisOnly":true,"executionEnabled":false})),
        )
    };
    if !valid_symbol(&query) {
        return Err(error(StatusCode::BAD_REQUEST, "unsupported_symbol"));
    }
    if id.is_empty()
        || id.len() > 512
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .".contains(&b))
        || id.contains(' ')
    {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_case_id"));
    }
    let snapshot = state.trader_context_response_snapshot();
    response::render(snapshot,Some(&id),crate::normalizers::trade::now_ms)
}
