use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

use axum::{
    extract::{Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Serialize;
use crate::contract_whale_monitor::volume_grade::canonical_grade_version;

use crate::{
    api::contract_event_projection_runtime::{
        ContractEventProjectionValue, ProjectionFailure, ProjectionKey, ProjectionOutcome,
        ProjectionUnavailable, ProjectionUnavailableReason,
    },
    api::contract_retention_runtime::ContractRetentionSnapshotOutcome,
    api::contract_timeline_routes::{build_canonical_timeline_meta, CanonicalTimelineMeta},
    api::contract_whale_routes::{
        build_contract_whale_items_response, decorate_contract_whale_oi_contexts,
        decorate_price_deviation_signals, encode_contract_history_cursor, parse_history_query,
        ContractWhaleQuery,
    },
    app::AppState,
    contract_whale_monitor::{
        behavior_assessment::{
            apply_post_event_validation, build_detection_behavior, CONTRACT_WHALE_BEHAVIOR_VERSION,
        },
        cluster::apply_contract_whale_signal_clusters,
        config::contract_whale_runtime_config,
        discord::{
            contract_whale_min_display_total_volume_btc, meets_contract_whale_display_total_volume,
        },
        event_lifecycle::{
            enrich_lifecycle_unique_turnover, lifecycle_raw_start_ts,
            project_contract_whale_event_lifecycle as apply_contract_whale_event_lifecycle,
            ContractWhaleLifecycleClock,
        },
        event_quality::decorate_contract_whale_event_quality,
        impact_forecast::ContractWhaleMultiHorizonImpactForecast,
        impact_grade::ContractEventImpactAssessment,
        merge::merge_contract_whale_signals,
        trajectory::apply_contract_whale_trajectories,
        types::{
            ContractWhaleDirection, ContractWhaleSeverity, ContractWhaleSignal,
            ContractWhaleTrend60s,
        },
    },
    core_event::final_store::final_event_store::{
        build_final_events_from_contract_whale_signals, FinalEvent, VolumeDisplayContext,
    },
    normalizers::trade::now_ms,
    storage::{
        contract_event_grade_repo::ContractEventGradeRepo,
        contract_whale_repo::{ContractWhaleRepo, ContractWhaleSignalQuery},
        SqliteStore,
    },
};

type ApiJsonResult<T = serde_json::Value> = Result<Json<T>, (StatusCode, Json<serde_json::Value>)>;
const FINAL_EVENTS_V2_CACHE_TTL_SEC: i64 = 30;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractEventItem {
    pub event_id: String,
    pub source_signal_id: Option<String>,
    pub symbol: String,
    pub price: Option<f64>,
    pub ts: i64,
    pub status: String,
    pub signal_type: String,
    pub severity: String,
    pub window_sec: u64,
    pub volume_btc: f64,
    pub notional_usd: f64,
    pub net_volume_btc: f64,
    pub direction: String,
    pub net_direction: String,
    pub main_force_score: Option<u8>,
    pub exchange_spot_count: usize,
    pub exchange_contract_count: usize,
    pub source: String,
    pub is_retention_protected: bool,
    pub retention_reason: Option<String>,
    pub is_visible: bool,
    pub hidden_reason: Option<String>,
    pub hidden_detail: Option<String>,
    #[serde(flatten)]
    pub final_event: FinalEvent,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractEventPage {
    pub items: Vec<ContractEventItem>,
    pub data_state: String,
    pub degraded: bool,
    pub error_code: Option<String>,
    pub last_known_data_available: bool,
    pub next_cursor: Option<String>,
    pub has_more: bool,
    pub limit: usize,
    pub range: String,
    pub server_time: i64,
    pub last_event_ts: Option<i64>,
    pub max_event_ts: Option<i64>,
    pub max_persisted_at: Option<i64>,
    pub history_lag_sec: i64,
    pub latest_lag_sec: i64,
    pub cache_age_sec: i64,
    pub cache_ttl_sec: i64,
    pub timeline: CanonicalTimelineMeta,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinalEventsV2Response {
    pub active: Vec<FinalEvent>,
    pub closed: Vec<FinalEvent>,
    pub data_state: String,
    pub degraded: bool,
    pub error_code: Option<String>,
    pub last_known_data_available: bool,
    pub next_cursor: Option<String>,
    pub has_more: bool,
    pub limit: usize,
    pub range: String,
    pub server_time: i64,
    pub last_event_ts: Option<i64>,
    pub max_event_ts: Option<i64>,
    pub generated_at: i64,
    pub cache_age_sec: i64,
    pub cache_ttl_sec: i64,
    pub projection_lag_sec: i64,
    pub timeline: CanonicalTimelineMeta,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetentionTableStats {
    pub oldest_ts: Option<i64>,
    pub newest_ts: Option<i64>,
    pub row_count: Option<i64>,
    pub rows_older_than_retention: Option<i64>,
    pub protected_impact_a_s_count: Option<i64>,
    pub has_retention_cleanup: Option<bool>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractRetentionStatusResponse {
    pub scope: &'static str,
    pub flow_retention_days: i64,
    pub signal_retention_days: i64,
    pub impact_b_retention_days: i64,
    pub signal_protect_impact_a_s: bool,
    pub cleanup_interval_hours: i64,
    pub tables: ContractRetentionTables,
    pub data_state: String,
    pub degraded: bool,
    pub last_known_data_available: bool,
    pub generated_at: Option<i64>,
    pub cache_age_sec: Option<u64>,
    pub retry_after_ms: Option<u64>,
    pub error_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractRetentionTables {
    pub contract_flow_1s: RetentionTableStats,
    pub contract_whale_signals: RetentionTableStats,
    pub main_force_events: RetentionTableStats,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractEventDebugCountsResponse {
    pub symbol: String,
    pub range: String,
    pub generated_at: String,
    pub db: DebugDbCounts,
    pub api_query: ApiQueryDebugCounts,
    pub visibility: VisibilityDebugCounts,
    pub latest: LatestDebugCounts,
    pub final_events_v2: FinalEventsDebugCounts,
    pub latest_vs_history: Vec<LatestVsHistoryEntry>,
    pub final_events_projection: FinalEventsProjectionDebug,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DebugDbCounts {
    pub contract_whale_signals_total_24h: i64,
    pub contract_whale_signals_btc_24h: i64,
    pub oldest_ts: Option<i64>,
    pub newest_ts: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ApiQueryDebugCounts {
    pub matched_before_filter: usize,
    pub matched_after_symbol_filter: usize,
    pub matched_after_range_filter: usize,
    pub matched_after_severity_filter: Option<usize>,
    pub matched_after_window_filter: Option<usize>,
    pub matched_after_direction_filter: Option<usize>,
    pub returned_items: usize,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VisibilityDebugCounts {
    pub visible_count: usize,
    pub hidden_count: usize,
    pub hidden_reasons: HiddenReasonCounts,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HiddenReasonCounts {
    pub price_deviation_gt_5pct: usize,
    pub missing_price: usize,
    pub bad_quality: usize,
    pub disabled_monitor: usize,
    pub unknown: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LatestDebugCounts {
    pub latest_count: usize,
    pub latest_symbols: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FinalEventsDebugCounts {
    pub active_count: usize,
    pub closed_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestVsHistoryEntry {
    pub latest_event_id: String,
    pub symbol: String,
    pub ts: i64,
    pub exists_in_history: bool,
    pub history_event_id: Option<String>,
    pub not_in_history_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FinalEventsProjectionDebug {
    pub source: String,
    pub raw_signals: usize,
    pub after_filter: usize,
    pub merged_events: usize,
    pub active: usize,
    pub closed: usize,
    pub range: String,
}

#[derive(Debug, Clone)]
struct ContractEventCandidate {
    event: FinalEvent,
    is_visible: bool,
    hidden_reason: Option<String>,
    hidden_detail: Option<String>,
}

#[allow(clippy::result_large_err)]
pub async fn contract_events_route(
    State(state): State<AppState>,
    Query(query): Query<ContractWhaleQuery>,
) -> Result<Response, Response> {
    let requested_limit =
        validate_contract_events_query(&query).map_err(IntoResponse::into_response)?;
    let include_hidden = parse_include_hidden(query.include_hidden.as_deref())
        .map_err(IntoResponse::into_response)?;
    let include_source_signal = parse_include_source_signal(query.include_source_signal.as_deref())
        .map_err(IntoResponse::into_response)?;
    let key = contract_projection_key("contract_events", &query, requested_limit, include_hidden);
    let runtime = state.contract_event_projection_runtime();
    let projection_state = state.clone();
    let projection_query = query.clone();
    let outcome = runtime
        .get_or_spawn(key, move || {
            contract_event_page_for_query(projection_state, projection_query)
                .map(ContractEventProjectionValue::ContractEvents)
                .map_err(|error| {
                    tracing::warn!(
                        status = %error.0,
                        "contract_event_projection_failed"
                    );
                    ProjectionFailure::new("contract_event_projection_failed")
                })
        })
        .await
        .map_err(projection_unavailable_response)?;
    let page =
        contract_event_page_from_outcome(outcome).map_err(projection_unavailable_response)?;
    Ok(contract_events_wire_response(page, include_source_signal))
}

pub async fn contract_events_debug_counts_route(
    State(state): State<AppState>,
    Query(query): Query<ContractWhaleQuery>,
) -> ApiJsonResult<ContractEventDebugCountsResponse> {
    let response =
        tokio::task::spawn_blocking(move || contract_event_debug_counts_for_query(state, query))
            .await
            .map_err(|error| {
                internal_error(anyhow::anyhow!("debug projection join failed: {error}"))
            })?;
    Ok(Json(response))
}

#[allow(clippy::result_large_err)]
pub async fn final_events_v2_route(
    State(state): State<AppState>,
    Query(query): Query<ContractWhaleQuery>,
) -> Result<Json<FinalEventsV2Wire<FinalEventsV2Response>>, Response> {
    let requested_limit =
        validate_final_events_query(&query).map_err(IntoResponse::into_response)?;
    let key = contract_projection_key("final_events_v2", &query, requested_limit, false);
    let runtime = state.contract_event_projection_runtime();
    let projection_state = state.clone();
    let projection_query = query.clone();
    let outcome = runtime
        .get_or_spawn(key, move || {
            final_events_v2_for_query(projection_state, projection_query)
                .map(ContractEventProjectionValue::FinalEventsV2)
                .map_err(|error| {
                    tracing::warn!(
                        status = %error.0,
                        "final_events_v2_projection_failed"
                    );
                    ProjectionFailure::new("final_events_v2_projection_failed")
                })
        })
        .await
        .map_err(projection_unavailable_response)?;
    let page =
        final_events_v2_page_from_outcome(outcome).map_err(projection_unavailable_response)?;
    Ok(Json(FinalEventsV2Wire(page)))
}

fn validate_contract_events_query(
    query: &ContractWhaleQuery,
) -> Result<usize, (StatusCode, Json<serde_json::Value>)> {
    let requested_limit = parse_requested_limit(query.limit.as_deref(), 100, 500)?;
    parse_include_hidden(query.include_hidden.as_deref())?;
    let mut history_query = query.clone();
    history_query.limit = Some((requested_limit + 1).to_string());
    parse_history_query(&history_query)?;
    Ok(requested_limit)
}

fn validate_final_events_query(
    query: &ContractWhaleQuery,
) -> Result<usize, (StatusCode, Json<serde_json::Value>)> {
    let requested_limit = parse_requested_limit(query.limit.as_deref(), 100, 500)?;
    let mut history_query = query.clone();
    history_query.limit = Some((requested_limit + 1).to_string());
    parse_history_query(&history_query)?;
    Ok(requested_limit)
}

fn contract_projection_key(
    view: &str,
    query: &ContractWhaleQuery,
    requested_limit: usize,
    include_hidden: bool,
) -> ProjectionKey {
    let normalize = |value: Option<&String>| {
        value
            .map(|value| value.trim().to_ascii_lowercase())
            .unwrap_or_default()
    };
    let symbol = query
        .symbol
        .as_deref()
        .unwrap_or("ALL")
        .trim()
        .to_ascii_uppercase();
    let range = query
        .range
        .as_deref()
        .unwrap_or("24h")
        .trim()
        .to_ascii_lowercase();
    let min_notional_bits = query
        .min_notional_usd
        .as_deref()
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(f64::to_bits)
        .unwrap_or_default();
    ProjectionKey::new(
        serde_json::json!({
            "view": view,
            "symbol": symbol,
            "severity": normalize(query.severity.as_ref()),
            "signalType": normalize(query.signal_type.as_ref()),
            "direction": normalize(query.direction.as_ref()),
            "discordSent": normalize(query.discord_sent.as_ref()),
            "windowSec": normalize(query.window_sec.as_ref()),
            "exchange": normalize(query.exchange.as_ref()),
            "netDirection": normalize(query.net_direction.as_ref()),
            "impactLevel": normalize(query.impact_level.as_ref()),
            "status": normalize_status_filter(query.status.as_deref()).unwrap_or_else(|| "all".to_string()),
            "range": range,
            "cursor": query.cursor.as_deref().map(str::trim).unwrap_or_default(),
            "from": normalize(query.from.as_ref()),
            "to": normalize(query.to.as_ref()),
            "offset": normalize(query.offset.as_ref()),
            "minNotionalBits": min_notional_bits,
            "includeHidden": include_hidden,
            "limit": requested_limit,
        })
        .to_string(),
    )
}

fn contract_event_page_from_outcome(
    outcome: ProjectionOutcome<ContractEventProjectionValue>,
) -> Result<ContractEventPage, ProjectionUnavailable> {
    match outcome {
        ProjectionOutcome::Fresh {
            value,
            cache_age,
            completed_at_ms,
        } => {
            match value {
                ContractEventProjectionValue::ContractEvents(page) => Ok(
                    serve_contract_event_page(page, cache_age, completed_at_ms, None),
                ),
                ContractEventProjectionValue::FinalEventsV2(_) => Err(projection_type_mismatch()),
            }
        }
        ProjectionOutcome::Stale {
            value,
            cache_age,
            completed_at_ms,
            reason,
        } => {
            match value {
                ContractEventProjectionValue::ContractEvents(page) => Ok(
                    serve_contract_event_page(page, cache_age, completed_at_ms, Some(reason)),
                ),
                ContractEventProjectionValue::FinalEventsV2(_) => Err(projection_type_mismatch()),
            }
        }
    }
}

fn final_events_v2_page_from_outcome(
    outcome: ProjectionOutcome<ContractEventProjectionValue>,
) -> Result<FinalEventsV2Response, ProjectionUnavailable> {
    match outcome {
        ProjectionOutcome::Fresh {
            value,
            cache_age,
            completed_at_ms,
        } => {
            match value {
                ContractEventProjectionValue::FinalEventsV2(page) => Ok(
                    serve_final_events_v2_page(page, cache_age, completed_at_ms, None),
                ),
                ContractEventProjectionValue::ContractEvents(_) => Err(projection_type_mismatch()),
            }
        }
        ProjectionOutcome::Stale {
            value,
            cache_age,
            completed_at_ms,
            reason,
        } => {
            match value {
                ContractEventProjectionValue::FinalEventsV2(page) => Ok(
                    serve_final_events_v2_page(page, cache_age, completed_at_ms, Some(reason)),
                ),
                ContractEventProjectionValue::ContractEvents(_) => Err(projection_type_mismatch()),
            }
        }
    }
}

fn serve_contract_event_page(
    mut page: ContractEventPage,
    cache_age: std::time::Duration,
    _completed_at_ms: i64,
    stale_reason: Option<ProjectionUnavailableReason>,
) -> ContractEventPage {
    let served_at = now_ms();
    page.server_time = served_at;
    page.cache_age_sec = duration_secs_i64(cache_age);
    page.cache_ttl_sec = FINAL_EVENTS_V2_CACHE_TTL_SEC;
    page.timeline.served_ts = served_at;
    if let Some(reason) = stale_reason {
        page.data_state = "stale".to_string();
        page.degraded = true;
        page.error_code = Some(reason.error_code().to_string());
        page.last_known_data_available = !page.items.is_empty();
    } else {
        page.degraded = false;
        page.error_code = None;
    }
    page
}

// Serialize one event at a time: unlike converting the full page to Value,
// peak temporary allocation is bounded by one event plus the response buffer.
struct WireFinalEvent<'a>(&'a FinalEvent);
impl serde::Serialize for WireFinalEvent<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Without forecasts, preserve the original streaming path and avoid
        // allocating a temporary JSON event.
        if self.0.multi_horizon_impact.is_none() && self.0.source_signal.multi_horizon_impact.is_none() {
            return self.0.serialize(serializer);
        }
        let event = serde_json::to_value(self.0).map_err(serde::ser::Error::custom)?;
        let mut object = serde_json::Map::new();
        object.insert("items".into(), serde_json::Value::Array(vec![event]));
        let mut wrapper = serde_json::Value::Object(object);
        sanitize_forecasts_for_wire(&mut wrapper, &["items"]);
        let event = wrapper.get_mut("items").and_then(serde_json::Value::as_array_mut)
            .and_then(|items| items.pop()).ok_or_else(|| serde::ser::Error::custom("missing wire event"))?;
        event.serialize(serializer)
    }
}

struct WireFinalEvents<'a>(&'a [FinalEvent]);
impl serde::Serialize for WireFinalEvents<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        for event in self.0 { seq.serialize_element(&WireFinalEvent(event))?; }
        seq.end()
    }
}

pub struct FinalEventsV2Wire<T>(pub T);
impl<T: std::borrow::Borrow<FinalEventsV2Response>> serde::Serialize for FinalEventsV2Wire<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let page = self.0.borrow();
        let mut state = serializer.serialize_struct("FinalEventsV2Response", 18)?;
        state.serialize_field("active", &WireFinalEvents(&page.active))?;
        state.serialize_field("closed", &WireFinalEvents(&page.closed))?;
        state.serialize_field("dataState", &page.data_state)?;
        state.serialize_field("degraded", &page.degraded)?;
        state.serialize_field("errorCode", &page.error_code)?;
        state.serialize_field("lastKnownDataAvailable", &page.last_known_data_available)?;
        state.serialize_field("nextCursor", &page.next_cursor)?;
        state.serialize_field("hasMore", &page.has_more)?;
        state.serialize_field("limit", &page.limit)?;
        state.serialize_field("range", &page.range)?;
        state.serialize_field("serverTime", &page.server_time)?;
        state.serialize_field("lastEventTs", &page.last_event_ts)?;
        state.serialize_field("maxEventTs", &page.max_event_ts)?;
        state.serialize_field("generatedAt", &page.generated_at)?;
        state.serialize_field("cacheAgeSec", &page.cache_age_sec)?;
        state.serialize_field("cacheTtlSec", &page.cache_ttl_sec)?;
        state.serialize_field("projectionLagSec", &page.projection_lag_sec)?;
        state.serialize_field("timeline", &page.timeline)?;
        state.end()
    }
}

pub struct FinalEventStoreWire<T>(pub T);
impl<T: std::borrow::Borrow<crate::core_event::final_store::final_event_store::FinalEventStoreResponse>> serde::Serialize for FinalEventStoreWire<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let page = self.0.borrow();
        let mut state = serializer.serialize_struct("FinalEventStoreResponse", 2)?;
        state.serialize_field("items", &WireFinalEvents(&page.items))?;
        state.serialize_field("count", &page.count)?;
        state.end()
    }
}

/// Redact unproven forecast values only from already-serialized API copies.
/// Stored snapshots, grading, alert eligibility and notifier inputs are untouched.
pub(crate) fn sanitize_forecasts_for_wire(value: &mut serde_json::Value, collections: &[&str]) {
    fn redact(item: &mut serde_json::Value) {
        let Some(object) = item.as_object_mut() else { return };
        let Some(forecast) = object.get_mut("multiHorizonImpact") else { return };
        if forecast.is_null() { return; }
        let known = forecast.as_object().is_some_and(|f| {
            f.get("outcomeAvailabilityPolicy").and_then(serde_json::Value::as_str)
                == Some(crate::contract_whale_monitor::impact_forecast::OUTCOME_AVAILABILITY_POLICY)
                && f.get("referenceAvailabilityPolicy").and_then(serde_json::Value::as_str)
                    == Some(crate::contract_whale_monitor::impact_forecast::REFERENCE_AVAILABILITY_POLICY)
                && f.get("horizons").is_none_or(|v| v.as_array().is_some_and(|rows| rows.len() <= 16))
                && f.get("tradePlan").is_none_or(|v| v.is_null() || v.is_object())
        });
        if !known {
            let version = forecast.get("forecastVersion").and_then(serde_json::Value::as_str).unwrap_or("").to_string();
            *forecast = serde_json::json!({"forecastVersion":version,"status":"unavailable",
                "unavailableReason":"historical_forecast_time_unverified"});
            return;
        }
        let Some(f) = forecast.as_object_mut() else { return };
        let mut had_synthetic_extrema = false;
        if let Some(plan) = f.get_mut("tradePlan").and_then(serde_json::Value::as_object_mut) {
            for key in ["eventHigh", "eventLow", "eventVwap"] {
                had_synthetic_extrema |= plan.get(key).is_some_and(|v| !v.is_null());
                plan.insert(key.to_string(), serde_json::Value::Null);
            }
            plan.insert("eventExtremaState".to_string(), serde_json::json!("unavailable"));
            if had_synthetic_extrema {
                for key in ["confirmationPrice", "invalidationPrice"] {
                    plan.insert(key.to_string(), serde_json::Value::Null);
                }
            }
        }
        if had_synthetic_extrema {
            for key in ["confirmation", "invalidation"] { f.insert(key.to_string(), serde_json::json!("")); }
            if let Some(horizons) = f.get_mut("horizons").and_then(serde_json::Value::as_array_mut) {
                for horizon in horizons {
                    if let Some(h) = horizon.as_object_mut() {
                        for key in ["confirmationRule", "invalidationRule"] { h.insert(key.to_string(), serde_json::json!("")); }
                    }
                }
            }
        }
    }
    for collection in collections {
        let Some(rows) = value.get_mut(*collection).and_then(serde_json::Value::as_array_mut) else { continue };
        for row in rows {
            redact(row);
            if let Some(source) = row.get_mut("sourceSignal") { redact(source); }
            if let Some(final_event) = row.get_mut("finalEvent") {
                redact(final_event);
                if let Some(source) = final_event.get_mut("sourceSignal") { redact(source); }
            }
        }
    }
}

fn contract_events_wire_response(page: ContractEventPage, include_source_signal: bool) -> Response {
    let Ok(mut value) = serde_json::to_value(page) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "dataState": "unavailable",
                "degraded": true,
                "errorCode": "contract_events_serialize_failed",
                "lastKnownDataAvailable": false,
                "readOnly": true,
                "executionEnabled": false,
            })),
        )
            .into_response();
    };
    if let Some(items) = value
        .get_mut("items")
        .and_then(|items| items.as_array_mut())
    {
        for item in items {
            promote_contract_event_tape_fields(item);
            if !include_source_signal {
                if let Some(object) = item.as_object_mut() {
                    object.remove("sourceSignal");
                }
            }
        }
    }
    sanitize_forecasts_for_wire(&mut value, &["items"]);
    Json(value).into_response()
}

fn promote_contract_event_tape_fields(item: &mut serde_json::Value) {
    let Some(object) = item.as_object_mut() else {
        return;
    };
    let Some(source_signal) = object.get("sourceSignal").cloned() else {
        return;
    };
    let Some(signal) = source_signal.as_object() else {
        return;
    };
    copy_json_field(object, signal, "mainExchange");
    copy_json_field(object, signal, "discordSent");
    copy_json_field(object, signal, "discordEligible");
    copy_json_field(object, signal, "discordReason");
    copy_json_field(object, signal, "discordWouldSend");
    copy_json_field(object, signal, "liquidationSuspected");
    copy_json_field(object, signal, "liquidationLongBtc");
    copy_json_field(object, signal, "liquidationShortBtc");
    copy_json_field(object, signal, "liquidationRatio");
    copy_json_field(object, signal, "fundingRate");
    copy_json_field(object, signal, "fundingBias");
    copy_json_field(object, signal, "oiChange5mBtc");
    copy_json_field(object, signal, "oiChange1mBtc");
    copy_json_field(object, signal, "oiChangePct");
    copy_json_field(object, signal, "oiBias");
    copy_json_field(object, signal, "score");
    copy_json_field(object, signal, "dynamicMultiple");
    copy_json_field(object, signal, "percentileLevel");
    copy_json_field(object, signal, "triggerPriceUsd");
    copy_json_field(object, signal, "orderPriceUsd");
    // Classification v2 is flattened on the nested signal; promote before sourceSignal is stripped
    // so the tape can render flow / price-response / OI semantics without the nested payload.
    copy_json_field(object, signal, "flowDirection");
    copy_json_field(object, signal, "priceResponseType");
    copy_json_field(object, signal, "priceResponseTypeV2");
    copy_json_field(object, signal, "displaySignalType");
    copy_json_field(object, signal, "structureInterpretation");
    copy_json_field(object, signal, "classificationReasons");
    copy_json_field(object, signal, "oiConsistentSources");
    copy_json_field(object, signal, "oiExcludedSources");
    copy_json_field(object, signal, "oiSourceCoverageChanged");
    copy_json_field(object, signal, "oiCrossExchangeConsensus");
    copy_json_field(object, signal, "oiEvidenceDegraded");
    copy_json_field(object, signal, "oiEvidenceReason");

    if !object.contains_key("eventLifecycle") {
        if let Some(lifecycle) = signal.get("eventLifecycle") {
            object.insert("eventLifecycle".to_string(), lifecycle.clone());
        }
    }
    if !object.contains_key("eventQuality") {
        if let Some(quality) = signal.get("eventQuality") {
            object.insert("eventQuality".to_string(), quality.clone());
        }
    }
}

fn copy_json_field(
    target: &mut serde_json::Map<String, serde_json::Value>,
    source: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) {
    if target.contains_key(key) {
        return;
    }
    if let Some(value) = source.get(key) {
        target.insert(key.to_string(), value.clone());
    }
}

fn serve_final_events_v2_page(
    mut page: FinalEventsV2Response,
    cache_age: std::time::Duration,
    _completed_at_ms: i64,
    stale_reason: Option<ProjectionUnavailableReason>,
) -> FinalEventsV2Response {
    let served_at = now_ms();
    page.server_time = served_at;
    page.cache_age_sec = duration_secs_i64(cache_age);
    page.cache_ttl_sec = FINAL_EVENTS_V2_CACHE_TTL_SEC;
    page.projection_lag_sec = page
        .max_event_ts
        .map(|ts| served_at.saturating_sub(ts).max(0).saturating_div(1000))
        .unwrap_or(0);
    page.timeline.served_ts = served_at;
    if let Some(reason) = stale_reason {
        page.data_state = "stale".to_string();
        page.degraded = true;
        page.error_code = Some(reason.error_code().to_string());
        page.last_known_data_available = !page.active.is_empty() || !page.closed.is_empty();
    } else {
        page.degraded = false;
        page.error_code = None;
    }
    page
}

fn duration_secs_i64(duration: std::time::Duration) -> i64 {
    duration.as_secs().min(i64::MAX as u64) as i64
}

fn projection_type_mismatch() -> ProjectionUnavailable {
    ProjectionUnavailable {
        reason: ProjectionUnavailableReason::Failed,
        retry_after_ms: 2_000,
    }
}

fn projection_unavailable_response(error: ProjectionUnavailable) -> Response {
    let mut response = (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "dataState": "degraded",
            "degraded": true,
            "errorCode": error.error_code(),
            "lastKnownDataAvailable": false,
            "retryAfterMs": error.retry_after_ms,
            "readOnly": true,
            "executionEnabled": false,
        })),
    )
        .into_response();
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static("2"));
    response
}

