//! Frozen synthetic raw packets shared with the independent Python oracle.
use super::*;
use super::super::{types::*,inputs,confluence,pressure};
use crate::{market_data::{event_bus::{MarketDataBus,MarketDataEvent},execution_stream::ExecutionStreamEvent},storage::trader_context_venue_prices::{write_work,read_response}};
use sha2::Digest;
use crate::contract_whale_monitor::{aggregator::aggregate_1s_buckets,types::{ContractTrade,ContractTradeSide,ContractExchange}};
use std::{sync::atomic::{AtomicI64,Ordering},time::{Instant,Duration}};
static SYNTHETIC_CLOCK:AtomicI64=AtomicI64::new(100000);
fn synthetic_now()->i64{SYNTHETIC_CLOCK.load(Ordering::SeqCst)}
fn deadline()->Instant{Instant::now()+Duration::from_secs(2)}
fn persist(c:&mut rusqlite::Connection,observer:&mut PriceObserver,at:i64){
    let work=observer.work_if_active().unwrap();
    {let tx=c.transaction().unwrap();write_work(&tx,&work,at,deadline()).unwrap();tx.commit().unwrap();}
    assert!(observer.committed(&work,at+1));
}
fn context(c:&rusqlite::Connection,observer:&PriceObserver,cutoff:i64)->ContextInputs{
    let mut input=ContextInputs::observation(cutoff,"synthetic-raw-price-contract",160000).unwrap();
    input.venues=inputs::flow_windows(c,100000,160000,cutoff).unwrap();
    input.flow=input.venues.first().cloned();
    let mut cache=std::collections::HashMap::new();
    inputs::attach_venue_price_paths(c,&mut input,observer.read_authority(cutoff).as_ref(),deadline(),&mut cache).unwrap_or_else(|error|{
        let payload:String=c.query_row("SELECT payload_json FROM contract_trader_context_venue_price_batches LIMIT 1",[],|r|r.get(0)).unwrap();
        let parsed:Vec<TradePriceObservation>=serde_json::from_str(&payload).unwrap();
        let encoded=serde_json::to_string(&parsed).unwrap();
        let first=payload.bytes().zip(encoded.bytes()).position(|(a,b)|a!=b).unwrap_or(0);
        panic!("{error}; serialization first difference at {first}, original={:?}, parsed={:?}",&payload[first.saturating_sub(20)..(first+30).min(payload.len())],&encoded[first.saturating_sub(20)..(first+30).min(encoded.len())]);
    });
    input
}
#[tokio::test]
async fn raw_parser_bus_service_sql_cutoffs_and_dual_conventions_match_independent_oracle(){
    let fixture:serde_json::Value=serde_json::from_str(include_str!("../../../tests/fixtures/contract_price_synthetic_v1.json")).unwrap();
    let oracle:serde_json::Value=serde_json::from_str(include_str!("../../../tests/fixtures/contract_price_synthetic_v1.expected.json")).unwrap();
    assert_eq!(format!("{:x}",sha2::Sha256::digest(include_bytes!("../../../tests/fixtures/contract_price_synthetic_v1.json"))),oracle["fixtureSha256"].as_str().unwrap());
    let mut c=rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE contract_flow_1s(ts_bucket INTEGER,exchange TEXT,market_type TEXT,symbol TEXT,buy_volume_btc REAL,sell_volume_btc REAL,buy_notional_usd REAL,sell_notional_usd REAL,created_at INTEGER,PRIMARY KEY(ts_bucket,exchange,market_type,symbol));").unwrap();
    crate::storage::trader_context_repo::initialize(&c).unwrap();
    let bus=MarketDataBus::new(256);let mut general=bus.subscribe();let mut execution=bus.subscribe_execution();
    let service=PriceObservationService::new(bus.clone());service.start_with_clock(synthetic_now);
    let mut general_trades=Vec::new();
    let mut total=0.0;let mut normal=0.0;let mut total_usd=0.0;let mut normal_usd=0.0;
    for row in fixture["raw"].as_array().unwrap(){
        let rx=row["receivedAtMs"].as_i64().unwrap();SYNTHETIC_CLOCK.store(row["observedAtMs"].as_i64().unwrap(),Ordering::SeqCst);
        crate::connectors::binance::handle_synthetic_price_message(&row["payload"].to_string(),&bus,rx,synthetic_now);
        let q=std::iter::from_fn(||general.try_recv().ok()).find_map(|e|if let MarketDataEvent::Trade(t)=e{Some(t)}else{None}).unwrap();
        let nq=std::iter::from_fn(||execution.try_recv().ok()).find_map(|e|if let ExecutionStreamEvent::Trade(t)=e{Some(t)}else{None}).unwrap();
        assert_eq!(q.size_btc,100.0);assert_eq!(nq.total_quantity,q.size_btc);
        assert_eq!(nq.trade.size_btc,nq.normal_quantity);assert_eq!(nq.trade.size_usd,nq.normal_quantity*q.price);
        total+=q.size_btc;normal+=nq.normal_quantity;total_usd+=q.size_usd;normal_usd+=nq.trade.size_usd;
        if q.ts<160000 {general_trades.push(ContractTrade{ts:q.ts,exchange:ContractExchange::Binance,symbol:"BTC".into(),market:"perp".into(),price:q.price,qty_btc:q.size_btc,notional_usd:q.size_usd,side:ContractTradeSide::Buy,raw_trade_count:Some(1)});}
        for _ in 0..10 {tokio::task::yield_now().await;}
    }
    // Existing aggregation consumes q from the general bus. Persistence below is
    // an explicit synthetic SQL fixture seam, not the live collector/repository.
    let buckets=aggregate_1s_buckets(&general_trades);assert_eq!(buckets.len(),60);
    for bucket in buckets {
        c.execute("INSERT INTO contract_flow_1s VALUES(?1,'binance','perp','BTC',?2,?3,?4,?5,160010)",rusqlite::params![bucket.ts_bucket,bucket.buy_volume_btc,bucket.sell_volume_btc,bucket.buy_notional_usd,bucket.sell_notional_usd]).unwrap();
    }
    assert_eq!(total,oracle["totalQuantity"].as_f64().unwrap());assert_eq!(normal,oracle["normalQuantity"].as_f64().unwrap());
    assert!((total_usd-oracle["totalNotionalUsd"].as_f64().unwrap()).abs()<1e-6);
    assert!((normal_usd-oracle["normalNotionalUsd"].as_f64().unwrap()).abs()<1e-6);
    let mut observer=service.observer.lock();
    assert_eq!(observer.batch().len(),oracle["sampledRows"].as_u64().unwrap() as usize);
    assert_eq!(observer.batch()[0].price,100000.0,"zero nq first price survives later same-slot nq10 price100001");
    let old=context(&c,&observer,165000);assert_eq!(confluence::build_confluence(&old).sources[0].price_response_bps.status,EvidenceStatus::Unavailable);
    persist(&mut c,&mut observer,170000);
    let confirmation=observer.work_if_active().unwrap();
    {let tx=c.transaction().unwrap();write_work(&tx,&confirmation,170002,deadline()).unwrap();tx.commit().unwrap();}
    assert_eq!(context(&c,&observer,175000).venue_price_paths[0].response_bps.status,EvidenceStatus::Unavailable,"SQL ACK without callback cannot activate");
    assert!(observer.committed(&confirmation,170003));
    for cutoff in [165000,174999] {assert_eq!(context(&c,&observer,cutoff).venue_price_paths[0].response_bps.status,EvidenceStatus::Unavailable);}
    let mut input=context(&c,&observer,175000);
    assert_eq!(input.flow.as_ref().unwrap().buy_btc,6100.0,"SQL flow carries general q, not nq");
    let last=confluence::build_confluence(&input).sources[0].price_response_bps.value.unwrap();
    assert!((last-oracle["simpleBps"].as_f64().unwrap()).abs()<1e-8);
    for (key,target) in [("start",&mut input.window_start_price),("end",&mut input.window_end_price)] {
        let p=&fixture["composite"][key];*target=Some(ClockedPrice{source:"monitor_btc_composite_mid".into(),source_at_ms:p["sourceAtMs"].as_i64().unwrap(),received_at_ms:p["receivedAtMs"].as_i64().unwrap(),price:p["price"].as_f64().unwrap()});
    }
    let p=pressure::build_pressure(&input);let log=p.price_move_bps.value.unwrap();
    assert!((log-oracle["logBps"].as_f64().unwrap()).abs()<1e-8);assert_ne!(log,last);
    let mut six_million=input.clone();let flow=six_million.flow.as_mut().unwrap();
    flow.buy_usd=fixture["composite"]["flow"]["buyUsd"].as_f64().unwrap();flow.sell_usd=fixture["composite"]["flow"]["sellUsd"].as_f64().unwrap();
    flow.buy_btc=80.0;flow.sell_btc=20.0;
    assert!((pressure::build_pressure(&six_million).response_per_million_net.value.unwrap()-oracle["responsePerMillionNet"].as_f64().unwrap()).abs()<1e-8);
    assert_eq!(p.return_convention.as_deref(),Some("log_bps"));
    assert_eq!(input.venue_price_paths[0].return_convention.as_deref(),Some("simple_bps"));
    assert_eq!(input.venue_price_paths[0].price_eligibility.as_deref(),Some("validated_aggtrade_including_zero_normal_quantity"));
    for variant in 0..5 {
        let mut bad=input.clone();let path=&mut bad.venue_price_paths[0];
        match variant {0=>path.venue="okx".into(),1=>path.window_end_at_ms-=1,2=>path.end.as_mut().unwrap().activation_fence_ms=180000,3=>path.return_convention=Some("log_bps".into()),_=>path.end.as_mut().unwrap().price*=2.0}
        assert_eq!(confluence::build_confluence(&bad).sources[0].price_response_bps.status,EvidenceStatus::Unavailable);
        assert_eq!(pressure::build_pressure(&bad).price_move_bps.value,Some(log));
    }
    let mut missing=input.clone();missing.window_start_price=None;
    assert_eq!(pressure::build_pressure(&missing).price_move_bps.status,EvidenceStatus::Unavailable);
    assert_eq!(confluence::build_confluence(&missing).sources[0].price_response_bps.value,Some(last));
    // A later unrelated gap cannot rewrite the frozen earlier cutoff.
    let frozen=serde_json::to_value(confluence::build_confluence(&input)).unwrap();
    observer.record_gap(1,180000,"identity_conflict");persist(&mut c,&mut observer,180001);
    assert_eq!(read_response(&c,&observer.read_authority(185000).unwrap(),100000,160000,deadline()).unwrap().response_bps.status,EvidenceStatus::Available,"gap outside actual path envelope cannot revoke unrelated history");
    assert_eq!(serde_json::to_value(confluence::build_confluence(&context(&c,&observer,175000))).unwrap(),frozen);
    assert_eq!(context(&c,&observer,165000).venue_price_paths[0].response_bps.status,EvidenceStatus::Unavailable);
    c.execute("UPDATE contract_flow_1s SET buy_volume_btc=999999,buy_notional_usd=999999999,created_at=180000",[]).unwrap();
    assert!(context(&c,&observer,165000).venues.is_empty(),"later upsert may remove old flow, never substitute later quantities");
    drop(observer);
    for missing in [false,true] {
        let mut invalid=fixture["raw"][0]["payload"].clone();
        invalid["data"]["a"]=serde_json::json!(999);invalid["data"]["T"]=serde_json::json!(180000);invalid["data"]["E"]=serde_json::json!(180001);
        invalid["data"]["nq"]=serde_json::json!("101");if missing{invalid["data"].as_object_mut().unwrap().remove("nq");}
        SYNTHETIC_CLOCK.store(180003,Ordering::SeqCst);
        crate::connectors::binance::handle_synthetic_price_message(&invalid.to_string(),&bus,180002,synthetic_now);
        let q=std::iter::from_fn(||general.try_recv().ok()).find_map(|e|if let MarketDataEvent::Trade(t)=e{Some(t)}else{None}).unwrap();assert_eq!(q.size_btc,100.0);
        let events:Vec<_>=std::iter::from_fn(||execution.try_recv().ok()).collect();
        assert!(events.iter().any(|e|matches!(e,ExecutionStreamEvent::Reset{..})));assert!(!events.iter().any(|e|matches!(e,ExecutionStreamEvent::Trade(_))));
        for _ in 0..10{tokio::task::yield_now().await;}
        assert!(service.observer.lock().batch().is_empty(),"invalid/missing nq never borrows general q to mint a price sample");
    }
    service.stop();
}

