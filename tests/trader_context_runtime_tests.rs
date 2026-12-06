#![recursion_limit = "512"]
#[path = "support/trader_context_inputs.rs"]
mod inputs;
use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::trader_context::TraderContextRuntime, storage::SqliteStore,
    toxicity::tof_alert_outcome as prices,
};
async fn drain(rt: &TraderContextRuntime) {
    for _ in 0..600 {
        if rt.metrics()["busy"] == false {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("context worker did not drain");
}

// Readiness belongs to the fixture, not to production budget exceptions.
async fn drain_ledger(rt: &TraderContextRuntime, end: tokio::time::Instant) -> bool {
    while rt.metrics()["ledgerBusy"] == true {
        if tokio::time::Instant::now() >= end { return false; }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    true
}
async fn verified_empty_ledger(rt: &TraderContextRuntime, store: &SqliteStore) {
    let started = tokio::time::Instant::now();
    let end = started + std::time::Duration::from_secs(3);
    loop {
        assert!(tokio::time::Instant::now() < end, "empty ledger discovery unavailable: {}", rt.metrics());
        assert!(drain_ledger(rt, end).await, "ledger preparation did not drain: {}", rt.metrics());
        assert!(tokio::time::Instant::now() < end, "empty ledger discovery unavailable: {}", rt.metrics());
        let before = rt.metrics()["ledgerIdleSkips"].as_u64().unwrap();
        let scheduled = rt.schedule_ledger(store.clone(), inputs::NOW + started.elapsed().as_millis() as i64);
        let after = rt.metrics();
        if !scheduled && after["ledgerIdleSkips"].as_u64().unwrap() == before + 1 {
            return; // Actual successful empty discovery, not merely busy=false.
        }
        assert!(drain_ledger(rt, end).await, "ledger preparation did not drain: {}", rt.metrics());
        assert!(tokio::time::Instant::now() < end, "empty ledger discovery unavailable: {}", rt.metrics());
        tokio::time::sleep(std::time::Duration::from_millis(250).min(end.saturating_duration_since(tokio::time::Instant::now()))).await;
    }
}
fn first_cohort_recorded(
    store: &SqliteStore, rt: &TraderContextRuntime,
    process: &btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::ExecutionProcess,
    sources: &[btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal],
    next_cutoff: i64,
) {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::evaluate_source_admission;
    let metrics = rt.metrics();
    assert_eq!(metrics["lastRun"]["status"], "published", "first context did not publish: {metrics}");
    assert!(metrics["lastRun"]["intakeDeferredCode"].is_null(), "first cohort was deferred: {metrics}");
    assert!(process.process.source_event_ids.contains(&process.process.latest_source_event_id));
    store.with_connection(|c| {
        for id in &process.process.source_event_ids {
            let source = sources.iter().find(|s| &s.id == id).expect("exact fixture member");
            let key = evaluate_source_admission(source).causal_evidence_key;
            let observed: i64 = c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations WHERE case_id=?1 AND source_event_id=?2 AND evidence_key=?3", rusqlite::params![process.process.process_id, id, key], |r| r.get(0))?;
            assert!((inputs::NOW..next_cutoff).contains(&observed), "first member outside next cutoff: {observed}; {metrics}");
        }
        Ok(())
    }).unwrap();
}

#[tokio::test]
async fn idle_delivery_ledger_does_not_compete_for_the_sampler_writer() {
    use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
    let path=std::env::temp_dir().join(format!("context-idle-ledger-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    let rt=TraderContextRuntime::default();verified_empty_ledger(&rt,&store).await;
    let before=rt.metrics();
    let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();let (release_tx,release_rx)=std::sync::mpsc::channel();let busy_store=store.clone();
    let released=Arc::new(AtomicBool::new(false));let flag=released.clone();
    let blocker=tokio::task::spawn_blocking(move||busy_store.with_write_connection(|_|{
        let _=ready_tx.send(());let _=release_rx.recv_timeout(std::time::Duration::from_secs(5));
        flag.store(true,Ordering::Release);Ok(())
    }));
    let ready=tokio::time::timeout(std::time::Duration::from_secs(3),ready_rx).await;
    let scheduled=if matches!(ready,Ok(Ok(()))) {Some(rt.schedule_ledger(store.clone(),inputs::NOW+250))}else{None};
    let drained=drain_ledger(&rt,tokio::time::Instant::now()+std::time::Duration::from_secs(3)).await;
    let held=!released.load(Ordering::Acquire);let after=rt.metrics();
    let _=release_tx.send(());let result=blocker.await;
    drop(store);std::fs::remove_file(path).unwrap();
    result.unwrap().unwrap();
    assert_eq!(scheduled,Some(false),"verified empty ledger scheduled while writer held: before={before} after={after}");
    assert!(drained&&held,"writer must remain held across the actual ledger check");
    assert_eq!(after["ledgerIdleSkips"].as_u64().unwrap(),before["ledgerIdleSkips"].as_u64().unwrap()+1);
    assert_eq!(after["ledgerFailures"],before["ledgerFailures"],"initialized empty queue competed for the writer: {after}");
    assert_eq!(after["ledgerWorkMs"],before["ledgerWorkMs"]);
}

#[tokio::test]
async fn verified_empty_ledger_does_not_open_a_reader_on_every_tick() {
    let path=std::env::temp_dir().join(format!("context-idle-reader-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    let rt=TraderContextRuntime::default();verified_empty_ledger(&rt,&store).await;
    let before=rt.metrics();let scheduled=rt.schedule_ledger(store.clone(),inputs::NOW+250);let after=rt.metrics();
    drop(store);std::fs::remove_file(path).unwrap();
    assert!(!scheduled,"known empty ledger reopened SQLite: before={before} after={after}");
    assert_eq!(after["ledgerIdleSkips"].as_u64().unwrap(),before["ledgerIdleSkips"].as_u64().unwrap()+1);
    assert_eq!(after["ledgerBusy"],false);assert_eq!(after["ledgerWorkMs"],before["ledgerWorkMs"]);
    assert_eq!(after["ledgerFailures"],before["ledgerFailures"]);
}

#[tokio::test]
async fn busy_research_writer_cannot_expire_existing_cases_or_invent_unseen_case_time() {
    let path=std::env::temp_dir().join(format!("context-live-writer-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    store.with_write_connection(|c|Ok(btc_toxic_flow_monitor_rs::storage::trader_context_repo::initialize(c)?)).unwrap();
    let process=inputs::input().execution.unwrap();let end=inputs::NOW-30000;
    let mut sources=vec![inputs::moderate("a",end-60000,true),inputs::moderate("b",end,true)];
    store.with_write_connection(|c|{prices::initialize(c)?;for t in (end-180000..=inputs::NOW).step_by(1000){prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:t,received_at_ms:t,price:if t<end-120000{100.0}else{100.4}},t)?;}Ok(())}).unwrap();
    let rt=TraderContextRuntime::default();
    assert!(rt.schedule(store.clone(),inputs::NOW,inputs::NOW,sources.clone(),vec![process.clone()]));drain(&rt).await;
    first_cohort_recorded(&store,&rt,&process,&sources,inputs::NOW+5000);
    assert!(rt.schedule(store.clone(),inputs::NOW+5000,inputs::NOW+5000,sources.clone(),vec![process.clone()]));drain(&rt).await;
    let before=rt.snapshot(true,inputs::NOW+5001);assert_eq!(before.cases.len(),1);
    let first=before.cases[0].first_seen_at_ms;
    let now=inputs::NOW+10000;
    store.with_write_connection(|c|{prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:now,received_at_ms:now,price:100.9},now)?;Ok(())}).unwrap();
    let new_sources=vec![inputs::moderate("unseen-a",end-60000,false),inputs::moderate("unseen-source",end,false)];
    let points=store.with_connection(|c|Ok(btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_evaluation_runtime::load_execution_prices(c,now-7200000,now)?)).unwrap();
    let mut built=btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::build_execution_processes(&new_sources,&points,now);
    assert_eq!(built.len(),1);let unseen=built.pop().unwrap();
    assert_ne!(unseen.process.process_id,process.process.process_id);
    assert_eq!(unseen.process.latest_source_event_id,"unseen-source");
    assert_eq!(unseen.process.source_event_ids.len(),2);
    assert!(unseen.process.source_event_ids.iter().all(|id|new_sources.iter().any(|s|&s.id==id)));
    let unseen_id=unseen.process.process_id.clone();sources.extend(new_sources.clone());
    let processes=vec![process.clone(),unseen];
    let (ready_tx,ready_rx)=tokio::sync::oneshot::channel();let (release_tx,release_rx)=std::sync::mpsc::channel();let busy_store=store.clone();
    let blocker=tokio::task::spawn_blocking(move||busy_store.with_write_connection(|_|{let _=ready_tx.send(());let _=release_rx.recv_timeout(std::time::Duration::from_secs(5));Ok(())}));
    ready_rx.await.unwrap();
    assert!(rt.schedule(store.clone(),now,now,sources.clone(),processes.clone()));drain(&rt).await;
    let current=rt.snapshot(true,now+1);
    release_tx.send(()).unwrap();blocker.await.unwrap().unwrap();
    let unseen_rows=store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE source_event_id='unseen-source'",[],|r|r.get::<_,i64>(0))?)).unwrap();
    // A valid unseen cohort must enter after releasing the writer, and only
    // become visible at a later cutoff than its real first observation.
    let recovery_end=tokio::time::Instant::now()+std::time::Duration::from_secs(3);
    let mut recovered_at=now+5000;
    let max_known=loop {
        assert!(tokio::time::Instant::now()<recovery_end,"unlocked cohort preparation exceeded bound: {}",rt.metrics());
        store.with_write_connection(|c|{prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:recovered_at,received_at_ms:recovered_at,price:100.9},recovered_at)?;Ok(())}).unwrap();
        assert!(rt.schedule(store.clone(),recovered_at,recovered_at,sources.clone(),processes.clone()));
        tokio::time::timeout_at(recovery_end,drain(&rt)).await.expect("unlocked context worker did not drain");
        let recorded=store.with_connection(|c|{
            use rusqlite::OptionalExtension;
            let mut times=Vec::new();
            for source in &new_sources {
                let key=btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::evaluate_source_admission(source).causal_evidence_key;
                let at=c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations WHERE case_id=?1 AND source_event_id=?2 AND evidence_key=?3",rusqlite::params![unseen_id,source.id,key],|r|r.get::<_,i64>(0)).optional()?;
                if let Some(at)=at {times.push(at);}
            }
            Ok(times)
        }).unwrap();
        let metrics=rt.metrics();
        if recorded.len()==new_sources.len() && metrics["lastRun"]["status"]=="published" && metrics["lastRun"]["intakeDeferredCode"].is_null() {
            assert!(recorded.iter().all(|at|*at>=now+5000));
            break *recorded.iter().max().unwrap();
        }
        assert!(tokio::time::Instant::now()<recovery_end,"exact cohort was not admitted: {metrics}, recorded={recorded:?}");
        tokio::time::sleep(std::time::Duration::from_millis(250).min(recovery_end.saturating_duration_since(tokio::time::Instant::now()))).await;
        recovered_at+=5000;
    };
    // Exactly one visibility check, strictly after the actual all-member key
    // witness. Preparation never loops on a successful case result.
    let visible_at=((max_known.div_euclid(5000)+1)*5000).max(recovered_at+5000);
    assert!(visible_at>max_known && visible_at>recovered_at);
    store.with_write_connection(|c|{prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:visible_at,received_at_ms:visible_at,price:100.9},visible_at)?;Ok(())}).unwrap();
    assert!(rt.schedule(store.clone(),visible_at,visible_at,sources.clone(),processes.clone()));drain(&rt).await;
    let recovered=rt.snapshot(true,visible_at+1);
    let recovered_members=store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE case_id=?1 AND observed_at_ms>=?2 AND observed_at_ms<=?3",rusqlite::params![unseen_id,now+5000,max_known],|r|r.get::<_,i64>(0))?)).unwrap();
    drop(store);std::fs::remove_file(path).unwrap();
    assert_eq!(recovered_members,2,"the unlocked valid cohort must actually be recorded");
    assert!(recovered.cases.iter().any(|c|c.case_id==unseen_id&&c.source_event_id=="unseen-source"),"the unlocked cohort must become visible at the later cutoff: {recovered:?}");
    assert_eq!(current.as_of_ms,Some(now),"display freshness must not require a research write lock");
    assert_eq!(current.cases.len(),1,"unrecorded first observations must stay unknown");
    assert_eq!(current.cases[0].first_seen_at_ms,first);
    assert_eq!(current.cases[0].structure.as_ref().unwrap().current_price.value,Some(100.9));
    assert_eq!(unseen_rows,0);
}
#[tokio::test]
async fn background_assembles_actual_sources_prices_and_closed_execution_flow_without_notifications(
) {
    let path = std::env::temp_dir().join(format!(
        "context-real-input-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    store.with_write_connection(|c|Ok(btc_toxic_flow_monitor_rs::storage::trader_context_repo::initialize(c)?)).unwrap();
    let i = inputs::input();
    let process = i.execution.unwrap();
    let end = inputs::NOW - 30000;
    let sources = vec![
        inputs::moderate("a", end - 60000, true),
        inputs::moderate("b", end, true),
    ];
    store.with_write_connection(|conn|{prices::initialize(conn)?;for t in (end-180000..=inputs::NOW).step_by(1000){prices::observe_price(conn,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:t,received_at_ms:t,price:if t<end-120000{100.0}else{100.4}},t)?;}
 for t in (end-60000..end).step_by(1000){conn.execute("INSERT INTO contract_flow_1s(ts_bucket,exchange,symbol,market_type,source_role,buy_volume_btc,sell_volume_btc,buy_notional_usd,sell_notional_usd,trade_count,created_at)VALUES(?1,'binance','BTC','perp','primary',1.0,?2,100.0,?3,10,?4)",rusqlite::params![t,2.0/3.0,200.0/3.0,t+1000])?;}Ok(())}).unwrap();
    let rt = TraderContextRuntime::default();
    assert!(rt.schedule(
        store.clone(),
        inputs::NOW,
        inputs::NOW,
        sources.clone(),
        vec![process.clone()]
    ));
    drain(&rt).await;
    first_cohort_recorded(&store,&rt,&process,&sources,inputs::NOW+5000);
    // Unknown source-network receipt is genuinely first seen by the producer;
    // that new observation cannot be backdated into the earlier evidence cutoff.
    assert!(rt.schedule(
        store.clone(),
        inputs::NOW + 5000,
        inputs::NOW + 5000,
        sources,
        vec![process]
    ));
    drain(&rt).await;
    let s = rt.snapshot(true, inputs::NOW + 5001);
    assert_eq!(
        s.cases.len(),
        1,
        "real input adapter did not produce a context case"
    );
    let c = &s.cases[0];
    assert_eq!(c.source_event_id, "b");
    assert!(c.first_seen_at_ms >= inputs::NOW);
    assert!(c.source_known_at_ms <= s.as_of_ms.unwrap());
    assert!(c.pressure.as_ref().unwrap().net_notional_usd.value.unwrap() > 1900.0);
    assert_eq!(c.canonical_grade, None);
    assert_eq!(c.delivery_ack_at_ms, None);
    let archived = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_trader_context_snapshots",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(
        archived, 1,
        "first observed context transition was not archived"
    );
    let again = rt.snapshot(true, inputs::NOW + 5002);
    assert_eq!(s.as_of_ms, again.as_of_ms);
    assert_eq!(s.published_at_ms, again.published_at_ms);
    store
        .with_write_connection(|conn| {
            prices::observe_price(
                conn,
                &prices::PriceObservation {
                    reference_source: prices::COMPOSITE_REFERENCE_SOURCE.into(),
                    source_ts_ms: inputs::NOW + 10000,
                    received_at_ms: inputs::NOW + 10000,
                    price: 100.4,
                },
                inputs::NOW + 10000,
            )?;
            Ok(())
        })
        .unwrap();
    assert!(rt.schedule(
        store.clone(),
        inputs::NOW + 10000,
        inputs::NOW + 10000,
        vec![
            inputs::moderate("a", end - 60000, true),
            inputs::moderate("b", end, true)
        ],
        vec![inputs::input().execution.unwrap()]
    ));
    drain(&rt).await;
    let next = rt.snapshot(true, inputs::NOW + 10001);
    assert_eq!(next.cases[0].timeline.len(), 1);
    assert!(next.cases[0].timeline[0].observed_at_ms >= inputs::NOW + 5000);
    assert!(next.cases[0].evaluation_summary.is_none());
    assert_eq!(
        serde_json::to_value(&next.cases[0]).unwrap()["messageUpdate"]["status"],
        "not_requested"
    );
    let outbox = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_discord_outbox",
                [],
                |r| r.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(outbox, 0);
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn corrupt_optional_grade_does_not_gate_valid_context_or_old_research() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::{
            behavior_evaluation_runtime::{BehaviorEvaluationRuntime, load_sources, load_execution_prices},
            execution_process::{build_execution_processes, evaluate_source_admission},
            behavior_grade::canonical_grade_version,
        },
        storage::{contract_whale_repo::ContractWhaleRepo, trader_context_repo as repo},
        types::flow::FlowState,
    };
    let path = std::env::temp_dir().join(format!(
        "context-grade-isolation-{}.sqlite",
        uuid::Uuid::new_v4()
    ));
    let store = SqliteStore::open(path.to_str().unwrap()).unwrap();
    store.migrate().unwrap();
    let end = inputs::NOW - 30000;
    let sources = vec![
        inputs::moderate("a", end - 60000, true),
        inputs::moderate("b", end, true),
    ];
    store.upsert_contract_whale_signals(&sources).unwrap();
    store.with_write_connection(|c|{prices::initialize(c)?;for t in (end-180000..=inputs::NOW).step_by(1000){prices::observe_price(c,&prices::PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:t,received_at_ms:t,price:if t<end-120000{100.0}else{100.4}},t)?;}
 let version=canonical_grade_version("BTC",&btc_toxic_flow_monitor_rs::contract_whale_monitor::config::contract_whale_runtime_config().impact_grade_v3.grade_version);
 c.execute("INSERT INTO contract_event_impact_grades(event_id,grade_version,episode_id,symbol,grade,state,reason_codes_json,evidence_json,assessed_at_ms,created_at_ms,updated_at_ms)VALUES('b',?1,'fixture','BTC','B','confirmed','[]','{invalid',?2,?2,?2)",rusqlite::params![version,end])?;Ok(())}).unwrap();
    // This regression isolates optional metadata on an already observed case.
    // Build every member identity using the actual engine and repository. Cold
    // intake and late-known-member behavior have separate strict regressions.
    let known = inputs::NOW - 5000;
    let (case_id, member_count) = store.with_write_connection(|c| {
        repo::initialize(c)?;
        let rows = load_sources(c, known - 600000, known)?;
        let points = load_execution_prices(c, known - 7200000, known)?;
        let processes = build_execution_processes(&rows, &points, known);
        assert_eq!(processes.len(), 1, "existing-case fixture must use a real process");
        let process = &processes[0].process;
        assert_eq!(process.latest_source_event_id, "b");
        assert_eq!(process.source_event_ids.len(), 2);
        for id in &process.source_event_ids {
            let source = rows.iter().find(|s| &s.id == id).expect("actual member source");
            assert!(source.ts < known);
            let admission = evaluate_source_admission(source);
            assert!(admission.source_admitted);
            repo::remember_source(c, &process.process_id, id, &admission.causal_evidence_key, known, None)?;
        }
        let count: i64 = c.query_row(
            "SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE case_id=?1 AND observed_at_ms=?2",
            rusqlite::params![process.process_id, known], |r| r.get(0))?;
        assert_eq!(count, process.source_event_ids.len() as i64);
        Ok((process.process_id.clone(), count))
    }).unwrap();
    let rt = BehaviorEvaluationRuntime::default();
    let before = rt.read_model_metrics()["failures"].as_u64().unwrap();
    let flow = FlowState { symbol: "BTC".into(), updated_at: 0, windows: Default::default() };
    rt.tick(Some(store.clone()), flow, inputs::NOW, inputs::NOW - 600000).await.unwrap();
    let end = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        let old = rt.read_model_metrics();
        let context = rt.trader_context_metrics();
        if old["busy"] == false && old["historyBusy"] == false && context["busy"] == false {
            break;
        }
        assert!(tokio::time::Instant::now() < end,
            "workers did not drain: legacy={old} context={context}");
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let context = rt.trader_context_metrics();
    let old = rt.read_model_metrics();
    assert_eq!(context["lastRun"]["status"], "published",
        "context did not publish: legacy={old} context={context}");
    let cutoff = context["lastRun"]["cutoffMs"].as_i64().unwrap();
    assert!((inputs::NOW..inputs::NOW + 5000).contains(&cutoff));
    let s = rt.trader_context_snapshot(true, cutoff + 1);
    assert_eq!(s.cases.len(), 1, "optional grade killed context: legacy={old} context={context} snapshot={s:?}");
    assert_eq!(s.cases[0].case_id, case_id);
    assert_eq!(s.cases[0].source_event_id, "b");
    assert_eq!(s.cases[0].canonical_grade, None);
    assert!(s.cases[0].missing_reasons.iter().any(|r| r == "canonical_grade_metadata_unavailable"));
    assert!(old["failures"].as_u64().unwrap() > before,
        "legacy failure semantics must stay separate: {old}");
    let (members, research, notifications): (i64, i64, i64) = store.with_connection(|c| {
        Ok((c.query_row("SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE case_id=?1 AND observed_at_ms=?2", rusqlite::params![case_id, known], |r| r.get(0))?,
            c.query_row("SELECT COUNT(*) FROM contract_behavior_candidate_audit WHERE source_event_id='b'", [], |r| r.get(0))?,
            c.query_row("SELECT COUNT(*) FROM contract_whale_discord_outbox", [], |r| r.get(0))?))
    }).unwrap();
    assert_eq!(members, member_count, "current work must not rewrite first observations");
    assert!(research > 0, "actual research decisions must survive optional grade corruption");
    assert_eq!(notifications, 0);
    drop(store);
    std::fs::remove_file(path).unwrap();
}