pub(crate) async fn contract_event_page_for_query_nonblocking(
    state: AppState,
    query: ContractWhaleQuery,
) -> Result<ContractEventPage, (StatusCode, Json<serde_json::Value>)> {
    let requested_limit = validate_contract_events_query(&query)?;
    let include_hidden = parse_include_hidden(query.include_hidden.as_deref())?;
    let key = contract_projection_key("contract_events", &query, requested_limit, include_hidden);
    let runtime = state.contract_event_projection_runtime();
    let projection_state = state.clone();
    let projection_query = query.clone();
    let outcome = runtime
        .get_or_spawn(key, move || {
            contract_event_page_for_query(projection_state, projection_query)
                .map(ContractEventProjectionValue::ContractEvents)
                .map_err(|_| ProjectionFailure::new("contract_event_projection_failed"))
        })
        .await
        .map_err(projection_unavailable_api_error)?;
    contract_event_page_from_outcome(outcome).map_err(projection_unavailable_api_error)
}

pub(crate) async fn final_events_v2_for_query_nonblocking(
    state: AppState,
    query: ContractWhaleQuery,
) -> Result<FinalEventsV2Response, (StatusCode, Json<serde_json::Value>)> {
    let requested_limit = validate_final_events_query(&query)?;
    let key = contract_projection_key("final_events_v2", &query, requested_limit, false);
    let runtime = state.contract_event_projection_runtime();
    let projection_state = state.clone();
    let projection_query = query.clone();
    let outcome = runtime
        .get_or_spawn(key, move || {
            final_events_v2_for_query(projection_state, projection_query)
                .map(ContractEventProjectionValue::FinalEventsV2)
                .map_err(|_| ProjectionFailure::new("final_events_v2_projection_failed"))
        })
        .await
        .map_err(projection_unavailable_api_error)?;
    final_events_v2_page_from_outcome(outcome).map_err(projection_unavailable_api_error)
}