#[test]
fn reset_lag_and_overflow_sql_paths_remain_unavailable(){
    for variant in 0..3 {
        let mut c=rusqlite::Connection::open_in_memory().unwrap();c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        crate::storage::trader_context_repo::initialize(&c).unwrap();
        let mut observer=PriceObserver::default();
        let (start,end,cutoff)=if variant==2 {
            for n in 0..MAX_PENDING as i64 {let at=100000+n*2500;assert!(observer.observe(&super::tests::trade(at),at));}
            let end=100000+MAX_PENDING as i64*2500;
            assert!(!observer.observe(&super::tests::trade(end),end),"actual capacity overflow records its gap");
            assert_eq!(observer.gaps.back().unwrap().reason,"unverified_identity_or_capacity");
            let mut at=end+1;
            for _ in 0..66 {
                if observer.pending.is_empty()&&observer.awaiting.is_empty()&&observer.gaps.is_empty(){break}
                persist(&mut c,&mut observer,at);at+=2;
            }
            assert!(observer.pending.is_empty()&&observer.awaiting.is_empty());
            (end-60000,end,at/5000*5000+5000)
        }else{
            for at in (100000..=160000).step_by(2500){assert!(observer.observe(&super::tests::trade(at),at));}
            persist(&mut c,&mut observer,165000);persist(&mut c,&mut observer,165002);
            observer.stream_break(if variant==0{2}else{1},165004);
            persist(&mut c,&mut observer,165005);
            (100000,160000,175000)
        };
        let path=read_response(&c,&observer.read_authority(cutoff).unwrap(),start,end,deadline()).unwrap();
        let mut input=ContextInputs::observation(cutoff,"synthetic-gap-sql",end).unwrap();
        input.venues=vec![WindowFlow{source:"binance_perp_execution".into(),venue:"binance".into(),market:"perp".into(),start_ms:start,end_ms:end,known_at_ms:end+1,buy_btc:2.0,sell_btc:1.0,buy_usd:200000.0,sell_usd:100000.0,coverage:1.0}];
        input.flow=input.venues.first().cloned();input.venue_price_paths=vec![path];assert_eq!(confluence::build_confluence(&input).sources[0].price_response_bps.status,EvidenceStatus::Unavailable);
    }
}

