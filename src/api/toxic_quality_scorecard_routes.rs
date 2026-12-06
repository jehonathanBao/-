use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde::Deserialize;

use crate::{
    app::AppState,
    toxicity::toxic_quality_scorecard_service::{
        toxic_quality_scorecard_status, toxic_quality_scorecard_summary,
    },
    types::toxic_signal::{ToxicSignalRecentResponse, ToxicSignalType},
};

#[derive(Debug, Deserialize)]
pub struct ToxicQualityScorecardQuery {
    symbol: Option<String>,
}

pub async fn toxic_quality_scorecard_status_route(
    State(state): State<AppState>,
    Query(query): Query<ToxicQualityScorecardQuery>,
) -> Json<serde_json::Value> {
    let requested_symbol = query
        .symbol
        .unwrap_or_else(|| state.config().symbol.clone());
    let fusion_recent = build_fusion_recent(&state, &requested_symbol);
    Json(serde_json::json!(toxic_quality_scorecard_status(
        &requested_symbol,
        &fusion_recent,
        |ts| state.price_snapshot_at_or_before_for_symbol(ts, &requested_symbol),
        |ts| state.price_snapshots_since_for_symbol(ts, &requested_symbol),
    )))
}

pub async fn toxic_quality_scorecard_summary_route(
    State(state): State<AppState>,
    Query(query): Query<ToxicQualityScorecardQuery>,
) -> Json<serde_json::Value> {
    let requested_symbol = query
        .symbol
        .unwrap_or_else(|| state.config().symbol.clone());
    Json(serde_json::json!(build_summary(&state, &requested_symbol)))
}

pub async fn toxic_quality_scorecard_for_symbol(
    State(state): State<AppState>,
    Path(symbol): Path<String>,
) -> Json<serde_json::Value> {
    Json(serde_json::json!(build_summary(&state, &symbol)))
}

pub(crate) fn build_summary(
    state: &AppState,
    requested_symbol: &str,
) -> crate::types::toxic_quality_scorecard::ToxicQualityScorecardSummaryResponse {
    let fusion_recent = build_fusion_recent(state, requested_symbol);
    toxic_quality_scorecard_summary(
        requested_symbol,
        &fusion_recent,
        |ts| state.price_snapshot_at_or_before_for_symbol(ts, requested_symbol),
        |ts| state.price_snapshots_since_for_symbol(ts, requested_symbol),
    )
}

pub(crate) fn build_fusion_recent(
    state: &AppState,
    requested_symbol: &str,
) -> ToxicSignalRecentResponse {
    let expected_venues: Vec<String> = state
        .config()
        .venues
        .all()
        .into_iter()
        .filter(|v| v.enabled)
        .map(|v| v.venue.as_key().to_string())
        .collect();
    let now_ms = crate::normalizers::trade::now_ms();
    let mut report = crate::toxicity::toxic_signal_quality::build_live_fusion_report(
        requested_symbol,
        &state.flow_state_for_symbol(requested_symbol),
        &state.sweep_state(),
        &state.markout_state(),
        &state.liquidation_state(),
        &state.orderbook_wall_lifecycle_state(),
        &expected_venues,
        now_ms,
        state.closed_hour_evidence(requested_symbol).as_ref(),
    );
    let hour_context = match state.closed_hour_diagnostic(requested_symbol, now_ms) {
        "unsupported_symbol" => "Closed 1h Delta context is supported for BTC-PERP only.",
        "source_disabled" => "Closed 1h Delta context is disabled for this runtime.",
        "not_yet_observed" => "No fresh closed 1h candle has been observed in this monitoring session.",
        "expired" => "The last closed 1h candle expired after 120 seconds; hourly Delta context is unavailable.",
        "below_delta" => "The fresh closed 1h candle is below the existing 2,000 BTC absolute Delta gate.",
        _ => "",
    };
    if !hour_context.is_empty() {
        report.warnings.push(hour_context.to_string());
    }
    if report.signals.iter().any(|signal| {
        matches!(
            signal.signal_type,
            ToxicSignalType::SqueezeRiskUpside | ToxicSignalType::SqueezeRiskDownside
        ) && signal.toxicity_score == 79
    }) {
        report.no_trade_reasons.push(
            "Squeeze risk score 79 is display-only: below the high-severity 80 cutoff and the existing notification gate; no shorter-period alert rule is validated.".to_string()
        );
    }
    report
}