fn projection_unavailable_api_error(
    error: ProjectionUnavailable,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "dataState": "degraded",
            "degraded": true,
            "errorCode": error.error_code(),
            "lastKnownDataAvailable": false,
            "retryAfterMs": error.retry_after_ms,
            "readOnly": true,
            "executionEnabled": false,
        })),
    )
}

pub async fn contract_retention_status_route(
    State(state): State<AppState>,
) -> ApiJsonResult<ContractRetentionStatusResponse> {
    let retention = contract_whale_runtime_config().retention;
    let (
        tables,
        data_state,
        degraded,
        last_known_data_available,
        generated_at,
        cache_age_sec,
        retry_after_ms,
        error_code,
    ) = match state.contract_whale_store() {
        Some(store) => {
            let flow_days = retention.flow_1s_days;
            let signal_days = retention.signals_days;
            match state
                .contract_retention_runtime()
                .get_or_spawn(move || retention_tables(store, flow_days, signal_days))
                .await
            {
                ContractRetentionSnapshotOutcome::Fresh {
                    value,
                    cache_age,
                    generated_at_ms,
                } => (
                    value,
                    "fresh",
                    false,
                    true,
                    Some(generated_at_ms),
                    Some(cache_age.as_secs()),
                    None,
                    None,
                ),
                ContractRetentionSnapshotOutcome::Stale {
                    value,
                    cache_age,
                    generated_at_ms,
                } => (
                    value,
                    "stale",
                    true,
                    true,
                    Some(generated_at_ms),
                    Some(cache_age.as_secs()),
                    Some(2_000),
                    Some("contract_retention_refresh_in_progress".to_string()),
                ),
                ContractRetentionSnapshotOutcome::Refreshing => (
                    unavailable_retention_tables("refresh_in_progress"),
                    "degraded",
                    true,
                    false,
                    None,
                    None,
                    Some(2_000),
                    Some("contract_retention_refresh_in_progress".to_string()),
                ),
                ContractRetentionSnapshotOutcome::RefreshFailed => (
                    unavailable_retention_tables("refresh_failed"),
                    "degraded",
                    true,
                    false,
                    None,
                    None,
                    Some(2_000),
                    Some("contract_retention_refresh_failed".to_string()),
                ),
            }
        }
        None => (
            unavailable_retention_tables("query_failed"),
            "degraded",
            true,
            false,
            None,
            None,
            None,
            Some("contract_retention_store_unavailable".to_string()),
        ),
    };

    Ok(Json(ContractRetentionStatusResponse {
        scope: "global",
        flow_retention_days: retention.flow_1s_days,
        signal_retention_days: retention.signals_days,
        impact_b_retention_days: retention.impact_b_days,
        signal_protect_impact_a_s: true,
        cleanup_interval_hours: 1,
        tables,
        data_state: data_state.to_string(),
        degraded,
        last_known_data_available,
        generated_at,
        cache_age_sec,
        retry_after_ms,
        error_code,
    }))
}

pub(crate) fn contract_event_page_for_query(
    state: AppState,
    mut query: ContractWhaleQuery,
) -> Result<ContractEventPage, (StatusCode, Json<serde_json::Value>)> {
    let projection_started = Instant::now();
    let mut request = RequestGradeAssessments::default();
    let requested_limit = parse_requested_limit(query.limit.as_deref(), 100, 500)?;
    let include_hidden = parse_include_hidden(query.include_hidden.as_deref())?;
    let range = query.range.clone().unwrap_or_else(|| "7d".to_string());
    let v3_impact_filter =
        contract_whale_runtime_config().impact_grade_v3.enabled && query.impact_level.is_some();
    query.limit = Some((requested_limit + 1).to_string());
    let mut history_query = parse_history_query(&query)?;
    if v3_impact_filter {
        history_query.impact_grade_version = Some(canonical_grade_version(
            history_query.symbol.as_deref().unwrap_or(""),
            &contract_whale_runtime_config().impact_grade_v3.grade_version,
        ));
    }
    let store = state
        .contract_whale_store()
        .ok_or_else(|| internal_error(anyhow::anyhow!("contract whale store unavailable")))?;
    let history_started = Instant::now();
    let raw_items = match store.query_contract_whale_signals(&history_query) {
        Ok(items) => items,
        Err(error) => {
            request.stats.history_ms = history_started.elapsed().as_millis();
            request.record(
                "contract_events",
                projection_started.elapsed().as_millis(),
                "history_query_failed",
            );
            return Err(internal_error(error));
        }
    };
    request.stats.history_ms = history_started.elapsed().as_millis();
    let raw_count = raw_items.len();
    let raw_has_more = raw_items.len() > requested_limit;
    let now = now_ms();
    let last_event_ts = raw_items
        .iter()
        .take(requested_limit)
        .next_back()
        .map(|signal| signal.ts);
    let max_event_ts = raw_items.first().map(|signal| signal.ts);
    let fallback_cursor = raw_items
        .iter()
        .take(requested_limit)
        .next_back()
        .map(|signal| encode_contract_history_cursor(signal.ts, &signal.id));
    let max_persisted_at = state.contract_whale_store().and_then(|store| {
        let symbol = history_query.symbol.clone()?;
        store
            .with_connection(|conn| {
                let mut stmt = conn.prepare(
                    "SELECT MAX(created_at) FROM contract_whale_signals_history WHERE symbol = ?1",
                )?;
                let value =
                    stmt.query_row([symbol.as_str()], |row| row.get::<_, Option<i64>>(0))?;
                Ok(value)
            })
            .ok()
            .flatten()
    });
    let history_lag_sec = max_event_ts
        .map(|ts| now.saturating_sub(ts).max(0).saturating_div(1000))
        .unwrap_or(0);
    let cache_age_sec = max_persisted_at
        .map(|ts| now.saturating_sub(ts).max(0).saturating_div(1000))
        .unwrap_or(history_lag_sec);
    let latest_lag_sec = state
        .contract_whale_store()
        .and_then(|store| {
            let symbol = history_query.symbol.clone()?;
            store
                .query_contract_whale_signals(&ContractWhaleSignalQuery {
                    symbol: Some(symbol),
                    limit: 1,
                    ..ContractWhaleSignalQuery::default()
                })
                .ok()
        })
        .and_then(|rows| rows.first().map(|signal| signal.ts))
        .map(|latest_ts| {
            latest_ts
                .saturating_sub(max_event_ts.unwrap_or(latest_ts))
                .max(0)
                .saturating_div(1000)
        })
        .unwrap_or(0);
    let requested_status = normalize_status_filter(query.status.as_deref());
    let store = state.contract_whale_store();
    let mut items = project_contract_event_candidates_with_assessments(
        raw_items,
        VolumeDisplayContext::ContractEventStream,
        store.as_ref(),
        &mut request,
    )
    .into_iter()
    .filter(|candidate| status_matches(requested_status.as_deref(), &candidate.event.status))
    .map(contract_event_from_candidate)
    .collect::<Vec<_>>();
    decorate_v3_impact_grades_with_assessments(store.as_ref(), &mut items, &mut request);
    items.retain(|item| include_hidden || item.is_visible);
    let has_more = raw_has_more || items.len() > requested_limit;
    items.truncate(requested_limit);
    let next_cursor = has_more
        .then(|| {
            items
                .last()
                .map(|item| {
                    encode_contract_history_cursor(
                        item.ts,
                        item.source_signal_id
                            .as_deref()
                            .unwrap_or(item.event_id.as_str()),
                    )
                })
                .or(fallback_cursor)
        })
        .flatten();

    request.record(
        "contract_events",
        projection_started.elapsed().as_millis(),
        if raw_count == 0 { "empty" } else { "fresh" },
    );
    Ok(ContractEventPage {
        items,
        data_state: if raw_count == 0 {
            "empty".to_string()
        } else {
            "fresh".to_string()
        },
        degraded: false,
        error_code: None,
        last_known_data_available: raw_count > 0,
        next_cursor,
        has_more,
        limit: requested_limit,
        range,
        server_time: now,
        last_event_ts,
        max_event_ts,
        max_persisted_at,
        history_lag_sec,
        latest_lag_sec,
        cache_age_sec,
        cache_ttl_sec: 5,
        timeline: build_canonical_timeline_meta(
            "contract_whale_signals",
            max_event_ts,
            max_persisted_at,
            max_persisted_at.or(max_event_ts),
            now,
        ),
    })
}

pub(crate) fn final_events_v2_for_query(
    state: AppState,
    mut query: ContractWhaleQuery,
) -> Result<FinalEventsV2Response, (StatusCode, Json<serde_json::Value>)> {
    let projection_started = Instant::now();
    let mut request = RequestGradeAssessments::default();
    let requested_limit = parse_requested_limit(query.limit.as_deref(), 100, 500)?;
    let range = query.range.clone().unwrap_or_else(|| "24h".to_string());
    let requested_status = normalize_status_filter(query.status.as_deref());
    let v3_impact_filter =
        contract_whale_runtime_config().impact_grade_v3.enabled && query.impact_level.is_some();
    query.limit = Some((requested_limit + 1).to_string());
    let mut history_query = parse_history_query(&query)?;
    if v3_impact_filter {
        history_query.impact_grade_version = Some(canonical_grade_version(
            history_query.symbol.as_deref().unwrap_or(""),
            &contract_whale_runtime_config().impact_grade_v3.grade_version,
        ));
    }
    let now = now_ms();
    let store = state
        .contract_whale_store()
        .ok_or_else(|| internal_error(anyhow::anyhow!("contract whale store unavailable")))?;
    let history_started = Instant::now();
    let raw_items = match store.query_contract_whale_signals(&history_query) {
        Ok(items) => items,
        Err(error) => {
            request.stats.history_ms = history_started.elapsed().as_millis();
            request.record(
                "final_events_v2",
                projection_started.elapsed().as_millis(),
                "history_query_failed",
            );
            return Err(internal_error(error));
        }
    };
    request.stats.history_ms = history_started.elapsed().as_millis();
    let raw_has_more = raw_items.len() > requested_limit;
    let last_event_ts = raw_items
        .iter()
        .take(requested_limit)
        .next_back()
        .map(|signal| signal.ts);
    let max_event_ts = raw_items.first().map(|signal| signal.ts);
    let fallback_cursor = raw_items
        .iter()
        .take(requested_limit)
        .next_back()
        .map(|signal| encode_contract_history_cursor(signal.ts, &signal.id));
    let mut active = Vec::new();
    let mut closed = Vec::new();
    let store = state.contract_whale_store();
    for candidate in project_contract_event_candidates_with_assessments(
        raw_items,
        VolumeDisplayContext::FinalLifecycleEvent,
        store.as_ref(),
        &mut request,
    ) {
        if !status_matches(requested_status.as_deref(), &candidate.event.status) {
            continue;
        }
        if candidate.event.status.eq_ignore_ascii_case("closed") {
            closed.push(candidate.event);
        } else {
            active.push(candidate.event);
        }
    }
    decorate_v3_final_events_with_assessments(store.as_ref(), &mut active, &mut request);
    decorate_v3_final_events_with_assessments(store.as_ref(), &mut closed, &mut request);
    // Filter against the final decorated evidence, never a pre-decoration
    // admission decision. The request-local grade snapshot has exact identity.
    active.retain(|event| visibility_metadata(&event.source_signal, event.display_volume_btc).0);
    closed.retain(|event| visibility_metadata(&event.source_signal, event.display_volume_btc).0);
    let has_more = raw_has_more || active.len().saturating_add(closed.len()) > requested_limit;
    if active.len().saturating_add(closed.len()) > requested_limit {
        let mut remaining = requested_limit;
        active.truncate(remaining.min(active.len()));
        remaining = remaining.saturating_sub(active.len());
        closed.truncate(remaining.min(closed.len()));
    }
    let next_cursor = has_more
        .then(|| {
            closed
                .last()
                .or_else(|| active.last())
                .map(|event| encode_contract_history_cursor(event.end_time, &event.event_id))
                .or(fallback_cursor)
        })
        .flatten();

    request.record(
        "final_events_v2",
        projection_started.elapsed().as_millis(),
        if max_event_ts.is_some() {
            "fresh"
        } else {
            "empty"
        },
    );
    Ok(FinalEventsV2Response {
        active,
        closed,
        data_state: if max_event_ts.is_some() {
            "fresh".to_string()
        } else {
            "empty".to_string()
        },
        degraded: false,
        error_code: None,
        last_known_data_available: max_event_ts.is_some(),
        next_cursor,
        has_more,
        limit: requested_limit,
        range,
        server_time: now,
        last_event_ts,
        max_event_ts,
        generated_at: now,
        cache_age_sec: 0,
        cache_ttl_sec: FINAL_EVENTS_V2_CACHE_TTL_SEC,
        projection_lag_sec: max_event_ts
            .map(|ts| now.saturating_sub(ts).max(0).saturating_div(1000))
            .unwrap_or(0),
        timeline: build_canonical_timeline_meta(
            "contract_whale_signals",
            max_event_ts,
            max_event_ts,
            Some(now),
            now,
        ),
    })
}

