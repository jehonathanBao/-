//! Isolated, single-writer storage. The Linux filesystem quota is the hard disk
//! boundary; these guards provide earlier degradation and preserve delivery state.
mod files;

use crate::types::{Bar, Event, Grade, ResourceSnapshot};
use fs2::FileExt;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    time::Duration,
};

const DAY_MS: i64 = 86_400_000;
const MARKER: &str = "bacm-anomaly-storage-v1\n";
const MAX_BATCH: usize = 8192;
const MAX_PAYLOAD: usize = 65_536;
const MAX_BATCH_BYTES: usize = 4 * 1024 * 1024;
const MAX_RESTORE: usize = 2048;
const MAX_EVENTS: usize = 1000;
const WRITE_OVERHEAD: u64 = 131_072;

#[derive(Debug, Clone)]
pub struct StorageLimits {
    pub disk_limit_bytes: u64,
    pub external_reserve_bytes: u64,
    pub warning_bytes: u64,
    pub cleanup_bytes: u64,
    pub emergency_bytes: u64,
    pub pause_bytes: u64,
    pub host_free_floor_bytes: u64,
    pub host_free_path: Option<PathBuf>,
    pub bar_retention_days: u32,
    pub event_retention_days: u32,
}
impl Default for StorageLimits {
    fn default() -> Self {
        Self {
            disk_limit_bytes: 150_000_000_000,
            external_reserve_bytes: 1_000_000_000,
            warning_bytes: 100_000_000_000,
            cleanup_bytes: 120_000_000_000,
            emergency_bytes: 135_000_000_000,
            pause_bytes: 145_000_000_000,
            host_free_floor_bytes: 20_000_000_000,
            host_free_path: None,
            bar_retention_days: 14,
            event_retention_days: 90,
        }
    }
}
impl StorageLimits {
    fn validate(&self) -> Result<()> {
        if !(self.warning_bytes > 0
            && self.warning_bytes < self.cleanup_bytes
            && self.cleanup_bytes < self.emergency_bytes
            && self.emergency_bytes < self.pause_bytes
            && self.pause_bytes < self.disk_limit_bytes
            && self.external_reserve_bytes < self.disk_limit_bytes - self.pause_bytes
            && self.bar_retention_days > 0
            && self.bar_retention_days <= 365
            && self.event_retention_days > 0
            && self.event_retention_days <= 3650)
        {
            return Err(StorageError::InvalidLimits);
        }
        Ok(())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("invalid storage limits")]
    InvalidLimits,
    #[error("unsafe or unowned storage path")]
    UnsafePath,
    #[error("storage is already opened by a writer")]
    Locked,
    #[error("invalid or oversized record")]
    InvalidRecord,
    #[error("disk budget exhausted")]
    DiskBudgetExhausted,
    #[error("host free space below required reserve")]
    HostFreeSpace,
    #[error("ordinary writes paused under disk pressure")]
    WritesPaused,
    #[error("pending delivery budget exhausted")]
    OutboxFull,
    #[error("invalid delivery state transition")]
    InvalidTransition,
    #[error("storage I/O failed")]
    Io,
    #[error("storage database operation failed")]
    Database,
    #[error("stored record cannot be decoded")]
    Decode,
}
type Result<T> = std::result::Result<T, StorageError>;
impl From<std::io::Error> for StorageError {
    fn from(_: std::io::Error) -> Self {
        Self::Io
    }
}
impl From<rusqlite::Error> for StorageError {
    fn from(e: rusqlite::Error) -> Self {
        match e {
            rusqlite::Error::SqliteFailure(ref f, _) if f.code == rusqlite::ErrorCode::DiskFull => {
                Self::DiskBudgetExhausted
            }
            _ => Self::Database,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboxState {
    Pending,
    Sending,
    Delivered,
    Simulated,
    Unknown,
    Failed,
}
impl OutboxState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Sending => "sending",
            Self::Delivered => "delivered",
            Self::Simulated => "simulated",
            Self::Unknown => "unknown",
            Self::Failed => "failed",
        }
    }
}
#[derive(Debug, Clone)]
pub struct OutboxItem {
    pub id: i64,
    pub event: Event,
    pub attempts: u32,
}
#[derive(Debug, Clone)]
pub struct DeliveryRecord {
    pub event_id: String,
    pub symbol: String,
    pub grade: Grade,
    pub state: String,
    pub updated_at_ms: i64,
    pub message_id: Option<String>,
}

