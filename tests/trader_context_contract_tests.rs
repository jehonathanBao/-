#![recursion_limit = "512"]
#[path = "support/trader_context.rs"]
mod context_support;
mod support;

use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::{
    Direction, EvidenceStatus, Metric,
};
use btc_toxic_flow_monitor_rs::{api::server::router, app::AppState};
use serde_json::Value;

#[test]
fn unavailable_metrics_are_null_and_real_zero_remains_available() {
    let missing = serde_json::to_value(Metric::unavailable("USD", "not_observed")).unwrap();
    assert!(missing["value"].is_null());
    let zero = Metric::observed(0.0, "USD", "public_execution", 100, 101, 102);
    assert_eq!(zero.status, EvidenceStatus::Available);
    assert_eq!(zero.value, Some(0.0));
}

#[test]
fn nonfinite_and_not_yet_received_observations_cannot_be_facts() {
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            Metric::observed(value, "USD", "public_execution", 100, 101, 102).value,
            None
        );
    }
    assert_eq!(
        Metric::observed(10.0, "USD", "public_execution", 100, 104, 102).value,
        None
    );
    assert_eq!(
        Metric::observed(10.0, "USD", "public_execution", 104, 104, 102).value,
        None
    );
    assert_eq!(Metric::observed(10.0, "USD", "", 100, 101, 102).value, None);
    assert!(serde_json::from_str::<Direction>("\"unrecognized\"").is_err());
}

#[tokio::test]
async fn disabled_trader_context_is_explicit_read_only_and_never_a_trade_signal() {
    let mut config = context_support::config();
    config.contract_whale_monitor.enabled = false;
    let app = router(AppState::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let response = support::test_http_get(format!(
        "http://{address}/api/contract-whale/trader-context?symbol=BTC"
    ))
    .await
    .unwrap();
    assert_eq!(
        response.status(),
        reqwest::StatusCode::OK,
        "the planned context contract is missing"
    );
    let value: Value = response.json().await.unwrap();
    assert_eq!(value["version"], "trader_context_v1");
    assert_eq!(value["dataState"], "disabled");
    assert_eq!(value["readOnly"], true);
    assert_eq!(value["analysisOnly"], true);
    assert_eq!(value["executionEnabled"], false);
    assert_eq!(value["forecastStatus"], "unvalidated");
    assert_eq!(value["cases"], serde_json::json!([]));
    assert!(value.get("winRate").is_none());
    server.abort();
}

#[test] fn unrelated_grade_source_and_cutoff_cannot_attach_to_context() {
 use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::{ContextInputs,GradeAssociation,ContextBuildError};
 let mut i=ContextInputs::observation(2000,"own-source",1999).unwrap();i.grade=Some(GradeAssociation{source_event_id:"neighbor".into(),grade_process_id:"v1".into(),causal_cutoff_ms:2000,grade:"S".into()});assert_eq!(i.validate(),Err(ContextBuildError::SourceMismatch));
 i.grade.as_mut().unwrap().source_event_id="own-source".into();i.grade.as_mut().unwrap().causal_cutoff_ms=2001;assert_eq!(i.validate(),Err(ContextBuildError::SourceMismatch));i.grade.as_mut().unwrap().causal_cutoff_ms=2000;assert!(i.validate().is_ok());
}
#[test]
fn research_capture_keeps_all_forward_candidates_before_display_limit() {
    #[path = "support/trader_context_inputs.rs"]
    mod fixtures;
    use btc_toxic_flow_monitor_rs::storage::trader_context_repo as repo;
    let c=rusqlite::Connection::open_in_memory().unwrap();
    repo::initialize(&c).unwrap();
    repo::capture_research_sources(&c,&[],fixtures::NOW-1000,std::time::Instant::now()+std::time::Duration::from_secs(2)).unwrap();
    let rows=(0..25).map(|n|fixtures::moderate(&format!("capture-{n}"),fixtures::NOW-500,true)).collect::<Vec<_>>();
    repo::capture_research_sources(&c,&rows,fixtures::NOW,std::time::Instant::now()+std::time::Duration::from_secs(2)).unwrap();
    assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_sources",[],|r|r.get::<_,i64>(0)).unwrap(),25);
    repo::capture_research_sources(&c,&rows,fixtures::NOW+5000,std::time::Instant::now()+std::time::Duration::from_secs(2)).unwrap();
    assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_sources",[],|r|r.get::<_,i64>(0)).unwrap(),25);
    let old=fixtures::moderate("old",fixtures::NOW-2000,true);
    repo::capture_research_sources(&c,&[old],fixtures::NOW+5000,std::time::Instant::now()+std::time::Duration::from_secs(2)).unwrap();
    assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_sources",[],|r|r.get::<_,i64>(0)).unwrap(),25);
    let late=fixtures::moderate("after-protocol",fixtures::NOW+29*86400000-1000,true);
    repo::capture_research_sources(&c,&[late],fixtures::NOW+29*86400000,std::time::Instant::now()+std::time::Duration::from_secs(2)).unwrap();
    assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_sources",[],|r|r.get::<_,i64>(0)).unwrap(),25);
}

#[test]
fn research_capture_freezes_observed_sources_and_unattributed_behavior() {
    #[path = "support/trader_context_inputs.rs"] mod fixtures;
    use btc_toxic_flow_monitor_rs::storage::trader_context_repo as repo;
    let c=rusqlite::Connection::open_in_memory().unwrap(); repo::initialize(&c).unwrap();
    let deadline=||std::time::Instant::now()+std::time::Duration::from_secs(2);
    repo::capture_research_sources(&c,&[],fixtures::NOW-120000,deadline()).unwrap();
    let mut row=fixtures::moderate("observed-metadata",fixtures::NOW-30000,true);
    row.exchanges=serde_json::from_value(serde_json::json!([{
        "exchange":"binance","buyVolumeBtc":60.0,"sellVolumeBtc":40.0,
        "totalVolumeBtc":100.0,"buyNotionalUsd":6000.0,"sellNotionalUsd":4000.0,
        "totalNotionalUsd":10000.0,"netVolumeBtc":20.0,"tradeCount":42
    }])).unwrap();
    repo::capture_research_sources(&c,&[row.clone()],fixtures::NOW,deadline()).unwrap();
    let payload=||c.query_row("SELECT payload_json FROM contract_trader_context_research_sources WHERE source_event_id='observed-metadata'",[],|r|r.get::<_,String>(0)).unwrap();
    let first=payload(); let facts:Value=serde_json::from_str(&first).unwrap();
    assert_eq!(facts["source_admitted"],true);
    assert_eq!(facts["behavior_type"],"persistent_buy_pressure_unattributed");
    assert_eq!(facts["source_coverage"],serde_json::json!(["binance:perp"]));
    repo::capture_research_sources(&c,&[row],fixtures::NOW+5000,deadline()).unwrap();
    assert_eq!(payload(),first);
    let mut missing=fixtures::moderate("declared-only",fixtures::NOW-30000,true);
    missing.sustained_flow=None;
    repo::capture_research_sources(&c,&[missing],fixtures::NOW+5000,deadline()).unwrap();
    let unknown:String=c.query_row("SELECT payload_json FROM contract_trader_context_research_sources WHERE source_event_id='declared-only'",[],|r|r.get(0)).unwrap();
    let unknown:Value=serde_json::from_str(&unknown).unwrap();
    assert_eq!(unknown["behavior_type"],"unknown");
    assert_eq!(unknown["source_coverage"],serde_json::json!([]));
}