fn contract_event_debug_counts_for_query(
    state: AppState,
    mut query: ContractWhaleQuery,
) -> ContractEventDebugCountsResponse {
    let generated_at_ms = now_ms();
    let requested_limit = parse_requested_limit(query.limit.as_deref(), 500, 500).unwrap_or(500);
    let range = query.range.clone().unwrap_or_else(|| "24h".to_string());
    let symbol = query
        .symbol
        .clone()
        .unwrap_or_else(|| "BTC".to_string())
        .to_ascii_uppercase();
    query.limit = Some(requested_limit.to_string());
    let history_query = match parse_history_query(&query) {
        Ok(history_query) => history_query,
        Err(_) => {
            return ContractEventDebugCountsResponse {
                symbol,
                range,
                generated_at: generated_at_ms.to_string(),
                db: DebugDbCounts::default(),
                api_query: ApiQueryDebugCounts {
                    limit: requested_limit,
                    ..ApiQueryDebugCounts::default()
                },
                visibility: VisibilityDebugCounts::default(),
                latest: LatestDebugCounts::default(),
                final_events_v2: FinalEventsDebugCounts::default(),
                latest_vs_history: Vec::new(),
                final_events_projection: FinalEventsProjectionDebug::default(),
                error: Some("bad_request".to_string()),
            };
        }
    };
    let Some(store) = state.contract_whale_store() else {
        return ContractEventDebugCountsResponse {
            symbol,
            range,
            generated_at: generated_at_ms.to_string(),
            db: DebugDbCounts::default(),
            api_query: ApiQueryDebugCounts {
                limit: requested_limit,
                ..ApiQueryDebugCounts::default()
            },
            visibility: VisibilityDebugCounts::default(),
            latest: LatestDebugCounts::default(),
            final_events_v2: FinalEventsDebugCounts::default(),
            latest_vs_history: Vec::new(),
            final_events_projection: FinalEventsProjectionDebug::default(),
            error: Some("query_failed".to_string()),
        };
    };

    let db = db_debug_counts(&store, &symbol, history_query.from_ts, history_query.to_ts)
        .unwrap_or_default();
    let db_contract_whale_signals_btc_24h = db.contract_whale_signals_btc_24h.max(0) as usize;
    let raw_items = store
        .query_contract_whale_signals(&history_query)
        .unwrap_or_default();
    let projected = project_contract_event_candidates(
        raw_items.clone(),
        VolumeDisplayContext::ContractEventStream,
        Some(&store),
    );
    let visibility = visibility_debug_counts(&projected);
    let visible_events = projected
        .iter()
        .filter(|candidate| candidate.is_visible)
        .map(|candidate| candidate.event.clone())
        .collect::<Vec<_>>();
    let final_counts = FinalEventsDebugCounts {
        active_count: visible_events
            .iter()
            .filter(|event| event.status.eq_ignore_ascii_case("active"))
            .count(),
        closed_count: visible_events
            .iter()
            .filter(|event| event.status.eq_ignore_ascii_case("closed"))
            .count(),
    };
    let final_active_count = final_counts.active_count;
    let final_closed_count = final_counts.closed_count;

    let latest_raw = store
        .query_contract_whale_signals(&ContractWhaleSignalQuery {
            symbol: Some(symbol.clone()),
            limit: 50,
            ..ContractWhaleSignalQuery::default()
        })
        .unwrap_or_default();
    let latest_response = build_contract_whale_items_response(
        latest_raw,
        &symbol,
        50,
        state.config().contract_whale_monitor.enabled,
        state.config().contract_whale_monitor.dry_run,
        BTreeMap::new(),
        ContractWhaleTrend60s::default(),
    );

    ContractEventDebugCountsResponse {
        symbol: symbol.clone(),
        range: range.clone(),
        generated_at: generated_at_ms.to_string(),
        db,
        api_query: ApiQueryDebugCounts {
            matched_before_filter: db_contract_whale_signals_btc_24h,
            matched_after_symbol_filter: db_contract_whale_signals_btc_24h,
            matched_after_range_filter: raw_items.len(),
            matched_after_severity_filter: history_query.severity.map(|_| raw_items.len()),
            matched_after_window_filter: history_query.window_sec.map(|_| raw_items.len()),
            matched_after_direction_filter: history_query.direction.map(|_| raw_items.len()),
            returned_items: projected
                .iter()
                .filter(|candidate| candidate.is_visible)
                .count(),
            limit: requested_limit,
        },
        visibility,
        latest: LatestDebugCounts {
            latest_count: latest_response.items.len(),
            latest_symbols: latest_response
                .items
                .iter()
                .map(|item| item.symbol.clone())
                .collect(),
        },
        final_events_v2: final_counts,
        latest_vs_history: latest_vs_history(
            &latest_response.items,
            &projected,
            history_query.from_ts,
            history_query.to_ts,
        ),
        final_events_projection: FinalEventsProjectionDebug {
            source: "contract_whale_signals".to_string(),
            raw_signals: raw_items.len(),
            after_filter: projected
                .iter()
                .filter(|candidate| candidate.is_visible)
                .count(),
            merged_events: visible_events.len(),
            active: final_active_count,
            closed: final_closed_count,
            range,
        },
        error: None,
    }
}

