use crate::{
    collector::{self, Control},
    config::Config,
    db::Db,
    storage::StorageLimits,
    types::{Grade, ResourceSnapshot, POLICY_VERSION},
};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    routing::get,
    Json, Router,
};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{atomic::Ordering, Arc},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryAction {
    Unknown,
    Normal,
    PauseBackfill,
    Shed,
    Restart,
}
pub fn pressure_action(rss: Option<u64>, limit: u64) -> MemoryAction {
    let Some(rss) = rss else {
        return MemoryAction::Unknown;
    };
    if rss >= limit.saturating_mul(1350) / 1536 {
        MemoryAction::Restart
    } else if rss >= limit.saturating_mul(1200) / 1536 {
        MemoryAction::Shed
    } else if rss >= limit.saturating_mul(900) / 1536 {
        MemoryAction::PauseBackfill
    } else {
        MemoryAction::Normal
    }
}
pub fn notification_allowed(boot: i64, opened: i64, updated: i64, now: i64) -> bool {
    opened >= boot && updated >= opened && updated <= now && now.saturating_sub(updated) <= 120_000
}
pub fn parse_cursor(raw: Option<String>) -> Result<Option<(i64, String)>, &'static str> {
    let Some(raw) = raw else { return Ok(None) };
    let (time, id) = raw.split_once(':').ok_or("invalid_cursor")?;
    let time = time.parse::<i64>().map_err(|_| "invalid_cursor")?;
    if time < 0
        || id.is_empty()
        || id.len() > 160
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err("invalid_cursor");
    }
    Ok(Some((time, id.into())))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub enabled: bool,
    pub read_only: bool,
    pub execution_enabled: bool,
    pub status: String,
    pub policy_version: String,
    pub universe_count: usize,
    pub connected_symbols: usize,
    pub baseline_ready_symbols: usize,
    pub last_data_at_ms: Option<i64>,
    pub dropped_messages: u64,
    pub loss_scope: String,
    pub last_drop_at_ms: Option<i64>,
    pub backpressure_state: String,
    pub input_freshness: String,
    pub window_completeness: String,
    pub queue_depth: usize,
    pub notification_mode: String,
    pub notification_min_grade: Grade,
    pub resources: ResourceSnapshot,
    pub quota_enforced: bool,
    pub memory_hard_limit_verified: bool,
    pub rest_errors: u64,
    pub storage_errors: u64,
    pub last_storage_error_at_ms: Option<i64>,
    pub ws_errors: u64,
    pub last_ws_error: Option<String>,
}
impl Summary {
    pub fn note_storage_error(&mut self) {
        self.storage_errors = self.storage_errors.saturating_add(1);
        self.last_storage_error_at_ms = Some(collector::now_ms());
    }
}
#[derive(Clone)]
pub struct ApiState {
    pub summary: Arc<RwLock<Summary>>,
    pub db: Db,
}
pub fn router(state: ApiState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/alt-anomaly/summary", get(summary))
        .route("/api/alt-anomaly/events", get(events))
        .with_state(state)
}
async fn health(State(state): State<ApiState>) -> Json<serde_json::Value> {
    Json(
        serde_json::json!({"healthy":true,"readOnly":true,"executionEnabled":false,"status":state.summary.read().status}),
    )
}
async fn summary(State(state): State<ApiState>) -> Json<Summary> {
    Json(state.summary.read().clone())
}
#[derive(Deserialize)]
struct EventsQuery {
    limit: Option<usize>,
    before: Option<String>,
}
async fn events(
    State(state): State<ApiState>,
    Query(query): Query<EventsQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let before = parse_cursor(query.before).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error":"invalid_cursor"})),
        )
    })?;
    let limit = query.limit.unwrap_or(100).clamp(1, 100);
    let mut items = state
        .db
        .call(move |s| s.recent_events_cursor(limit + 1, before))
        .await
        .map_err(|_| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({"error":"storage_unavailable"})),
            )
        })?;
    let has_more = items.len() > limit;
    items.truncate(limit);
    let next = if has_more {
        items
            .last()
            .map(|e| format!("{}:{}", e.updated_at_ms, e.id))
    } else {
        None
    };
    Ok(Json(
        serde_json::json!({"items":items,"hasMore":has_more,"nextCursor":next}),
    ))
}
pub fn storage_limits(config: &Config) -> StorageLimits {
    let n = config.disk_limit_bytes;
    StorageLimits {
        disk_limit_bytes: n,
        external_reserve_bytes: n / 150,
        warning_bytes: n * 100 / 150,
        cleanup_bytes: n * 120 / 150,
        emergency_bytes: n * 135 / 150,
        pause_bytes: n * 145 / 150,
        host_free_path: std::env::var_os("BACM_HOST_SPACE_PATH").map(Into::into),
        ..StorageLimits::default()
    }
}
pub fn quota_verified(path: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let Some(host) = std::env::var_os("BACM_HOST_SPACE_PATH").map(std::path::PathBuf::from)
        else {
            return false;
        };
        let marker = std::fs::read_to_string(host.join(".bacm-quota-v1")).ok();
        let different_device = std::fs::metadata(path)
            .ok()
            .zip(std::fs::metadata(&host).ok())
            .is_some_and(|(a, b)| a.dev() != b.dev());
        let bounded =
            fs2::total_space(path).is_ok_and(|n| (140_000_000_000..=149_000_000_000).contains(&n));
        different_device
            && bounded
            && marker.as_deref() == Some("bacm-quota-v1\nimage_bytes=148999999488\n")
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = path;
        false
    }
}
pub fn memory_limit_verified(limit: u64) -> bool {
    let cap = std::fs::read_to_string("/sys/fs/cgroup/memory.max")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok());
    let swap = std::fs::read_to_string("/sys/fs/cgroup/memory.swap.max")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok());
    cap.is_some_and(|n| n > 0 && n <= limit) && swap == Some(0)
}
pub fn initial_summary(config: &Config, resources: ResourceSnapshot, mode: &str) -> Summary {
    Summary {
        enabled: config.enabled,
        read_only: true,
        execution_enabled: false,
        status: if config.enabled {
            "warming_up"
        } else {
            "disabled"
        }
        .into(),
        policy_version: POLICY_VERSION.into(),
        universe_count: 0,
        connected_symbols: 0,
        baseline_ready_symbols: 0,
        last_data_at_ms: None,
        dropped_messages: 0,
        loss_scope: "process_cumulative".into(),
        last_drop_at_ms: None,
        backpressure_state: "unknown".into(),
        input_freshness: "unknown".into(),
        window_completeness: "unknown".into(),
        queue_depth: 0,
        notification_mode: mode.into(),
        notification_min_grade: Grade::S,
        resources,
        quota_enforced: quota_verified(&config.data_dir),
        memory_hard_limit_verified: memory_limit_verified(config.memory_limit_bytes),
        rest_errors: 0,
        storage_errors: 0,
        last_storage_error_at_ms: None,
        ws_errors: 0,
        last_ws_error: None,
    }
}
pub fn update_input_health(summary: &mut Summary, control: &Control, queue_depth: usize) {
    update_input_health_at(summary, control, queue_depth, collector::now_ms());
}
pub fn update_input_health_at(
    summary: &mut Summary,
    control: &Control,
    queue_depth: usize,
    now: i64,
) {
    summary.connected_symbols = control.connected.read().len();
    summary.queue_depth = queue_depth;
    summary.dropped_messages = control.dropped.load(Ordering::Relaxed);
    let last_drop = control.last_drop_at_ms.load(Ordering::Relaxed);
    summary.last_drop_at_ms = (last_drop > 0).then_some(last_drop);
    summary.backpressure_state = if last_drop > 0
        && last_drop <= now.saturating_add(5_000)
        && now.saturating_sub(last_drop) <= 30_000
    {
        "active"
    } else if summary.dropped_messages > 0 && last_drop == 0 {
        "unknown"
    } else {
        "clear"
    }
    .into();
    // A quiet queue proves transport improvement, not reconstruction of lost analytical windows.
    summary.window_completeness = "unknown".into();
    summary.rest_errors = control.rest_errors.load(Ordering::Relaxed);
    summary.ws_errors = control.ws_errors.load(Ordering::Relaxed);
    summary.last_ws_error = control.last_ws_error.read().clone();
    let stale = summary
        .last_data_at_ms
        .is_none_or(|t| t <= 0 || t > now.saturating_add(5_000) || now.saturating_sub(t) > 90_000);
    summary.input_freshness = if summary.last_data_at_ms.is_none() {
        "unknown"
    } else if stale {
        "stale"
    } else {
        "fresh"
    }
    .into();
    summary.status = if !summary.enabled {
        "disabled"
    } else if summary
        .last_storage_error_at_ms
        .is_some_and(|t| now.saturating_sub(t) < 60_000)
        || summary.resources.pressure != "normal"
        || summary.backpressure_state == "active"
        || (summary.dropped_messages > 0 && summary.window_completeness == "unknown")
        || control.degraded.load(Ordering::Relaxed)
    {
        "degraded"
    } else if summary.connected_symbols == 0 || stale {
        "reconnecting"
    } else if summary.baseline_ready_symbols < summary.universe_count {
        "warming_up"
    } else {
        "live"
    }
    .into();
}

/// Clears only a transient transport flag after the existing maintenance checks.
/// A previous queue loss still keeps analytical health degraded until window repair is proven.
pub fn clear_transport_degraded_after_maintenance(
    control: &Control,
    last_dropped: u64,
    queue_depth: usize,
    queue_capacity: usize,
    universe_count: usize,
    last_data_at_ms: Option<i64>,
    now: i64,
) -> bool {
    let stable = control.dropped.load(Ordering::Relaxed) == last_dropped
        && queue_depth < queue_capacity / 4
        && control.connected.read().len() == universe_count
        && last_data_at_ms.is_some_and(|t| now.saturating_sub(t) < 30_000);
    if stable {
        control.degraded.store(false, Ordering::Relaxed);
    }
    stable
}
