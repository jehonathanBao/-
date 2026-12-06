//! Synthetic real-clock engineering evidence, not market/strategy validation.
use super::*;
use std::time::Duration;
use crate::market_data::execution_stream::{ExecutionStreamEvent,VisibleExecutionTrade,ExecutionProvenance,ExecutionMarket};
use crate::types::market::{NormalizedTrade,Venue,AggressorSide};
fn source(id:&str,end:i64)->crate::contract_whale_monitor::types::ContractWhaleSignal {
 let mut v:serde_json::Value=serde_json::from_str(r#"{"id":"fixture","ts":1,"symbol":"BTC","windowSec":60,"signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,
 "totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,"dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,"priceResponseType":"no_clear_response","flowDirection":"balanced","dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},"mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],"dataQuality":95,"discordEligible":false,"discordSent":false,"discordReason":"candidate","finalResult":"candidate","readOnly":true,"analysisOnly":true,"executionEnabled":false,
 "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction","direction":"buy","score":80,"latestSignalAt":1},
 "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,"observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,"alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,"admissionReason":"concentrated_directional_flow","status":"candidate","attribution":"persistent_buy_pressure_unattributed"}}"#).unwrap();
 v["id"]=id.into();v["ts"]=(end-1).into();v["spotConfirmation"]["latestSignalAt"]=(end-1).into();serde_json::from_value(v).unwrap()
}
async fn until(at:i64){let wait=at.saturating_sub(crate::normalizers::trade::now_ms());if wait>0{tokio::time::sleep(Duration::from_millis(wait as u64)).await;}}
async fn drain(runtime:&crate::contract_whale_monitor::behavior_evaluation_runtime::BehaviorEvaluationRuntime){
 tokio::time::timeout(Duration::from_secs(5),async{loop{let m=runtime.read_model_metrics();let c=runtime.trader_context_metrics();if m["busy"]==false&&m["historyBusy"]==false&&c["busy"]==false{break}tokio::time::sleep(Duration::from_millis(5)).await;}}).await.expect("owned projection tasks must drain");
}
#[tokio::test]
// Required default gate: <=140s real-clock fixture, not an optional ignored test.
async fn synthetic_real_clock_bus_to_production_case_and_http_preserves_price_path(){
 use crate::toxicity::tof_alert_outcome as prices;
 let path=std::env::temp_dir().join(format!("price-bus-http-{}.sqlite",uuid::Uuid::new_v4()));
 let mut config=super::tests::test_config(path.to_string_lossy().into());config.contract_whale_monitor.enabled=true;
 let state=AppState::new(config);let store=state.contract_whale_store().expect("fixture store");
 store.with_write_connection(|c|{crate::storage::trader_context_repo::initialize(c)?;prices::initialize(c)?;Ok(())}).unwrap();
 state.inner.contract_price_observer.start();state.inner.behavior_evaluation_runtime.bind_trader_price_observer(state.inner.contract_price_observer.observer.clone());
 let minute=(crate::normalizers::trade::now_ms().div_euclid(60000)+2)*60000;let start=minute-60000+100;let mut native_times=Vec::new();
 for i in 0..=24 {until(start+i*2500).await;let at=crate::normalizers::trade::now_ms();let price=100000.0+i as f64;native_times.push(at);
 state.inner.market_data_bus.publish_execution(ExecutionStreamEvent::Trade(VisibleExecutionTrade{trade:NormalizedTrade{venue:Venue::Binance,symbol:"BTC-PERP".into(),ts:at,price,size_btc:1.0,size_usd:price,aggressor_side:AggressorSide::Buy,trade_id:Some(at.to_string())},provenance:ExecutionProvenance{market:ExecutionMarket::BinanceUsdsPerpetual,provider_symbol:"BTCUSDT".into(),epoch:1,received_at_ms:at,event_time_ms:at,transaction_time_ms:at},total_quantity:1.0,normal_quantity:1.0}));}
 tokio::time::timeout(Duration::from_secs(1),async{while state.inner.contract_price_observer.observer.lock().batch().len()<25{tokio::task::yield_now().await;}}).await.unwrap();
 let end=minute;
 assert!((native_times[0]-(end-60000)).abs()<=1000);assert!((native_times.last().unwrap()-end).abs()<=1000);
 let sources=vec![source("synthetic-first",end-60000),source("synthetic-last",end)];
 assert!(sources.iter().all(|s|(s.ts+1)%60000==0));
 store.upsert_contract_whale_signals(&sources).unwrap();
 store.with_write_connection(|c|{for t in (end-180000..=end).step_by(1000){prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:t,received_at_ms:t,price:if t<end-120000{100.0}else{100.4}},t)?;}
 for t in (end-60000..end).step_by(1000){c.execute("INSERT INTO contract_flow_1s(ts_bucket,exchange,symbol,market_type,source_role,buy_volume_btc,sell_volume_btc,buy_notional_usd,sell_notional_usd,trade_count,created_at)VALUES(?1,'binance','BTC','perp','primary',1,0.5,100,50,10,?2)",rusqlite::params![t,t+1000])?;}Ok(())}).unwrap();
 // Fixed three genuine cutoffs; no retry-until-favorable case selection.
 let mut final_tick_start=0;
 for _ in 0..3 {let next=(crate::normalizers::trade::now_ms().div_euclid(5000)+1)*5000+100;until(next).await;let now=crate::normalizers::trade::now_ms();final_tick_start=now;
 store.with_write_connection(|c|{for t in (end+1000..=now).step_by(1000){prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:t,received_at_ms:t,price:100.4},t)?;}Ok(())}).unwrap();
 state.inner.behavior_evaluation_runtime.tick(Some(store.clone()),FlowState{symbol:"BTC".into(),updated_at:0,windows:Default::default()},now,end-600000).await.unwrap();drain(&state.inner.behavior_evaluation_runtime).await;}
 let final_tick_end=crate::normalizers::trade::now_ms();
 let expected_path=(end-180000..=final_tick_start).step_by(1000).map(|ts_ms|crate::contract_whale_monitor::execution_process::ExecutionPricePoint{ts_ms,price:if ts_ms<end-120000{100.0}else{100.4}}).collect::<Vec<_>>();
 let expected=crate::contract_whale_monitor::execution_process::build_execution_processes(&sources,&expected_path,final_tick_start).pop().expect("exact synthetic candidates must form a process");
 let router=crate::api::server::router(state.clone());let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let address=listener.local_addr().unwrap();
 let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
 let response=reqwest::Client::builder().no_proxy().build().unwrap().get(format!("http://{address}/api/contract-whale/trader-context?symbol=BTC")).send().await.unwrap();
 assert!(response.status().is_success());let body:serde_json::Value=response.json().await.unwrap();server.abort();let _=server.await;
 state.inner.contract_price_observer.stop();drain(&state.inner.behavior_evaluation_runtime).await;
 let cases=body["cases"].as_array().expect("public cases");
 assert_eq!(body["dataState"],"fresh");
 let cutoff=body["asOfMs"].as_i64().unwrap();assert!((final_tick_start..=final_tick_end).contains(&cutoff));assert_eq!(body["evidenceCutoffMs"],cutoff);
 let expected_case=cases.iter().find(|c|c["sourceEventId"]=="synthetic-last"&&c["executionProcessId"]==expected.process.process_id&&c["caseId"]==expected.process.process_id).unwrap_or_else(||panic!("exact target production case missing: {}",body));
 let evidence=expected_case["confluence"]["sources"].as_array().unwrap().iter().find(|s|s["venue"]=="binance"&&s["market"]=="perp").and_then(|s|s.get("pricePath")).filter(|p|p["responseBps"]["status"]=="available").unwrap_or_else(||panic!("target bus to production case to HTTP path missing: {} ; {}",body,state.inner.behavior_evaluation_runtime.trader_context_metrics()));
 assert!(native_times.contains(&evidence["end"]["transactionAtMs"].as_i64().unwrap()));
 assert_eq!(body["readOnly"],true);assert_eq!(body["executionEnabled"],false);assert_eq!(body["forecastStatus"],"unvalidated");assert!(evidence["nativeSlotCoverage"].as_f64().unwrap()>=0.95);
 assert!(evidence["end"]["activationFenceMs"].as_i64().unwrap()<=body["evidenceCutoffMs"].as_i64().unwrap());assert!(!serde_json::to_string(evidence).unwrap().contains("trade_id"));
 store.with_connection(|c|{assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_anchors",[],|r|r.get::<_,i64>(0))?,0);Ok(())}).unwrap();
 drop(store);drop(state);for file in [path.clone(),path.with_extension("sqlite-wal"),path.with_extension("sqlite-shm")]{match std::fs::remove_file(file){Ok(())=>{},Err(e)if e.kind()==std::io::ErrorKind::NotFound=>{},Err(e)=>panic!("cleanup: {e}")}}
}