pub struct Store {
    root: PathBuf,
    limits: StorageLimits,
    state: Connection,
    _writer: File,
    reclaimed_bytes: u64,
    last_cleanup_ms: Option<i64>,
}

impl Store {
    pub fn open(root: &Path, limits: StorageLimits) -> Result<Self> {
        limits.validate()?;
        files::validate_path(root)?;
        if !root.exists() {
            fs::create_dir_all(root)?;
        }
        files::scan_allocated(root)?;
        let marker = root.join(".bacm-owner");
        if !marker.exists() {
            if fs::read_dir(root)?.next().is_some() {
                return Err(StorageError::UnsafePath);
            }
            use std::io::Write;
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)?
                .write_all(MARKER.as_bytes())?;
        } else if fs::read_to_string(&marker).map_err(|_| StorageError::UnsafePath)? != MARKER {
            return Err(StorageError::UnsafePath);
        }
        let writer = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(root.join(".writer.lock"))?;
        writer
            .try_lock_exclusive()
            .map_err(|_| StorageError::Locked)?;
        let allocated = files::scan_allocated(root)?.saturating_add(limits.external_reserve_bytes);
        guard_space(root, &limits, allocated, WRITE_OVERHEAD, true)?;
        let state_path = root.join("state.sqlite");
        let new = !state_path.exists();
        let state = open_database(&state_path, &limits, new)?;
        state.execute_batch("CREATE TABLE IF NOT EXISTS events (id TEXT PRIMARY KEY, updated_ms INTEGER NOT NULL, payload TEXT NOT NULL); CREATE INDEX IF NOT EXISTS events_time ON events(updated_ms DESC,id DESC); CREATE TABLE IF NOT EXISTS outbox (id INTEGER PRIMARY KEY,event_id TEXT NOT NULL,grade TEXT NOT NULL,policy_version TEXT NOT NULL,symbol TEXT NOT NULL,payload TEXT NOT NULL,state TEXT NOT NULL,created_ms INTEGER NOT NULL,updated_ms INTEGER NOT NULL,message_id TEXT,reason TEXT NOT NULL,attempts INTEGER NOT NULL DEFAULT 0,UNIQUE(event_id,grade,policy_version)); CREATE INDEX IF NOT EXISTS outbox_pending ON outbox(state,created_ms,id); CREATE INDEX IF NOT EXISTS outbox_event ON outbox(event_id,state); CREATE INDEX IF NOT EXISTS outbox_updated ON outbox(updated_ms);")?;
        // A crash after sending begins cannot distinguish a lost HTTP response from
        // a message Discord already accepted. Never automatically send it again.
        state.execute("UPDATE outbox SET state='unknown',reason='restart_during_delivery' WHERE state='sending'",[])?;
        checkpoint(&state)?;
        Ok(Self {
            root: root.to_owned(),
            limits,
            state,
            _writer: writer,
            reclaimed_bytes: 0,
            last_cleanup_ms: None,
        })
    }

    pub fn put_bars(&mut self, bars: &[Bar]) -> Result<usize> {
        if bars.len() > MAX_BATCH {
            return Err(StorageError::InvalidRecord);
        }
        let mut groups: BTreeMap<i64, Vec<(&Bar, String)>> = BTreeMap::new();
        let mut size = 0usize;
        for bar in bars {
            // Persist real closed 1m/5m bars; no all-market raw trades or fake 15s history.
            if !bar.valid()
                || !bar.complete
                || !matches!(bar.period_sec, 60 | 300)
                || bar.open_time_ms % (i64::from(bar.period_sec) * 1000) != 0
            {
                return Err(StorageError::InvalidRecord);
            }
            let payload = serde_json::to_string(bar).map_err(|_| StorageError::InvalidRecord)?;
            size = size.saturating_add(payload.len());
            if size > MAX_BATCH_BYTES {
                return Err(StorageError::InvalidRecord);
            }
            groups
                .entry(bar.open_time_ms / DAY_MS)
                .or_default()
                .push((bar, payload));
        }
        if groups.len() > 32 {
            return Err(StorageError::InvalidRecord);
        }
        self.guard(size as u64 * 4 + WRITE_OVERHEAD, false)?;
        for (day, records) in groups {
            let path = self.root.join(format!("bars-{day:08}.sqlite"));
            files::validate_path(&path)?;
            let new = !path.exists();
            let mut connection = open_database(&path, &self.limits, new)?;
            connection.execute_batch("CREATE TABLE IF NOT EXISTS bars (symbol TEXT NOT NULL,period_sec INTEGER NOT NULL,open_ms INTEGER NOT NULL,payload TEXT NOT NULL,PRIMARY KEY(symbol,period_sec,open_ms)) WITHOUT ROWID;")?;
            let tx = connection.transaction()?;
            {
                let mut statement=tx.prepare("INSERT INTO bars(symbol,period_sec,open_ms,payload) VALUES (?1,?2,?3,?4) ON CONFLICT(symbol,period_sec,open_ms) DO UPDATE SET payload=excluded.payload")?;
                for (bar, payload) in records {
                    statement.execute(params![
                        bar.symbol,
                        bar.period_sec,
                        bar.open_time_ms,
                        payload
                    ])?;
                }
            }
            tx.commit()?;
            checkpoint(&connection)?;
        }
        Ok(bars.len())
    }

    pub fn put_event(&mut self, event: &Event) -> Result<()> {
        let payload = encode_event(event)?;
        self.guard(payload.len() as u64 * 4 + WRITE_OVERHEAD, true)?;
        // Receipt fields are overlaid from the durable outbox on every read, so a
        // later market update cannot erase a completed delivery or unknown state.
        self.state.execute("INSERT INTO events(id,updated_ms,payload) VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET updated_ms=excluded.updated_ms,payload=excluded.payload WHERE excluded.updated_ms>=events.updated_ms",params![event.id,event.updated_at_ms,payload])?;
        checkpoint(&self.state)
    }

    /// Persist the displayed decision and its delivery intent in one transaction.
    /// A full outbox records an explicit failure rather than a fictitious pending row.
    pub fn put_event_with_outbox(
        &mut self,
        event: &Event,
        now_ms: i64,
        enqueue: bool,
    ) -> Result<()> {
        let payload = encode_event(event)?;
        self.guard(payload.len() as u64 * 8 + WRITE_OVERHEAD, true)?;
        let tx = self.state.transaction()?;
        let stored_time: Option<i64> = tx
            .query_row(
                "SELECT updated_ms FROM events WHERE id=?1",
                [&event.id],
                |row| row.get(0),
            )
            .optional()?;
        if stored_time.is_some_and(|time| time > event.updated_at_ms) {
            return Ok(());
        }
        let existing:bool=tx.query_row("SELECT EXISTS (SELECT 1 FROM outbox WHERE event_id=?1 AND grade=?2 AND policy_version=?3)",params![event.id,event.peak_grade.as_str(),event.policy_version],|row|row.get(0))?;
        let mut stored = event.clone();
        let eligible = enqueue
            && event.detection.notification_eligible
            && event.peak_grade >= Grade::A
            && now_ms >= event.opened_at_ms;
        if eligible && !existing {
            let active: u64 = tx.query_row(
                "SELECT COUNT(*) FROM outbox WHERE state IN ('pending','sending')",
                [],
                |row| row.get(0),
            )?;
            if active >= 512 {
                stored.notification_state = "failed".into();
                stored.notification_reason = "outbox_full".into();
                stored.message_id = None;
            } else {
                stored.notification_state = "pending".into();
                stored.notification_reason = "queued".into();
                stored.message_id = None;
                let queue_payload = encode_event(&stored)?;
                tx.execute("INSERT INTO outbox(event_id,grade,policy_version,symbol,payload,state,created_ms,updated_ms,reason) VALUES(?1,?2,?3,?4,?5,'pending',?6,?6,'queued')",params![event.id,event.peak_grade.as_str(),event.policy_version,event.detection.symbol,queue_payload,now_ms])?;
            }
        } else if !existing && stored.notification_state == "pending" {
            stored.notification_state = "not_sent".into();
            stored.notification_reason = "not_enqueued".into();
            stored.message_id = None;
        }
        let payload = encode_event(&stored)?;
        tx.execute("INSERT INTO events(id,updated_ms,payload) VALUES (?1,?2,?3) ON CONFLICT(id) DO UPDATE SET updated_ms=excluded.updated_ms,payload=excluded.payload WHERE excluded.updated_ms>=events.updated_ms",params![stored.id,stored.updated_at_ms,payload])?;
        tx.commit()?;
        checkpoint(&self.state)
    }

    pub fn recent_events(&self, limit: usize, before_ms: Option<i64>) -> Result<Vec<Event>> {
        self.recent_events_cursor(limit, before_ms.map(|time| (time, String::new())))
    }

    pub fn recent_events_cursor(
        &self,
        limit: usize,
        before: Option<(i64, String)>,
    ) -> Result<Vec<Event>> {
        let limit = limit.min(MAX_EVENTS);
        if limit == 0 {
            return Ok(Vec::new());
        }
        let (time, id) = before.unwrap_or((i64::MAX, String::new()));
        let mut query=self.state.prepare("SELECT payload FROM events WHERE updated_ms<?1 OR (updated_ms=?1 AND id<?2) ORDER BY updated_ms DESC,id DESC LIMIT ?3")?;
        let values = query.query_map(params![time, id, limit as i64], |row| {
            row.get::<_, String>(0)
        })?;
        let mut result = Vec::with_capacity(limit);
        for value in values {
            let mut event: Event =
                serde_json::from_str(&value?).map_err(|_| StorageError::Decode)?;
            self.overlay_receipt(&mut event)?;
            result.push(event);
        }
        Ok(result)
    }

    pub fn load_bars(&self, symbol: &str, period_sec: u32, limit: usize) -> Result<Vec<Bar>> {
        if !valid_symbol(symbol) || !matches!(period_sec, 60 | 300) {
            return Err(StorageError::InvalidRecord);
        }
        let limit = limit.min(MAX_RESTORE);
        let mut result = Vec::with_capacity(limit);
        let mut partitions = files::partitions(&self.root)?;
        partitions.reverse();
        for (_, path) in partitions.into_iter().take(366) {
            if result.len() >= limit {
                break;
            }
            let connection = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )?;
            let mut query=connection.prepare("SELECT payload FROM bars WHERE symbol=?1 AND period_sec=?2 ORDER BY open_ms DESC LIMIT ?3")?;
            let rows = query.query_map(
                params![symbol, period_sec, (limit - result.len()) as i64],
                |row| row.get::<_, String>(0),
            )?;
            for row in rows {
                result.push(serde_json::from_str(&row?).map_err(|_| StorageError::Decode)?)
            }
        }
        result.reverse();
        Ok(result)
    }

    pub fn enqueue(&mut self, event: &Event, now_ms: i64) -> Result<bool> {
        if !event.detection.notification_eligible
            || event.peak_grade < Grade::A
            || now_ms < event.opened_at_ms
        {
            return Ok(false);
        }
        let existing:bool=self.state.query_row("SELECT EXISTS (SELECT 1 FROM outbox WHERE event_id=?1 AND grade=?2 AND policy_version=?3)",params![event.id,event.peak_grade.as_str(),event.policy_version],|row|row.get(0))?;
        if existing {
            return Ok(false);
        }
        let active: u64 = self.state.query_row(
            "SELECT COUNT(*) FROM outbox WHERE state IN ('pending','sending')",
            [],
            |row| row.get(0),
        )?;
        if active >= 512 {
            return Err(StorageError::OutboxFull);
        }
        let payload = encode_event(event)?;
        self.guard(payload.len() as u64 * 4 + WRITE_OVERHEAD, true)?;
        let changed=self.state.execute("INSERT OR IGNORE INTO outbox(event_id,grade,policy_version,symbol,payload,state,created_ms,updated_ms,reason) VALUES(?1,?2,?3,?4,?5,'pending',?6,?6,'queued')",params![event.id,event.peak_grade.as_str(),event.policy_version,event.detection.symbol,payload,now_ms])?;
        checkpoint(&self.state)?;
        Ok(changed > 0)
    }

    pub fn claim(&mut self, now_ms: i64) -> Result<Option<OutboxItem>> {
        self.claim_filtered(now_ms, None, None, None, None)
    }

    pub fn claim_filtered(
        &mut self,
        now_ms: i64,
        grade: Option<Grade>,
        created_before_ms: Option<i64>,
        kind: Option<&str>,
        direction: Option<&str>,
    ) -> Result<Option<OutboxItem>> {
        if now_ms < 0
            || kind.is_some_and(|v| v.len() > 100)
            || direction.is_some_and(|v| v.len() > 32)
        {
            return Err(StorageError::InvalidRecord);
        }
        self.guard(WRITE_OVERHEAD, true)?;
        let tx = self.state.transaction()?;
        let row=tx.query_row("SELECT id,payload,attempts FROM outbox WHERE state='pending' AND (?1 IS NULL OR grade=?1) AND created_ms<=?2 AND (?3 IS NULL OR json_extract(payload,'$.kind')=?3) AND (?4 IS NULL OR json_extract(payload,'$.direction')=?4) ORDER BY created_ms,id LIMIT 1",params![grade.map(Grade::as_str),created_before_ms.unwrap_or(now_ms).min(now_ms),kind,direction],|row|Ok((row.get::<_,i64>(0)?,row.get::<_,String>(1)?,row.get::<_,u32>(2)?))).optional()?;
        let result = if let Some((id, payload, attempts)) = row {
            let event = serde_json::from_str(&payload).map_err(|_| StorageError::Decode)?;
            tx.execute("UPDATE outbox SET state='sending',updated_ms=?1,attempts=attempts+1,reason='delivery_started' WHERE id=?2 AND state='pending'",params![now_ms,id])?;
            Some(OutboxItem {
                id,
                event,
                attempts: attempts + 1,
            })
        } else {
            None
        };
        tx.commit()?;
        checkpoint(&self.state)?;
        Ok(result)
    }

    pub fn finish(
        &mut self,
        id: i64,
        state: OutboxState,
        message_id: Option<&str>,
        reason: &str,
        now_ms: i64,
    ) -> Result<()> {
        if !matches!(
            state,
            OutboxState::Delivered
                | OutboxState::Simulated
                | OutboxState::Unknown
                | OutboxState::Failed
        ) || reason.len() > 256
            || !reason
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b' '))
        {
            return Err(StorageError::InvalidTransition);
        }
        if state == OutboxState::Delivered
            && !message_id.is_some_and(|id| {
                !id.is_empty() && id.len() <= 32 && id.bytes().all(|b| b.is_ascii_digit())
            })
        {
            return Err(StorageError::InvalidTransition);
        }
        if state != OutboxState::Delivered && message_id.is_some() {
            return Err(StorageError::InvalidTransition);
        }
        self.guard(WRITE_OVERHEAD, true)?;
        let changed=self.state.execute("UPDATE outbox SET state=?1,message_id=?2,reason=?3,updated_ms=?4 WHERE id=?5 AND state='sending'",params![state.as_str(),message_id,reason,now_ms,id])?;
        if changed != 1 {
            return Err(StorageError::InvalidTransition);
        }
        checkpoint(&self.state)
    }

    pub fn pending_count(&self) -> Result<usize> {
        self.state
            .query_row(
                "SELECT COUNT(*) FROM outbox WHERE state='pending'",
                [],
                |row| row.get(0),
            )
            .map_err(Into::into)
    }

    pub fn last_deliveries(&self, limit: usize) -> Result<Vec<DeliveryRecord>> {
        self.delivery_history(limit, true)
    }

    pub fn last_formal_deliveries(&self, limit: usize) -> Result<Vec<DeliveryRecord>> {
        self.delivery_history(limit, false)
    }

    fn delivery_history(
        &self,
        limit: usize,
        include_simulated: bool,
    ) -> Result<Vec<DeliveryRecord>> {
        let mut query=self.state.prepare("SELECT event_id,symbol,grade,state,updated_ms,message_id FROM outbox WHERE state IN ('delivered','unknown','sending') OR (?2 AND state='simulated') ORDER BY updated_ms DESC LIMIT ?1")?;
        let rows = query.query_map(
            params![limit.min(MAX_EVENTS) as i64, include_simulated],
            |row| {
                let grade: String = row.get(2)?;
                Ok(DeliveryRecord {
                    event_id: row.get(0)?,
                    symbol: row.get(1)?,
                    grade: if grade == "S" { Grade::S } else { Grade::A },
                    state: row.get(3)?,
                    updated_at_ms: row.get(4)?,
                    message_id: row.get(5)?,
                })
            },
        )?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Into::into)
    }

    pub fn maintain(&mut self, now_ms: i64) -> Result<ResourceSnapshot> {
        if now_ms < 0 {
            return Err(StorageError::InvalidRecord);
        }
        self.verify_owner()?;
        let before = files::scan_allocated(&self.root)?;
        checkpoint(&self.state)?;
        let cutoff_day = now_ms / DAY_MS - i64::from(self.limits.bar_retention_days);
        let mut partitions = files::partitions(&self.root)?;
        for (day, path) in &partitions {
            if *day < cutoff_day {
                files::remove_partition(path)?;
            }
        }
        partitions.retain(|(day, _)| *day >= cutoff_day);
        let mut used =
            files::scan_allocated(&self.root)?.saturating_add(self.limits.external_reserve_bytes);
        if used >= self.limits.cleanup_bytes {
            // Under pressure shed oldest history first; preserve current-day bars.
            for (day, path) in partitions {
                if used <= self.limits.warning_bytes || day >= now_ms / DAY_MS {
                    break;
                }
                files::remove_partition(&path)?;
                used = files::scan_allocated(&self.root)?
                    .saturating_add(self.limits.external_reserve_bytes);
            }
        }
        let event_cutoff =
            now_ms.saturating_sub(i64::from(self.limits.event_retention_days) * DAY_MS);
        // Bound each transaction and reclamation pass. Pending/unknown rows are
        // retained indefinitely and eventually produce an explicit exhausted state.
        for _ in 0..8 {
            let tx = self.state.transaction()?;
            let removed=tx.execute("DELETE FROM events WHERE id IN (SELECT e.id FROM events e WHERE e.updated_ms<?1 AND NOT EXISTS (SELECT 1 FROM outbox o WHERE o.event_id=e.id AND o.state IN ('pending','sending','unknown')) LIMIT 500)",[event_cutoff])?;
            tx.execute("DELETE FROM outbox WHERE id IN (SELECT id FROM outbox WHERE updated_ms<?1 AND state IN ('delivered','simulated','failed') LIMIT 500)",[event_cutoff])?;
            tx.commit()?;
            checkpoint(&self.state)?;
            if removed < 500 {
                break;
            }
        }
        // Incremental vacuum removes free tail pages without a second database copy.
        for _ in 0..32 {
            // This pragma yields one row per reclaimed page. execute_batch only
            // steps once; drain the bounded result to finish the requested work.
            let mut statement = self.state.prepare("PRAGMA incremental_vacuum(128)")?;
            let mut pages = statement.query([])?;
            while pages.next()?.is_some() {}
        }
        checkpoint(&self.state)?;
        let after = files::scan_allocated(&self.root)?;
        self.reclaimed_bytes = self
            .reclaimed_bytes
            .saturating_add(before.saturating_sub(after));
        self.last_cleanup_ms = Some(now_ms);
        self.resource_snapshot()
    }

    pub fn resource_snapshot(&self) -> Result<ResourceSnapshot> {
        self.verify_owner()?;
        let disk_used_bytes = files::scan_allocated(&self.root)?;
        let budget_used_bytes = disk_used_bytes.saturating_add(self.limits.external_reserve_bytes);
        let filesystem_free_bytes = fs2::available_space(&self.root)?;
        let host_free = host_free(&self.root, &self.limits)?;
        let memory_rss_bytes = files::memory_rss_bytes();
        let pressure = if budget_used_bytes >= self.limits.disk_limit_bytes
            || filesystem_free_bytes < WRITE_OVERHEAD
        {
            "exhausted"
        } else if host_free < self.limits.host_free_floor_bytes {
            "host_space_low"
        } else if budget_used_bytes >= self.limits.pause_bytes {
            "writes_paused"
        } else if budget_used_bytes >= self.limits.emergency_bytes {
            "emergency"
        } else if budget_used_bytes >= self.limits.cleanup_bytes {
            "reclaiming"
        } else if budget_used_bytes >= self.limits.warning_bytes {
            "warning"
        } else {
            "normal"
        };
        Ok(ResourceSnapshot {
            disk_used_bytes,
            disk_reserved_bytes: self.limits.external_reserve_bytes,
            disk_limit_bytes: self.limits.disk_limit_bytes,
            filesystem_free_bytes,
            memory_rss_bytes,
            memory_limit_bytes: 1536 * 1024 * 1024,
            pressure: pressure.into(),
            backfill_paused: budget_used_bytes >= self.limits.emergency_bytes
                || host_free < self.limits.host_free_floor_bytes,
            writes_paused: budget_used_bytes >= self.limits.pause_bytes
                || host_free < self.limits.host_free_floor_bytes
                || filesystem_free_bytes < WRITE_OVERHEAD,
            reclaimed_bytes: self.reclaimed_bytes,
            last_cleanup_ms: self.last_cleanup_ms,
        })
    }

    fn guard(&self, estimated: u64, essential: bool) -> Result<()> {
        self.verify_owner()?;
        guard_space(
            &self.root,
            &self.limits,
            files::scan_allocated(&self.root)?.saturating_add(self.limits.external_reserve_bytes),
            estimated,
            essential,
        )
    }
    fn verify_owner(&self) -> Result<()> {
        files::validate_path(&self.root)?;
        files::validate_path(&self.root.join(".bacm-owner"))?;
        if fs::read_to_string(self.root.join(".bacm-owner"))
            .map_err(|_| StorageError::UnsafePath)?
            != MARKER
        {
            return Err(StorageError::UnsafePath);
        }
        Ok(())
    }
    fn overlay_receipt(&self, event: &mut Event) -> Result<()> {
        let status=self.state.query_row("SELECT state,reason,message_id FROM outbox WHERE event_id=?1 AND grade=?2 AND policy_version=?3 LIMIT 1",params![event.id,event.peak_grade.as_str(),event.policy_version],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,Option<String>>(2)?))).optional()?;
        if let Some((state, reason, id)) = status {
            event.notification_state = state;
            event.notification_reason = reason;
            event.message_id = id;
        }
        Ok(())
    }
}

