#![cfg(all(target_os="linux",target_arch="x86_64"))]
#![recursion_limit="512"]
//! Synthetic workload based on anonymous physical metadata, not strategy validation.
use btc_toxic_flow_monitor_rs as monitor;
use monitor::storage::contract_whale_repo::ContractWhaleRepo;
use monitor::{storage::{SqliteStore,trader_context_repo as repo},contract_whale_monitor::{types::ContractWhaleSignal,behavior_evaluation_runtime::BehaviorEvaluationRuntime},types::flow::FlowState};
use std::{sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Duration,Instant},collections::BTreeMap};
fn source(id:&str,ts:i64)->ContractWhaleSignal {
 let mut v:serde_json::Value=serde_json::from_str(r#"{"id":"synthetic","ts":1,"symbol":"BTC","windowSec":60,"signalType":"aggressive_buy","direction":"buy","severity":"medium","score":50,"totalVolumeBtc":100.0,"netVolumeBtc":20.0,"totalNotionalUsd":10000.0,"dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,"priceResponseType":"no_clear_response","flowDirection":"balanced","dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},"mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],"dataQuality":95,"discordEligible":false,"discordSent":false,"discordReason":"candidate","finalResult":"candidate","readOnly":true,"analysisOnly":true,"executionEnabled":false,"spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction","direction":"buy","score":80,"latestSignalAt":1},"sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,"observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,"alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,"admissionReason":"concentrated_directional_flow","status":"candidate","attribution":"persistent_buy_pressure_unattributed"}}"#).unwrap();
 v["id"]=id.into();v["ts"]=ts.into();v["spotConfirmation"]["latestSignalAt"]=ts.into();serde_json::from_value(v).unwrap()
}
fn flow(at:i64)->FlowState {
 let window=serde_json::from_value(serde_json::json!({"symbol":"BTC","windowMs":60000,"nowTs":at,"aggressiveBuyBtc":450.0,"aggressiveSellBtc":250.0,"aggressiveBuyUsd":45000.0,"aggressiveSellUsd":25000.0,"netAggressiveBtc":200.0,"absAggressiveBtc":700.0,"tradeCount":1000,"buyTradeCount":600,"sellTradeCount":400,"avgTradeSizeBtc":0.7,"maxTradeSizeBtc":10.0,"venueBreakdown":{},"midStart":100.0,"midEnd":100.4,"priceMoveBps":40.0,"spreadBpsMedian":1.0,"imbalance10bpsMedian":0.2,"dataQuality":{"hasTrades":true,"hasBooks":true,"activeVenues":["binance"],"staleVenues":[]}})).unwrap();
 FlowState{symbol:"BTC".into(),updated_at:at,windows:BTreeMap::from([("60000".into(),window)])}
}
    #[tokio::test]
    async fn r54_representative_source_shape_and_lease_cycles() {
        use monitor::toxicity::tof_alert_outcome as prices;
        use monitor::contract_whale_monitor::{behavior_evaluation,behavior_diagnostics,hunter_case_ledger};
        let path=std::env::temp_dir().join(format!("r54-representative-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
        let now=1_800_000_030_000_i64;
        let original=vec![source("synthetic-original-a",now-90000),source("synthetic-original-b",now-30000)];
        store.with_write_connection(|c|{repo::initialize(c)?;prices::initialize(c)?;c.execute_batch("CREATE TABLE r35_unrelated_probe(n INTEGER)")?;Ok(())}).unwrap();
        let path=store.path().to_path_buf();
        let mut history=original.clone();let mut shadow=Vec::new();
        for n in 0..198 {let mut s=original[1].clone();s.id=format!("synthetic-r54-history-{n:04}");s.ts=now-60000+n*100;history.push(s);}
        for n in 0..1500 {let mut s=original[1].clone();s.id=format!("synthetic-r54-shadow-{n:04}");s.ts=now-55000+n*20;shadow.push(s);}
        store.upsert_contract_whale_signals(&history).unwrap();
        let keeper=rusqlite::Connection::open(&path).unwrap();
        behavior_evaluation::initialize(&keeper).unwrap();behavior_diagnostics::initialize(&keeper).unwrap();hunter_case_ledger::initialize(&keeper).unwrap();
        keeper.execute_batch("PRAGMA wal_autocheckpoint=0;BEGIN").unwrap();
        for s in &shadow {keeper.execute("INSERT INTO contract_execution_shadow_sources(source_event_id,ts,payload_json)VALUES(?1,?2,?3)",rusqlite::params![s.id,s.ts,serde_json::to_string(s).unwrap()]).unwrap();}
        let public_prices=(now-7200000..=now+90000).step_by(1000).map(|at|monitor::contract_whale_monitor::execution_process::ExecutionPricePoint{ts_ms:at,price:if at<now-150000{100.0}else{100.4}}).collect::<Vec<_>>();
        for p in &public_prices {prices::observe_price(&keeper,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price},p.ts_ms).unwrap();}
        // Upgrade fixture already has archived historical prices. Keep the
        // production 4096-row copy guard; only the incremental tail is new.
        let archived=public_prices.iter().filter(|p|p.ts_ms<=now-10000).map(|p|monitor::contract_whale_monitor::trader_context::types::ClockedPrice{source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_at_ms:p.ts_ms,received_at_ms:p.ts_ms,price:p.price}).collect::<Vec<_>>();
        for chunk in archived.chunks(4096){repo::observe_prices(&keeper,chunk,now,Instant::now()+Duration::from_secs(30)).unwrap();}
        keeper.execute_batch("COMMIT").unwrap();
        // A persisted cohort is the upgrade starting state, not a fresh 28-day
        // database. All values below are synthetic and never leave this fixture.
        let mut all=history.clone();all.extend(shadow);
        repo::capture_research_sources(&keeper,&all,now-5000,Instant::now()+Duration::from_secs(30)).unwrap();
        let processes=monitor::contract_whale_monitor::execution_process::build_execution_processes(&all,&public_prices.iter().filter(|p|p.ts_ms<=now).cloned().collect::<Vec<_>>(),now);
        for p in &processes {for id in &p.process.source_event_ids {if let Some(s)=all.iter().find(|s|&s.id==id){repo::remember_source(&keeper,&p.process.process_id,&s.id,&monitor::contract_whale_monitor::execution_process::evaluate_source_admission(s).causal_evidence_key,now-5000,None).unwrap();}}}
        keeper.execute_batch("CREATE TABLE contract_trader_context_r54_snapshot(id INTEGER PRIMARY KEY,at INTEGER,payload TEXT);CREATE INDEX r54_snapshot_clock ON contract_trader_context_r54_snapshot(at);CREATE TABLE contract_trader_context_r54_venue(id TEXT PRIMARY KEY,at INTEGER,payload TEXT);CREATE INDEX r54_venue_clock ON contract_trader_context_r54_venue(at);CREATE TABLE r54_other_writes(id INTEGER PRIMARY KEY,at INTEGER,payload TEXT);BEGIN").unwrap();
        {
            let mut insert=keeper.prepare("INSERT INTO contract_trader_context_first_observations VALUES(?1,?2,?3,?4,?5)").unwrap();
            for n in 0..154000 {insert.execute(rusqlite::params![format!("synthetic-case-{n:08}-{}","c".repeat(40)),format!("synthetic-source-{n:08}-public"),format!("{n:064x}"),now-5000,serde_json::json!({"price":100.4,"sourceAtMs":now-6000,"receivedAtMs":now-6000,"source":"public_composite"}).to_string()]).unwrap();}
            let payload=serde_json::json!({"symbol":"BTC","levels":vec![(100.4,1.0);64],"synthetic":true}).to_string();
            let mut insert=keeper.prepare("INSERT INTO contract_trader_context_r54_venue VALUES(?1,?2,?3)").unwrap();
            for n in 0..12000 {insert.execute(rusqlite::params![format!("synthetic-venue-{n:08}"),now-5000,payload]).unwrap();}
        }
        keeper.execute_batch("COMMIT").unwrap();
        let shape_payload=serde_json::json!({"symbol":"BTC","prices":vec![100.4;2000],"synthetic":true}).to_string();
        let namespace=||keeper.query_row("SELECT COALESCE(SUM(pgsize),0)FROM dbstat WHERE aggregate=TRUE AND name IN(SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')",[],|r|r.get::<_,i64>(0)).unwrap();
        let mut row=0;
        while namespace()<166*1024*1024 {
            keeper.execute_batch("BEGIN").unwrap();
            for _ in 0..64 {keeper.execute("INSERT INTO contract_trader_context_r54_snapshot VALUES(?1,?2,?3)",rusqlite::params![row,now-5000,shape_payload]).unwrap();row+=1;}
            keeper.execute_batch("COMMIT").unwrap();
        }
        let namespace_bytes=namespace();
        keeper.execute_batch("CREATE TEMP TABLE r54_frozen_first AS SELECT case_id,source_event_id,evidence_key,observed_at_ms FROM contract_trader_context_first_observations").unwrap();
        let first_count:i64=keeper.query_row("SELECT COUNT(*) FROM r54_frozen_first",[],|r|r.get(0)).unwrap();
        keeper.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);CREATE TABLE r54_retained_space(p);INSERT INTO r54_retained_space VALUES(zeroblob(35000000));PRAGMA wal_checkpoint(RESTART)").unwrap();
        keeper.execute("INSERT INTO r35_unrelated_probe VALUES(1)",[]).unwrap();
        let physical_wal=std::fs::metadata(format!("{}-wal",path.display())).unwrap().len();
        assert!(physical_wal>32*1024*1024);assert!((namespace_bytes as u64)+physical_wal<242*1024*1024);
        struct OtherWriter {stop:Arc<AtomicBool>,worker:Option<std::thread::JoinHandle<u64>>}
        impl Drop for OtherWriter {fn drop(&mut self){self.stop.store(true,Ordering::Release);if let Some(w)=self.worker.take(){let _=w.join();}}}
        let stop=Arc::new(AtomicBool::new(false));let flag=stop.clone();let writer=store.clone();
        let worker=std::thread::spawn(move|| {let mut n=0;while !flag.load(Ordering::Acquire) {writer.with_write_connection(|c|{c.execute("INSERT INTO r54_other_writes VALUES(?1,?2,?3)",rusqlite::params![n,now,"synthetic-other-prefix"])?;Ok(())}).unwrap();n+=1;std::thread::sleep(Duration::from_millis(40));}n});
        let mut other=OtherWriter{stop,worker:Some(worker)};let runtime=BehaviorEvaluationRuntime::default();let started=Instant::now();let mut records=Vec::new();
        for tick in 0..12 {
            tokio::time::sleep(Duration::from_millis((tick*5000_u64).saturating_sub(started.elapsed().as_millis()as u64))).await;
            let cutoff=now+started.elapsed().as_millis()as i64;
            let tick_result=runtime.tick(Some(store.clone()),flow(cutoff),cutoff,now-14400000).await;
            let drained=tokio::time::timeout(Duration::from_secs(5),async {
                loop {let r=runtime.read_model_metrics();let c=runtime.trader_context_metrics();if r["busy"]==false&&r["historyBusy"]==false&&c["busy"]==false{break;}tokio::time::sleep(Duration::from_millis(5)).await;}
            }).await.is_ok();
            let metrics=runtime.trader_context_metrics();let cutoff_db:Option<i64>=keeper.query_row("SELECT MAX(evidence_cutoff_ms)FROM contract_trader_context_current",[],|r|r.get(0)).unwrap();
            let measured_at=now+started.elapsed().as_millis()as i64;
            let snapshot=runtime.trader_context_snapshot(true,measured_at);
            records.push(serde_json::json!({"tick":tick,"cutoff":cutoff,"measuredAt":measured_at,"sourceSnapshot":runtime.read_model_snapshot(measured_at),"tickOk":tick_result.is_ok(),"drained":drained,"dataState":snapshot.data_state,"caseCount":snapshot.cases.len(),"sourceMetrics":runtime.read_model_metrics(),"contextMetrics":metrics,"persistedCutoff":cutoff_db,"retention":store.writer_diagnostics().wal_retention}));
            keeper.execute_batch("PRAGMA wal_checkpoint(PASSIVE)").unwrap();keeper.execute("INSERT INTO r35_unrelated_probe VALUES(?1)",[tick+2]).unwrap();
        }
        other.stop.store(true,Ordering::Release);let writes=other.worker.take().unwrap().join().unwrap();
        let persisted:i64=keeper.query_row("SELECT COUNT(*)FROM r54_other_writes",[],|r|r.get(0)).unwrap();assert_eq!(persisted,writes as i64);
        let changed:i64=keeper.query_row("SELECT COUNT(*)FROM(SELECT case_id,source_event_id,evidence_key,observed_at_ms FROM r54_frozen_first EXCEPT SELECT case_id,source_event_id,evidence_key,observed_at_ms FROM contract_trader_context_first_observations)",[],|r|r.get(0)).unwrap();
        let first_unchanged=changed==0;
        let retention=store.writer_diagnostics().wal_retention;
        let qualified=first_unchanged&&retention.opened>=2&&retention.released>=1&&records.iter().all(|r|r["tickOk"]==true&&r["drained"]==true&&r["dataState"]=="fresh"&&r["persistedCutoff"]==r["contextMetrics"]["lastRun"]["cutoffMs"]&&r["persistedCutoff"]==r["sourceSnapshot"]["asOfMs"]&&r["persistedCutoff"].as_i64().unwrap_or(0)>=r["cutoff"].as_i64().unwrap_or(i64::MAX)&&r["persistedCutoff"].as_i64().unwrap_or(i64::MAX)<=r["measuredAt"].as_i64().unwrap_or(0)&&r["contextMetrics"]["lastRun"]["status"]=="published"&&r["contextMetrics"]["lastRun"]["intakeDeferredCode"].is_null()&&r["contextMetrics"]["lastRun"]["archiveDeferredCode"].is_null());
        eprintln!("R54_REPRESENTATIVE {}",serde_json::json!({"syntheticOnly":true,"shapeBasedOnAnonymousMetadata":true,"namespaceBytes":namespace_bytes,"physicalWalBytes":physical_wal,"sourceCount":all.len(),"firstObservationRows":first_count,"firstObservationsUnchanged":first_unchanged,"otherWrites":writes,"otherPersisted":persisted,"elapsedMs":started.elapsed().as_millis(),"records":records,"qualified":qualified}));
        drop(runtime);drop(other);drop(keeper);drop(store);let _=std::fs::remove_file(path);
        assert!(qualified,"representative combined candidate did not preserve every actual task; evidence retained above");
    }