/// Producer-side subscription uses the same grouping, turnover and quality
/// projection as the event tape. Calling the HTTP/read projection never enqueues.
pub(crate) fn visible_contract_event_tape_signals(
    store: &SqliteStore,
    symbol: &str,
    new_after_ms: i64,
) -> anyhow::Result<Vec<ContractWhaleSignal>> {
    // This synchronous projection owns one private autocommit read lease.
    // Reads retain their order and see later commits; subsequent delivery
    // checks and outbox writes in the caller still use its original store.
    let batch = store.for_maintenance_read_batch();
    let store = &batch;
    let raw = store.query_contract_whale_signals(&ContractWhaleSignalQuery {
        symbol: Some(symbol.to_string()),
        from_ts: Some(new_after_ms.saturating_add(1)),
        limit: 1_000,
        ..Default::default()
    })?;
    let mut events = project_contract_event_candidates(
        raw,
        VolumeDisplayContext::ContractEventStream,
        Some(store),
    )
    .into_iter()
    .map(contract_event_from_candidate)
    .collect::<Vec<_>>();
    decorate_v3_impact_grades(Some(store), &mut events);
    Ok(events
        .into_iter()
        .filter(|item| item.is_visible)
        .map(|item| item.final_event.source_signal)
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct GradeLookupKey {
    version: String,
    symbol: String,
    original_id: String,
    lifecycle_id: String,
    merged_aliases: Vec<String>,
    window_sec: u64,
    threshold_profile: String,
}

impl GradeLookupKey {
    fn new(signal: &ContractWhaleSignal, version: &str) -> Self {
        Self {
            version: version.to_string(),
            symbol: signal.symbol.clone(),
            original_id: signal.id.trim().to_string(),
            lifecycle_id: signal.event_lifecycle.event_id.trim().to_string(),
            merged_aliases: signal
                .merged_from
                .iter()
                .map(|id| id.trim())
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            window_sec: signal.window_sec,
            threshold_profile: match signal.threshold_profile.trim() {
                "" => "default".to_string(),
                value => value.to_string(),
            },
        }
    }
}

#[derive(Default)]
struct ProjectionStageMetrics {
    history_ms: u128,
    merge_lifecycle_flow_ms: u128,
    signal_grade_ms: u128,
    final_build_ms: u128,
    final_grade_behavior_ms: u128,
    v4_forecast_ms: u128,
    raw_signals: usize,
    candidates: usize,
    flow_ranges: usize,
    hits: usize,
    misses: usize,
    unavailable: usize,
    grade_resolver_errors: usize,
}

#[derive(Default)]
struct RequestGradeAssessments {
    positive: BTreeMap<GradeLookupKey, ContractEventImpactAssessment>,
    stats: ProjectionStageMetrics,
}

impl RequestGradeAssessments {
    fn resolve_with<F>(
        &mut self,
        signal: &ContractWhaleSignal,
        version: &str,
        resolver: &mut F,
    ) -> Option<ContractEventImpactAssessment>
    where
        F: FnMut(
            &ContractWhaleSignal,
            &str,
        ) -> anyhow::Result<Option<ContractEventImpactAssessment>>,
    {
        let key = GradeLookupKey::new(signal, version);
        if let Some(value) = self.positive.get(&key) {
            self.stats.hits += 1;
            return Some(value.clone());
        }
        self.stats.misses += 1;
        match resolver(signal, version) {
            Ok(Some(value)) => {
                self.positive.insert(key, value.clone());
                Some(value)
            }
            Ok(None) => {
                self.stats.unavailable += 1;
                None
            }
            Err(_) => {
                self.stats.unavailable += 1;
                self.stats.grade_resolver_errors += 1;
                None
            }
        }
    }

    fn resolve(
        &mut self,
        repo: &ContractEventGradeRepo,
        signal: &ContractWhaleSignal,
        version: &str,
    ) -> Option<ContractEventImpactAssessment> {
        let version = canonical_grade_version(&signal.symbol, version);
        self.resolve_with(signal, &version, &mut |signal, version| {
            repo.get_assessment_for_signal(signal, version)
        })
    }

    fn record(&self, route: &'static str, total_ms: u128, result_state: &'static str) {
        tracing::info!(
            route,
            result_state,
            total_ms,
            history_ms = self.stats.history_ms,
            merge_lifecycle_flow_ms = self.stats.merge_lifecycle_flow_ms,
            signal_grade_ms = self.stats.signal_grade_ms,
            final_build_ms = self.stats.final_build_ms,
            final_grade_behavior_ms = self.stats.final_grade_behavior_ms,
            v4_forecast_ms = self.stats.v4_forecast_ms,
            raw_signals = self.stats.raw_signals,
            candidates = self.stats.candidates,
            flow_ranges = self.stats.flow_ranges,
            grade_lookups = self.stats.misses,
            grade_hits = self.stats.hits,
            grade_unavailable = self.stats.unavailable,
            grade_resolver_errors = self.stats.grade_resolver_errors,
            "contract event projection stages"
        );
    }
}

fn project_contract_event_candidates(
    raw_items: Vec<ContractWhaleSignal>,
    context: VolumeDisplayContext,
    store: Option<&SqliteStore>,
) -> Vec<ContractEventCandidate> {
    project_contract_event_candidates_with_assessments(
        raw_items,
        context,
        store,
        &mut RequestGradeAssessments::default(),
    )
}

fn project_contract_event_candidates_with_assessments(
    raw_items: Vec<ContractWhaleSignal>,
    context: VolumeDisplayContext,
    store: Option<&SqliteStore>,
    request: &mut RequestGradeAssessments,
) -> Vec<ContractEventCandidate> {
    request.stats.raw_signals += raw_items.len();
    if raw_items.is_empty() {
        return Vec::new();
    }
    let merge_started = Instant::now();
    let mut items = merge_contract_whale_signals(raw_items);
    decorate_price_deviation_signals(
        &mut items,
        None,
        contract_whale_runtime_config()
            .toxic_order
            .max_price_deviation_pct,
    );
    items = apply_contract_whale_event_lifecycle(
        items,
        ContractWhaleLifecycleClock::Live { now_ms: now_ms() },
    );
    if let Some(store) = store {
        let mut ranges_by_symbol = BTreeMap::<String, Vec<(i64, i64)>>::new();
        for signal in &items {
            let start_ts = lifecycle_raw_start_ts(signal);
            let end_ts = signal.event_lifecycle.last_update_time.max(signal.ts);
            ranges_by_symbol
                .entry(signal.symbol.to_ascii_uppercase())
                .or_default()
                .push((start_ts, end_ts));
        }
        let mut buckets = Vec::new();
        let mut failed_symbols = BTreeSet::new();
        for (symbol, ranges) in coalesce_lifecycle_flow_ranges(ranges_by_symbol) {
            for (from_ts, to_ts) in ranges {
                request.stats.flow_ranges += 1;
                match store.list_contract_flow_buckets_between(&symbol, from_ts, to_ts) {
                    Ok(mut symbol_buckets) => buckets.append(&mut symbol_buckets),
                    Err(error) => {
                        tracing::warn!(
                            symbol = %symbol,
                            from_ts,
                            to_ts,
                            error = %error,
                            "contract lifecycle raw-flow range query failed"
                        );
                        failed_symbols.insert(symbol.clone());
                        break;
                    }
                }
            }
        }
        enrich_lifecycle_unique_turnover(&mut items, &buckets, &failed_symbols);
    }
    items = decorate_contract_whale_event_quality(items);
    request.stats.merge_lifecycle_flow_ms += merge_started.elapsed().as_millis();
    // Grouping may choose a different window/representative. Resolve canonical
    // persisted evidence again before either API or producer visibility checks.
    decorate_v3_signal_grades_with_assessments(store, &mut items, request);
    let final_build_started = Instant::now();
    if let Some(store) = store {
        decorate_contract_whale_oi_contexts(store, &mut items);
    }
    apply_contract_whale_signal_clusters(&mut items);
    apply_contract_whale_trajectories(&mut items);
    items.sort_by(|left, right| {
        right
            .ts
            .cmp(&left.ts)
            .then_with(|| right.severity.rank().cmp(&left.severity.rank()))
            .then_with(|| right.score.cmp(&left.score))
    });
    let final_events = build_final_events_from_contract_whale_signals(&items, context);
    request.stats.final_build_ms += final_build_started.elapsed().as_millis();
    request.stats.candidates += items.len();
    items
        .into_iter()
        .zip(final_events)
        .map(|(signal, event)| {
            let (is_visible, hidden_reason, hidden_detail) =
                visibility_metadata(&signal, event.display_volume_btc);
            ContractEventCandidate {
                event,
                is_visible,
                hidden_reason,
                hidden_detail,
            }
        })
        .collect()
}

fn coalesce_lifecycle_flow_ranges(
    mut ranges_by_symbol: BTreeMap<String, Vec<(i64, i64)>>,
) -> BTreeMap<String, Vec<(i64, i64)>> {
    for ranges in ranges_by_symbol.values_mut() {
        for range in ranges.iter_mut() {
            if range.0 > range.1 {
                std::mem::swap(&mut range.0, &mut range.1);
            }
        }
        ranges.sort_unstable_by_key(|range| (range.0, range.1));

        let mut merged = Vec::<(i64, i64)>::with_capacity(ranges.len());
        for (start_ts, end_ts) in ranges.drain(..) {
            match merged.last_mut() {
                Some(current) if start_ts <= current.1.saturating_add(1_000) => {
                    current.1 = current.1.max(end_ts);
                }
                _ => merged.push((start_ts, end_ts)),
            }
        }
        *ranges = merged;
    }
    ranges_by_symbol
}

fn visibility_metadata(
    signal: &ContractWhaleSignal,
    display_volume_btc: f64,
) -> (bool, Option<String>, Option<String>) {
    let hidden = crate::contract_whale_monitor::discord::contract_event_hidden_reason(
        signal,
        display_volume_btc,
    );
    if hidden.is_none() {
        return (true, None, None);
    }
    if signal.price_deviation_filtered {
        let detail = signal
            .price_deviation_pct
            .map(|value| format!("price deviation {:.2}% > max 5%", value))
            .or_else(|| Some("price deviation exceeded configured max".to_string()));
        return (false, Some("price_deviation_gt_5pct".to_string()), detail);
    }
    if hidden == Some("bad_quality") {
        let detail = if signal.event_quality.false_event_flags.is_empty() {
            format!(
                "quality score {:.2} <= publish threshold",
                signal.event_quality.quality_score
            )
        } else {
            format!(
                "quality rejected: {}",
                signal.event_quality.false_event_flags.join(", ")
            )
        };
        return (false, Some("bad_quality".to_string()), Some(detail));
    }
    if !meets_contract_whale_display_total_volume(&signal.symbol, display_volume_btc) {
        let unit = if signal.quantity_unit.trim().is_empty() {
            signal.symbol.as_str()
        } else {
            signal.quantity_unit.as_str()
        };
        let detail = contract_whale_min_display_total_volume_btc(&signal.symbol).map(|threshold| {
            format!(
                "total volume {:.2} {unit} < display threshold {:.2} {unit}",
                display_volume_btc, threshold
            )
        });
        return (
            false,
            Some("below_display_volume_threshold".to_string()),
            detail,
        );
    }
    (false, hidden.map(str::to_owned), hidden.map(str::to_owned))
}

fn visibility_debug_counts(candidates: &[ContractEventCandidate]) -> VisibilityDebugCounts {
    let mut counts = VisibilityDebugCounts::default();
    for candidate in candidates {
        if candidate.is_visible {
            counts.visible_count += 1;
            continue;
        }
        counts.hidden_count += 1;
        match candidate.hidden_reason.as_deref() {
            Some("price_deviation_gt_5pct") => counts.hidden_reasons.price_deviation_gt_5pct += 1,
            Some("missing_price") => counts.hidden_reasons.missing_price += 1,
            Some("bad_quality") => counts.hidden_reasons.bad_quality += 1,
            Some("disabled_monitor") => counts.hidden_reasons.disabled_monitor += 1,
            _ => counts.hidden_reasons.unknown += 1,
        }
    }
    counts
}

fn latest_vs_history(
    latest_items: &[ContractWhaleSignal],
    projected: &[ContractEventCandidate],
    from_ts: Option<i64>,
    to_ts: Option<i64>,
) -> Vec<LatestVsHistoryEntry> {
    latest_items
        .iter()
        .map(|item| {
            let latest_event_id = if item.event_lifecycle.event_id.is_empty() {
                item.id.clone()
            } else {
                item.event_lifecycle.event_id.clone()
            };
            let matching_candidate = projected.iter().find(|candidate| {
                candidate.event.event_id == latest_event_id
                    || candidate.event.source_signal.id == item.id
                    || candidate
                        .event
                        .source_signal_ids
                        .iter()
                        .any(|id| id == &item.id)
            });
            if let Some(candidate) = matching_candidate {
                return LatestVsHistoryEntry {
                    latest_event_id,
                    symbol: item.symbol.clone(),
                    ts: item.ts,
                    exists_in_history: candidate.is_visible,
                    history_event_id: Some(candidate.event.event_id.clone()),
                    not_in_history_reason: if candidate.is_visible {
                        None
                    } else {
                        candidate.hidden_reason.clone()
                    },
                };
            }

            let not_in_history_reason = if from_ts.is_some_and(|from_ts| item.ts < from_ts)
                || to_ts.is_some_and(|to_ts| item.ts > to_ts)
            {
                Some("outside_requested_range".to_string())
            } else {
                Some("latest_snapshot_not_persisted_yet".to_string())
            };
            LatestVsHistoryEntry {
                latest_event_id,
                symbol: item.symbol.clone(),
                ts: item.ts,
                exists_in_history: false,
                history_event_id: None,
                not_in_history_reason,
            }
        })
        .collect()
}

fn db_debug_counts(
    store: &SqliteStore,
    symbol: &str,
    from_ts: Option<i64>,
    to_ts: Option<i64>,
) -> anyhow::Result<DebugDbCounts> {
    let start_ts = from_ts.unwrap_or_else(|| now_ms() - 24 * 60 * 60 * 1000);
    let end_ts = to_ts.unwrap_or_else(now_ms);
    store.with_connection(|conn| {
        let total_24h = conn.query_row(
            "SELECT COUNT(*) FROM contract_whale_signals_history WHERE market_type = 'perp' AND ts >= ?1 AND ts <= ?2",
            [start_ts, end_ts],
            |row| row.get(0),
        )?;
        let symbol_24h = conn.query_row(
            "SELECT COUNT(*) FROM contract_whale_signals_history WHERE market_type = 'perp' AND symbol = ?1 AND ts >= ?2 AND ts <= ?3",
            rusqlite::params![symbol, start_ts, end_ts],
            |row| row.get(0),
        )?;
        let oldest_ts = conn.query_row(
            "SELECT MIN(ts) FROM contract_whale_signals_history WHERE market_type = 'perp' AND symbol = ?1 AND ts >= ?2 AND ts <= ?3",
            rusqlite::params![symbol, start_ts, end_ts],
            |row| row.get(0),
        )?;
        let newest_ts = conn.query_row(
            "SELECT MAX(ts) FROM contract_whale_signals_history WHERE market_type = 'perp' AND symbol = ?1 AND ts >= ?2 AND ts <= ?3",
            rusqlite::params![symbol, start_ts, end_ts],
            |row| row.get(0),
        )?;
        Ok(DebugDbCounts {
            contract_whale_signals_total_24h: total_24h,
            contract_whale_signals_btc_24h: symbol_24h,
            oldest_ts,
            newest_ts,
        })
    })
}

fn contract_event_from_candidate(candidate: ContractEventCandidate) -> ContractEventItem {
    let event = candidate.event;
    let source_signal = &event.source_signal;
    let exchange_spot_count = source_signal.active_sources.spot.len();
    let exchange_contract_count = source_signal.active_sources.contract.len();
    let severity_key = severity_key(source_signal.severity);
    let direction_key = direction_key(source_signal.direction);
    let impact_level = source_signal
        .impact_level
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_ascii_uppercase());
    let impact_permanent = source_signal
        .impact_grade_state
        .as_deref()
        .is_some_and(|state| state.eq_ignore_ascii_case("confirmed"))
        && matches!(impact_level.as_deref(), Some("A") | Some("S"));
    let is_retention_protected = impact_permanent;
    let retention_reason = if impact_permanent && impact_level.as_deref() == Some("S") {
        Some("confirmed_v3_impact_s".to_string())
    } else if impact_permanent && impact_level.as_deref() == Some("A") {
        Some("confirmed_v3_impact_a".to_string())
    } else {
        None
    };
    ContractEventItem {
        event_id: event.event_id.clone(),
        source_signal_id: Some(source_signal.id.clone()),
        symbol: event.symbol.clone(),
        price: event.price,
        ts: event.end_time,
        status: event.status.clone(),
        signal_type: event.event_type.clone(),
        severity: severity_key.to_string(),
        window_sec: event.window_sec,
        volume_btc: event.volume,
        notional_usd: event.notional,
        net_volume_btc: event.net_volume,
        direction: direction_key.to_string(),
        net_direction: event.direction_bias.clone(),
        main_force_score: source_signal.main_force_score,
        exchange_spot_count,
        exchange_contract_count,
        source: "contract_whale_signals".to_string(),
        is_retention_protected,
        retention_reason,
        is_visible: candidate.is_visible,
        hidden_reason: candidate.hidden_reason,
        hidden_detail: candidate.hidden_detail,
        final_event: event,
    }
}

fn decorate_v3_impact_grades(store: Option<&SqliteStore>, items: &mut [ContractEventItem]) {
    decorate_v3_impact_grades_with_assessments(
        store,
        items,
        &mut RequestGradeAssessments::default(),
    );
}

fn decorate_v3_impact_grades_with_assessments(
    store: Option<&SqliteStore>,
    items: &mut [ContractEventItem],
    request: &mut RequestGradeAssessments,
) {
    let Some(store) = store else { return };
    let runtime_config = contract_whale_runtime_config();
    let grade_started = Instant::now();
    if runtime_config.impact_grade_v3.enabled {
        let repo = ContractEventGradeRepo::new(store.clone());
        let version = runtime_config.impact_grade_v3.grade_version;
        for item in items.iter_mut() {
            match request.resolve(&repo, &item.final_event.source_signal, &version) {
                Some(assessment) => {
                    apply_v3_grade_to_final_event(&mut item.final_event, &assessment);
                    apply_behavior_assessment(
                        &mut item.final_event,
                        Some(&assessment),
                        Some(store),
                    );
                }
                None => {
                    apply_v3_unavailable_grade(&mut item.final_event, &version);
                    apply_behavior_assessment(&mut item.final_event, None, Some(store));
                }
            }
        }
    }
    request.stats.final_grade_behavior_ms += grade_started.elapsed().as_millis();
    let forecast_started = Instant::now();
    let ids = items
        .iter()
        .flat_map(|item| {
            std::iter::once(item.final_event.event_id.as_str())
                .chain(std::iter::once(item.final_event.episode_id.as_str()))
                .chain(std::iter::once(item.final_event.source_signal.id.as_str()))
        })
        .collect::<Vec<_>>();
    let v42_forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
    ).unwrap_or_default();
    let v41_forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        crate::contract_whale_monitor::impact_forecast::CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
    ).unwrap_or_default();
    let v42_states = store
        .load_contract_whale_v4_decision_states(
            &ids,
            crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
        )
        .unwrap_or_default();
    let v41_states = store
        .load_contract_whale_v4_decision_states(
            &ids,
            crate::contract_whale_monitor::impact_forecast::CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
        )
        .unwrap_or_default();
    for item in items {
            let (visible, reason, detail) = visibility_metadata(&item.final_event.source_signal, item.final_event.display_volume_btc);
            item.is_visible = visible;
            item.hidden_reason = reason;
            item.hidden_detail = detail;
            let event = &mut item.final_event;
            let mut forecast = [
                event.event_id.as_str(),
                event.episode_id.as_str(),
                event.source_signal.id.as_str(),
            ]
            .iter()
            .find_map(|alias| v42_forecasts.get(*alias))
            .or_else(|| [
                event.event_id.as_str(),
                event.episode_id.as_str(),
                event.source_signal.id.as_str(),
            ].iter().find_map(|alias| v41_forecasts.get(*alias)))
            .cloned();
            if let Some(forecast) = forecast.as_mut() {
                if forecast.forecast_version == crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION {
                    apply_v4_decision_state(forecast, &v42_states);
                } else {
                    apply_v4_decision_state(forecast, &v41_states);
                }
            }
            event.multi_horizon_impact = forecast;
        }
    request.stats.v4_forecast_ms += forecast_started.elapsed().as_millis();
}

pub(crate) fn decorate_v3_final_events(store: Option<&SqliteStore>, items: &mut [FinalEvent]) {
    decorate_v3_final_events_with_assessments(
        store,
        items,
        &mut RequestGradeAssessments::default(),
    );
}

fn decorate_v3_final_events_with_assessments(
    store: Option<&SqliteStore>,
    items: &mut [FinalEvent],
    request: &mut RequestGradeAssessments,
) {
    let Some(store) = store else { return };
    let runtime_config = contract_whale_runtime_config();
    let grade_started = Instant::now();
    if runtime_config.impact_grade_v3.enabled {
        let repo = ContractEventGradeRepo::new(store.clone());
        let version = runtime_config.impact_grade_v3.grade_version;
        for item in items.iter_mut() {
            match request.resolve(&repo, &item.source_signal, &version) {
                Some(assessment) => {
                    apply_v3_grade_to_final_event(item, &assessment);
                    apply_behavior_assessment(item, Some(&assessment), Some(store));
                }
                None => {
                    apply_v3_unavailable_grade(item, &version);
                    apply_behavior_assessment(item, None, Some(store));
                }
            }
        }
    }
    request.stats.final_grade_behavior_ms += grade_started.elapsed().as_millis();
    let forecast_started = Instant::now();
    decorate_v4_impact_forecasts(store, items);
    request.stats.v4_forecast_ms += forecast_started.elapsed().as_millis();
}

/// Batch-decorate the event projection. Forecasts are persisted event-owned
/// snapshots; the API prefers the V4.2 hybrid payload and falls back to V4.1
/// for legacy rows. It never computes a page-relative rating or performs one
/// page-relative rating or performs one query per event.
pub(crate) fn decorate_v4_impact_forecasts(store: &SqliteStore, items: &mut [FinalEvent]) {
    let ids = items
        .iter()
        .flat_map(|item| {
            std::iter::once(item.event_id.as_str())
                .chain(std::iter::once(item.episode_id.as_str()))
                .chain(std::iter::once(
                    item.source_signal.event_lifecycle.event_id.as_str(),
                ))
                .chain(std::iter::once(item.source_signal.id.as_str()))
                .chain(item.source_signal.merged_from.iter().map(String::as_str))
        })
        .collect::<Vec<_>>();
    let v42_forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
    ).unwrap_or_default();
    let v41_forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        crate::contract_whale_monitor::impact_forecast::CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
    ).unwrap_or_default();
    let v42_states = store
        .load_contract_whale_v4_decision_states(
            &ids,
            crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
        )
        .unwrap_or_default();
    let v41_states = store
        .load_contract_whale_v4_decision_states(
            &ids,
            crate::contract_whale_monitor::impact_forecast::CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
        )
        .unwrap_or_default();
    for item in items {
        let aliases = [
            item.event_id.as_str(),
            item.episode_id.as_str(),
            item.source_signal.event_lifecycle.event_id.as_str(),
            item.source_signal.id.as_str(),
        ];
        let mut forecast = aliases.iter()
            .find_map(|alias| v42_forecasts.get(*alias))
            .or_else(|| aliases.iter().find_map(|alias| v41_forecasts.get(*alias)))
            .cloned();
        if let Some(forecast) = forecast.as_mut() {
            if forecast.forecast_version == crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION {
                apply_v4_decision_state(forecast, &v42_states);
            } else {
                apply_v4_decision_state(forecast, &v41_states);
            }
        }
        item.multi_horizon_impact = forecast;
    }
}

