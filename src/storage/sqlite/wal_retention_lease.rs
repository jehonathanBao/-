//! Performance-only, bounded read snapshot. Never supplies a capacity proof.

use super::{SqliteStore, writer_diagnostics::{WriterDiagnostics, WalRetentionEnd}};
use rusqlite::Connection;
#[cfg(all(target_os="linux",target_arch="x86_64"))]
use rusqlite::OpenFlags;
use std::{path::PathBuf, sync::Arc, time::{Duration, Instant}};

pub(super) const MAX_AGE: Duration = Duration::from_secs(15);
pub(super) const COOLDOWN: Duration = Duration::from_secs(5);
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(250);
const MAX_WAL_BYTES: u64 = 32 * 1024 * 1024;

#[cfg(all(target_os="linux",target_arch="x86_64"))]
#[path="wal_generation_extent.rs"]
mod wal_generation_extent;

pub(super) struct WalRetentionLease {
    connection: Option<Connection>,
    opened: Instant,
    wal: PathBuf,
    diagnostics: Arc<WriterDiagnostics>,
    end_reason: WalRetentionEnd,
}

impl WalRetentionLease {
    fn wal_bytes(path: &std::path::Path) -> Option<u64> {
        let metadata=std::fs::symlink_metadata(path).ok()?;
        if !metadata.file_type().is_file() {return None;}
        Some(metadata.len())
    }

    pub(super) fn try_open(store: &SqliteStore) -> Option<Self> {
        let result=Self::open_inner(store);
        if result.is_none() {store.writer_diagnostics.retention_unavailable();}
        result
    }

