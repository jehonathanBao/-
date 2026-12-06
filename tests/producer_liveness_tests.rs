use btc_toxic_flow_monitor_rs::contract_whale_monitor::producer_liveness::{evaluate, LoopSample};

fn sample()->LoopSample { LoopSample { enabled:true,task_running:true,now_ms:1_000_000,interval_ms:5_000,
    last_started_ms:Some(990_000),last_completed_ms:Some(991_000),last_duration_ms:Some(1000),overlap_skipped:0 } }

#[test]
fn stopped_disabled_and_no_observation_are_distinct() {
    let mut x=sample();x.enabled=false;
    assert_eq!(evaluate(x).loop_state,"disabled");
    x.enabled=true;x.task_running=false;
    assert_eq!(evaluate(x).loop_state,"stopped");
    x.task_running=true;x.last_started_ms=None;x.last_completed_ms=None;x.last_duration_ms=None;
    let v=evaluate(x);assert_eq!(v.loop_state,"awaiting_first_completion");
    let json=serde_json::to_value(v).unwrap();
    assert!(json["lastCompletedAtMs"].is_null());
    assert!(json["lastDurationMs"].is_null());
    assert_eq!(json["sourceCoverage"],"unknown");
    assert_eq!(json["candidateCount"],serde_json::Value::Null);
    assert_eq!(json["deliveryState"],"unknown");
}

#[test]
fn recent_completion_means_loop_only_not_successful_grade_or_signal() {
    let v=evaluate(sample());
    assert_eq!(v.loop_state,"recent_completion_observed");
    let json=serde_json::to_value(v).unwrap();
    assert_eq!(json["observationScope"],"producer_loop_return_only_process_wide");
    assert_eq!(json["completionTaskIdentity"],"unknown");
    assert_eq!(json["clockState"],"unverified_wall_clock");
    assert_eq!(json["sourceCoverage"],"unknown");
    assert_eq!(json["gradeState"],"unknown");
    assert_eq!(json["candidateCount"],serde_json::Value::Null);
    assert!(json["lastDurationMs"].is_null(),"separate atomics cannot prove this duration belongs to this completion");
}

#[test]
fn stale_and_future_clocks_fail_closed() {
    let mut x=sample();x.last_completed_ms=Some(819_999);x.last_started_ms=Some(819_000);
    assert_eq!(evaluate(x).loop_state,"stale");
    x.last_completed_ms=Some(1_000_001);
    let value=serde_json::to_value(evaluate(x)).unwrap();
    assert_eq!(value["loopState"],"clock_unknown");
    assert!(value["lastCompletedAtMs"].is_null());
    x=sample();x.last_started_ms=None;
    assert_eq!(evaluate(x).loop_state,"clock_unknown");
}

#[test]
fn freshness_budget_does_not_assume_the_current_config_matches_the_started_task() {
    let mut x=sample();x.interval_ms=60_000;x.last_completed_ms=Some(820_000);x.last_started_ms=Some(819_000);
    assert_eq!(evaluate(x).loop_state,"recent_completion_observed");
    x.last_completed_ms=Some(819_999);
    assert_eq!(evaluate(x).loop_state,"stale");
    x.interval_ms=5_000;x.last_started_ms=Some(899_000);x.last_completed_ms=Some(900_000);
    assert_eq!(evaluate(x).loop_state,"recent_completion_observed");
}

#[tokio::test]
async fn read_only_endpoint_reports_unknown_without_starting_monitoring_or_storage() {
    use axum::extract::State;
    use btc_toxic_flow_monitor_rs::{api::contract_whale_routes::contract_whale_producer_liveness_route,app::AppState,config::AppConfig};
    let mut config=AppConfig::from_env_with_config_file("__no_such_test_config__").unwrap();
    config.sqlite_enabled=false;config.contract_whale_monitor.enabled=true;
    let state=AppState::new(config);
    let response=contract_whale_producer_liveness_route(State(state)).await.1.0;
    let v=serde_json::to_value(response).unwrap();
    assert!(v["loopState"]=="stopped" || v["loopState"]=="disabled");
    assert_eq!(v["taskRunning"],false);
    assert_eq!(v["sourceCoverage"],"unknown");
    assert!(v["candidateCount"].is_null());
    assert_eq!(v["deliveryState"],"unknown");
    assert_eq!(v["readOnly"],true);
    assert_eq!(v["executionEnabled"],false);
}

#[tokio::test]
async fn router_serves_get_only_without_starting_a_producer() {
    use btc_toxic_flow_monitor_rs::{api::server::router,app::AppState,config::AppConfig};
    let mut config=AppConfig::from_env_with_config_file("__no_such_test_config__").unwrap();
    config.sqlite_enabled=false;config.contract_whale_monitor.enabled=true;
    let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr=listener.local_addr().unwrap();
    let server=tokio::spawn(async move {
        axum::serve(listener,router(AppState::new(config)).into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
    });
    let client=reqwest::Client::builder().no_proxy().build().unwrap();
    let url=format!("http://{addr}/api/contract-whale/producer-liveness");
    let result=client.get(&url).send().await.unwrap();
    assert_eq!(result.status(),reqwest::StatusCode::OK);
    assert_eq!(result.headers().get(reqwest::header::CACHE_CONTROL).unwrap(),"no-store");
    let value:serde_json::Value=result.json().await.unwrap();
    assert!(value["loopState"]=="stopped" || value["loopState"]=="disabled");
    assert_eq!(value["taskRunning"],false);
    assert_eq!(value["sourceCoverage"],"unknown");
    assert_eq!(value["executionEnabled"],false);
    let rejected=client.post(&url).send().await.unwrap();
    assert!(!rejected.status().is_success());
    server.abort();
}