/// Apply the persisted v3 assessment to legacy signal responses. This keeps
/// `/contract-whale/history` and the event projection on the same event-owned
/// grade instead of allowing either route to derive a page-relative badge.
pub(crate) fn decorate_v3_signal_grades(
    store: Option<&SqliteStore>,
    items: &mut [ContractWhaleSignal],
) {
    decorate_v3_signal_grades_with_assessments(
        store,
        items,
        &mut RequestGradeAssessments::default(),
    );
}

fn decorate_v3_signal_grades_with_assessments(
    store: Option<&SqliteStore>,
    items: &mut [ContractWhaleSignal],
    request: &mut RequestGradeAssessments,
) {
    let Some(store) = store else { return };
    let runtime_config = contract_whale_runtime_config();
    let grade_started = Instant::now();
    if runtime_config.impact_grade_v3.enabled {
        let repo = ContractEventGradeRepo::new(store.clone());
        let version = runtime_config.impact_grade_v3.grade_version;
        for signal in items.iter_mut() {
            let assessment = request.resolve(&repo, signal, &version);
            match assessment {
                Some(assessment) => apply_v3_grade_to_signal(signal, &assessment),
                None => {
                    crate::contract_whale_monitor::impact_grade::apply_unavailable_impact_assessment_to_signal(
                        signal,
                        &version,
                        "v3_assessment_unavailable",
                    );
                    reconcile_v3_delivery_projection(signal, None);
                }
            }
        }
    }
    request.stats.signal_grade_ms += grade_started.elapsed().as_millis();
    let forecast_started = Instant::now();
    decorate_v4_signal_impact_forecasts(&store, items);
    request.stats.v4_forecast_ms += forecast_started.elapsed().as_millis();
}

/// Attach the persisted V4.2 snapshot (falling back to V4.1) to raw signal responses as well as the
/// final-event projection. This keeps `/contract-whale/history`, latest, and
/// the event tape on one visible rating source.
pub(crate) fn decorate_v4_signal_impact_forecasts(
    store: &SqliteStore,
    items: &mut [ContractWhaleSignal],
) {
    let ids = items
        .iter()
        .flat_map(|signal| {
            std::iter::once(signal.event_lifecycle.event_id.as_str())
                .chain(std::iter::once(signal.id.as_str()))
                .chain(signal.merged_from.iter().map(String::as_str))
        })
        .filter(|id| !id.trim().is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let v42_forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
    ).unwrap_or_default();
    let v41_forecasts = store.load_contract_whale_impact_forecasts(
        &ids,
        crate::contract_whale_monitor::impact_forecast::CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
    ).unwrap_or_default();
    let v42_states = store
        .load_contract_whale_v4_decision_states(
            &ids,
            crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION,
        )
        .unwrap_or_default();
    let v41_states = store
        .load_contract_whale_v4_decision_states(
            &ids,
            crate::contract_whale_monitor::impact_forecast::CONTRACT_WHALE_IMPACT_FORECAST_VERSION,
        )
        .unwrap_or_default();
    for signal in items {
        let mut forecast = std::iter::once(signal.event_lifecycle.event_id.as_str())
            .chain(std::iter::once(signal.id.as_str()))
            .chain(signal.merged_from.iter().map(String::as_str))
            .find_map(|alias| v42_forecasts.get(alias))
            .or_else(|| std::iter::once(signal.event_lifecycle.event_id.as_str())
                .chain(std::iter::once(signal.id.as_str()))
                .chain(signal.merged_from.iter().map(String::as_str))
                .find_map(|alias| v41_forecasts.get(alias)))
            .cloned();
        if let Some(forecast) = forecast.as_mut() {
            if forecast.forecast_version == crate::contract_whale_monitor::impact_v4_2::CONTRACT_WHALE_IMPACT_FORECAST_V4_2_VERSION {
                apply_v4_decision_state(forecast, &v42_states);
            } else {
                apply_v4_decision_state(forecast, &v41_states);
            }
        }
        signal.multi_horizon_impact = forecast;
    }
}

fn apply_v4_decision_state(
    forecast: &mut ContractWhaleMultiHorizonImpactForecast,
    states: &BTreeMap<String, crate::contract_whale_monitor::impact_forecast::ContractWhaleV4DecisionState>,
) {
    if let Some(state) = [forecast.event_id.as_str(), forecast.episode_id.as_str()]
        .iter()
        .find_map(|alias| states.get(*alias))
    {
        forecast.decision_state = state.state.clone();
        forecast.trade_plan.state = state.state.clone();
    }
}

fn apply_v3_grade_to_signal(
    signal: &mut ContractWhaleSignal,
    assessment: &crate::contract_whale_monitor::impact_grade::ContractEventImpactAssessment,
) {
    crate::contract_whale_monitor::impact_grade::apply_impact_assessment_to_signal(
        signal, assessment,
    );
    reconcile_v3_delivery_projection(signal, Some(assessment));
}

/// Reads may close a stale eligibility claim, but must never enqueue a delivery
/// or turn a newly regraded historical event into a pending notification.
fn reconcile_v3_delivery_projection(
    signal: &mut ContractWhaleSignal,
    assessment: Option<&crate::contract_whale_monitor::impact_grade::ContractEventImpactAssessment>,
) {
    if signal.discord_sent {
        return;
    }
    if crate::contract_whale_monitor::discord_notifier::c_grade_is_display_only(signal) {
        signal.discord_eligible = false;
        signal.discord_would_send = false;
        signal.discord_reason = "c_grade_display_only".into();
        return;
    }
    if crate::contract_whale_monitor::config::contract_whale_runtime_config()
            .discord
            .event_tape_push_enabled
        || signal.discord_reason == "event_tape_visible"
    {
        return;
    }
    let reason = if signal.sustained_flow.is_some() {
        Some("sustained_candidate_display_only")
    } else {
        match assessment {
            None => Some("v3_assessment_unavailable"),
            Some(value)
                if !crate::contract_whale_monitor::discord_gate::impact_grade_v3_discord_eligible(value) =>
            {
                Some("v3_grade_not_confirmed")
            }
            Some(_) => None,
        }
    };
    if let Some(reason) = reason {
        signal.discord_eligible = false;
        signal.discord_would_send = false;
        signal.discord_reason = reason.to_string();
    }
}

fn apply_v3_unavailable_grade(event: &mut FinalEvent, version: &str) {
    let version = canonical_grade_version(&event.source_signal.symbol, version);
    crate::contract_whale_monitor::impact_grade::apply_unavailable_impact_assessment_to_signal(
        &mut event.source_signal, &version, "v3_assessment_unavailable",
    );
    reconcile_v3_delivery_projection(&mut event.source_signal, None);
    event.impact_level = "UNRATED".to_string();
    event.impact_grade = "UNRATED".to_string();
    event.impact_grade_state = "evidence_insufficient".to_string();
    event.assessment_status = "assessment_pending".to_string();
    event.impact_grade_version = Some(version.to_string());
    event.impact_evidence = None;
    event.impact_reason_codes = vec![
        "v3_assessment_unavailable".to_string(),
        "legacy_grade_not_authoritative".to_string(),
    ];
    event.signal_level = "N/A".to_string();
    event.signal_label = "RATING PENDING".to_string();
    event.normalized_strength = "PENDING".to_string();
    event.z_score = 0.0;
    event.percentile = 0.0;
    event.impact_score = 0.0;
    event.normalized_score = 0.0;
}

fn apply_behavior_assessment(
    event: &mut FinalEvent,
    impact: Option<&crate::contract_whale_monitor::impact_grade::ContractEventImpactAssessment>,
    store: Option<&SqliteStore>,
) {
    let mut behavior = build_detection_behavior(&event.source_signal, impact, now_ms());
    let aliases = [
        event.event_id.as_str(),
        event.episode_id.as_str(),
        event.source_signal.id.as_str(),
    ];
    if let Some(outcome) = store
        .and_then(|store| {
            store
                .latest_contract_whale_outcome_markouts(
                    crate::contract_whale_monitor::outcome_calibration::CONTRACT_WHALE_OUTCOME_VERSION,
                    &aliases,
                )
                .ok()
        })
        .flatten()
    {
        behavior = apply_post_event_validation(
            behavior,
            &[
                ("30s".to_string(), outcome.markout_30s_bps),
                ("2m".to_string(), outcome.markout_2m_bps),
                ("5m".to_string(), outcome.markout_5m_bps),
            ],
            outcome.evaluated_at,
        );
    }
    debug_assert_eq!(behavior.behavior_version, CONTRACT_WHALE_BEHAVIOR_VERSION);
    event.behavior_assessment = Some(behavior);
}

fn apply_v3_unavailable_status(event: &mut FinalEvent, status: &str, reason: &str) {
    event.assessment_status = status.to_string();
    event.signal_label = match status {
        "baseline_warming_up" => "BASELINE WARMING UP",
        "historical_baseline_unavailable" => "HISTORICAL BASELINE UNAVAILABLE",
        "evidence_missing" => "EVIDENCE MISSING",
        "assessment_failed" => "RATING ERROR",
        _ if reason == "v3_assessment_unavailable" => "RATING PENDING",
        _ => "RATING UNAVAILABLE",
    }
    .to_string();
}

fn apply_v3_grade_to_final_event(
    event: &mut FinalEvent,
    assessment: &crate::contract_whale_monitor::impact_grade::ContractEventImpactAssessment,
) {
    if assessment.status != crate::contract_whale_monitor::impact_grade::AssessmentStatus::Graded
        && assessment.state != crate::contract_whale_monitor::impact_grade::ImpactGradeState::Provisional {
        apply_v3_unavailable_grade(event, &assessment.grade_version);
        apply_v3_grade_to_signal(&mut event.source_signal, assessment);
        event.impact_reason_codes = assessment.reason_codes.clone();
        event.assessment_status = assessment.status.as_str().to_string();
        if let Some(reason) = assessment.reason_codes.first() {
            apply_v3_unavailable_status(event, assessment.status.as_str(), reason);
        }
        event.impact_evidence = serde_json::to_value(&assessment.evidence).ok();
        return;
    }
    apply_v3_grade_to_signal(&mut event.source_signal, assessment);
    let grade = serde_json::to_string(&assessment.grade)
        .unwrap_or_else(|_| "\"C\"".to_string())
        .trim_matches('"')
        .to_string();
    event.impact_level = grade.clone();
    event.impact_grade = grade.clone();
    event.impact_grade_state = serde_json::to_string(&assessment.state)
        .unwrap_or_else(|_| "\"evidence_insufficient\"".to_string())
        .trim_matches('"')
        .to_string();
    event.impact_grade_version = Some(assessment.grade_version.clone());
    event.impact_reason_codes = assessment.reason_codes.clone();
    event.assessment_status = assessment.status.as_str().to_string();
    event.impact_evidence = serde_json::to_value(&assessment.evidence).ok();
    event.signal_level = match grade.as_str() {
        "S" => "S",
        "A" => "L3",
        "B" => "L2",
        _ => "L1",
    }
    .to_string();
    event.signal_label = match grade.as_str() {
        "S" => "SHOCK IMPACT EVENT",
        "A" => "HIGH IMPACT EVENT",
        "B" => "MEDIUM IMPACT EVENT",
        _ => "LOW IMPACT EVENT",
    }
    .to_string();
    event.normalized_strength = match grade.as_str() {
        "S" => "EXTREME",
        "A" => "HIGH",
        "B" => "MEDIUM",
        _ => "LOW",
    }
    .to_string();
    event.z_score = assessment.evidence.robust_z.unwrap_or(0.0);
    event.percentile = assessment.evidence.robust_percentile.unwrap_or(0.0);
    event.impact_score = event.source_signal.impact_score.unwrap_or_default();
    event.normalized_score = event.impact_score.clamp(0.0, 1.0);
    event.signal_label = event.source_signal.signal_label.clone().unwrap_or_default();
}

fn severity_key(severity: ContractWhaleSeverity) -> &'static str {
    match severity {
        ContractWhaleSeverity::Calm => "calm",
        ContractWhaleSeverity::Medium => "medium",
        ContractWhaleSeverity::High => "high",
        ContractWhaleSeverity::Critical => "critical",
        ContractWhaleSeverity::S => "s",
    }
}

fn direction_key(direction: ContractWhaleDirection) -> &'static str {
    match direction {
        ContractWhaleDirection::Buy => "buy",
        ContractWhaleDirection::Sell => "sell",
        ContractWhaleDirection::Absorption => "absorption",
        ContractWhaleDirection::Suppression => "suppression",
    }
}

fn parse_requested_limit(
    value: Option<&str>,
    default: usize,
    max: usize,
) -> Result<usize, (StatusCode, Json<serde_json::Value>)> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(default);
    };
    let parsed = value
        .parse::<usize>()
        .map_err(|_| bad_request("limit_invalid"))?;
    Ok(parsed.clamp(1, max))
}

fn parse_include_hidden(
    value: Option<&str>,
) -> Result<bool, (StatusCode, Json<serde_json::Value>)> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(false),
        Some("true") | Some("1") => Ok(true),
        Some("false") | Some("0") => Ok(false),
        Some(_) => Err(bad_request("include_hidden_invalid")),
    }
}

fn parse_include_source_signal(
    value: Option<&str>,
) -> Result<bool, (StatusCode, Json<serde_json::Value>)> {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        None => Ok(false),
        Some("true") | Some("1") => Ok(true),
        Some("false") | Some("0") => Ok(false),
        Some(_) => Err(bad_request("include_source_signal_invalid")),
    }
}

fn normalize_status_filter(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("all"))
        .map(|value| value.to_ascii_lowercase())
}

fn status_matches(filter: Option<&str>, actual: &str) -> bool {
    match filter {
        Some("active") => actual.eq_ignore_ascii_case("active"),
        Some("closed") => actual.eq_ignore_ascii_case("closed"),
        _ => true,
    }
}