#[test]
fn decimal_price_storage_roundtrip_preserves_original_bits_and_digest(){
    assert_eq!(serde_json::from_str::<f64>("100008.33333333333").unwrap().to_bits(),0x40f86a8555555554,"ordinary JSON number semantics remain unchanged");
    for price in [100008.33333333333,100013.33333333333,0.0000012345678901234567,1.2345678901234567e100] {
        let mut observer=PriceObserver::default();let mut trade=super::tests::trade(100000);
        trade.trade.price=price;trade.trade.size_usd=price;assert!(observer.observe(&trade,100000));
        let row=observer.batch().remove(0);let payload=serde_json::to_string(&row).unwrap();
        let restored:TradePriceObservation=serde_json::from_str(&payload).unwrap();
        let encoded=serde_json::to_string(&restored).unwrap();
        let original_sha=format!("{:x}",sha2::Sha256::digest(payload.as_bytes()));
        let restored_sha=format!("{:x}",sha2::Sha256::digest(encoded.as_bytes()));
        assert_eq!(restored.price.to_bits(),row.price.to_bits(),"original_bits={:016x} restored_bits={:016x} original_payload={} original_sha={} restored_payload={} restored_sha={}",row.price.to_bits(),restored.price.to_bits(),payload,original_sha,encoded,restored_sha);
        assert_eq!(payload,encoded);assert_eq!(original_sha,restored_sha);
    }
}

#[test]
fn stored_price_decoder_keeps_legacy_numeric_json_and_rejects_invalid_prices(){
    let mut observer=PriceObserver::default();assert!(observer.observe(&super::tests::trade(100000),100000));
    let row=observer.batch().remove(0);let original=serde_json::to_string(&row).unwrap();
    assert_eq!(serde_json::from_str::<TradePriceObservation>(&original).unwrap(),row);
    for token in ["\"100000\"","true","null","1e999","NaN","0","-1"] {
        let payload=original.replace("\"price\":100000.0",&format!("\"price\":{token}"));
        assert_ne!(payload,original);
        assert!(serde_json::from_str::<TradePriceObservation>(&payload).is_err(),"invalid stored price {token}");
    }
}
