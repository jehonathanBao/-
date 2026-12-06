//! Read-only projections. GET never initializes tables, evaluates results,
//! mutates detector state, decorates historical evidence with current context,
//! or enqueues external notifications.

use std::{path::Path, time::Duration};

use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::Semaphore;

use crate::{
    app::AppState,
    contract_whale_monitor::behavior_process::BEHAVIOR_PROCESS_VERSION,
    normalizers::trade::now_ms,
    toxicity::tof_alert_outcome as ledger,
};

static READ_SLOTS: Semaphore = Semaphore::const_new(4);
const READ_TIMEOUT: Duration = Duration::from_secs(2);
#[path = "tof_outcome_read_runtime.rs"]
pub(crate) mod tof_read_runtime;

#[derive(Debug, Deserialize, Default)]
pub struct BehaviorProcessQuery {
    pub symbol: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct TofOutcomeQuery {
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

fn readonly_connection(path: &Path) -> anyhow::Result<Connection> {
    // OPEN_READ_ONLY also prevents a missing database from being recreated by a
    // dashboard request. No startup or migration helpers are called here.
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(Duration::from_millis(200))?;
    Ok(connection)
}

pub async fn behavior_process_route(
    State(state): State<AppState>,
    Query(query): Query<BehaviorProcessQuery>,
) -> Result<Json<Value>, (StatusCode, Json<Value>)> {
    let at = now_ms();
    let requested = query
        .symbol
        .as_deref()
        .unwrap_or("BTC")
        .trim()
        .to_ascii_uppercase();
    let symbol = match requested.as_str() {
        "BTC" | "BTCUSDT" | "BTC-PERP" => "BTC",
        "ETH" | "ETHUSDT" | "ETH-PERP" => "ETH",
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(
                    json!({"readOnly":true,"executionEnabled":false,"errorCode":"invalid_symbol"}),
                ),
            ))
        }
    };
    let mut result = json!({"readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "symbol":symbol,"serverTime":at,"behaviorVersion":BEHAVIOR_PROCESS_VERSION,
        "dataState":"disabled","items":[],"sourceBasis":"raw_persisted_event_time_evidence",
        "forecastShadowOnly":true,"targetHorizonSec":900,"targetMoveUsd":500});
    if symbol != "BTC" || !state.config().contract_whale_monitor.enabled {
        return Ok(Json(result));
    }
    // Process-local sampling telemetry remains observable during storage trouble.
    result["sampling"]=json!(state.outcome_sampling_snapshot());
    let Some(_store) = state.contract_whale_store() else {
        result["dataState"] = json!("storage_unavailable");
        result["errorCode"] = json!("storage_read_unavailable");
        return Ok(Json(result));
    };
    if let Some(snapshot)=state.behavior_read_model_snapshot(at) {
        result=snapshot;
        // Request clock drives the existing client clock estimator; evidence
        // retains its separately frozen asOf/expiry and cannot be renewed here.
        result["serverTime"]=json!(at);
        result["sampling"]=json!(state.outcome_sampling_snapshot());
    } else {
        result["dataState"]=json!("unavailable");
        result["errorCode"]=json!("snapshot_not_observed");
        result["asOfMs"]=Value::Null;
    }
    result["readModelMetrics"]=state.behavior_read_model_metrics();
    Ok(Json(result))
}

pub async fn tof_outcomes_route(
    State(state): State<AppState>,
    Query(query): Query<TofOutcomeQuery>,
) -> Json<Value> {
    let at = now_ms();
    let key = tof_read_runtime::TofReadKey::new(query.limit.unwrap_or(6), query.offset.unwrap_or(0));
    let (limit, offset) = key.values();
    let reads = state.tof_outcome_reads();
    let mut result = json!({"readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "serverTime":at,"dataState":"storage_unavailable","summary":null,"recent":null,
        "errorCode":"storage_read_unavailable","evaluationBasis":"sampled_reference_price"});
    let Some(store) = state.contract_whale_store() else {
        return Json(result);
    };
    #[cfg(test)]
    let read_hooks = state.tof_read_test_hooks();
    let snapshot = reads.read(key, move || {
        let mut connection = readonly_connection(store.path())?;
        // A deferred read transaction makes counts and recent rows one snapshot;
        // it cannot write through an OPEN_READ_ONLY connection.
        let transaction = connection.transaction()?;
        let summary = ledger::summary(&transaction)?;
        #[cfg(test)]
        read_hooks.after_summary();
        let recent = ledger::recent(&transaction, limit, offset)?;
        transaction.commit()?;
        Ok((summary, recent))
    })
    .await;
    if let Some(snapshot) = snapshot {
        result["dataState"] = json!("fresh");
        result["errorCode"] = Value::Null;
        result["summary"] = json!(&snapshot.0);
        result["recent"] = json!(&snapshot.1);
    }
    result["readDiagnostics"] = json!(reads.diagnostics());
    Json(result)
}