fn retention_tables(
    store: SqliteStore,
    flow_days: i64,
    signal_days: i64,
) -> anyhow::Result<ContractRetentionTables> {
    let now_ms = now_ms();
    let flow_cutoff = now_ms.saturating_sub(flow_days.max(1) * 24 * 60 * 60 * 1000);
    let signal_cutoff = now_ms.saturating_sub(signal_days.max(1) * 24 * 60 * 60 * 1000);
    store.with_connection(|conn| {
        let contract_flow_1s = RetentionTableStats {
            oldest_ts: query_min_ts(conn, "contract_flow_1s", "ts_bucket")?,
            newest_ts: query_max_ts(conn, "contract_flow_1s", "ts_bucket")?,
            row_count: Some(query_count(conn, "contract_flow_1s")?),
            rows_older_than_retention: Some(query_older_than(
                conn,
                "contract_flow_1s",
                "ts_bucket",
                flow_cutoff,
            )?),
            protected_impact_a_s_count: None,
            has_retention_cleanup: None,
            reason: None,
        };
        let contract_whale_signals = RetentionTableStats {
            oldest_ts: query_min_ts(conn, "contract_whale_signals_history", "ts")?,
            newest_ts: query_max_ts(conn, "contract_whale_signals_history", "ts")?,
            row_count: Some(query_count(conn, "contract_whale_signals_history")?),
            rows_older_than_retention: Some(query_older_than(
                conn,
                "contract_whale_signals_history",
                "ts",
                signal_cutoff,
            )?),
            protected_impact_a_s_count: Some(conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_signals_history s
                  WHERE EXISTS (
                    SELECT 1 FROM contract_event_impact_grades g
                     WHERE g.event_id IN (s.signal_id, COALESCE(NULLIF(json_extract(s.payload_json, '$.eventLifecycle.eventId'), ''), s.signal_id))
                       AND g.grade_version IN (?1, ?1 || '_btc_behavior_v1', ?1 || '_volume_timeframe_v1')
                       AND g.state = 'confirmed'
                       AND g.grade IN ('A', 'S')
                  )",
                [contract_whale_runtime_config()
                    .impact_grade_v3
                    .grade_version],
                |row| row.get(0),
            )?),
            has_retention_cleanup: None,
            reason: None,
        };
        let main_force_events = RetentionTableStats {
            oldest_ts: query_min_ts(conn, "main_force_events", "started_at")?,
            newest_ts: query_max_ts(conn, "main_force_events", "started_at")?,
            row_count: Some(query_count(conn, "main_force_events")?),
            rows_older_than_retention: None,
            protected_impact_a_s_count: None,
            has_retention_cleanup: Some(false),
            reason: None,
        };
        Ok(ContractRetentionTables {
            contract_flow_1s,
            contract_whale_signals,
            main_force_events,
        })
    })
}

fn unavailable_retention_tables(reason: &str) -> ContractRetentionTables {
    let empty = RetentionTableStats {
        oldest_ts: None,
        newest_ts: None,
        row_count: None,
        rows_older_than_retention: None,
        protected_impact_a_s_count: None,
        has_retention_cleanup: None,
        reason: Some(reason.to_string()),
    };
    ContractRetentionTables {
        contract_flow_1s: empty.clone(),
        contract_whale_signals: empty.clone(),
        main_force_events: empty,
    }
}

fn query_count(conn: &rusqlite::Connection, table: &str) -> rusqlite::Result<i64> {
    conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
        row.get(0)
    })
}

fn query_min_ts(
    conn: &rusqlite::Connection,
    table: &str,
    column: &str,
) -> rusqlite::Result<Option<i64>> {
    conn.query_row(&format!("SELECT MIN({column}) FROM {table}"), [], |row| {
        row.get(0)
    })
}

fn query_max_ts(
    conn: &rusqlite::Connection,
    table: &str,
    column: &str,
) -> rusqlite::Result<Option<i64>> {
    conn.query_row(&format!("SELECT MAX({column}) FROM {table}"), [], |row| {
        row.get(0)
    })
}

fn query_older_than(
    conn: &rusqlite::Connection,
    table: &str,
    column: &str,
    cutoff: i64,
) -> rusqlite::Result<i64> {
    conn.query_row(
        &format!("SELECT COUNT(*) FROM {table} WHERE {column} < ?1"),
        [cutoff],
        |row| row.get(0),
    )
}

pub(crate) fn internal_error(error: anyhow::Error) -> (StatusCode, Json<serde_json::Value>) {
    tracing::warn!(error = %error, "contract_event_route_failed");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": "internal_error",
            "reason": "contract_event_route_failed",
            "dataState": "degraded",
            "degraded": true,
            "errorCode": "contract_history_query_failed",
            "errorMessage": "历史事件查询暂时不可用",
            "servedAt": crate::normalizers::trade::now_ms(),
            "lastKnownDataAvailable": true,
            "readOnly": true,
            "executionEnabled": false,
        })),
    )
}

