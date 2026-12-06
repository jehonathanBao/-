//! Serialize only the private response copy; immutable observation clocks stay owned by the producer.
use crate::contract_whale_monitor::trader_context::{apply_snapshot_read_clock,types::TraderContextSnapshot};
use axum::{http::{header,StatusCode},response::{IntoResponse,Response},Json};
use serde_json::{json,Value};

type RouteError=(StatusCode,Json<Value>);
fn error(status:StatusCode,code:&str)->RouteError {
    (status,Json(json!({"version":"trader_context_v1","errorCode":code,"case":null,
        "readOnly":true,"analysisOnly":true,"executionEnabled":false})))
}
fn encode(snapshot:&TraderContextSnapshot,case_id:Option<&str>)->Result<Vec<u8>,RouteError> {
    let result=if let Some(id)=case_id {
        let case=snapshot.cases.iter().find(|case|case.case_id==id)
            .ok_or_else(||error(StatusCode::NOT_FOUND,"case_not_observed"))?;
        serde_json::to_vec(&json!({"version":&snapshot.version,"ruleVersion":&snapshot.rule_version,"symbol":&snapshot.symbol,
            "serverTimeMs":snapshot.server_time_ms,"asOfMs":snapshot.as_of_ms,"publishedAtMs":snapshot.published_at_ms,"expiresAtMs":snapshot.expires_at_ms,
            "dataState":&snapshot.data_state,"forecastStatus":&snapshot.forecast_status,"readOnly":true,
            "analysisOnly":true,"executionEnabled":false,"case":case}))
    } else {serde_json::to_vec(snapshot)};
    result.map_err(|_|error(StatusCode::INTERNAL_SERVER_ERROR,"context_serialization_failed"))
}

pub(super) fn render(mut snapshot:TraderContextSnapshot,case_id:Option<&str>,mut clock:impl FnMut()->i64)->Result<Response,RouteError> {
    let now=clock();
    apply_snapshot_read_clock(&mut snapshot,now);
    snapshot.server_time_ms=Some(now);
    let mut body=encode(&snapshot,case_id)?;
    let finished=clock();
    if apply_snapshot_read_clock(&mut snapshot,finished) {
        snapshot.server_time_ms=Some(finished);
        body=encode(&snapshot,case_id)?;
    }
    Ok((StatusCode::OK,[(header::CONTENT_TYPE,"application/json")],body).into_response())
}

#[cfg(test)]
#[path="trader_context_response_tests.rs"]
mod tests;
