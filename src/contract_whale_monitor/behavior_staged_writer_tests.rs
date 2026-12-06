#[tokio::test]
async fn r55_sampler_commits_between_independently_committed_behavior_stages() {
    let path=std::env::temp_dir().join(format!("r55-stage-interleave-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    store.upsert_contract_whale_signals(&[qualified_source("r55-first",END-60000),qualified_source("r55-second",END)]).unwrap();
    store.with_write_connection(|c|{price_ledger::initialize(c)?;Ok(())}).unwrap();
    let runtime=Arc::new(BehaviorEvaluationRuntime::default());
    let (entered_tx,entered_rx)=tokio::sync::oneshot::channel();
    let (release_tx,release_rx)=std::sync::mpsc::channel();
    *runtime.state.after_candidate_audit.lock().unwrap()=Some(Box::new(move||{
        let _=entered_tx.send(());release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
    }));
    let worker=runtime.clone();let input=store.clone();
    let tick=tokio::spawn(async move{worker.tick(Some(input),FlowState{symbol:"BTC".into(),updated_at:NOW,windows:Default::default()},NOW,END-600000).await});
    tokio::time::timeout(Duration::from_secs(3),entered_rx).await.unwrap().unwrap();
    let committed_prefix=store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*)FROM contract_behavior_candidate_audit WHERE source_event_id IN('r55-first','r55-second')",[],|r|r.get::<_,i64>(0))?)).unwrap();
    let writer=store.clone();let mut sampler=tokio::task::spawn_blocking(move||writer.with_write_connection_tagged(crate::storage::sqlite::WriterRole::PriceSampler,|c|{
        price_ledger::observe_price(c,&price_ledger::PriceObservation{reference_source:price_ledger::COMPOSITE_REFERENCE_SOURCE.into(),source_ts_ms:NOW-1000,received_at_ms:NOW+120000,price:123.0},NOW+120000)?;Ok(())
    }));
    let attempt=tokio::time::timeout(Duration::from_millis(250),&mut sampler).await;
    let timed_out=attempt.is_err();let interleaved=matches!(attempt,Ok(Ok(Ok(()))));
    tokio::time::sleep(Duration::from_millis(20)).await;
    release_tx.send(()).unwrap();
    tick.await.unwrap().unwrap();if timed_out{sampler.await.unwrap().unwrap();}
    r21_wait_projection_workers(&runtime).await;
    let (anchors,future_used)=store.with_connection(|c|Ok((c.query_row("SELECT COUNT(*)FROM contract_behavior_anchors",[],|r|r.get::<_,i64>(0))?,c.query_row("SELECT COUNT(*)FROM contract_behavior_anchors WHERE reference_price IS NOT NULL",[],|r|r.get::<_,i64>(0))?))).unwrap();
    let (frozen,renewed)=store.with_connection(|c|{
        let first:i64=c.query_row("SELECT MIN(first_observed_at_ms)FROM contract_behavior_candidate_audit WHERE source_event_id IN('r55-first','r55-second')",[],|r|r.get(0))?;
        let changed:i64=c.query_row("SELECT COUNT(*)FROM contract_behavior_anchors WHERE anchor_at_ms!=?1",[first],|r|r.get(0))?;
        Ok((first,changed))
    }).unwrap();
    drop(runtime);drop(store);std::fs::remove_file(path).unwrap();
    assert!(committed_prefix>=2,"candidate audit must already be durably visible");
    assert!(anchors>0,"exercise the real frozen-time anchor path");
    assert_eq!(future_used,0,"an interleaved late receipt cannot strengthen a past observation");
    assert!(frozen>=NOW);assert_eq!(renewed,0,"later stages cannot renew the first acquired observation clock");
    assert!(interleaved,"sampler was blocked by the next independent behavior stage");
}

#[tokio::test]
async fn r57_actual_behavior_writes_identify_inner_costs_without_payloads() {
    let path=std::env::temp_dir().join(format!("r57-substeps-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    store.upsert_contract_whale_signals(&[qualified_source("r57-private-source",END)]).unwrap();
    let runtime=BehaviorEvaluationRuntime::default();
    let captured=Arc::new(std::sync::Mutex::new(None));let output=captured.clone();let input=store.clone();
    *runtime.state.after_candidate_audit.lock().unwrap()=Some(Box::new(move||{*output.lock().unwrap()=Some(serde_json::to_value(input.writer_diagnostics()).unwrap());}));
    runtime.tick(Some(store.clone()),FlowState{symbol:"BTC".into(),updated_at:NOW,windows:Default::default()},NOW,END-600000).await.unwrap();
    r21_wait_projection_workers(&runtime).await;
    let json=captured.lock().unwrap().take().expect("real stage captured immediately after commit");
    let stage=&json["last"]["stages"][0];
    drop(runtime);drop(store);std::fs::remove_file(path).unwrap();
    assert_eq!(stage["stage"],"candidate_audit");
    assert!(stage["details"].as_array().is_some_and(|v|v.iter().any(|x|x["step"]=="commit")),"candidate audit must identify actual commit separately");
    assert!(stage["details"].as_array().unwrap().iter().any(|s|s["step"]=="statement_prepare"&&s["calls"]==2));
    assert!(!json.to_string().contains("r57-private-source"));
}

#[test]
fn r57_hunter_and_failed_candidate_report_real_transaction_prefixes() {
    use crate::storage::sqlite::WriterStage;
    let path=std::env::temp_dir().join(format!("r57-prefix-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    store.with_write_connection(|c|{super::super::behavior_diagnostics::initialize(c)?;super::super::hunter_case_ledger::initialize(c)?;Ok(())}).unwrap();
    let batch=store.behavior_write_batch();
    let sources=[qualified_source("r57-first",END-60000),qualified_source("r57-second",END)];
    let processes=build_execution_processes(&sources,&[],NOW);
    assert!(!processes.is_empty(),"exercise actual nonempty hunter input");
    batch.profiled_stage(WriterStage::HunterCases,|c,p|{
        assert!(super::super::hunter_case_ledger::observe_profiled(c,&processes,NOW,END-600000,p)?>0);Ok(())
    }).unwrap();
    let event=serde_json::to_value(store.writer_diagnostics()).unwrap();
    let steps=event["last"]["stages"][0]["details"].as_array().unwrap();
    for name in ["begin","load","prepare","case_loop_inclusive","retention","commit"]{assert!(steps.iter().any(|s|s["step"]==name&&s["calls"]==1),"missing hunter phase {name}");}
    for name in ["encode","write"]{assert!(steps.iter().any(|s|s["step"]==name&&s["calls"].as_u64().unwrap()>0),"nonempty hunter phase {name}");}
    store.with_write_connection(|c|{c.execute_batch("CREATE TRIGGER r57_abort BEFORE INSERT ON contract_behavior_candidate_audit BEGIN SELECT RAISE(ABORT,'r57-private-error');END")?;Ok(())}).unwrap();
    let source=qualified_source("r57-private-failure-source",END);
    let result=batch.profiled_stage(WriterStage::CandidateAudit,|c,p|{
        super::super::behavior_diagnostics::record_decisions_profiled(c,&[source],&[],NOW,END-600000,p)?;Ok(())
    });
    assert!(result.is_err());let event=serde_json::to_value(store.writer_diagnostics()).unwrap();
    let steps=event["last"]["stages"][0]["details"].as_array().unwrap();
    assert!(steps.iter().any(|s|s["step"]=="write"&&s["errors"]==1));assert!(!steps.iter().any(|s|s["step"]=="commit"));
    assert!(!event.to_string().contains("r57-private"));
    let count=store.with_connection(|c|Ok(c.query_row("SELECT COUNT(*)FROM contract_behavior_candidate_audit",[],|r|r.get::<_,i64>(0))?)).unwrap();assert_eq!(count,0);
    drop(batch);drop(store);std::fs::remove_file(path).unwrap();
}

#[test]
fn r57_profiled_stage_preserves_commit_error_and_panic_prefix() {
    use crate::storage::sqlite::{WriterStage,BehaviorWriteStep as Step};
    let path=std::env::temp_dir().join(format!("r57-commit-prefix-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();store.migrate().unwrap();
    store.with_write_connection(|c|{c.execute_batch("CREATE TABLE r57_parent(id INTEGER PRIMARY KEY);CREATE TABLE r57_child(id INTEGER REFERENCES r57_parent(id) DEFERRABLE INITIALLY DEFERRED);CREATE TABLE r57_prefix(id INTEGER PRIMARY KEY)")?;Ok(())}).unwrap();
    let batch=store.behavior_write_batch();
    batch.stage(WriterStage::CandidateAudit,|c|{c.execute("INSERT INTO r57_prefix VALUES(1)",[])?;Ok(())}).unwrap();
    let result=batch.profiled_stage(WriterStage::HunterCases,|c,p|{
        let tx=p.measure(Step::Begin,||c.unchecked_transaction())?;
        p.measure(Step::Write,||tx.execute("INSERT INTO r57_child VALUES(99)",[]))?;
        p.measure(Step::Commit,||tx.commit())?;Ok(())
    });
    assert!(result.is_err());let event=serde_json::to_value(store.writer_diagnostics()).unwrap();
    let steps=event["last"]["stages"][0]["details"].as_array().unwrap();
    assert!(steps.iter().any(|x|x["step"]=="commit"&&x["errors"]==1));
    assert!(steps.iter().any(|x|x["step"]=="write"&&x["errors"]==0));
    let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{
        let _:anyhow::Result<()>=batch.profiled_stage(WriterStage::HunterCases,|c,p|{
            let tx=p.measure(Step::Begin,||c.unchecked_transaction())?;
            p.measure(Step::Write,||tx.execute("INSERT INTO r57_prefix VALUES(2)",[]))?;
            p.measure::<(),()>(Step::Commit,||panic!("r57-private-panic")).unwrap();Ok(())
        });
    }));
    assert!(result.is_err());let event=serde_json::to_value(store.writer_diagnostics()).unwrap();
    let steps=event["last"]["stages"][0]["details"].as_array().unwrap();
    assert_eq!(event["last"]["stages"][0]["result"],"panicked");
    assert!(steps.iter().any(|x|x["step"]=="commit"&&x["panics"]==1));assert!(!event.to_string().contains("r57-private-panic"));
    let (prefix,children)=store.with_connection(|c|Ok((c.query_row("SELECT SUM(id)FROM r57_prefix",[],|r|r.get::<_,i64>(0))?,c.query_row("SELECT COUNT(*)FROM r57_child",[],|r|r.get::<_,i64>(0))?))).unwrap();
    assert_eq!((prefix,children),(1,0));drop(batch);drop(store);std::fs::remove_file(path).unwrap();
}

#[test]
fn r57_profiled_and_compatibility_paths_preserve_rows_and_first_clocks() {
    use crate::storage::sqlite::BehaviorWriteProfile;
    use super::super::{behavior_diagnostics as audit,hunter_case_ledger as hunter};
    let a=rusqlite::Connection::open_in_memory().unwrap();let b=rusqlite::Connection::open_in_memory().unwrap();
    for c in [&a,&b]{audit::initialize(c).unwrap();hunter::initialize(c).unwrap();}
    let sources=[qualified_source("r57-equivalent-first",END-60000),qualified_source("r57-equivalent-second",END)];
    let processes=build_execution_processes(&sources,&[],NOW);assert!(!processes.is_empty());
    fn rows(c:&rusqlite::Connection,sql:&str)->Vec<String>{c.prepare(sql).unwrap().query_map([],|r|r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()}
    for at in [NOW,NOW+5000,NOW+35000]{
        let p=BehaviorWriteProfile::default();
        assert_eq!(audit::record_decisions(&a,&sources,&processes,at,END-600000).unwrap(),audit::record_decisions_profiled(&b,&sources,&processes,at,END-600000,&p).unwrap());
        assert_eq!(hunter::observe(&a,&processes,at,END-600000).unwrap(),hunter::observe_profiled(&b,&processes,at,END-600000,&p).unwrap());
        for sql in ["SELECT payload_json FROM contract_behavior_candidate_audit ORDER BY process_id,source_event_id,behavior_version,decision_key","SELECT payload_json FROM contract_hunter_cases ORDER BY case_id","SELECT payload_json FROM contract_hunter_case_transitions ORDER BY case_id,seq"]{assert_eq!(rows(&a,sql),rows(&b,sql));}
    }
    let first:i64=b.query_row("SELECT MIN(first_observed_at_ms)FROM contract_behavior_candidate_audit",[],|r|r.get(0)).unwrap();assert_eq!(first,NOW);
}

fn r58_cap_rows(c:&rusqlite::Connection,sql:&str)->(Vec<i64>,i32,i32){
    let mut statement=c.prepare(sql).unwrap();
    let rows=statement.query_map([20000_i64],|r|r.get(0)).unwrap().collect::<rusqlite::Result<Vec<i64>>>().unwrap();
    (rows,statement.get_status(rusqlite::StatementStatus::Sort),statement.get_status(rusqlite::StatementStatus::VmStep))
}
fn r58_order_oracle(c:&rusqlite::Connection,sql:&str)->Vec<(i64,i64)>{
    let mut rows=c.prepare(sql).unwrap().query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
    rows.sort_by(|a,b|b.1.cmp(&a.1).then(b.0.cmp(&a.0)));rows
}
fn r58_call_work(c:&rusqlite::Connection,call:impl FnOnce()->rusqlite::Result<usize>)->(usize,u64){
    use std::sync::atomic::{AtomicU64,Ordering};
    let counter=Arc::new(AtomicU64::new(0));let seen=counter.clone();
    c.progress_handler(1,Some(move||{seen.fetch_add(1,Ordering::Relaxed);false}));
    let result=call();c.progress_handler(0,None::<fn()->bool>);
    (result.unwrap(),counter.load(Ordering::Relaxed))
}
#[test]
fn r58_candidate_cap_avoids_sort_and_preserves_actual_retention_and_first_clock(){
    use super::super::behavior_diagnostics as audit;
    let c=rusqlite::Connection::open_in_memory().unwrap();let old=rusqlite::Connection::open_in_memory().unwrap();
    for db in [&c,&old]{audit::initialize(db).unwrap();}
    // Only this throwaway in-memory fixture uses the exact frozen old index set.
    for db in [&c,&old]{db.execute_batch("DROP INDEX IF EXISTS contract_behavior_audit_cap_order").unwrap();}
    for db in [&c,&old]{db.execute("WITH RECURSIVE seq(n)AS(VALUES(1)UNION ALL SELECT n+1 FROM seq WHERE n<21037)INSERT INTO contract_behavior_candidate_audit(process_id,source_event_id,behavior_version,decision_key,first_observed_at_ms,last_observed_at_ms,payload_json) SELECT 'r58-process-'||n,'r58-source-'||n,'r58-fixture','r58-key',?1-(n%13)*1000,?1,'{}'FROM seq",[NOW]).unwrap();}
    for db in [&c,&old]{db.execute_batch("ANALYZE").unwrap();}
    let schema_before:i64=c.pragma_query_value(None,"schema_version",|r|r.get(0)).unwrap();let began=std::time::Instant::now();
    let created=r58_call_work(&c,||audit::initialize(&c).map(|_|0));let create_us=began.elapsed().as_micros();
    let schema_after:i64=c.pragma_query_value(None,"schema_version",|r|r.get(0)).unwrap();assert_eq!(schema_after,schema_before+1);
    audit::initialize(&c).unwrap();assert_eq!(c.pragma_query_value(None,"schema_version",|r|r.get::<_,i64>(0)).unwrap(),schema_after);
    println!("R58_CANDIDATE_UPGRADE {}",serde_json::json!({"createVmOps":created.1,"createElapsedUs":create_us,"idempotentSchema":true}));
    let mut oracle=r58_order_oracle(&c,"SELECT rowid,first_observed_at_ms FROM contract_behavior_candidate_audit");
    let sql="SELECT rowid FROM contract_behavior_candidate_audit ORDER BY first_observed_at_ms DESC,rowid DESC LIMIT -1 OFFSET ?1";
    let fast=r58_cap_rows(&c,sql);let legacy=r58_cap_rows(&old,sql);
    assert_eq!(fast.0,oracle.iter().skip(20000).map(|x|x.0).collect::<Vec<_>>());assert_eq!(fast.0,legacy.0);
    println!("R58_CANDIDATE_CAP {}",serde_json::json!({"sorts":fast.1,"vmSteps":fast.2,"frozenSorts":legacy.1,"frozenVmSteps":legacy.2}));
    assert_eq!(fast.1,0,"the actual cap query must not temp-sort retained history on every write");assert!(i64::from(fast.2)*100<i64::from(legacy.2)*70);
    let next=oracle.iter().map(|x|x.0).max().unwrap()+1;oracle.push((next,NOW));oracle.sort_by(|a,b|b.1.cmp(&a.1).then(b.0.cmp(&a.0)));oracle.truncate(20000);
    let sources=[qualified_source("r58-actual-new",END)];
    let current=r58_call_work(&c,||audit::record_decisions(&c,&sources,&[],NOW,END-600000));let frozen=r58_call_work(&old,||audit::record_decisions(&old,&sources,&[],NOW,END-600000));
    assert_eq!(current.0,1);assert_eq!(current.0,frozen.0);assert!(current.1*100<frozen.1*80,"full call must include new-index write work and still improve");
    println!("R58_CANDIDATE_FULL {}",serde_json::json!({"newVmOps":current.1,"frozenVmOps":frozen.1}));
    for db in [&c,&old]{assert_eq!(r58_order_oracle(db,"SELECT rowid,first_observed_at_ms FROM contract_behavior_candidate_audit"),oracle);}
    for db in [&c,&old]{
        assert_eq!(audit::record_decisions(db,&sources,&[],NOW+5000,END-600000).unwrap(),0);
        assert_eq!(audit::record_decisions(db,&sources,&[],NOW+35000,END-600000).unwrap(),1);
        let first:i64=db.query_row("SELECT first_observed_at_ms FROM contract_behavior_candidate_audit WHERE source_event_id=?1",[&sources[0].id],|r|r.get(0)).unwrap();assert_eq!(first,NOW);
    }
    audit::initialize(&c).unwrap();assert_eq!(r58_order_oracle(&c,"SELECT rowid,first_observed_at_ms FROM contract_behavior_candidate_audit"),oracle);
}
#[test]
fn r58_hunter_transition_cap_avoids_sort_and_keeps_exact_existing_rows(){
    use super::super::hunter_case_ledger as hunter;
    let c=rusqlite::Connection::open_in_memory().unwrap();let old=rusqlite::Connection::open_in_memory().unwrap();
    for db in [&c,&old]{hunter::initialize(db).unwrap();db.execute_batch("DROP INDEX IF EXISTS idx_hunter_transition_cap_order").unwrap();}
    let sources=[qualified_source("r58-hunter-first",END-60000),qualified_source("r58-hunter-second",END)];let processes=build_execution_processes(&sources,&[],NOW);assert!(!processes.is_empty());
    for db in [&c,&old]{
        assert!(hunter::observe(db,&processes,NOW,END-600000).unwrap()>0);
        let (case,seq):(String,i64)=db.query_row("SELECT case_id,MAX(seq)FROM contract_hunter_case_transitions GROUP BY case_id ORDER BY case_id LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        db.execute("WITH RECURSIVE seq(n)AS(VALUES(1)UNION ALL SELECT n+1 FROM seq WHERE n<21037)INSERT INTO contract_hunter_case_transitions(case_id,seq,observed_at_ms,payload_json)SELECT ?1,n+?2,?3-(n%13)*1000,'{}'FROM seq",rusqlite::params![case,seq,NOW]).unwrap();
        db.execute("UPDATE contract_hunter_cases SET seq=?2 WHERE case_id=?1",rusqlite::params![case,seq+21037]).unwrap();
    }
    for db in [&c,&old]{db.execute_batch("ANALYZE").unwrap();}
    let schema_before:i64=c.pragma_query_value(None,"schema_version",|r|r.get(0)).unwrap();let began=std::time::Instant::now();
    let created=r58_call_work(&c,||hunter::initialize(&c).map(|_|0));let create_us=began.elapsed().as_micros();
    let schema_after:i64=c.pragma_query_value(None,"schema_version",|r|r.get(0)).unwrap();assert_eq!(schema_after,schema_before+1);
    hunter::initialize(&c).unwrap();assert_eq!(c.pragma_query_value(None,"schema_version",|r|r.get::<_,i64>(0)).unwrap(),schema_after);
    println!("R58_HUNTER_UPGRADE {}",serde_json::json!({"createVmOps":created.1,"createElapsedUs":create_us,"idempotentSchema":true}));
    let mut oracle=r58_order_oracle(&c,"SELECT rowid,observed_at_ms FROM contract_hunter_case_transitions");
    let sql="SELECT rowid FROM contract_hunter_case_transitions ORDER BY observed_at_ms DESC,rowid DESC LIMIT -1 OFFSET ?1";
    let fast=r58_cap_rows(&c,sql);let legacy=r58_cap_rows(&old,sql);
    assert_eq!(fast.0,oracle.iter().skip(20000).map(|x|x.0).collect::<Vec<_>>());assert_eq!(fast.0,legacy.0);
    println!("R58_HUNTER_CAP {}",serde_json::json!({"sorts":fast.1,"vmSteps":fast.2,"frozenSorts":legacy.1,"frozenVmSteps":legacy.2}));
    assert_eq!(fast.1,0,"transition cap must not sort history on each unchanged poll");assert!(i64::from(fast.2)*100<i64::from(legacy.2)*70);
    let mut changed=processes.clone();for p in &mut changed{p.process.state=BehaviorProcessState::Invalidated;p.market_validation.status="invalidated".into();}
    let next=oracle.iter().map(|x|x.0).max().unwrap()+1;for n in 0..changed.len(){oracle.push((next+n as i64,NOW+5000));}oracle.sort_by(|a,b|b.1.cmp(&a.1).then(b.0.cmp(&a.0)));oracle.truncate(20000);
    let current=r58_call_work(&c,||hunter::observe(&c,&changed,NOW+5000,END-600000));let frozen=r58_call_work(&old,||hunter::observe(&old,&changed,NOW+5000,END-600000));
    assert_eq!(current.0,changed.len());assert_eq!(current.0,frozen.0);assert!(current.1*100<frozen.1*80,"measure full call including actual transition insert index work");
    println!("R58_HUNTER_FULL {}",serde_json::json!({"newVmOps":current.1,"frozenVmOps":frozen.1}));
    for db in [&c,&old]{assert_eq!(r58_order_oracle(db,"SELECT rowid,observed_at_ms FROM contract_hunter_case_transitions"),oracle);}
    assert_eq!(hunter::observe(&c,&changed,NOW+5000,END-600000).unwrap(),0);
    hunter::initialize(&c).unwrap();assert_eq!(r58_order_oracle(&c,"SELECT rowid,observed_at_ms FROM contract_hunter_case_transitions"),oracle);
}