fn bad_request(reason: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({
            "error": "bad_request",
            "reason": reason,
            "readOnly": true,
            "executionEnabled": false
        })),
    )
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn causality_wire_final_events_stream_preserves_metadata_and_redacts_both_sources() {
        let mut signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id":"stream-wire-event","ts":1800000060000_i64,"symbol":"BTC","windowSec":60,
            "signalType":"aggressive_buy","direction":"buy","severity":"high","score":90,
            "totalVolumeBtc":400.0,"netVolumeBtc":20.0,"totalNotionalUsd":45000000.0,
            "dominance":0.05,"mainExchange":"binance","exchanges":[],"dataQuality":90,
            "discordEligible":false,"discordSent":false,"discordReason":"","finalResult":"",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false
        })).unwrap();
        let mut forecast=crate::contract_whale_monitor::impact_forecast::build_forecast(&signal,&[],&[],signal.ts);
        forecast.outcome_availability_policy.clear();
        forecast.reference_availability_policy.clear();
        forecast.impact_score=99.0;
        signal.multi_horizon_impact=Some(forecast);
        let event=FinalEvent::from_contract_signal(&signal);
        let mut top_only=event.clone();
        top_only.source_signal.multi_horizon_impact=None;
        let mut source_only=event.clone();
        source_only.multi_horizon_impact=None;
        let mut no_forecast=event.clone();
        no_forecast.multi_horizon_impact=None;
        no_forecast.source_signal.multi_horizon_impact=None;
        let page=super::FinalEventsV2Response {active:vec![event.clone(),top_only,source_only],closed:vec![no_forecast],
            data_state:"stale".into(),degraded:true,error_code:Some("source_stale".into()),
            last_known_data_available:true,next_cursor:Some("next".into()),has_more:true,
            limit:10,range:"24h".into(),server_time:4,last_event_ts:Some(3),max_event_ts:Some(3),
            generated_at:3,cache_age_sec:2,cache_ttl_sec:30,projection_lag_sec:1,timeline:Default::default()};
        let before=serde_json::to_value(&page).unwrap();
        let wire=serde_json::to_value(super::FinalEventsV2Wire(&page)).unwrap();
        assert_eq!(wire["dataState"],"stale");
        assert_eq!(wire["nextCursor"],"next");
        assert_eq!(wire["active"][0]["multiHorizonImpact"]["unavailableReason"],"historical_forecast_time_unverified");
        assert_eq!(wire["active"][0]["sourceSignal"]["multiHorizonImpact"]["status"],"unavailable");
        assert!(wire["active"][0]["multiHorizonImpact"].get("impactScore").is_none());
        assert_eq!(wire["active"][1]["multiHorizonImpact"]["status"],"unavailable");
        assert!(wire["active"][1]["sourceSignal"]["multiHorizonImpact"].is_null());
        assert!(wire["active"][2]["multiHorizonImpact"].is_null());
        assert_eq!(wire["active"][2]["sourceSignal"]["multiHorizonImpact"]["status"],"unavailable");
        assert!(wire["closed"][0]["multiHorizonImpact"].is_null());
        assert_eq!(serde_json::to_value(&page).unwrap(),before);
        let mut comparable=before;
        comparable["active"][0]["multiHorizonImpact"]=wire["active"][0]["multiHorizonImpact"].clone();
        comparable["active"][0]["sourceSignal"]["multiHorizonImpact"]=wire["active"][0]["sourceSignal"]["multiHorizonImpact"].clone();
        comparable["active"][1]["multiHorizonImpact"]=wire["active"][1]["multiHorizonImpact"].clone();
        comparable["active"][2]["sourceSignal"]["multiHorizonImpact"]=wire["active"][2]["sourceSignal"]["multiHorizonImpact"].clone();
        assert_eq!(wire,comparable);
        let response=axum::response::IntoResponse::into_response(axum::Json(super::FinalEventsV2Wire(&page)));
        assert_eq!(response.status(),axum::http::StatusCode::OK);
        let bytes=axum::body::to_bytes(response.into_body(),2*1024*1024).await.unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&bytes).unwrap(),wire);
        let history=crate::core_event::final_store::final_event_store::FinalEventStoreResponse {items:vec![event],count:1};
        let wire_history=serde_json::to_value(super::FinalEventStoreWire(&history)).unwrap();
        assert_eq!(wire_history["count"],1);
        assert_eq!(wire_history["items"][0]["sourceSignal"]["multiHorizonImpact"]["status"],"unavailable");
        assert_eq!(history.items[0].multi_horizon_impact.as_ref().unwrap().impact_score,99.0);
    }
    #[test]
    fn causality_wire_legacy_forecasts_are_redacted_at_both_event_and_source() {
        let original = serde_json::json!({"items":[{"impactLevel":"A","eventId":"event-1",
            "multiHorizonImpact":{"forecastVersion":"legacy","impactScore":99,"directionProbability":0.9,"tradePlan":{"eventHigh":12345}},
            "sourceSignal":{"id":"source-1","multiHorizonImpact":{"impactScore":88,"tradePlan":{"eventLow":54321}}}}]});
        let mut wire = original.clone();
        super::sanitize_forecasts_for_wire(&mut wire, &["items"]);
        let row = &wire["items"][0];
        assert_eq!(row["impactLevel"], "A");
        assert_eq!(row["eventId"], "event-1");
        for value in [&row["multiHorizonImpact"], &row["sourceSignal"]["multiHorizonImpact"]] {
            assert_eq!(value["status"], "unavailable");
            assert_eq!(value["unavailableReason"], "historical_forecast_time_unverified");
            assert!(value.get("impactScore").is_none());
            assert!(value.get("tradePlan").is_none());
        }
        assert_eq!(original["items"][0]["multiHorizonImpact"]["impactScore"], 99);
    }

    #[test]
    fn causality_wire_preserves_current_cohort_but_hides_unobserved_event_extrema() {
        let mut wire = serde_json::json!({"active":[{"multiHorizonImpact":{
            "outcomeAvailabilityPolicy":"evaluated_by_event_v1",
            "referenceAvailabilityPolicy":"received_by_event_v1",
            "impactScore":42,"confirmation":"derived price","invalidation":"derived price",
            "tradePlan":{"referencePrice":50000,"eventHigh":55555,"eventLow":44444,
                "eventVwap":50000,"structureHigh":52000,"confirmationPrice":55555,"invalidationPrice":44444},
            "horizons":[{"horizon":"15m","confirmationRule":"derived","invalidationRule":"derived"}]}}]});
        super::sanitize_forecasts_for_wire(&mut wire, &["active"]);
        let f = &wire["active"][0]["multiHorizonImpact"];
        assert_eq!(f["impactScore"], 42);
        assert_eq!(f["tradePlan"]["referencePrice"], 50000);
        assert!(f["tradePlan"]["eventHigh"].is_null());
        assert!(f["tradePlan"]["eventLow"].is_null());
        assert!(f["tradePlan"]["eventVwap"].is_null());
        assert!(f["tradePlan"]["confirmationPrice"].is_null());
        assert!(f["tradePlan"]["invalidationPrice"].is_null());
        assert_eq!(f["confirmation"], "");
        assert_eq!(f["horizons"][0]["confirmationRule"], "");
        assert_eq!(f["tradePlan"]["eventExtremaState"], "unavailable");
    }

    #[test]
    fn causality_wire_unknown_and_malformed_policy_fail_closed_without_inventing_data() {
        let mut wire = serde_json::json!({"items":[
            {"multiHorizonImpact":null},
            {"multiHorizonImpact":"malformed"},
            {"multiHorizonImpact":{"outcomeAvailabilityPolicy":"evaluated_by_event_v1","referenceAvailabilityPolicy":"future"}},
            {"finalEvent":{"sourceSignal":{"multiHorizonImpact":{"impactScore":99}}}},
            {"multiHorizonImpact":{"outcomeAvailabilityPolicy":"evaluated_by_event_v1","referenceAvailabilityPolicy":"received_by_event_v1","horizons":"bad"}}
        ]});
        super::sanitize_forecasts_for_wire(&mut wire, &["items"]);
        assert!(wire["items"][0]["multiHorizonImpact"].is_null());
        for index in [1,2] { assert_eq!(wire["items"][index]["multiHorizonImpact"]["status"], "unavailable"); }
        assert_eq!(wire["items"][3]["finalEvent"]["sourceSignal"]["multiHorizonImpact"]["status"], "unavailable");
        assert_eq!(wire["items"][4]["multiHorizonImpact"]["status"], "unavailable");
    }

    #[test]
    fn causality_wire_current_verified_shape_keeps_existing_structure_boundaries() {
        let mut value = serde_json::json!({"items":[{"multiHorizonImpact":{
            "outcomeAvailabilityPolicy":"evaluated_by_event_v1","referenceAvailabilityPolicy":"received_by_event_v1",
            "tradePlan":{"eventHigh":null,"eventLow":null,"eventVwap":null,"confirmationPrice":52000},
            "confirmation":"结构条件","horizons":[]}}]});
        super::sanitize_forecasts_for_wire(&mut value, &["items"]);
        let forecast=&value["items"][0]["multiHorizonImpact"];
        assert_eq!(forecast["tradePlan"]["confirmationPrice"],52000);
        assert_eq!(forecast["confirmation"],"结构条件");
    }
    use super::*;

    #[test]
    fn request_grade_assessments_reuse_only_exact_positive_identity() {
        let mut signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id":"original", "ts":1800000060000_i64, "symbol":"ETH", "windowSec":60,
            "signalType":"aggressive_buy", "direction":"buy", "severity":"high",
            "score":90, "totalVolumeBtc":400.0, "netVolumeBtc":20.0,
            "totalNotionalUsd":45000000.0, "dominance":0.05, "priceMovePct":0.2,
            "mainExchange":"binance", "exchanges":[], "dataQuality":90,
            "discordEligible":false, "discordSent":false, "discordReason":"pending",
            "finalResult":"test", "readOnly":true, "analysisOnly":true, "executionEnabled":false,
            "mergedFrom":["alias-a", "alias-b"]
        }))
        .unwrap();
        signal.threshold_profile = "default".into();
        let assessment: ContractEventImpactAssessment = serde_json::from_value(serde_json::json!({
                "eventId":"original", "episodeId":"original", "symbol":"ETH",
                "gradeVersion":"cwm_impact_v3_5", "grade":"C", "state":"confirmed",
                "reasonCodes":[], "assessedAtMs":1800000060000_i64,
                "evidence":{"dataQuality":90, "confirmedSourceCount":2, "baselineSampleCount":1000,
                    "baselineContext":{"windowSec":60,"thresholdProfile":"default",
                        "requiredSamples":100,"lookbackFromMs":0,"lookbackToMs":1,
                        "policyVersion":"window_population_7d_v1"}}
        }))
        .unwrap();
        let mut request = RequestGradeAssessments::default();
        let lookups = std::cell::Cell::new(0);
        let version = "cwm_impact_v3_5";
        let mut resolve = |_: &ContractWhaleSignal, _: &str| {
            lookups.set(lookups.get() + 1);
            Ok(Some(assessment.clone()))
        };
        let first = request
            .resolve_with(&signal, version, &mut resolve)
            .unwrap();
        let final_signal = FinalEvent::from_contract_signal(&signal).source_signal;
        let second = request
            .resolve_with(&final_signal, version, &mut resolve)
            .unwrap();
        assert_eq!(
            lookups.get(),
            1,
            "final stage must reuse the exact signal lookup"
        );
        assert_eq!(first.grade.as_str(), second.grade.as_str());
        assert_eq!(first.assessed_at_ms, second.assessed_at_ms);
        let mut equivalent = signal.clone();
        equivalent.merged_from = vec![" alias-b ".into(), "alias-a".into(), "alias-a".into()];
        equivalent.threshold_profile = "   ".into();
        request
            .resolve_with(&equivalent, version, &mut resolve)
            .unwrap();
        assert_eq!(
            lookups.get(),
            1,
            "canonical aliases and default profile must share"
        );
        for changed in [
            {
                let mut s = signal.clone();
                s.symbol = "BTC".into();
                s
            },
            {
                let mut s = signal.clone();
                s.id = "other".into();
                s
            },
            {
                let mut s = signal.clone();
                s.event_lifecycle.event_id = "other".into();
                s
            },
            {
                let mut s = signal.clone();
                s.merged_from.push("alias-c".into());
                s
            },
            {
                let mut s = signal.clone();
                s.window_sec = 300;
                s
            },
            {
                let mut s = signal.clone();
                s.threshold_profile = "strict".into();
                s
            },
        ] {
            request
                .resolve_with(&changed, version, &mut resolve)
                .unwrap();
        }
        request
            .resolve_with(&signal, "other-version", &mut resolve)
            .unwrap();
        assert_eq!(lookups.get(), 8, "each identity field change must miss");
        assert_eq!(request.stats.hits, 2);
        assert_eq!(request.stats.misses, 8);
    }

    #[test]
    fn request_grade_assessments_do_not_cache_unavailable_or_error() {
        let signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id":"unavailable", "ts":1800000060000_i64, "symbol":"ETH", "windowSec":60,
            "signalType":"aggressive_buy", "direction":"buy", "severity":"high",
            "score":90, "totalVolumeBtc":400.0, "netVolumeBtc":20.0,
            "totalNotionalUsd":45000000.0, "dominance":0.05, "priceMovePct":0.2,
            "mainExchange":"binance", "exchanges":[], "dataQuality":90,
            "discordEligible":false, "discordSent":false, "discordReason":"pending",
            "finalResult":"test", "readOnly":true, "analysisOnly":true, "executionEnabled":false
        }))
        .unwrap();
        let mut request = RequestGradeAssessments::default();
        let mut calls = 0;
        let mut unavailable = |_: &ContractWhaleSignal, _: &str| {
            calls += 1;
            Ok(None::<ContractEventImpactAssessment>)
        };
        assert!(request
            .resolve_with(&signal, "v3", &mut unavailable)
            .is_none());
        assert!(request
            .resolve_with(&signal, "v3", &mut unavailable)
            .is_none());
        assert_eq!(calls, 2);
        let mut failed = |_: &ContractWhaleSignal, _: &str| {
            calls += 1;
            Err::<Option<ContractEventImpactAssessment>, _>(anyhow::anyhow!("db unavailable"))
        };
        assert!(request.resolve_with(&signal, "v3", &mut failed).is_none());
        assert!(request.resolve_with(&signal, "v3", &mut failed).is_none());
        assert_eq!(calls, 4);
        assert_eq!(request.stats.unavailable, 4);
        assert_eq!(request.stats.grade_resolver_errors, 2);
    }

    #[test]
    fn eth_tape_api_producer_and_last_gate_use_canonical_evidence_before_visibility() {
        use crate::contract_whale_monitor::discord_notifier::{evaluate_contract_whale_event_tape_gate, ContractWhaleDiscordCooldownStore, ContractWhaleDiscordSettings};
        let path = std::env::temp_dir().join(format!("eth-tape-parity-{}.sqlite", uuid::Uuid::new_v4()));
        let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        let mut signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id":"contract-whale:ETH:300:1000000:buy", "ts":1000000,"symbol":"ETH","windowSec":300,
            "signalType":"aggressive_buy","direction":"buy","severity":"medium","score":70,
            "totalVolumeBtc":15000,"netVolumeBtc":6000,"totalNotionalUsd":45000000,
            "dominance":0.4,"priceMovePct":0.0,"mainExchange":"binance","exchanges":[],"dataQuality":100,
            "discordEligible":false,"discordSent":false,"discordReason":"pending","finalResult":"test",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false
        })).unwrap();
        signal.active_sources.configured_contract_sources=vec!["binance".into()];
        let mut assessment: crate::contract_whale_monitor::impact_grade::ContractEventImpactAssessment = serde_json::from_value(serde_json::json!({
            "eventId":signal.id,"episodeId":signal.id,"symbol":"ETH","gradeVersion":"cwm_impact_v3_5",
            "grade":"C","state":"provisional","reasonCodes":[],"assessedAtMs":1000000,
            "evidence":{"dataQuality":100,"confirmedSourceCount":2,"baselineSampleCount":10000,
                "robustPercentile":94.0,"uniqueTurnoverNotionalUsd":999999999.0,
                "baselineContext":{"windowSec":300,"thresholdProfile":signal.threshold_profile,"requiredSamples":100,
                    "lookbackFromMs":0,"lookbackToMs":999999,"policyVersion":"window_population_7d_v1"},
                "materialityPolicy":{"policyVersion":"symbol_materiality_v1","symbol":"ETH","nativeBtcFallback":false}}
        })).unwrap();
        // Raw payload claims a passing percentile; persisted evidence is authoritative.
        signal.impact_evidence=Some(assessment.evidence.clone());
        signal.impact_evidence.as_mut().unwrap().robust_percentile=Some(100.0);
        signal.impact_grade_version=Some(assessment.grade_version.clone());
        store.upsert_contract_whale_signals(&[signal.clone()]).unwrap();
        store.upsert_contract_flow_buckets(&[crate::contract_whale_monitor::types::ContractFlowBucket{
            ts_bucket:990000,symbol:"ETH".into(),exchange:"binance".into(),buy_volume_btc:15000.0,
            buy_notional_usd:45_000_000.0,trade_count:100,..Default::default()
        }]).unwrap();
        let repo=ContractEventGradeRepo::new(store.clone());
        repo.upsert_assessment(&assessment,1000000).unwrap();
        let candidates=project_contract_event_candidates(vec![signal.clone()],VolumeDisplayContext::ContractEventStream,Some(&store));
        assert!(!candidates[0].is_visible);
        assert_eq!(candidates[0].hidden_reason.as_deref(),Some("eth_below_robust_percentile_threshold"));
        assert!(visible_contract_event_tape_signals(&store,"ETH",999999).unwrap().is_empty());
        assessment.evidence.robust_percentile=Some(95.0);
        repo.upsert_assessment(&assessment,1000001).unwrap();
        let stored=store.query_contract_whale_signals(&ContractWhaleSignalQuery{symbol:Some("ETH".into()),from_ts:Some(1000000),limit:1000,..Default::default()}).unwrap();
        assert_eq!(stored.len(),1);
        let audited = project_contract_event_candidates(
            stored.clone(),
            VolumeDisplayContext::ContractEventStream,
            Some(&store),
        );
        assert!(audited[0].is_visible,"{:?}; {:?}",audited[0].hidden_reason,audited[0].event.source_signal.impact_evidence);
        let mut request = RequestGradeAssessments::default();
        let mut staged = project_contract_event_candidates_with_assessments(
            stored,
            VolumeDisplayContext::ContractEventStream,
            Some(&store),
            &mut request,
        )
        .into_iter()
        .map(contract_event_from_candidate)
        .collect::<Vec<_>>();
        decorate_v3_impact_grades_with_assessments(Some(&store), &mut staged, &mut request);
        assert_eq!(
            request.stats.hits,
            1,
            "final stage must reuse the signal assessment"
        );
        assert_eq!(staged[0].final_event.impact_grade, "C");
        assert_eq!(
            staged[0]
                .final_event
                .source_signal
                .impact_evidence
                .as_ref()
                .and_then(|evidence| evidence.robust_percentile),
            Some(95.0)
        );
        assert!(staged[0].is_visible);
        let opened_before = store.read_connection_open_count();
        let visible=visible_contract_event_tape_signals(&store,"ETH",999999).unwrap();
        assert_eq!(store.read_connection_open_count()-opened_before,1,
            "one synchronous producer projection must reuse one autocommit read lease");
        let legacy_store = SqliteStore::open(path.to_str().unwrap()).unwrap();
        legacy_store.disable_batch_read_reuse_for_test();
        let legacy_before = legacy_store.read_connection_open_count();
        let legacy = visible_contract_event_tape_signals(&legacy_store,"ETH",999999).unwrap();
        assert!(legacy_store.read_connection_open_count()-legacy_before>1);
        assert_eq!(serde_json::to_value(&visible).unwrap(),serde_json::to_value(&legacy).unwrap(),
            "connection reuse must preserve every projected business field");
        drop(legacy_store);
        assert_eq!(visible.len(),1);
        assert_eq!(visible[0].event_lifecycle.unique_turnover_notional_usd,Some(45_000_000.0));
        assert_eq!(visible[0].impact_level.as_deref(),Some("C"));
        assert!(!visible[0].discord_eligible && !visible[0].discord_would_send);
        assert_eq!(visible[0].discord_reason,"c_grade_display_only");
        let gate=evaluate_contract_whale_event_tape_gate(&ContractWhaleDiscordSettings::dry_run_for_tests(),&visible[0],&ContractWhaleDiscordCooldownStore::new(),999999,1000001);
        assert!(!gate.allowed);
        assert_eq!(gate.reason,"c_grade_display_only");
        assert!(visible_contract_event_tape_signals(&store,"ETH",1000000).unwrap().is_empty());
        assert!(visible[0].read_only && visible[0].analysis_only && !visible[0].execution_enabled);
        // A background canonical update between projection and final envelope
        // decoration must never leave an admitted P94 row marked visible.
        let mut interposed=project_contract_event_candidates(vec![signal],VolumeDisplayContext::ContractEventStream,Some(&store))
            .into_iter().map(contract_event_from_candidate).collect::<Vec<_>>();
        assert!(interposed[0].is_visible);
        assessment.evidence.robust_percentile=Some(94.0);
        repo.upsert_assessment(&assessment,1000002).unwrap();
        decorate_v3_impact_grades(Some(&store),&mut interposed);
        assert!(!interposed[0].is_visible);
        assert_eq!(interposed[0].hidden_reason.as_deref(),Some("eth_below_robust_percentile_threshold"));
        assert!(visible_contract_event_tape_signals(&store,"ETH",999999).unwrap().is_empty(),
            "a new call must observe the newly committed grade rather than a result cache");
    }

    #[test]
    fn unavailable_rating_clears_stale_policy_at_both_levels_without_erasing_receipt() {
        let signal: ContractWhaleSignal = serde_json::from_value(serde_json::json!({
            "id":"stale-policy", "ts":1800000060000_i64, "symbol":"ETH", "windowSec":60,
            "signalType":"aggressive_buy", "direction":"buy", "severity":"high",
            "score":90, "totalVolumeBtc":400.0, "netVolumeBtc":20.0,
            "totalNotionalUsd":45000000.0, "dominance":0.05, "priceMovePct":0.2,
            "mainExchange":"binance", "exchanges":[], "dataQuality":90,
            "discordEligible":true, "discordSent":true, "discordReason":"sent",
            "finalResult":"test", "readOnly":true, "analysisOnly":true, "executionEnabled":false,
            "impactGradeVersion":"cwm_impact_v3_5", "impactGradeState":"confirmed", "impactLevel":"B",
            "impactEvidence":{"dataQuality":90, "confirmedSourceCount":1, "baselineSampleCount":10000}
        })).unwrap();
        let mut event = FinalEvent::from_contract_signal(&signal);
        assert!(event.impact_evidence.is_some());
        assert!(event.source_signal.impact_evidence.is_some());
        apply_v3_unavailable_grade(&mut event, "cwm_impact_v3_5");
        assert_eq!(event.impact_grade, "UNRATED");
        assert!(event.impact_evidence.is_none());
        assert!(event.source_signal.impact_evidence.is_none());
        assert!(event.source_signal.discord_sent);
        assert_eq!(event.source_signal.discord_reason, "sent");
    }

    #[test]
    fn lifecycle_flow_ranges_keep_separated_events_disjoint() {
        let ranges = BTreeMap::from([(
            "BTC".to_string(),
            vec![(1_000, 5_000), (4_000, 7_000), (60_000, 65_000)],
        )]);

        let merged = coalesce_lifecycle_flow_ranges(ranges);

        assert_eq!(
            merged.get("BTC"),
            Some(&vec![(1_000, 7_000), (60_000, 65_000)])
        );
    }
}