fn valid_symbol(symbol: &str) -> bool {
    !symbol.is_empty()
        && symbol.len() <= 32
        && symbol
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}
fn encode_event(event: &Event) -> Result<String> {
    if event.id.is_empty()
        || event.id.len() > 160
        || event.policy_version.is_empty()
        || event.policy_version.len() > 80
        || !valid_symbol(&event.detection.symbol)
        || event.opened_at_ms < 0
        || event.updated_at_ms < event.opened_at_ms
    {
        return Err(StorageError::InvalidRecord);
    }
    let payload = serde_json::to_string(event).map_err(|_| StorageError::InvalidRecord)?;
    if payload.len() > MAX_PAYLOAD {
        return Err(StorageError::InvalidRecord);
    }
    Ok(payload)
}
fn host_free(root: &Path, limits: &StorageLimits) -> Result<u64> {
    let path = limits
        .host_free_path
        .as_deref()
        .or_else(|| root.parent())
        .ok_or(StorageError::UnsafePath)?;
    files::validate_path(path)?;
    fs2::available_space(path).map_err(Into::into)
}
fn guard_space(
    root: &Path,
    limits: &StorageLimits,
    used: u64,
    estimated: u64,
    essential: bool,
) -> Result<()> {
    if host_free(root, limits)? < limits.host_free_floor_bytes {
        return Err(StorageError::HostFreeSpace);
    }
    if used.saturating_add(estimated) >= limits.disk_limit_bytes
        || fs2::available_space(root)? <= estimated
    {
        return Err(StorageError::DiskBudgetExhausted);
    }
    if !essential && used.saturating_add(estimated) >= limits.pause_bytes {
        return Err(StorageError::WritesPaused);
    }
    Ok(())
}
fn open_database(path: &Path, limits: &StorageLimits, new: bool) -> Result<Connection> {
    files::validate_path(path)?;
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.busy_timeout(Duration::from_secs(2))?;
    if new {
        connection.execute_batch("PRAGMA page_size=4096; PRAGMA auto_vacuum=INCREMENTAL;")?;
    }
    // Temp operations must never spill outside the bounded filesystem.
    connection.execute_batch("PRAGMA temp_store=MEMORY; PRAGMA cache_size=-2048; PRAGMA mmap_size=0; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=128; PRAGMA journal_size_limit=524288;")?;
    let pages = ((limits.disk_limit_bytes - limits.external_reserve_bytes) / 4096).min(524_288);
    connection.pragma_update(None, "max_page_count", pages.max(64))?;
    Ok(connection)
}
fn checkpoint(connection: &Connection) -> Result<()> {
    let (busy, _, _) = connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    if busy != 0 {
        return Err(StorageError::Database);
    }
    Ok(())
}