    #[cfg(not(all(target_os="linux",target_arch="x86_64")))]
    fn open_inner(_store: &SqliteStore) -> Option<Self> { None }

    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    fn open_inner(store: &SqliteStore) -> Option<Self> {
        let mut path=store.path.as_os_str().to_os_string();path.push("-wal");
        let wal=PathBuf::from(path);
        let opened=Instant::now();
        let c=Connection::open_with_flags(&store.path,OpenFlags::SQLITE_OPEN_READ_ONLY|OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
        c.busy_timeout(Duration::ZERO).ok()?;
        c.execute_batch("PRAGMA query_only=ON;PRAGMA cache_size=-64").ok()?;
        store.validate_research_path(&c).ok()?;
        if super::super::trader_context_capacity_native::owned_main_has_moved(&c).ok()!=Some(Some(false)) {return None;}
        c.execute_batch("BEGIN").ok()?;
        // BEGIN is lazy: force an actual WAL read snapshot. A main-only reader
        // may be ineffective; existing same-handle native generation checks
        // still decide whether the capacity baseline can be reused.
        c.query_row("SELECT COUNT(*) FROM sqlite_schema",[],|r|r.get::<_,i64>(0)).ok()?;
        let extent=wal_generation_extent::observe(&wal)?;
        if extent.generation_bytes<=32 || extent.generation_bytes>MAX_WAL_BYTES {return None;}
        if opened.elapsed()>=MAX_AGE {return None;}
        store.writer_diagnostics.retention_opened(extent.physical_bytes);
        Some(Self{connection:Some(c),opened,wal,diagnostics:store.writer_diagnostics.clone(),end_reason:WalRetentionEnd::Shutdown})
    }

    pub(super) fn release_reason(&self, store: &SqliteStore) -> Option<WalRetentionEnd> {
        if self.opened.elapsed()>=MAX_AGE {return Some(WalRetentionEnd::Age);}
        let Some(c)=self.connection.as_ref() else {return Some(WalRetentionEnd::InvalidPathOrIo);};
        if c.is_autocommit() || store.validate_research_path(c).is_err()
            || super::super::trader_context_capacity_native::owned_main_has_moved(c).ok()!=Some(Some(false)) {
            return Some(WalRetentionEnd::InvalidPathOrIo);
        }
        let Some(bytes)=Self::wal_bytes(&self.wal) else {return Some(WalRetentionEnd::InvalidPathOrIo);};
        self.diagnostics.retention_observed(bytes);
        #[cfg(all(target_os="linux",target_arch="x86_64"))]
        {
            let Some(extent)=wal_generation_extent::observe(&self.wal) else {return Some(WalRetentionEnd::InvalidPathOrIo);};
            if extent.generation_bytes>MAX_WAL_BYTES {Some(WalRetentionEnd::WalSize)} else {None}
        }
        #[cfg(not(all(target_os="linux",target_arch="x86_64")))]
        {if bytes>MAX_WAL_BYTES {Some(WalRetentionEnd::WalSize)} else {None}}
    }

    pub(super) fn retire(mut self, reason: WalRetentionEnd) { self.end_reason=reason; }
    #[cfg(all(test,target_os="linux"))]
    pub(super) fn expire_for_test(&mut self) { self.opened=Instant::now()-MAX_AGE; }
}

impl Drop for WalRetentionLease {
    fn drop(&mut self) {
        // Caller is the producer actor, outside every shared writer scope.
        // The ordinary session remains open while this read snapshot closes.
        drop(self.connection.take());
        self.diagnostics.retention_released(self.end_reason);
    }
}

#[cfg(all(test, target_os = "linux", target_arch="x86_64"))]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn fixture() -> (std::path::PathBuf, super::super::SqliteStore, Connection) {
        let path=std::env::temp_dir().join(format!("r48-wal-{}.sqlite",uuid::Uuid::new_v4()));
        let store=super::super::SqliteStore::open(path.to_str().unwrap()).unwrap();
        let writer=Connection::open(&path).unwrap();
        writer.execute_batch("CREATE TABLE lease_probe(n INTEGER);INSERT INTO lease_probe VALUES(0)").unwrap();
        writer.busy_timeout(std::time::Duration::ZERO).unwrap();
        (path,store,writer)
    }

    fn cleanup(path: &std::path::Path) {
        for suffix in ["","-wal","-shm"] {let _=std::fs::remove_file(format!("{}{suffix}",path.display()));}
    }

    #[test]
    fn r48_readonly_lease_keeps_generation_without_blocking_commits_and_releases_checkpoint() {
        let (path,store,writer)=fixture();
        let lease=WalRetentionLease::try_open(&store).expect("active WAL must offer optional lease");
        let c=lease.connection.as_ref().unwrap();
        assert_eq!(c.pragma_query_value::<i64,_>(None,"query_only",|r|r.get(0)).unwrap(),1);
        assert!(!c.is_autocommit());
        assert!(c.execute("INSERT INTO lease_probe VALUES(99)",[]).is_err());
        let wal=format!("{}-wal",path.display());let header=std::fs::read(&wal).unwrap()[..32].to_vec();
        for _ in 0..4 {
            writer.execute("UPDATE lease_probe SET n=n+1",[]).unwrap();
            writer.execute_batch("PRAGMA wal_checkpoint(PASSIVE)").unwrap();
            assert_eq!(&std::fs::read(&wal).unwrap()[..32],header.as_slice());
        }
        drop(lease);
        let busy:i64=writer.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get(0)).unwrap();
        assert_eq!(busy,0);
        let metrics=store.writer_diagnostics().wal_retention;
        assert_eq!(metrics.opened,1);assert_eq!(metrics.active,0);assert_eq!(metrics.released,1);
        drop(writer);drop(store);cleanup(&path);
    }

    #[test]
    fn r48_lease_retires_on_age_and_real_wal_growth() {
        let(path,store,writer)=fixture();
        let mut lease=WalRetentionLease::try_open(&store).unwrap();
        lease.opened=std::time::Instant::now()-MAX_AGE;
        assert_eq!(lease.release_reason(&store),Some(WalRetentionEnd::Age));
        lease.opened=std::time::Instant::now();
        writer.execute_batch("CREATE TABLE lease_growth(payload BLOB);INSERT INTO lease_growth VALUES(zeroblob(33554432))").unwrap();
        assert_eq!(lease.release_reason(&store),Some(WalRetentionEnd::WalSize));
        lease.end_reason=WalRetentionEnd::WalSize;drop(lease);
        assert_eq!(writer.query_row("PRAGMA wal_checkpoint(TRUNCATE)",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(writer);drop(store);cleanup(&path);
    }

    #[test]
    fn r48_missing_wal_falls_back_without_creating_database_or_granting_capacity() {
        let(path,store,writer)=fixture();drop(writer);
        assert!(WalRetentionLease::try_open(&store).is_none());
        assert_eq!(store.writer_diagnostics().wal_retention.active,0);
        std::fs::remove_file(&path).unwrap();
        assert!(WalRetentionLease::try_open(&store).is_none());
        assert!(!path.exists());drop(store);cleanup(&path);
    }

    #[test]
    fn r49_reused_large_wal_can_offer_a_small_generation_lease() {
        let(path,store,writer)=fixture();
        writer.execute_batch("PRAGMA wal_autocheckpoint=0;CREATE TABLE retained_space(p);INSERT INTO retained_space VALUES(zeroblob(35000000));PRAGMA wal_checkpoint(RESTART)").unwrap();
        let wal=format!("{}-wal",path.display());
        let physical=std::fs::metadata(&wal).unwrap().len();
        assert!(physical>MAX_WAL_BYTES);
        writer.execute("UPDATE lease_probe SET n=n+1",[]).unwrap();
        assert_eq!(std::fs::metadata(&wal).unwrap().len(),physical);
        let lease=WalRetentionLease::try_open(&store).expect("old allocation must not reject a small new generation");
        assert_eq!(lease.release_reason(&store),None);
        let header=std::fs::read(&wal).unwrap()[..32].to_vec();
        for _ in 0..3 {
            writer.execute("UPDATE lease_probe SET n=n+1",[]).unwrap();
            writer.execute_batch("PRAGMA wal_checkpoint(PASSIVE)").unwrap();
            assert_eq!(&std::fs::read(&wal).unwrap()[..32],header.as_slice());
            assert_eq!(lease.release_reason(&store),None);
        }
        drop(lease);
        assert_eq!(writer.query_row("PRAGMA wal_checkpoint(RESTART)",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(writer);drop(store);cleanup(&path);
    }

    #[test]
    fn r49_preallocated_concurrent_append_covers_frames_valid_before_each_sample() {
        use std::sync::atomic::{AtomicU64,Ordering};
        let(path,store,writer)=fixture();
        writer.execute_batch("PRAGMA wal_autocheckpoint=0;CREATE TABLE retained_space(p);INSERT INTO retained_space VALUES(zeroblob(35000000));PRAGMA wal_checkpoint(RESTART)").unwrap();
        writer.execute("UPDATE lease_probe SET n=n+1",[]).unwrap();
        let lease=WalRetentionLease::try_open(&store).unwrap();
        let wal=std::path::PathBuf::from(format!("{}-wal",path.display()));
        let allocated=std::fs::metadata(&wal).unwrap().len();
        let committed=Arc::new(AtomicU64::new(1));let counter=committed.clone();
        let worker=std::thread::spawn(move || {
            for n in 2..=201 {
                writer.execute("UPDATE lease_probe SET n=n+1",[]).unwrap();
                counter.store(n,Ordering::Release);
                std::thread::yield_now();
            }
            writer
        });
        for _ in 0..200 {
            let start=committed.load(Ordering::Acquire);
            if let Some(observed)=wal_generation_extent::observe(&wal) {
                assert!(observed.generation_bytes>=32+start*4120);
            }
        }
        let writer=worker.join().unwrap();
        assert_eq!(std::fs::metadata(&wal).unwrap().len(),allocated);
        assert_eq!(lease.release_reason(&store),None);
        drop(lease);drop(writer);drop(store);cleanup(&path);
    }

    #[test]
    fn r48_replaced_database_retires_only_optional_reader() {
        let(path,store,writer)=fixture();
        let lease=WalRetentionLease::try_open(&store).unwrap();
        let moved=path.with_extension("moved.sqlite");std::fs::rename(&path,&moved).unwrap();
        assert_eq!(lease.release_reason(&store),Some(WalRetentionEnd::InvalidPathOrIo));
        drop(lease);drop(writer);drop(store);cleanup(&path);cleanup(&moved);
    }
}
