use super::*;
use std::time::Instant;

#[cfg(all(target_os="linux",target_arch="x86_64"))]
#[test]
fn r48_retention_cooldown_offers_normal_checkpoint_window() {
    let path=std::env::temp_dir().join(format!("r48-cooldown-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
    let writer=Connection::open(&path).unwrap();
    writer.execute_batch("CREATE TABLE lease_probe(n);INSERT INTO lease_probe VALUES(1)").unwrap();
    let mut session=ResearchSession::open(&store).unwrap();session.refresh_wal_retention();
    assert!(session.wal_lease.is_some());
    session.wal_lease.as_mut().unwrap().expire_for_test();
    session.maintain_wal_retention();assert!(session.wal_lease.is_none());
    session.refresh_wal_retention();assert!(session.wal_lease.is_none(),"do not continuously repin and starve checkpoint");
    assert_eq!(writer.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    assert_eq!(session.maintenance_wait(),Duration::MAX);
    drop(session);drop(writer);drop(store);let _=fs::remove_file(path);
}



#[test]
fn r45_poisoned_writer_discards_research_session_before_callback() {
    let path=std::env::temp_dir().join(format!("r45-poison-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
    let mut slot=Some(ResearchSession::open(&store).unwrap());
    let panic=std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _=store.with_write_connection::<(),_>(|_|panic!("intentional writer poison"));
    }));
    assert!(panic.is_err()); assert!(store.write_lock.is_poisoned());
    let entered=std::cell::Cell::new(false);
    let result=store.with_research_session(&mut slot,Instant::now()+Duration::from_secs(1), |_| {
        entered.set(true); Ok(((),None))
    });
    assert!(result.is_err()); assert!(!entered.get()); assert!(slot.is_none());
    // Existing ordinary-writer recovery policy must remain intact.
    store.with_write_connection(|c| {c.execute_batch("CREATE TABLE recovered(n INTEGER)")?;Ok(())}).unwrap();
    drop(store);fs::remove_file(path).unwrap();
}

#[test]
fn r45_expired_research_job_discards_session_before_callback() {
    let path=std::env::temp_dir().join(format!("r45-expired-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
    let mut slot=Some(ResearchSession::open(&store).unwrap());
    let entered=std::cell::Cell::new(false);
    let result=store.with_research_session(&mut slot,Instant::now()-Duration::from_millis(1), |_| {
        entered.set(true);Ok(((),None))
    });
    assert!(result.is_err()); assert!(!entered.get()); assert!(slot.is_none());
    drop(store);fs::remove_file(path).unwrap();
}

#[test]
fn r45_research_path_rejects_another_database_connection() {
    let path=std::env::temp_dir().join(format!("r45-path-{}.sqlite",uuid::Uuid::new_v4()));
    let other=path.with_extension("other.sqlite");
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
    let own=Connection::open(&path).unwrap();
    let wrong=Connection::open(&other).unwrap();
    assert!(store.validate_research_path(&own).is_ok());
    assert!(store.validate_research_path(&wrong).is_err());
    drop(own);drop(wrong);drop(store);
    fs::remove_file(path).unwrap();fs::remove_file(other).unwrap();
}

#[cfg(unix)]
#[test]
fn r45_retargeted_symlink_discards_old_session_before_business_callback() {
    let dir=std::env::temp_dir().join(format!("r45-alias-{}",uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let old=dir.join("old.sqlite");let new=dir.join("new.sqlite");let alias=dir.join("alias.sqlite");
    for path in [&old,&new] {let c=Connection::open(path).unwrap();c.execute_batch("CREATE TABLE marker(n INTEGER)").unwrap();}
    std::os::unix::fs::symlink(&old,&alias).unwrap();
    let store=SqliteStore::open(alias.to_str().unwrap()).unwrap();
    let mut slot=Some(ResearchSession::open(&store).unwrap());
    fs::remove_file(&alias).unwrap();std::os::unix::fs::symlink(&new,&alias).unwrap();
    let entered=std::cell::Cell::new(false);
    let result=store.with_research_session(&mut slot,Instant::now()+Duration::from_secs(1), |_| {
        entered.set(true);Ok(((),None))
    });
    assert!(result.is_err());assert!(!entered.get());assert!(slot.is_none());
    for path in [&old,&new] {let c=Connection::open(path).unwrap();assert_eq!(c.query_row("SELECT COUNT(*) FROM marker",[],|r|r.get::<_,i64>(0)).unwrap(),0);}
    drop(store);fs::remove_file(alias).unwrap();fs::remove_file(old).unwrap();fs::remove_file(new).unwrap();
    for name in ["old.sqlite-wal","old.sqlite-shm","new.sqlite-wal","new.sqlite-shm"] {let _=fs::remove_file(dir.join(name));}
    fs::remove_dir(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn r45_retarget_after_committed_prefix_rejects_next_transaction() {
    let dir=std::env::temp_dir().join(format!("r45-prefix-{}",uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let old=dir.join("old.sqlite");let new=dir.join("new.sqlite");let alias=dir.join("alias.sqlite");
    for path in [&old,&new] {let c=Connection::open(path).unwrap();c.execute_batch("CREATE TABLE marker(n INTEGER)").unwrap();super::super::trader_context_repo::initialize(&c).unwrap();}
    std::os::unix::fs::symlink(&old,&alias).unwrap();
    let store=SqliteStore::open(alias.to_str().unwrap()).unwrap();
    let c=Connection::open(&alias).unwrap();c.pragma_update(None,"query_only",true).unwrap();
    let end=Instant::now()+Duration::from_secs(2);
    let prepared=super::super::trader_context_repo::IntakeCapacity::prepare_for_session(&c,None,end).unwrap().bind_store_path(store.path()).unwrap();
    c.pragma_update(None,"query_only",false).unwrap();
    let (prepared,admitted)=prepared.write_retained(end,|_|Ok(()),|tx|{tx.execute("INSERT INTO marker VALUES(1)",[])?;Ok(())}).unwrap();
    assert!(admitted);assert!(c.is_autocommit());
    fs::remove_file(&alias).unwrap();std::os::unix::fs::symlink(&new,&alias).unwrap();
    let suffix=std::cell::Cell::new(false);
    let result=prepared.write_retained(end,|_|Ok(()),|tx|{suffix.set(true);tx.execute("INSERT INTO marker VALUES(2)",[])?;Ok(())});
    assert!(result.is_err());assert!(!suffix.get());assert!(c.is_autocommit());
    assert_eq!(c.query_row("SELECT SUM(n) FROM marker",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    let current=Connection::open(&new).unwrap();assert_eq!(current.query_row("SELECT COUNT(*) FROM marker",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    drop(result);drop(current);drop(c);drop(store);
    fs::remove_file(alias).unwrap();fs::remove_file(old).unwrap();fs::remove_file(new).unwrap();
    for name in ["old.sqlite-wal","old.sqlite-shm","new.sqlite-wal","new.sqlite-shm"] {let _=fs::remove_file(dir.join(name));}
    fs::remove_dir(dir).unwrap();
}

#[cfg(all(target_os="linux",target_arch="x86_64"))]
#[test]
fn r59_optional_no_write_cache_failure_keeps_business_result_and_drops_connection() {
    use crate::storage::trader_context_repo as repo;
    for fault in ["write", "schema", "transaction", "expired", "error", "panic"] {
        let path=std::env::temp_dir().join(format!("r59-optional-{}.sqlite",uuid::Uuid::new_v4()));
        let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
        let keeper=Connection::open(&path).unwrap();
        repo::initialize(&keeper).unwrap();
        keeper.execute_batch("CREATE TABLE no_write_probe(n);INSERT INTO no_write_probe VALUES(1)").unwrap();
        let mut slot=None;
        let end=Instant::now()+Duration::from_millis(300);
        let attempt=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||store.with_research_session_cache(&mut slot,end,|operation| {
            let c=operation.connection;
            c.pragma_update(None,"query_only",true)?;
            let prepared=operation.prepare_capacity(c,end)?;
            let seed=prepared.into_session_seed()?.expect("native fixture must produce a baseline");
            c.pragma_update(None,"query_only",false)?;
            match fault {
                "schema"=>{c.execute_batch("CREATE TEMP TABLE changed_layout(n)")?;},
                "write"=>{c.execute_batch("INSERT INTO no_write_probe VALUES(2)")?;},
                "transaction"=>{c.execute_batch("BEGIN")?;},
                "expired"=>{std::thread::sleep(end.saturating_duration_since(Instant::now())+Duration::from_millis(1));},
                "error"=>return Err(anyhow::anyhow!("intentional callback error")),
                "panic"=>panic!("intentional callback panic"),
                _=>unreachable!(),
            }
            Ok((17,Some(ResearchCacheReturn::CleanNoWrite(seed))))
        })));
        match fault {
            "error"=>assert!(attempt.unwrap().is_err()),
            "panic"=>assert!(attempt.is_err()),
            _=>assert_eq!(attempt.unwrap().unwrap(),17,"optional cache may not create a business error"),
        }
        assert!(slot.is_none(),"invalid/failed attempt must never retain its session: {fault}");
        drop(keeper);drop(store);fs::remove_file(path).unwrap();
    }
}

#[cfg(all(target_os="linux",target_arch="x86_64"))]
#[test]
fn r59_clean_no_write_seed_cannot_survive_wal_generation_reset_without_exact_scan() {
    use crate::storage::trader_context_repo as repo;
    let path=std::env::temp_dir().join(format!("r59-generation-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();
    let keeper=Connection::open(&path).unwrap();repo::initialize(&keeper).unwrap();
    keeper.execute_batch("CREATE TABLE generation_probe(n);INSERT INTO generation_probe VALUES(1)").unwrap();
    let scans=Arc::new(AtomicUsize::new(0));let _counter=repo::CapacityScanCounter::install(scans.clone());
    let mut slot=None;let mut reason=None;
    store.with_research_session_cache(&mut slot,Instant::now()+Duration::from_secs(2),|operation| {
        let c=operation.connection;c.pragma_update(None,"query_only",true)?;
        let seed=operation.prepare_capacity_observed(c,Instant::now()+Duration::from_secs(1),&mut reason)?.into_session_seed()?.unwrap();
        Ok(((),Some(ResearchCacheReturn::CleanNoWrite(seed))))
    }).unwrap();
    assert!(slot.is_some());assert_eq!(scans.load(Ordering::Relaxed),1);
    assert_eq!(reason,Some(repo::CapacityPreparationReason::NoSeed));
    // Revoke only the fixture's lease so the real reset actually happens.
    drop(slot.as_mut().unwrap().wal_lease.take());
    assert_eq!(keeper.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    keeper.execute_batch("INSERT INTO generation_probe VALUES(2)").unwrap();
    store.with_research_session_cache(&mut slot,Instant::now()+Duration::from_secs(2),|operation| {
        let c=operation.connection;c.pragma_update(None,"query_only",true)?;
        let _prepared=operation.prepare_capacity_observed(c,Instant::now()+Duration::from_secs(1),&mut reason)?;
        Ok(((),None))
    }).unwrap();
    assert_eq!(scans.load(Ordering::Relaxed),2,"new WAL generation must rescan, even from a clean-busy seed");
    assert_eq!(reason,Some(repo::CapacityPreparationReason::WalIdentity));
    assert!(slot.is_none());drop(keeper);drop(store);fs::remove_file(path).unwrap();
}

#[cfg(all(target_os="linux",target_arch="x86_64"))]
#[test]
fn r61_schema_miss_is_observed_without_new_admission_authority() {
    use crate::storage::trader_context_repo as repo;
    let path=std::env::temp_dir().join(format!("r61-schema-{}.sqlite",uuid::Uuid::new_v4()));
    let store=SqliteStore::open(path.to_str().unwrap()).unwrap();let keeper=Connection::open(&path).unwrap();
    repo::initialize(&keeper).unwrap();keeper.execute_batch("CREATE TABLE original_layout(n);INSERT INTO original_layout VALUES(1)").unwrap();
    let scans=Arc::new(AtomicUsize::new(0));let _counter=repo::CapacityScanCounter::install(scans.clone());let mut reason=None;let mut slot=None;
    store.with_research_session_cache(&mut slot,Instant::now()+Duration::from_secs(2),|operation| {
        let c=operation.connection;c.pragma_update(None,"query_only",true)?;
        let seed=operation.prepare_capacity_observed(c,Instant::now()+Duration::from_secs(1),&mut reason)?.into_session_seed()?.unwrap();
        Ok(((),Some(ResearchCacheReturn::CleanNoWrite(seed))))
    }).unwrap();assert_eq!(reason,Some(repo::CapacityPreparationReason::NoSeed));assert_eq!(scans.load(Ordering::Relaxed),1);
    keeper.execute_batch("CREATE TABLE independent_layout(n)").unwrap();
    store.with_research_session_cache(&mut slot,Instant::now()+Duration::from_secs(2),|operation| {
        let c=operation.connection;c.pragma_update(None,"query_only",true)?;
        let _prepared=operation.prepare_capacity_observed(c,Instant::now()+Duration::from_secs(1),&mut reason)?;
        Ok(((),None))
    }).unwrap();assert_eq!(reason,Some(repo::CapacityPreparationReason::SchemaChanged));assert_eq!(scans.load(Ordering::Relaxed),2);
    assert_eq!(keeper.query_row("SELECT COUNT(*)FROM contract_trader_context_first_observations",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    assert!(slot.is_none());drop(keeper);drop(store);std::fs::remove_file(path).unwrap();
}
