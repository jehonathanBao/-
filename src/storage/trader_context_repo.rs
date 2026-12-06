//! Independent public-observation archive. No old ledger or notification writes.
use crate::contract_whale_monitor::trader_context::types::{ClockedPrice, PressureBaseline};
use rusqlite::{params, Connection, OptionalExtension};
#[cfg(test)]
thread_local! {
    static R19_EXACT_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static R19_CAPTURE_DERIVATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static R19_KEY_DERIVATIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static R31_DURING_PREFLIGHT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    static R31_AFTER_INITIALIZE: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
    static R35_SCAN_OBSERVER: std::cell::RefCell<Option<Box<dyn FnOnce()+Send>>> = const { std::cell::RefCell::new(None) };
    static R40_SCAN_COUNTER: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicUsize>>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
pub(crate) struct CapacityScanCounter;
#[cfg(test)]
impl CapacityScanCounter {
    pub(crate) fn install(counter:std::sync::Arc<std::sync::atomic::AtomicUsize>)->Self {
        R40_SCAN_COUNTER.with(|slot|assert!(slot.borrow_mut().replace(counter).is_none()));
        Self
    }
}
#[cfg(test)]
impl Drop for CapacityScanCounter {
    fn drop(&mut self){R40_SCAN_COUNTER.with(|slot|{slot.borrow_mut().take();});}
}
#[cfg(test)]
pub(crate) struct CapacityScanObserver;
#[cfg(test)]
impl CapacityScanObserver {
    pub(crate) fn install(observer:Box<dyn FnOnce()+Send>)->Self {
        R35_SCAN_OBSERVER.with(|slot|assert!(slot.borrow_mut().replace(observer).is_none()));
        Self
    }
}
#[cfg(test)]
impl Drop for CapacityScanObserver {
    fn drop(&mut self) {R35_SCAN_OBSERVER.with(|slot|{slot.borrow_mut().take();});}
}
pub const HARD_BUDGET_BYTES: i64 = 250 * 1024 * 1024;
pub const INTAKE_BUDGET_BYTES: i64 = HARD_BUDGET_BYTES - 8 * 1024 * 1024;
const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS contract_trader_context_prices(source TEXT NOT NULL,source_at_ms INTEGER NOT NULL,received_at_ms INTEGER NOT NULL,price REAL NOT NULL,conflict INTEGER NOT NULL DEFAULT 0,PRIMARY KEY(source,source_at_ms));
CREATE INDEX IF NOT EXISTS idx_trader_context_price_time ON contract_trader_context_prices(source_at_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_first_observations(case_id TEXT NOT NULL,source_event_id TEXT NOT NULL,evidence_key TEXT NOT NULL,observed_at_ms INTEGER NOT NULL,price_json TEXT,PRIMARY KEY(case_id,source_event_id,evidence_key));
CREATE INDEX IF NOT EXISTS idx_trader_context_first_time ON contract_trader_context_first_observations(case_id,observed_at_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_first_retention ON contract_trader_context_first_observations(observed_at_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_pressure_windows(source TEXT NOT NULL,window_ms INTEGER NOT NULL,end_ms INTEGER NOT NULL,known_at_ms INTEGER NOT NULL,payload_json TEXT NOT NULL,PRIMARY KEY(source,window_ms,end_ms));
CREATE INDEX IF NOT EXISTS idx_trader_context_pressure_time ON contract_trader_context_pressure_windows(end_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_meta(key TEXT PRIMARY KEY,value INTEGER NOT NULL);
INSERT OR IGNORE INTO contract_trader_context_meta(key,value)VALUES('intake_overflow',0);
CREATE TABLE IF NOT EXISTS contract_trader_context_snapshots(case_id TEXT NOT NULL,source_event_id TEXT NOT NULL,observed_at_ms INTEGER NOT NULL,transition_key TEXT NOT NULL,payload_json TEXT NOT NULL,PRIMARY KEY(case_id,observed_at_ms));
CREATE INDEX IF NOT EXISTS idx_trader_context_snapshot_source ON contract_trader_context_snapshots(source_event_id,observed_at_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_snapshot_retention ON contract_trader_context_snapshots(observed_at_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_current(case_id TEXT PRIMARY KEY,observed_at_ms INTEGER NOT NULL,evidence_cutoff_ms INTEGER NOT NULL,transition_key TEXT NOT NULL,payload_json TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS idx_trader_context_current_retention ON contract_trader_context_current(observed_at_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_anchors(platform TEXT NOT NULL,message_id TEXT NOT NULL,case_id TEXT NOT NULL,source_event_id TEXT NOT NULL,rule_version TEXT NOT NULL,delivery_ack_at_ms INTEGER NOT NULL,payload_json TEXT NOT NULL,PRIMARY KEY(platform,message_id));
CREATE INDEX IF NOT EXISTS idx_trader_context_anchor_case ON contract_trader_context_anchors(case_id,delivery_ack_at_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_anchor_retention ON contract_trader_context_anchors(delivery_ack_at_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_outcomes(platform TEXT NOT NULL,message_id TEXT NOT NULL,horizon_sec INTEGER NOT NULL,status TEXT NOT NULL CHECK(status IN ('pending','complete','unknown')),horizon_end_ms INTEGER NOT NULL,evaluated_at_ms INTEGER,payload_json TEXT NOT NULL,PRIMARY KEY(platform,message_id,horizon_sec),FOREIGN KEY(platform,message_id) REFERENCES contract_trader_context_anchors(platform,message_id));
CREATE INDEX IF NOT EXISTS idx_trader_context_outcome_due ON contract_trader_context_outcomes(status,horizon_end_ms);
CREATE TABLE IF NOT EXISTS contract_trader_context_message_updates(platform TEXT NOT NULL,message_id TEXT NOT NULL,kind TEXT NOT NULL,status TEXT NOT NULL CHECK(status IN ('prepared','applied','unavailable','update_unknown')),observed_at_ms INTEGER NOT NULL,updated_at_ms INTEGER NOT NULL,PRIMARY KEY(platform,message_id,kind),FOREIGN KEY(platform,message_id) REFERENCES contract_trader_context_anchors(platform,message_id));

"#;
pub fn initialize(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(SCHEMA)?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS contract_trader_context_research_capture(id INTEGER PRIMARY KEY CHECK(id=1),start_ms INTEGER NOT NULL,last_ms INTEGER NOT NULL,gaps INTEGER NOT NULL); CREATE TABLE IF NOT EXISTS contract_trader_context_research_sources(source_event_id TEXT NOT NULL,evidence_key TEXT NOT NULL,source_at_ms INTEGER NOT NULL,observed_at_ms INTEGER NOT NULL,payload_json TEXT NOT NULL,PRIMARY KEY(source_event_id,evidence_key)); CREATE INDEX IF NOT EXISTS idx_trader_context_research_source_time ON contract_trader_context_research_sources(observed_at_ms);")?;
    super::trader_context_venue_prices::initialize(c)
}

/// Compact forward candidate universe, before the twenty-case display limit.
/// Does not alter the existing detector, policy, receipts or account attribution.
pub fn capture_research_sources(c: &Connection, sources: &[crate::contract_whale_monitor::types::ContractWhaleSignal], observed: i64, end: std::time::Instant) -> anyhow::Result<()> {
    anyhow::ensure!(sources.len()<=2248,"research_source_cohort_overflow");
    let rows=sources.iter().map(|s|(s,None)).collect::<Vec<_>>();
    capture_research_rows(c,&rows,observed,end)
}

/// The borrowed signal cannot change after its causal key is computed.
/// Fields stay private so callers cannot supply an unrelated key.
pub(crate) struct PreparedResearchSource<'a> {
    source: &'a crate::contract_whale_monitor::types::ContractWhaleSignal,
    key: String,
}
impl<'a> PreparedResearchSource<'a> {
    pub(crate) fn new(source:&'a crate::contract_whale_monitor::types::ContractWhaleSignal)->Self {
        #[cfg(test)]
        R19_KEY_DERIVATIONS.with(|n|n.set(n.get()+1));
        use sha2::{Digest,Sha256};
        let key=format!("{:x}",Sha256::digest(crate::contract_whale_monitor::execution_process::causal_fingerprint(source).as_bytes()));
        Self{source,key}
    }
    pub(crate) fn source(&self)->&'a crate::contract_whale_monitor::types::ContractWhaleSignal {self.source}
    pub(crate) fn key(&self)->&str {&self.key}
}
pub(crate) fn capture_prepared_research_sources(c:&Connection,sources:&[PreparedResearchSource<'_>],observed:i64,end:std::time::Instant)->anyhow::Result<()> {
    anyhow::ensure!(sources.len()<=2248,"research_source_cohort_overflow");
    let rows=sources.iter().map(|s|(s.source,Some(s.key.as_str()))).collect::<Vec<_>>();
    capture_research_rows(c,&rows,observed,end)
}
fn capture_research_rows(c:&Connection,sources:&[(&crate::contract_whale_monitor::types::ContractWhaleSignal,Option<&str>)],observed:i64,end:std::time::Instant)->anyhow::Result<()> {
    use crate::contract_whale_monitor::{execution_process::evaluate_source_admission,behavior_process::behavior_phase_metadata};
    use sha2::{Digest,Sha256};
    c.execute("INSERT OR IGNORE INTO contract_trader_context_research_capture VALUES(1,?1,?1,0)",[observed])?;
    let (start,last): (i64,i64)=c.query_row("SELECT start_ms,last_ms FROM contract_trader_context_research_capture WHERE id=1",[],|r|Ok((r.get(0)?,r.get(1)?)))?;
    if observed>=start.saturating_add(28*86400000) {return Ok(())}
    // The first INSERT has acquired the writer in an explicit transaction.
    // Autocommit callers and any trigger retain the original INSERT behavior.
    let skip_existing=!c.is_autocommit() && c.query_row("SELECT NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='trigger') AND NOT EXISTS(SELECT 1 FROM sqlite_temp_schema WHERE type='trigger')",[],|r|r.get::<_,bool>(0))?;
    let mut existing=c.prepare("SELECT EXISTS(SELECT 1 FROM contract_trader_context_research_sources WHERE source_event_id=?1 AND evidence_key=?2)")?;
    let mut st=c.prepare("INSERT OR IGNORE INTO contract_trader_context_research_sources VALUES(?1,?2,?3,?4,?5)")?;
    for (s,provided_key) in sources.iter().copied().filter(|(s,_)|s.ts>=start&&s.ts<observed&&s.symbol=="BTC"&&s.market_type==crate::contract_whale_monitor::types::ContractWhaleMarketType::Perp) {
        anyhow::ensure!(std::time::Instant::now()<end,"research_capture_budget_exceeded");
        let lookup_key=provided_key.map(std::borrow::Cow::Borrowed).or_else(||skip_existing.then(||std::borrow::Cow::Owned(format!("{:x}",Sha256::digest(crate::contract_whale_monitor::execution_process::causal_fingerprint(s).as_bytes())))));
        if skip_existing && existing.query_row(params![s.id,lookup_key.as_deref().unwrap()],|r|r.get::<_,bool>(0))? {continue}
        #[cfg(test)]
        R19_CAPTURE_DERIVATIONS.with(|n| n.set(n.get()+1));
        let a=evaluate_source_admission(s);
        anyhow::ensure!(provided_key.is_none_or(|key|key==a.causal_evidence_key),"context_source_identity_conflict");
        let phase=behavior_phase_metadata(s);
        let text=crate::contract_whale_monitor::behavior_process::behavior_public_text(s);
        let direction=if phase.is_some() {if text.starts_with("[行为过程] 偏多 ·"){"bullish"}else if text.starts_with("[行为过程] 偏空 ·"){"bearish"}else{"unknown"}}else if s.net_volume_btc>0.0{"bullish"}else if s.net_volume_btc<0.0{"bearish"}else{"unknown"};
        let persistent=s.sustained_flow.as_ref().is_some_and(|f|f.status=="candidate"&&f.coverage>=0.9&&f.observed_bins>=3&&f.aligned_bin_fraction>=0.8);
        let book=s.passive_execution.as_ref().map(|p|p.supports(s)||p.supports_visible(s)||p.supports_discovery(s));
        let spot=if s.spot_confirmation.status=="confirmed" {Some(true)}else if s.spot_confirmation.status=="divergent" {Some(false)}else{None};
        // Only a validated process token or admitted sampled flow supplies a family.
        // Volume and free-form display text never establish account attribution.
        let behavior_type=phase.as_ref().and_then(|p|p.process_id.strip_prefix("cwm-behavior:BTC:"))
            .and_then(|tail|tail.split_once(':').map(|(family,_)|family))
            .or_else(||a.source_admitted.then(||s.sustained_flow.as_ref().map(|f|f.attribution.as_str())).flatten()
                .filter(|family|matches!(*family,"persistent_buy_pressure_unattributed"|"persistent_sell_pressure_unattributed")))
            .unwrap_or("unknown");
        // A configured/active venue alone is not an observed execution source.
        let mut source_coverage=s.exchanges.iter().filter(|e| {
            let amounts=[e.buy_volume_btc,e.sell_volume_btc,e.total_volume_btc];
            e.trade_count>0 && amounts.iter().all(|v|v.is_finite()&&*v>=0.0)
                && e.total_volume_btc>0.0
                && (e.buy_volume_btc+e.sell_volume_btc-e.total_volume_btc).abs()<=1e-8*e.total_volume_btc.max(1.0)
        }).filter_map(|e|match e.exchange.as_str(){
            "binance"=>Some("binance:perp"),"okx"=>Some("okx:perp"),"bybit"=>Some("bybit:perp"),_=>None
        }).collect::<Vec<_>>();
        source_coverage.sort_unstable();source_coverage.dedup();
        let value=serde_json::json!({"behavior_type":behavior_type,"source_coverage":source_coverage,"direction":direction,"grade_process_id":phase.as_ref().map(|p|&p.process_id),"quality":a.source_quality,"source_admitted":a.source_admitted,"source_qualified":a.source_qualified,"persistent":persistent,"structure":a.price_accepted,"book":book,"spot":spot,"reason_codes":a.reasons});
        st.execute(params![s.id,a.causal_evidence_key,s.ts,observed,serde_json::to_string(&value)?])?;
    }
    c.execute("UPDATE contract_trader_context_research_capture SET gaps=gaps+CASE WHEN ?1-last_ms>10000 THEN 1 ELSE 0 END,last_ms=MAX(last_ms,?1) WHERE id=1",[observed.max(last)])?;
    Ok(())
}
pub fn exists(c: &Connection, table: &str) -> rusqlite::Result<bool> {
    c.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
        [table],
        |r| r.get(0),
    )
}
// Keep one dbstat row per page so the operation-owned progress/deadline
// handler can run during a large B-tree traversal. aggregate=TRUE can hide
// thousands of page reads inside one virtual-table step. The exact physical
// namespace, including indexes, remains unchanged within this transaction.
const NAMESPACE_BYTES_SQL: &str = "SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')";
pub fn bytes(c: &Connection) -> rusqlite::Result<i64> {
    #[cfg(test)]
    R40_SCAN_COUNTER.with(|slot|if let Some(counter)=slot.borrow().as_ref(){counter.fetch_add(1,std::sync::atomic::Ordering::Relaxed);});
    #[cfg(test)]
    if let Some(observer)=R35_SCAN_OBSERVER.with(|slot|slot.borrow_mut().take()) {observer();}
    #[cfg(test)]
    R19_EXACT_SCANS.with(|n| n.set(n.get()+1));
    c.query_row(NAMESPACE_BYTES_SQL,[],|r|r.get(0))
}
pub fn intake_allowed(c: &Connection) -> rusqlite::Result<bool> {
    Ok(bytes(c)? < INTAKE_BUDGET_BYTES)
}
pub fn overflow(c: &Connection) -> rusqlite::Result<()> {
    c.execute("UPDATE contract_trader_context_meta SET value=MIN(value+1,9223372036854775806) WHERE key='intake_overflow'",[])?;
    Ok(())
}
// Private to the closed archive writer; never a general connection cache.
trait ArchiveBudget {
    fn allows(&mut self, c: &Connection, limit: i64, inclusive: bool) -> rusqlite::Result<bool>;
    fn invalidate(&mut self) {}
    fn before_transaction(&mut self, _c: &Connection) -> rusqlite::Result<()> { Ok(()) }
    fn after_transaction(&mut self, _c: &Connection) -> rusqlite::Result<bool> { Ok(true) }
    fn transaction_behavior(&self)->rusqlite::TransactionBehavior {rusqlite::TransactionBehavior::Deferred}
    fn after_begin(&mut self,_c:&Connection)->anyhow::Result<()> {Ok(())}
    fn before_commit(&mut self,_c:&Connection)->anyhow::Result<()> {Ok(())}
}
struct ExactArchiveBudget;
fn within(bytes: i64, limit: i64, inclusive: bool) -> bool {
    if inclusive { bytes <= limit } else { bytes < limit }
}
impl ArchiveBudget for ExactArchiveBudget {
    fn allows(&mut self,c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
        Ok(within(bytes(c)?,limit,inclusive))
    }
}
#[derive(Clone)]
struct CapacityToken {
    epoch: i64,
    schema: i64,
    temp_schema: i64,
    page_size: i64,
    page_count: i64,
    used_pages: i64,
    namespace_bytes: i64,
}
#[derive(Default)]
struct ArchiveBudgetProof {
    token: Option<CapacityToken>,
    entry_epoch: Option<i64>,
    guarded_schema: Option<(i64,i64,i64,bool)>,
    #[cfg(test)]
    before_read_snapshot: Option<Box<dyn FnOnce()>>,
    #[cfg(test)]
    after_read_snapshot: Option<Box<dyn FnOnce()>>,
}
impl ArchiveBudgetProof {
    fn pragma(c:&Connection,name:&str)->rusqlite::Result<i64> {
        c.pragma_query_value(Some(rusqlite::DatabaseName::Main),name,|r|r.get(0))
    }
    fn epoch(c:&Connection)->rusqlite::Result<i64> {Self::pragma(c,"data_version")}
    fn layout_supported(c:&Connection)->rusqlite::Result<bool> {
        if Self::pragma(c,"auto_vacuum")? != 0 {return Ok(false)}
        c.query_row(r#"SELECT
            NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='trigger')
            AND NOT EXISTS(SELECT 1 FROM sqlite_temp_schema WHERE type='trigger')
            AND NOT EXISTS(SELECT 1 FROM sqlite_temp_schema WHERE name GLOB 'contract_trader_context_*')
            AND NOT EXISTS(SELECT 1 FROM pragma_database_list WHERE name NOT IN ('main','temp'))
            AND NOT EXISTS(SELECT 1 FROM pragma_table_list WHERE schema='main' AND name GLOB 'contract_trader_context_*' AND type!='table')
            AND NOT EXISTS(SELECT 1 FROM sqlite_schema WHERE name GLOB 'contract_trader_context_*' AND instr(upper(COALESCE(sql,'')),'AUTOINCREMENT')>0)
            AND NOT EXISTS(SELECT 1 FROM sqlite_schema m JOIN pragma_foreign_key_list(m.name) f
              WHERE m.type='table' AND m.name NOT GLOB 'contract_trader_context_*'
                AND lower(f."table") GLOB 'contract_trader_context_*')"#,[],|r|r.get(0))
    }
    fn upper_bound(token:&CapacityToken,page_size:i64,page_count:i64,used_pages:i64)->Option<i64> {
        if page_size!=token.page_size || page_count<token.page_count || used_pages<0 || used_pages>page_count {return None}
        // With auto-vacuum off, no schema/triggers/FK escape and only owned DML,
        // non-owned B-trees cannot shrink. A newly allocated pending-byte page
        // can only increase this bound. Freelist reuse is counted explicitly.
        let growth=used_pages.checked_sub(token.used_pages)?.max(0);
        token.namespace_bytes.checked_add(growth.checked_mul(page_size)?)
    }
    fn in_snapshot(&mut self,c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
        // schema_version opens/pins the same read view used for all accounting.
        let schema=Self::pragma(c,"schema_version")?;
        let temp_schema=c.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?;
        let epoch=Self::epoch(c)?;
        let supported=Self::pragma(c,"auto_vacuum")?==0 && match self.guarded_schema {
            Some((old_epoch,old,temp,ok)) if old_epoch==epoch&&old==schema&&temp==temp_schema=>ok,
            _=>{let ok=Self::layout_supported(c)?;self.guarded_schema=Some((epoch,schema,temp_schema,ok));ok}
        };
        if !supported {self.token=None;return Ok(within(bytes(c)?,limit,inclusive))}
        let page_size=Self::pragma(c,"page_size")?;
        let page_count=Self::pragma(c,"page_count")?;
        let free_pages=Self::pragma(c,"freelist_count")?;
        let used_pages=page_count.checked_sub(free_pages);
        let valid=page_size>=512 && page_size<=65536 && (page_size as u64).is_power_of_two()
            && page_count>=0 && free_pages>=0 && used_pages.is_some_and(|n|n>=0);
        if valid {
            if let Some(token)=self.token.as_ref().filter(|t|t.epoch==epoch&&t.schema==schema&&t.temp_schema==temp_schema) {
                if let Some(upper)=Self::upper_bound(token,page_size,page_count,used_pages.unwrap()) {
                    if within(upper,limit,inclusive) {return Ok(true)}
                }
            }
        }
        // Unknown/near-limit never means denial or allowance by approximation.
        let exact=bytes(c)?;
        self.token=valid.then_some(CapacityToken{epoch,schema,temp_schema,page_size,page_count,used_pages:used_pages.unwrap_or(0),namespace_bytes:exact});
        Ok(within(exact,limit,inclusive))
    }
}
impl ArchiveBudget for ArchiveBudgetProof {
    fn invalidate(&mut self) {self.token=None;self.entry_epoch=None;self.guarded_schema=None;}
    fn before_transaction(&mut self,c:&Connection)->rusqlite::Result<()> {
        let epoch=Self::epoch(c)?;
        if self.token.as_ref().is_some_and(|t|t.epoch!=epoch) {self.token=None}
        self.entry_epoch=Some(epoch);Ok(())
    }
    fn after_transaction(&mut self,c:&Connection)->rusqlite::Result<bool> {
        let epoch=Self::epoch(c)?;
        let stable=c.is_autocommit() && self.entry_epoch==Some(epoch)
            && self.token.as_ref().is_none_or(|t|t.epoch==epoch);
        if !stable {self.token=None}
        self.entry_epoch=None;Ok(stable)
    }
    fn allows(&mut self,c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
        let result=(|| -> rusqlite::Result<bool> {
        if !c.is_autocommit() {
            let answer=self.in_snapshot(c,limit,inclusive)?;
            #[cfg(test)]
            if let Some(hook)=self.after_read_snapshot.take(){hook();}
            return Ok(answer)
        }
        self.before_transaction(c)?;
        #[cfg(test)]
        if let Some(hook)=self.before_read_snapshot.take(){hook();}
        let tx=c.unchecked_transaction()?;
        let answer=self.in_snapshot(&tx,limit,inclusive)?;
        #[cfg(test)]
        if let Some(hook)=self.after_read_snapshot.take(){hook();}
        tx.commit()?;
        if self.after_transaction(c)? {Ok(answer)} else {
            // A concurrent commit invalidates this attempt too. Return one
            // fresh exact statement, and retain no token from the old view.
            self.token=None;Ok(within(bytes(c)?,limit,inclusive))
        }
        })();
        if result.is_err() {self.invalidate();}
        result
    }
}

/// Operation-local preparation, borrowing the exact connection whose epoch was
/// observed. Never store this between jobs or transfer its proof to another DB.
pub(crate) struct IntakeCapacity<'c> {
    connection: &'c Connection,
    proof: ArchiveBudgetProof,
    epoch: i64,
    schema: i64,
    temp_schema: i64,
    total_changes: u64,
    native: Option<NativeIntakeBaseline>,
    session_bound: bool,
    store_path: Option<std::path::PathBuf>,
}

/// Bounded observation of existing capacity checks; never admission authority.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum CapacityPreparationReason {
    NoSeed,SeedCheck,SchemaChanged,LayoutCheck,NativeTransaction,NativeObservation,
    WalIdentity,NativeLayout,ConservativeUpper,Hit,
}
impl CapacityPreparationReason {
    pub(crate) fn as_str(self)->&'static str {
        match self {
            Self::NoSeed=>"no_seed",Self::SeedCheck=>"seed_check",Self::SchemaChanged=>"schema_changed",
            Self::LayoutCheck=>"layout_check",Self::NativeTransaction=>"native_transaction",Self::NativeObservation=>"native_observation",
            Self::WalIdentity=>"wal_identity",Self::NativeLayout=>"native_layout",Self::ConservativeUpper=>"conservative_upper",Self::Hit=>"hit",
        }
    }
}

// Immutable facts from one pinned snapshot. This is never a connection cache:
// the enclosing IntakeCapacity borrows the same connection until COMMIT.
#[derive(Clone)]
struct NativeIntakeBaseline {
    header: [u8;32],
    minimum_wal_bytes: u64,
    namespace_bytes: i64,
    page_size: i64,
}
impl NativeIntakeBaseline {
    fn prepare(before:Option<super::trader_context_capacity_native::NativeWalObservation>,after:Option<super::trader_context_capacity_native::NativeWalObservation>,token:Option<&CapacityToken>)->Option<Self> {
        let (before,after,token)=(before?,after?,token?);
        if before.main_has_moved!=Some(false)||after.main_has_moved!=Some(false)
            ||before.header!=after.header||after.file_size<before.file_size||token.namespace_bytes<0
            ||super::trader_context_capacity_native::validate_wal_header(&after.header).ok()? as i64!=token.page_size {return None}
        Some(Self{header:before.header,minimum_wal_bytes:after.file_size,namespace_bytes:token.namespace_bytes,page_size:token.page_size})
    }
    fn rebase(&self,c:&Connection,proof:&mut ArchiveBudgetProof,schema:i64,temp_schema:i64)->anyhow::Result<()> {
        anyhow::ensure!(super::trader_context_capacity_native::transaction_state(c)==rusqlite::ffi::SQLITE_TXN_WRITE,"context_capacity_preflight_changed");
        self.rebase_snapshot(c,proof,schema,temp_schema)
    }
    fn rebase_snapshot(&self,c:&Connection,proof:&mut ArchiveBudgetProof,schema:i64,temp_schema:i64)->anyhow::Result<()> {
        self.rebase_snapshot_observed(c,proof,schema,temp_schema,&mut None)
    }
    fn rebase_snapshot_observed(&self,c:&Connection,proof:&mut ArchiveBudgetProof,schema:i64,temp_schema:i64,reason:&mut Option<CapacityPreparationReason>)->anyhow::Result<()> {
        use super::trader_context_capacity_native as native;
        *reason=Some(CapacityPreparationReason::NativeTransaction);
        anyhow::ensure!(matches!(native::transaction_state(c),rusqlite::ffi::SQLITE_TXN_READ|rusqlite::ffi::SQLITE_TXN_WRITE),"context_capacity_preflight_changed");
        *reason=Some(CapacityPreparationReason::NativeObservation);
        let stamp=native::observe_owned_wal(c).map_err(|_|anyhow::anyhow!("context_capacity_preflight_changed"))?;
        *reason=Some(CapacityPreparationReason::WalIdentity);
        anyhow::ensure!(stamp.main_has_moved==Some(false)&&stamp.header==self.header&&stamp.file_size>=self.minimum_wal_bytes,"context_capacity_preflight_changed");
        // Every external namespace allocation must have a frame in this same
        // generation. Count the WHOLE WAL, including headers/partial tails,
        // without refreshing the original exact namespace baseline.
        let upper=i64::try_from(stamp.file_size).ok().and_then(|size|self.namespace_bytes.checked_add(size));
        *reason=Some(CapacityPreparationReason::NativeLayout);
        let page_size=ArchiveBudgetProof::pragma(c,"page_size")?;
        let page_count=ArchiveBudgetProof::pragma(c,"page_count")?;
        let free_pages=ArchiveBudgetProof::pragma(c,"freelist_count")?;
        anyhow::ensure!(page_size==self.page_size&&page_count>=0&&free_pages>=0&&free_pages<=page_count&&upper.is_some(),"context_capacity_preflight_changed");
        let epoch=ArchiveBudgetProof::epoch(c)?;
        proof.token=Some(CapacityToken{epoch,schema,temp_schema,page_size,page_count,used_pages:page_count-free_pages,namespace_bytes:upper.unwrap()});
        proof.guarded_schema=Some((epoch,schema,temp_schema,true));
        Ok(())
    }
}

/// Opaque owned facts, not a borrowed prepared capacity. Only storage can apply it
/// to its still-live private session. It is deliberately neither Clone nor Default.
pub(crate) struct SessionSeed {
    handle:usize,
    total_changes:u64,
    schema:i64,
    temp_schema:i64,
    native:NativeIntakeBaseline,
}
impl SessionSeed {
    pub(in crate::storage) fn validate_clean_no_write(&self,c:&Connection)->anyhow::Result<()> {
        self.validate_identity(c)?;
        anyhow::ensure!(self.schema==ArchiveBudgetProof::pragma(c,"schema_version")?
            && self.temp_schema==c.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?,
            "context_capacity_preflight_changed");
        Ok(())
    }
    pub(in crate::storage) fn validate_identity(&self,c:&Connection)->anyhow::Result<()> {
        // SAFETY: only compare a borrowed live sqlite3 handle; it never escapes
        // the SessionSeed + owning Connection pair or becomes dereferenced here.
        anyhow::ensure!(self.handle==unsafe{c.handle()} as usize && c.is_autocommit()
            && c.total_changes()==self.total_changes
            && super::trader_context_capacity_native::owned_main_has_moved(c).ok()==Some(Some(false)),
            "context_capacity_preflight_changed");
        Ok(())
    }
}

/// One archive operation on the exact connection prepared outside the writer.
/// The original baseline and per-case transaction boundaries remain unchanged.
pub(crate) struct ArchiveCapacity<'c> {
    prepared: IntakeCapacity<'c>,
}
struct FrozenArchiveBudget {
    proof: ArchiveBudgetProof,
    epoch: i64,
    schema: i64,
    temp_schema: i64,
}
impl FrozenArchiveBudget {
    fn changed()->rusqlite::Error {
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),Some("context_capacity_preflight_changed".into()))
    }
    fn validate(&self,c:&Connection)->rusqlite::Result<()> {
        let schema=ArchiveBudgetProof::pragma(c,"schema_version")?;
        let temp=c.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?;
        if self.epoch!=ArchiveBudgetProof::epoch(c)? || self.schema!=schema || self.temp_schema!=temp {
            return Err(Self::changed());
        }
        Ok(())
    }
}
impl ArchiveBudget for FrozenArchiveBudget {
    fn allows(&mut self,c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
        self.validate(c)?;
        // Frozen preparation must defer on a changed epoch. The ordinary
        // proof's autocommit fallback performs a fresh exact scan; using it
        // here would reintroduce that scan inside the shared writer.
        if !c.is_autocommit() {
            let allowed=self.proof.in_snapshot(c,limit,inclusive)?;
            #[cfg(test)]
            if let Some(hook)=self.proof.after_read_snapshot.take(){hook();}
            self.validate(c)?;
            return Ok(allowed);
        }
        self.before_transaction(c)?;
        let tx=c.unchecked_transaction()?;
        self.validate(&tx)?;
        let allowed=self.proof.in_snapshot(&tx,limit,inclusive)?;
        #[cfg(test)]
        if let Some(hook)=self.proof.after_read_snapshot.take(){hook();}
        tx.commit()?;
        self.after_transaction(c)?;
        Ok(allowed)
    }
    fn before_transaction(&mut self,c:&Connection)->rusqlite::Result<()> {
        self.validate(c)?;self.proof.before_transaction(c)
    }
    fn after_transaction(&mut self,c:&Connection)->rusqlite::Result<bool> {
        let stable=self.proof.after_transaction(c)?;
        self.validate(c)?;
        if !stable {return Err(Self::changed());}
        Ok(true)
    }
    fn invalidate(&mut self) {self.proof.invalidate();}
}
impl<'c> ArchiveCapacity<'c> {
    pub(crate) fn prepare(connection:&'c Connection,end:std::time::Instant)->anyhow::Result<Self> {
        Ok(Self{prepared:IntakeCapacity::prepare_legacy(connection,end)?})
    }
    pub(crate) fn write(self,baselines:&[PressureBaseline],cases:&[crate::contract_whale_monitor::trader_context::types::TraderCaseContext],cutoff:i64,observed:i64,end:std::time::Instant)->anyhow::Result<()> {
        let p=self.prepared;let c=p.connection;
        anyhow::ensure!(std::time::Instant::now()<end,"display_budget_exceeded");
        anyhow::ensure!(c.is_autocommit()&&c.total_changes()==p.total_changes,"context_capacity_preflight_changed");
        let mut budget=FrozenArchiveBudget{proof:p.proof,epoch:p.epoch,schema:p.schema,temp_schema:p.temp_schema};
        budget.validate(c)?;
        archive_context_observations_with_budget(c,baselines,cases,cutoff,observed,end,&mut budget)
    }
}

/// Consumed within one job: the exact original baseline is never refreshed
/// from an approximate bound or transferred to another connection.
struct OperationArchiveBudget<'c> {
    prepared:IntakeCapacity<'c>,
    pending_commit:Option<(u64,i64)>,
    valid:bool,
}
impl ArchiveBudget for OperationArchiveBudget<'_> {
    fn transaction_behavior(&self)->rusqlite::TransactionBehavior {rusqlite::TransactionBehavior::Immediate}
    fn before_transaction(&mut self,c:&Connection)->rusqlite::Result<()> {
        if !self.valid || !std::ptr::eq(c,self.prepared.connection) || !c.is_autocommit()
            || c.total_changes()!=self.prepared.total_changes {return Err(FrozenArchiveBudget::changed())}
        self.pending_commit=None;
        Ok(())
    }
    fn after_begin(&mut self,c:&Connection)->anyhow::Result<()> {
        self.prepared.enter_writer(c)?;
        // Unsupported legacy layouts remain exact, even if ATTACH does not
        // advance main/temp schema_version or data_version.
        if self.prepared.native.is_none() && !ArchiveBudgetProof::layout_supported(c)? {self.prepared.proof.invalidate();}
        Ok(())
    }
    fn allows(&mut self,c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
        if !self.valid {return Err(FrozenArchiveBudget::changed())}
        self.prepared.proof.allows(c,limit,inclusive)
    }
    fn before_commit(&mut self,c:&Connection)->anyhow::Result<()> {
        anyhow::ensure!(self.valid&&!c.is_autocommit(),"context_capacity_preflight_changed");
        self.pending_commit=Some((c.total_changes(),ArchiveBudgetProof::epoch(c)?));
        Ok(())
    }
    fn after_transaction(&mut self,c:&Connection)->rusqlite::Result<bool> {
        if !self.valid || !c.is_autocommit() {return Err(FrozenArchiveBudget::changed())}
        if let Some((changes,epoch))=self.pending_commit.take() {
            if c.total_changes()!=changes {return Err(FrozenArchiveBudget::changed())}
            self.prepared.total_changes=changes;
            self.prepared.epoch=epoch;
        }else if c.total_changes()!=self.prepared.total_changes {return Err(FrozenArchiveBudget::changed())}
        Ok(true)
    }
    fn invalidate(&mut self){self.valid=false;self.pending_commit=None;self.prepared.proof.invalidate();}
}
impl<'c> IntakeCapacity<'c> {
    pub(crate) fn record_anchor(&mut self,a:&ContextAnchor,trace:impl FnMut(AnchorWritePhase))->anyhow::Result<AnchorWriteStatus>{
        let c=self.connection;
        record_anchor_traced_impl(c,a,INTAKE_BUDGET_BYTES,trace,Some(self))
    }

    pub(crate) fn prepare(connection:&'c Connection,end:std::time::Instant)->anyhow::Result<Self> {
        Self::prepare_inner(connection,end,true)
    }
    pub(in crate::storage) fn prepare_for_session(connection:&'c Connection,seed:Option<&SessionSeed>,end:std::time::Instant)->anyhow::Result<Self> {
        Self::prepare_for_session_observed(connection,seed,end,&mut None)
    }
    pub(in crate::storage) fn prepare_for_session_observed(connection:&'c Connection,seed:Option<&SessionSeed>,end:std::time::Instant,reason:&mut Option<CapacityPreparationReason>)->anyhow::Result<Self> {
        *reason=Some(CapacityPreparationReason::NoSeed);
        let Some(seed)=seed else{return Self::prepare(connection,end)};
        *reason=Some(CapacityPreparationReason::SeedCheck);
        seed.validate_identity(connection)?;
        anyhow::ensure!(std::time::Instant::now()<end,"context_capacity_preflight_budget");
        anyhow::ensure!(ArchiveBudgetProof::pragma(connection,"query_only")?==1,"context_capacity_preflight_not_readonly");
        let tx=connection.unchecked_transaction()?;
        let schema=ArchiveBudgetProof::pragma(&tx,"schema_version")?;
        let temp_schema=tx.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?;
        let mut proof=ArchiveBudgetProof::default();
        // Observe the original short-circuit sequence without adding probes.
        // A reason records the selected cache path/check, not write success.
        let hit=if schema!=seed.schema || temp_schema!=seed.temp_schema {
            *reason=Some(CapacityPreparationReason::SchemaChanged);false
        }else{
            *reason=Some(CapacityPreparationReason::LayoutCheck);
            if !ArchiveBudgetProof::layout_supported(&tx)? {false}
            else if seed.native.rebase_snapshot_observed(&tx,&mut proof,schema,temp_schema,reason).is_err(){false}
            else if !proof.token.as_ref().is_some_and(|t|t.namespace_bytes<INTAKE_BUDGET_BYTES) {
                *reason=Some(CapacityPreparationReason::ConservativeUpper);false
            }else{*reason=Some(CapacityPreparationReason::Hit);true}
        };
        let epoch=ArchiveBudgetProof::epoch(&tx)?;
        tx.commit()?;
        seed.validate_identity(connection)?;
        anyhow::ensure!(std::time::Instant::now()<end,"context_capacity_preflight_budget");
        if hit {
            return Ok(Self{connection,proof,epoch,schema,temp_schema,total_changes:seed.total_changes,native:Some(seed.native.clone()),session_bound:true,store_path:None});
        }
        // Generation/schema/capacity invalidation discards only the seed, never
        // refreshes its exact value from an earlier approximate upper bound.
        let mut fresh=Self::prepare(connection,end)?;
        seed.validate_identity(connection)?;
        fresh.session_bound=true;
        Ok(fresh)
    }
    pub(crate) fn into_session_seed(self)->anyhow::Result<Option<SessionSeed>> {
        let c=self.connection;
        anyhow::ensure!(c.is_autocommit() && c.total_changes()==self.total_changes
            && self.schema==ArchiveBudgetProof::pragma(c,"schema_version")?
            && self.temp_schema==c.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?,"context_capacity_preflight_changed");
        let Some(native)=self.native else{return Ok(None)};
        anyhow::ensure!(super::trader_context_capacity_native::owned_main_has_moved(c).ok()==Some(Some(false)),"context_capacity_preflight_changed");
        // SAFETY: comparison-only identity, retained with this same live owned connection.
        Ok(Some(SessionSeed{handle:unsafe{c.handle()} as usize,total_changes:self.total_changes,schema:self.schema,temp_schema:self.temp_schema,native}))
    }
    fn prepare_legacy(connection:&'c Connection,end:std::time::Instant)->anyhow::Result<Self> {
        Self::prepare_inner(connection,end,false)
    }
    fn prepare_inner(connection:&'c Connection,end:std::time::Instant,native_enabled:bool)->anyhow::Result<Self> {
        anyhow::ensure!(std::time::Instant::now()<end,"context_capacity_preflight_budget");
        anyhow::ensure!(connection.is_autocommit(),"context_capacity_preflight_transaction");
        anyhow::ensure!(ArchiveBudgetProof::pragma(connection,"query_only")?==1,"context_capacity_preflight_not_readonly");
        let mut proof=ArchiveBudgetProof::default();
        let epoch=ArchiveBudgetProof::epoch(connection)?;
        let tx=connection.unchecked_transaction()?;
        // Pin all identity/accounting fields to one actual read snapshot.
        let schema=ArchiveBudgetProof::pragma(&tx,"schema_version")?;
        let temp_schema=tx.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?;
        let pinned_epoch=ArchiveBudgetProof::epoch(&tx)?;
        let before=native_enabled.then(||super::trader_context_capacity_native::observe_owned_wal(&tx).ok()).flatten();
        let _=proof.in_snapshot(&tx,HARD_BUDGET_BYTES,true)?;
        #[cfg(test)]
        if let Some(hook)=R31_DURING_PREFLIGHT.with(|h|h.borrow_mut().take()){hook();}
        let after=native_enabled.then(||super::trader_context_capacity_native::observe_owned_wal(&tx).ok()).flatten();
        let native=if super::trader_context_capacity_native::transaction_state(&tx)==rusqlite::ffi::SQLITE_TXN_READ {
            NativeIntakeBaseline::prepare(before,after,proof.token.as_ref())
        }else{None};
        tx.commit()?;
        anyhow::ensure!(native.is_some()||(epoch==pinned_epoch&&epoch==ArchiveBudgetProof::epoch(connection)?),"context_capacity_preflight_changed");
        anyhow::ensure!(std::time::Instant::now()<end,"context_capacity_preflight_budget");
        Ok(Self{connection,proof,epoch,schema,temp_schema,total_changes:connection.total_changes(),native,session_bound:false,store_path:None})
    }

    pub(in crate::storage) fn bind_store_path(mut self,path:&std::path::Path)->anyhow::Result<Self> {
        super::sqlite::validate_research_connection_path(path,self.connection)?;
        self.store_path=Some(path.to_path_buf());
        Ok(self)
    }
    fn enter_writer(&mut self,c:&Connection)->anyhow::Result<()> {
        if let Some(path)=self.store_path.as_ref(){super::sqlite::validate_research_connection_path(path,c)?;}
        if self.session_bound {
            anyhow::ensure!(super::trader_context_capacity_native::owned_main_has_moved(c).ok()==Some(Some(false)),"context_capacity_preflight_changed");
        }
        anyhow::ensure!(std::ptr::eq(c,self.connection)&&!c.is_autocommit()
            &&self.total_changes==c.total_changes()
            &&self.schema==ArchiveBudgetProof::pragma(c,"schema_version")?
            &&self.temp_schema==c.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?,"context_capacity_preflight_changed");
        if let Some(native)=self.native.as_ref() {
            // ATTACH and some connection-local layout changes do not advance
            // schema_version/total_changes. Recheck before granting authority.
            anyhow::ensure!(ArchiveBudgetProof::layout_supported(c)?,"context_capacity_preflight_changed");
            native.rebase(c,&mut self.proof,self.schema,self.temp_schema)?;
        }else{
            anyhow::ensure!(self.epoch==ArchiveBudgetProof::epoch(c)?,"context_capacity_preflight_changed");
        }
        Ok(())
    }

    fn final_capacity(&mut self,c:&Connection,limit:i64,exceeded:&'static str)->anyhow::Result<()> {
        let changes=c.total_changes();
        anyhow::ensure!(self.proof.allows(c,limit,true)?,"{exceeded}");
        anyhow::ensure!(changes==c.total_changes(),"context_capacity_preflight_changed");
        Ok(())
    }

    /// Only this fixed initializer may revoke the fast proof after its own DDL.
    pub(crate) fn initialize(mut self,end:std::time::Instant)->anyhow::Result<Self> {
        let c=self.connection;
        anyhow::ensure!(c.is_autocommit()
            &&(self.native.is_some()||self.epoch==ArchiveBudgetProof::epoch(c)?)
            &&self.schema==ArchiveBudgetProof::pragma(c,"schema_version")?
            &&self.temp_schema==c.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?
            &&self.total_changes==c.total_changes(),"context_capacity_preflight_changed");
        anyhow::ensure!(std::time::Instant::now()<end,"context_write_budget_exceeded");
        let tx=rusqlite::Transaction::new_unchecked(c,rusqlite::TransactionBehavior::Immediate)?;
        self.enter_writer(&tx)?;
        initialize(&tx)?;
        let schema=ArchiveBudgetProof::pragma(&tx,"schema_version")?;
        let temp_schema=tx.pragma_query_value(Some(rusqlite::DatabaseName::Temp),"schema_version",|r|r.get::<_,i64>(0))?;
        let total_changes=tx.total_changes();
        let changed=self.schema!=schema||self.temp_schema!=temp_schema||self.total_changes!=total_changes;
        if changed {self.native=None;self.proof.invalidate();}
        self.final_capacity(&tx,HARD_BUDGET_BYTES,"context_schema_budget_exceeded")?;
        let committed_epoch=ArchiveBudgetProof::epoch(&tx)?;
        anyhow::ensure!(std::time::Instant::now()<end,"context_write_budget_exceeded");
        tx.commit()?;
        #[cfg(test)]
        if let Some(hook)=R31_AFTER_INITIALIZE.with(|h|h.borrow_mut().take()){hook();}
        anyhow::ensure!(self.native.is_some()||committed_epoch==ArchiveBudgetProof::epoch(c)?,"context_capacity_preflight_changed");
        anyhow::ensure!(total_changes==c.total_changes(),"context_capacity_preflight_changed");
        if changed {
            self.proof.invalidate();
            self.schema=schema;self.temp_schema=temp_schema;self.total_changes=total_changes;
            self.epoch=committed_epoch;
        }
        Ok(self)
    }

    /// Caller already owns the original writer mutex and a <=100ms deadline.
    /// BEGIN IMMEDIATE precedes the final same-connection identity check.
    pub(crate) fn write(
        self,
        end:std::time::Instant,
        cleanup:impl FnOnce(&Connection)->anyhow::Result<()>,
        body:impl FnOnce(&Connection)->anyhow::Result<()>,
    )->anyhow::Result<bool> {
        self.write_bounded(end,INTAKE_BUDGET_BYTES,HARD_BUDGET_BYTES,cleanup,body)
    }
    fn write_bounded(
        self,end:std::time::Instant,intake_limit:i64,hard_limit:i64,
        cleanup:impl FnOnce(&Connection)->anyhow::Result<()>,
        body:impl FnOnce(&Connection)->anyhow::Result<()>,
    )->anyhow::Result<bool> {
        self.write_bounded_retained(end,intake_limit,hard_limit,cleanup,body).map(|(_,admitted)|admitted)
    }
    pub(crate) fn write_retained(self,end:std::time::Instant,
        cleanup:impl FnOnce(&Connection)->anyhow::Result<()>,body:impl FnOnce(&Connection)->anyhow::Result<()>,
    )->anyhow::Result<(Self,bool)> {
        self.write_bounded_retained(end,INTAKE_BUDGET_BYTES,HARD_BUDGET_BYTES,cleanup,body)
    }
    pub(crate) fn archive(self,baselines:&[PressureBaseline],cases:&[crate::contract_whale_monitor::trader_context::types::TraderCaseContext],cutoff:i64,observed:i64,end:std::time::Instant)->anyhow::Result<()> {
        let c=self.connection;
        let mut budget=OperationArchiveBudget{prepared:self,pending_commit:None,valid:true};
        archive_context_observations_with_budget(c,baselines,cases,cutoff,observed,end,&mut budget)
    }
    pub(crate) fn archive_for_session(self,baselines:&[PressureBaseline],cases:&[crate::contract_whale_monitor::trader_context::types::TraderCaseContext],cutoff:i64,observed:i64,end:std::time::Instant)->anyhow::Result<Option<SessionSeed>> {
        let c=self.connection;
        let mut budget=OperationArchiveBudget{prepared:self,pending_commit:None,valid:true};
        archive_context_observations_with_budget(c,baselines,cases,cutoff,observed,end,&mut budget)?;
        anyhow::ensure!(budget.valid && budget.pending_commit.is_none(),"context_capacity_preflight_changed");
        budget.prepared.into_session_seed()
    }
    fn write_bounded_retained(mut self,end:std::time::Instant,intake_limit:i64,hard_limit:i64,
        cleanup:impl FnOnce(&Connection)->anyhow::Result<()>,body:impl FnOnce(&Connection)->anyhow::Result<()>,
    )->anyhow::Result<(Self,bool)> {
        let c=self.connection;
        anyhow::ensure!(std::time::Instant::now()<end,"context_write_budget_exceeded");
        let tx=rusqlite::Transaction::new_unchecked(c,rusqlite::TransactionBehavior::Immediate)?;
        self.enter_writer(&tx)?;
        cleanup(&tx)?;
        anyhow::ensure!(std::time::Instant::now()<end,"context_write_budget_exceeded");
        // A stable supported token may use the original conservative bound.
        // Unsupported/changed layouts and near limits still use exact bytes.
        if !self.proof.allows(&tx,intake_limit,false)? {
            overflow(&tx)?;
            self.final_capacity(&tx,hard_limit,"context_research_budget_exceeded")?;
            anyhow::ensure!(std::time::Instant::now()<end,"context_write_budget_exceeded");
            let changes=tx.total_changes();let epoch=ArchiveBudgetProof::epoch(&tx)?;
            tx.commit()?;self.total_changes=changes;self.epoch=epoch;return Ok((self,false));
        }
        body(&tx)?;
        self.final_capacity(&tx,hard_limit,"context_research_budget_exceeded")?;
        anyhow::ensure!(std::time::Instant::now()<end,"context_write_budget_exceeded");
        let changes=tx.total_changes();let epoch=ArchiveBudgetProof::epoch(&tx)?;
        tx.commit()?;self.total_changes=changes;self.epoch=epoch;Ok((self,true))
    }
}


pub fn observe_prices(
    c: &Connection,
    points: &[ClockedPrice],
    cutoff: i64,
    end: std::time::Instant,
) -> anyhow::Result<()> {
    anyhow::ensure!(points.len() <= 4096, "context_price_copy_limit");
    let mut st=c.prepare("INSERT INTO contract_trader_context_prices(source,source_at_ms,received_at_ms,price)VALUES(?1,?2,?3,?4) ON CONFLICT(source,source_at_ms) DO UPDATE SET conflict=1 WHERE price!=excluded.price")?;
    for p in points {
        anyhow::ensure!(
            std::time::Instant::now() < end,
            "context_write_budget_exceeded"
        );
        anyhow::ensure!(
            p.source == "monitor_btc_composite_mid" && p.valid_at(cutoff),
            "context_invalid_price_capture"
        );
        st.execute(params![p.source, p.source_at_ms, p.received_at_ms, p.price])?;
    }
    Ok(())
}
pub fn remember_source(
    c: &Connection,
    case: &str,
    source: &str,
    key: &str,
    observed: i64,
    price: Option<&ClockedPrice>,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        !case.is_empty()
            && case.len() <= 512
            && !source.is_empty()
            && source.len() <= 512
            && key.len() == 64
            && observed > 0,
        "context_source_identity_invalid"
    );
    let p = price
        .filter(|p| p.valid_at(observed) && observed - p.source_at_ms <= 5000)
        .map(serde_json::to_string)
        .transpose()?;
    c.execute("INSERT OR IGNORE INTO contract_trader_context_first_observations(case_id,source_event_id,evidence_key,observed_at_ms,price_json)VALUES(?1,?2,?3,?4,?5)",params![case,source,key,observed,p])?;
    Ok(())
}
pub fn first_observation(
    c: &Connection,
    case: &str,
    source: &str,
    key: &str,
    cutoff: i64,
) -> anyhow::Result<Option<(i64, Option<ClockedPrice>, i64)>> {
    let known=c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations WHERE case_id=?1 AND source_event_id=?2 AND evidence_key=?3 AND observed_at_ms<=?4",params![case,source,key,cutoff],|r|r.get::<_,i64>(0)).optional()?;
    let Some(known) = known else { return Ok(None) };
    let (first,payload)=c.query_row("SELECT observed_at_ms,price_json FROM contract_trader_context_first_observations WHERE case_id=?1 AND observed_at_ms<=?2 ORDER BY observed_at_ms,source_event_id,evidence_key LIMIT 1",params![case,cutoff],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,Option<String>>(1)?)))?;
    let p = payload
        .map(|s| -> anyhow::Result<ClockedPrice> {
            anyhow::ensure!(s.len() <= 2048, "context_first_price_oversized");
            Ok(serde_json::from_str::<ClockedPrice>(&s)?)
        })
        .transpose()?;
    Ok(Some((first, p, known)))
}
/// Every exact member must have been observed for this case by the cutoff.
/// This is independent of the research protocol's start/retention filter.
pub(crate) fn cohort_known_at(
    c: &Connection,
    case: &str,
    members: &[(&str, &str)],
    cutoff: i64,
    end: std::time::Instant,
) -> anyhow::Result<Option<i64>> {
    anyhow::ensure!(members.len() <= 2248, "context_input_cohort_overflow");
    if members.is_empty() || case.is_empty() || case.len() > 512 || cutoff <= 0 {
        return Ok(None);
    }
    anyhow::ensure!(std::time::Instant::now() < end, "context_input_budget_exceeded");
    let mut statement = c.prepare(
        "SELECT observed_at_ms FROM contract_trader_context_first_observations
         WHERE case_id=?1 AND source_event_id=?2 AND evidence_key=?3
         AND observed_at_ms>0 AND observed_at_ms<=?4",
    )?;
    let mut seen = std::collections::BTreeSet::new();
    let mut known = 0;
    for &(source, key) in members {
        anyhow::ensure!(std::time::Instant::now() < end, "context_input_budget_exceeded");
        if source.is_empty() || source.len() > 512 || key.len() != 64 || !seen.insert(source) {
            return Ok(None);
        }
        let observed = statement.query_row(params![case, source, key, cutoff], |row| row.get::<_, i64>(0)).optional()?;
        let Some(observed) = observed else { return Ok(None) };
        known = known.max(observed);
    }
    anyhow::ensure!(std::time::Instant::now() < end, "context_input_budget_exceeded");
    Ok(Some(known))
}

pub fn load_prices(c: &Connection, cutoff: i64) -> anyhow::Result<Vec<ClockedPrice>> {
    let mut st=c.prepare("SELECT source,source_at_ms,received_at_ms,price,conflict FROM contract_trader_context_prices WHERE source='monitor_btc_composite_mid' AND source_at_ms>=?1 AND source_at_ms<=?2 AND received_at_ms<=?2 ORDER BY source_at_ms LIMIT 100001")?;
    let rows = st.query_map(params![cutoff.saturating_sub(2 * 86400000), cutoff], |r| {
        Ok((
            ClockedPrice {
                source: r.get(0)?,
                source_at_ms: r.get(1)?,
                received_at_ms: r.get(2)?,
                price: r.get(3)?,
            },
            r.get::<_, i64>(4)?,
        ))
    })?;
    let mut result = Vec::new();
    for row in rows {
        let (p, conflict) = row?;
        anyhow::ensure!(
            conflict == 0 && p.valid_at(cutoff) && result.len() < 100000,
            "context_price_conflict_invalid_or_overflow"
        );
        result.push(p);
    }
    Ok(result)
}
pub fn store_baseline(c: &Connection, b: &PressureBaseline, observed: i64) -> anyhow::Result<()> {
    anyhow::ensure!(
        b.flow.valid_at(observed)
            && b.start.valid_at(observed)
            && b.end.valid_at(observed)
            && b.start.source == b.end.source,
        "context_baseline_invalid"
    );
    let mut b = b.clone();
    b.flow.known_at_ms = observed;
    let json = serde_json::to_string(&b)?;
    anyhow::ensure!(json.len() <= 65536, "context_baseline_oversized");
    c.execute("INSERT OR IGNORE INTO contract_trader_context_pressure_windows(source,window_ms,end_ms,known_at_ms,payload_json)VALUES(?1,?2,?3,?4,?5)",params![b.flow.source,b.flow.end_ms-b.flow.start_ms,b.flow.end_ms,observed,json])?;
    Ok(())
}
pub fn load_baselines(c: &Connection, cutoff: i64) -> anyhow::Result<Vec<PressureBaseline>> {
    let mut st=c.prepare("SELECT CASE WHEN length(CAST(payload_json AS BLOB))<=65536 THEN payload_json ELSE NULL END FROM contract_trader_context_pressure_windows WHERE end_ms>=?1 AND end_ms<=?2 AND known_at_ms<=?2 ORDER BY end_ms LIMIT 20001")?;
    let mut rows = st.query(params![cutoff.saturating_sub(7 * 86400000), cutoff])?;
    let mut v = Vec::new();
    let mut size = 0;
    while let Some(r) = rows.next()? {
        let s = r
            .get::<_, Option<String>>(0)?
            .ok_or_else(|| anyhow::anyhow!("context_baseline_oversized"))?;
        size += s.len();
        anyhow::ensure!(
            v.len() < 20000 && size <= 32 * 1024 * 1024,
            "context_baseline_cohort_limit"
        );
        let b: PressureBaseline = serde_json::from_str(&s)?;
        anyhow::ensure!(
            b.flow.valid_at(cutoff) && b.start.valid_at(cutoff) && b.end.valid_at(cutoff),
            "context_baseline_invalid"
        );
        v.push(b);
    }
    Ok(v)
}
pub fn prune_observations(c: &Connection, now: i64) -> rusqlite::Result<()> {
    if exists(c,"contract_trader_context_research_admissions")? {
        // Compact journal is detail, while its immutable admission/rejection
        // denominator remains in the ninety-day research table. Never prune an
        // unprocessed candidate merely because a worker was unavailable.
        c.execute("DELETE FROM contract_trader_context_research_sources WHERE rowid IN (SELECT s.rowid FROM contract_trader_context_research_sources s WHERE observed_at_ms<?1 AND EXISTS(SELECT 1 FROM contract_trader_context_research_admissions a WHERE a.policy='source_universe_v1' AND a.candidate_key=s.source_event_id||':'||s.evidence_key) LIMIT 256)",[now.saturating_sub(30*86400000)])?;
    }
    c.execute(
        "DELETE FROM contract_trader_context_prices WHERE rowid IN (SELECT p.rowid FROM contract_trader_context_prices p WHERE source_at_ms<?1 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_outcomes o JOIN contract_trader_context_anchors a USING(platform,message_id) WHERE o.status='pending' AND p.source_at_ms>a.delivery_ack_at_ms AND p.source_at_ms<=o.horizon_end_ms) LIMIT 256)",
        [now.saturating_sub(2 * 86400000)],
    )?;
    c.execute(
        "DELETE FROM contract_trader_context_first_observations WHERE rowid IN (SELECT s.rowid FROM contract_trader_context_first_observations s WHERE observed_at_ms<?1 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_anchors a JOIN contract_trader_context_outcomes o USING(platform,message_id) WHERE a.case_id=s.case_id AND o.status='pending') LIMIT 256)",
        [now.saturating_sub(30 * 86400000)],
    )?;
    c.execute(
        "DELETE FROM contract_trader_context_pressure_windows WHERE rowid IN (SELECT rowid FROM contract_trader_context_pressure_windows WHERE end_ms<?1 LIMIT 256)",
        [now.saturating_sub(7 * 86400000)],
    )?;
    // Mature results expire together with their receipt denominator. Pending is never TTL-deleted.
    c.execute("DELETE FROM contract_trader_context_outcomes WHERE rowid IN (SELECT o.rowid FROM contract_trader_context_outcomes o JOIN contract_trader_context_anchors a USING(platform,message_id) WHERE a.delivery_ack_at_ms<?1 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_outcomes p WHERE p.platform=a.platform AND p.message_id=a.message_id AND p.status='pending') LIMIT 256)",[now.saturating_sub(90*86400000)])?;
    c.execute("DELETE FROM contract_trader_context_message_updates WHERE rowid IN (SELECT u.rowid FROM contract_trader_context_message_updates u JOIN contract_trader_context_anchors a USING(platform,message_id) WHERE a.delivery_ack_at_ms<?1 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_outcomes o WHERE o.platform=a.platform AND o.message_id=a.message_id AND o.status='pending') LIMIT 256)",[now.saturating_sub(90*86400000)])?;
    c.execute("DELETE FROM contract_trader_context_anchors WHERE rowid IN (SELECT a.rowid FROM contract_trader_context_anchors a WHERE delivery_ack_at_ms<?1 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_outcomes o WHERE o.platform=a.platform AND o.message_id=a.message_id) AND NOT EXISTS(SELECT 1 FROM contract_trader_context_message_updates u WHERE u.platform=a.platform AND u.message_id=a.message_id) LIMIT 256)",[now.saturating_sub(90*86400000)])?;
    for table in [
        "contract_trader_context_snapshots",
        "contract_trader_context_current",
    ] {
        c.execute(&format!("DELETE FROM {table} WHERE rowid IN (SELECT s.rowid FROM {table} s WHERE observed_at_ms<?1 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_anchors a JOIN contract_trader_context_outcomes o USING(platform,message_id) WHERE a.case_id=s.case_id AND o.status='pending') LIMIT 256)"),[now.saturating_sub(30*86400000)])?;
    }
    Ok(())
}

/// Persist the latest case, archiving only first/meaningful observed transitions.
pub fn remember_context(
    c: &Connection,
    case: &crate::contract_whale_monitor::trader_context::types::TraderCaseContext,
    cutoff: i64,
    observed: i64,
) -> anyhow::Result<bool> {
    remember_context_with_budget(c,case,cutoff,observed,&mut ExactArchiveBudget)
}

fn remember_context_with_budget(
    c: &Connection,
    case: &crate::contract_whale_monitor::trader_context::types::TraderCaseContext,
    cutoff: i64,
    observed: i64,
    budget: &mut impl ArchiveBudget,
) -> anyhow::Result<bool> {
    let result=(|| -> anyhow::Result<bool> {
    anyhow::ensure!(
        safe_id(&case.case_id, 512)
            && safe_id(&case.source_event_id, 512)
            && case.execution_process_id == case.case_id
            && case.source_known_at_ms <= cutoff
            && cutoff <= observed
            && case.expires_at_ms > observed,
        "context_snapshot_identity_clock_invalid"
    );
    let payload = serde_json::to_string(case)?;
    anyhow::ensure!(payload.len() <= 65536, "context_snapshot_payload_limit");
    let key = serde_json::to_string(&(
        &case.behavior_stage,
        &case.direction,
        &case.current_price_validation,
        case.opportunity.as_ref().map(|o| &o.state),
    ))?;
    budget.before_transaction(c)?;
    let tx = rusqlite::Transaction::new_unchecked(c,budget.transaction_behavior())?;
    budget.after_begin(&tx)?;
    let prior=tx.query_row("SELECT observed_at_ms,transition_key FROM contract_trader_context_current WHERE case_id=?1",[&case.case_id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?;
    if prior.as_ref().is_some_and(|(at, _)| *at >= observed) {
        drop(tx);
        budget.after_transaction(c)?;
        return Ok(false);
    }
    if !budget.allows(&tx,INTAKE_BUDGET_BYTES,false)? {
        overflow(&tx)?;
        anyhow::ensure!(budget.allows(&tx,HARD_BUDGET_BYTES,true)?,"context_research_budget_exceeded");
        budget.before_commit(&tx)?;
        tx.commit()?;
        budget.after_transaction(c)?;
        return Ok(false);
    }
    let changed = prior.as_ref().is_none_or(|(_, k)| *k != key);
    if changed {
        tx.execute("INSERT INTO contract_trader_context_snapshots(case_id,source_event_id,observed_at_ms,transition_key,payload_json)VALUES(?1,?2,?3,?4,?5)",params![case.case_id,case.source_event_id,observed,key,payload])?;
    }
    tx.execute("INSERT INTO contract_trader_context_current(case_id,observed_at_ms,evidence_cutoff_ms,transition_key,payload_json)VALUES(?1,?2,?3,?4,?5) ON CONFLICT(case_id) DO UPDATE SET observed_at_ms=excluded.observed_at_ms,evidence_cutoff_ms=excluded.evidence_cutoff_ms,transition_key=excluded.transition_key,payload_json=excluded.payload_json WHERE observed_at_ms<excluded.observed_at_ms",params![case.case_id,observed,cutoff,key,payload])?;
    anyhow::ensure!(
        budget.allows(&tx,HARD_BUDGET_BYTES,true)?,
        "context_research_budget_exceeded"
    );
    budget.before_commit(&tx)?;
    tx.commit()?;
    budget.after_transaction(c)?;
    Ok(changed)
    })();
    if result.is_err() {budget.invalidate();}
    result
}

/// The existing baseline transaction followed by independently committed cases.
/// The caller owns the private connection, writer guard and SQL cancellation.
pub(crate) fn archive_context_observations(
    c: &Connection,
    baselines: &[PressureBaseline],
    cases: &[crate::contract_whale_monitor::trader_context::types::TraderCaseContext],
    cutoff: i64,
    observed: i64,
    end: std::time::Instant,
) -> anyhow::Result<()> {
    archive_context_observations_with_budget(c,baselines,cases,cutoff,observed,end,&mut ArchiveBudgetProof::default())
}

fn archive_context_observations_with_budget(
    c: &Connection,
    baselines: &[PressureBaseline],
    cases: &[crate::contract_whale_monitor::trader_context::types::TraderCaseContext],
    cutoff: i64,
    observed: i64,
    end: std::time::Instant,
    budget: &mut impl ArchiveBudget,
) -> anyhow::Result<()> {
    let result=(|| -> anyhow::Result<()> {
    let check = || -> anyhow::Result<()> {
        anyhow::ensure!(std::time::Instant::now() < end, "display_budget_exceeded");
        Ok(())
    };
    budget.before_transaction(c)?;
    let tx = rusqlite::Transaction::new_unchecked(c,budget.transaction_behavior())?;
    budget.after_begin(&tx)?;
    if budget.allows(&tx,INTAKE_BUDGET_BYTES,false)? {
        for b in baselines {
            check()?;
            store_baseline(&tx, b, observed)?;
        }
        anyhow::ensure!(budget.allows(&tx,HARD_BUDGET_BYTES,true)?, "context_research_budget_exceeded");
    } else {
        overflow(&tx)?;
        anyhow::ensure!(budget.allows(&tx,HARD_BUDGET_BYTES,true)?,"context_research_budget_exceeded");
    }
    check()?;
    budget.before_commit(&tx)?;
    tx.commit()?;
    budget.after_transaction(c)?;
    for case in cases {
        check()?;
        if case.expires_at_ms > observed {
            remember_context_with_budget(c, case, cutoff, observed, budget)?;
        }
    }
    Ok(())
    })();
    if result.is_err() {budget.invalidate();}
    result
}

pub fn attach_history(
    c: &Connection,
    i: &mut crate::contract_whale_monitor::trader_context::types::ContextInputs,
) -> anyhow::Result<()> {
    use crate::contract_whale_monitor::trader_context::types::{TimelineEntry, TraderCaseContext};
    let Some(p) = &i.execution else { return Ok(()) };
    let case = &p.process.process_id;
    let mut st=c.prepare("SELECT observed_at_ms,CASE WHEN length(CAST(payload_json AS BLOB))<=65536 THEN payload_json ELSE NULL END FROM contract_trader_context_snapshots WHERE case_id=?1 AND observed_at_ms<=?2 ORDER BY observed_at_ms DESC LIMIT 24")?;
    let rows = st
        .query_map(params![case, i.cutoff_ms], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (at, json) in rows.into_iter().rev() {
        let Some(c) = json
            .and_then(|s| serde_json::from_str::<TraderCaseContext>(&s).ok())
            .filter(|c| c.case_id == *case && c.source_known_at_ms <= at)
        else {
            i.missing_reasons
                .push("malformed_archived_transition".into());
            continue;
        };
        i.timeline.push(TimelineEntry {
            observed_at_ms: at,
            stage: c.behavior_stage,
            direction: c.direction,
            source_event_id: c.source_event_id,
            reason_codes: vec!["actual_context_observation_not_backdated_source_time".into()],
        });
    }
    // SQL filters only the internal, bounded, valid JSON projection, never external input.
    let first=c.query_row("SELECT observed_at_ms,payload_json FROM contract_trader_context_snapshots WHERE case_id=?1 AND observed_at_ms<=?2 AND length(CAST(payload_json AS BLOB))<=65536 AND json_valid(payload_json) AND json_extract(CASE WHEN json_valid(payload_json) THEN payload_json ELSE '{}' END,'$.behaviorStage') IN ('confirmed','strengthened') AND json_extract(CASE WHEN json_valid(payload_json) THEN payload_json ELSE '{}' END,'$.currentPriceValidation')='accepted' ORDER BY observed_at_ms LIMIT 1",params![case,i.cutoff_ms],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?;
    if let Some((at, json)) = first {
        if let Ok(c) = serde_json::from_str::<TraderCaseContext>(&json) {
            if c.case_id == *case {
                i.confirmed_at_ms = Some(at);
                i.confirmed_price = c
                    .structure
                    .and_then(|s| {
                        let m = s.current_price;
                        Some(ClockedPrice {
                            source: m.source,
                            source_at_ms: m.source_at_ms?,
                            received_at_ms: m.received_at_ms?,
                            price: m.value?,
                        })
                    })
                    .filter(|p| p.valid_at(at) && at - p.source_at_ms <= 5000);
            }
        }
    }
    let mut st=c.prepare("SELECT CASE WHEN length(CAST(payload_json AS BLOB))<=65536 THEN payload_json ELSE NULL END FROM contract_trader_context_anchors WHERE case_id=?1 AND delivery_ack_at_ms<=?2 ORDER BY delivery_ack_at_ms DESC LIMIT 8")?;
    let rows = st
        .query_map(params![case, i.cutoff_ms], |r| {
            r.get::<_, Option<String>>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    i.delivery_anchor = rows
        .into_iter()
        .flatten()
        .filter_map(|s| serde_json::from_str::<ContextAnchor>(&s).ok())
        .find(|a| {
            validate_anchor(a).is_ok()
                && a.execution_process_id.as_deref() == Some(case.as_str())
                && p.process.source_event_ids.contains(&a.source_event_id)
        });
    Ok(())
}
/// One committed receipt view per display job. Callers must release this view
/// before archive writes; errors and unwinding roll back through Transaction.
pub fn with_snapshot_read_view<T>(
    c: &mut Connection,
    read: impl FnOnce(&Connection) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let view = c.transaction()?;
    let value = read(&view)?;
    view.commit()?;
    Ok(value)
}

pub fn evaluation_summary(
    c: &Connection,
    case: &str,
    cutoff: i64,
) -> anyhow::Result<Option<crate::contract_whale_monitor::trader_context::types::EvaluationSummary>>
{
    let (messages,complete,pending,unknown)=c.query_row("SELECT COUNT(DISTINCT a.platform||':'||a.message_id),COALESCE(SUM(o.status='complete' AND o.evaluated_at_ms<=?2),0),COALESCE(SUM(o.status='pending' OR o.evaluated_at_ms>?2),0),COALESCE(SUM(o.status='unknown' AND o.evaluated_at_ms<=?2),0) FROM contract_trader_context_anchors a LEFT JOIN contract_trader_context_outcomes o USING(platform,message_id) WHERE a.case_id=?1 AND a.delivery_ack_at_ms<=?2",params![case,cutoff],|r|Ok((r.get::<_,usize>(0)?,r.get::<_,usize>(1)?,r.get::<_,usize>(2)?,r.get::<_,usize>(3)?)))?;
    if messages == 0 {
        return Ok(None);
    }
    Ok(Some(
        crate::contract_whale_monitor::trader_context::types::EvaluationSummary {
            status: "available_receipt_ledger_horizons_1_5_15m".into(),
            case_count: 1,
            message_count: messages,
            complete,
            pending,
            unknown,
        },
    ))
}
pub fn receipt_outcomes(
    c: &Connection,
    case: &str,
    cutoff: i64,
) -> anyhow::Result<(
    Vec<crate::contract_whale_monitor::trader_context::types::ReceiptOutcomeView>,
    bool,
)> {
    use crate::contract_whale_monitor::trader_context::types::{
        ContextOutcome, ReceiptOutcomeView,
    };
    let mut st=c.prepare("SELECT CASE WHEN length(CAST(a.payload_json AS BLOB))<=65536 THEN a.payload_json ELSE NULL END,CASE WHEN length(CAST(o.payload_json AS BLOB))<=65536 THEN o.payload_json ELSE NULL END,o.platform,o.message_id,o.horizon_sec,o.horizon_end_ms,o.evaluated_at_ms FROM contract_trader_context_anchors a JOIN contract_trader_context_outcomes o USING(platform,message_id) WHERE a.case_id=?1 AND a.delivery_ack_at_ms<=?2 ORDER BY a.delivery_ack_at_ms DESC,a.message_id,o.horizon_sec LIMIT 9")?;
    let mut rows = st.query(params![case, cutoff])?;
    let mut result = Vec::new();
    let mut malformed = false;
    while let Some(r) = rows.next()? {
        let a = r
            .get::<_, Option<String>>(0)?
            .and_then(|s| serde_json::from_str::<ContextAnchor>(&s).ok());
        let o = r
            .get::<_, Option<String>>(1)?
            .and_then(|s| serde_json::from_str::<ContextOutcome>(&s).ok());
        let (Some(a), Some(mut o)) = (a, o) else {
            malformed = true;
            continue;
        };
        if validate_anchor(&a).is_err()
            || a.case_id != case
            || a.execution_process_id.as_deref() != Some(case)
            || a.platform != r.get::<_, String>(2)?
            || a.message_id != r.get::<_, String>(3)?
            || o.platform != a.platform
            || o.message_id != a.message_id
            || o.horizon_sec as i64 != r.get::<_, i64>(4)?
            || o.horizon_end_ms != r.get::<_, i64>(5)?
            || o.rule_version != outcome::EVALUATION_VERSION
        {
            malformed = true;
            continue;
        }
        let known = r.get::<_, Option<i64>>(6)?;
        if o.status != "pending" && known.is_none_or(|at| at > cutoff) {
            o.status = "pending".into();
            o.evaluated_at_ms = None;
            o.mfe_usd = None;
            o.mae_usd = None;
            o.end_change_usd = None;
            o.favorable_500 = None;
            o.adverse_500 = None;
            o.first_touch = "unknown".into();
            o.last_observed_source_at_ms = None;
        }
        let quality_known = !o
            .reason_codes
            .iter()
            .any(|s| s == "corrupt_anchor_evidence_unavailable")
            && o.status != "pending";
        result.push(ReceiptOutcomeView {
            delivery_ack_at_ms: a.delivery_ack_at_ms,
            direction: a.direction,
            reference_price: a.reference_price,
            rule_version: o.rule_version,
            horizon_sec: o.horizon_sec,
            horizon_end_ms: o.horizon_end_ms,
            evaluated_at_ms: o.evaluated_at_ms,
            last_observed_source_at_ms: o.last_observed_source_at_ms,
            status: o.status,
            coverage: quality_known.then_some(o.coverage),
            max_gap_ms: quality_known.then_some(o.max_gap_ms),
            mfe_usd: o.mfe_usd,
            mae_usd: o.mae_usd,
            end_change_usd: o.end_change_usd,
            favorable_500: o.favorable_500,
            adverse_500: o.adverse_500,
            first_touch: o.first_touch,
            reason_codes: o.reason_codes,
        });
    }
    Ok((result, malformed))
}

use crate::contract_whale_monitor::trader_context::{outcome, types::ContextAnchor};
fn safe_id(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_: .+".contains(&b))
        && !s.contains(' ')
}
fn snowflake(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 20
        && !s.starts_with('0')
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u64>().is_ok()
}
pub fn validate_anchor(a: &ContextAnchor) -> anyhow::Result<()> {
    anyhow::ensure!(
        a.message_embeds.len() <= 10 && a.message_embeds.iter().all(serde_json::Value::is_object),
        "context_receipt_template_invalid"
    );
    if let Some(c) = &a.context_at_delivery {
        anyhow::ensure!(
            a.association_status == "context_attached_at_send"
                && a.case_identity_version == "cwm_execution_process_v2"
                && a.execution_process_id.as_deref() == Some(c.case_id.as_str())
                && a.case_id == c.case_id
                && c.execution_process_id == c.case_id
                && a.grade_process_id == c.grade_process_id
                && a.source_event_id == c.source_event_id
                && a.source_event_at_ms == c.event_at_ms
                && a.context_as_of_ms
                    .is_some_and(|at| c.source_known_at_ms <= at
                        && at <= a.send_started_at_ms
                        && a.send_started_at_ms - at < 15000)
                && c.expires_at_ms > a.send_started_at_ms,
            "context_receipt_used_context_mismatch"
        );
    } else {
        anyhow::ensure!(
            a.context_as_of_ms.is_none()
                && a.execution_process_id.is_none()
                && a.association_status == "context_unavailable",
            "context_receipt_false_association"
        );
    }
    anyhow::ensure!(
        a.platform == "discord"
            && snowflake(&a.message_id)
            && snowflake(&a.channel_id)
            && safe_id(&a.route_key, 128)
            && safe_id(&a.case_id, 512)
            && safe_id(&a.source_event_id, 512),
        "context_receipt_identity_invalid"
    );
    anyhow::ensure!(
        a.rule_version == crate::contract_whale_monitor::trader_context::types::VERSION
            && matches!(
                a.stage.as_str(),
                "waiting"
                    | "confirmed"
                    | "strengthened"
                    | "reversed"
                    | "invalidated"
                    | "unassociated"
            )
            && a.delivery_ack_at_ms > 0
            && a.source_event_at_ms > 0
            && a.source_event_at_ms <= a.send_started_at_ms
            && a.send_started_at_ms <= a.delivery_ack_at_ms
            && a.context_as_of_ms
                .is_none_or(|t| t > 0 && t <= a.delivery_ack_at_ms),
        "context_receipt_clock_or_rule_invalid"
    );
    anyhow::ensure!(
        outcome::valid_reference(a)
            || (a.reference_price.status
                != crate::contract_whale_monitor::trader_context::types::EvidenceStatus::Available
                && a.reference_price.value.is_none()),
        "context_receipt_reference_invalid"
    );
    Ok(())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorWriteStatus {
    Written,
    Duplicate,
    IntakeOverflow,
}
#[derive(Clone, Copy)]
pub(crate) enum AnchorWritePhase {
    Identity, Lookup, Validation, IntakeCapacity, Insert, PendingOutcomes, HardCapacity, Commit,
}
impl AnchorWritePhase {
    pub(crate) fn as_str(self)->&'static str {
        match self {
            Self::Identity=>"receipt_identity",Self::Lookup=>"receipt_lookup",Self::Validation=>"receipt_validation",
            Self::IntakeCapacity=>"intake_capacity",Self::Insert=>"anchor_insert",Self::PendingOutcomes=>"pending_outcomes",
            Self::HardCapacity=>"hard_capacity",Self::Commit=>"anchor_commit",
        }
    }
}
pub fn record_anchor(c: &Connection, a: &ContextAnchor) -> anyhow::Result<bool> {
    Ok(record_anchor_with_status(c, a)? == AnchorWriteStatus::Written)
}
pub fn record_anchor_with_status(
    c: &Connection,
    a: &ContextAnchor,
) -> anyhow::Result<AnchorWriteStatus> {
    record_anchor_with_budget(c, a, INTAKE_BUDGET_BYTES)
}
pub fn record_anchor_with_budget(
    c: &Connection,
    a: &ContextAnchor,
    limit: i64,
) -> anyhow::Result<AnchorWriteStatus> {
    record_anchor_traced(c,a,limit,|_|{})
}
pub(crate) fn record_anchor_with_status_traced(
    c:&Connection,a:&ContextAnchor,trace:impl FnMut(AnchorWritePhase),
)->anyhow::Result<AnchorWriteStatus>{
    record_anchor_traced(c,a,INTAKE_BUDGET_BYTES,trace)
}
fn record_anchor_traced(
    c:&Connection,a:&ContextAnchor,limit:i64,trace:impl FnMut(AnchorWritePhase),
)->anyhow::Result<AnchorWriteStatus>{
    record_anchor_traced_impl(c,a,limit,trace,None)
}
fn record_anchor_traced_impl(
    c:&Connection,a:&ContextAnchor,limit:i64,mut trace:impl FnMut(AnchorWritePhase),
    mut prepared:Option<&mut IntakeCapacity<'_>>,
)->anyhow::Result<AnchorWriteStatus>{
    trace(AnchorWritePhase::Identity);
    anyhow::ensure!(
        a.platform == "discord" && snowflake(&a.message_id),
        "context_receipt_identity_invalid"
    );
    let behavior=if prepared.is_some(){rusqlite::TransactionBehavior::Immediate}else{rusqlite::TransactionBehavior::Deferred};
    let tx=rusqlite::Transaction::new_unchecked(c,behavior)?;
    if let Some(p)=prepared.as_deref_mut(){p.enter_writer(&tx)?;}
    trace(AnchorWritePhase::Lookup);
    let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM contract_trader_context_anchors WHERE platform=?1 AND message_id=?2)",params![a.platform,a.message_id],|r|r.get(0))?;
    if exists {
        return Ok(AnchorWriteStatus::Duplicate);
    }
    trace(AnchorWritePhase::Validation);
    validate_anchor(a)?;
    let json = serde_json::to_string(a)?;
    anyhow::ensure!(json.len() <= 65536, "context_receipt_payload_limit");
    trace(AnchorWritePhase::IntakeCapacity);
    let reserved=(json.len() as i64).saturating_add(65536);
    let allowed=if let Some(p)=prepared.as_deref_mut(){p.proof.allows(&tx,limit.min(INTAKE_BUDGET_BYTES).saturating_sub(reserved),false)?}
        else{bytes(&tx)?.saturating_add(reserved)<limit.min(INTAKE_BUDGET_BYTES)};
    if !allowed
    {
        overflow(&tx)?;
        trace(AnchorWritePhase::Commit);
        if let Some(p)=prepared.as_deref_mut(){p.final_capacity(&tx,HARD_BUDGET_BYTES,"context_research_budget_exceeded")?;}
        let changes=tx.total_changes();let epoch=ArchiveBudgetProof::epoch(&tx)?;
        tx.commit()?;
        if let Some(p)=prepared.as_deref_mut(){p.total_changes=changes;p.epoch=epoch;}
        return Ok(AnchorWriteStatus::IntakeOverflow);
    }
    trace(AnchorWritePhase::Insert);
    let wrote=tx.execute("INSERT OR IGNORE INTO contract_trader_context_anchors(platform,message_id,case_id,source_event_id,rule_version,delivery_ack_at_ms,payload_json)VALUES(?1,?2,?3,?4,?5,?6,?7)",params![a.platform,a.message_id,a.case_id,a.source_event_id,a.rule_version,a.delivery_ack_at_ms,json])?;
    if wrote == 0 {
        return Ok(AnchorWriteStatus::Duplicate);
    }
    trace(AnchorWritePhase::PendingOutcomes);
    for h in [60, 300, 900] {
        let o = outcome::evaluate(a, &[], a.delivery_ack_at_ms, h);
        tx.execute("INSERT INTO contract_trader_context_outcomes(platform,message_id,horizon_sec,status,horizon_end_ms,payload_json)VALUES(?1,?2,?3,'pending',?4,?5)",params![a.platform,a.message_id,h as i64,o.horizon_end_ms,serde_json::to_string(&o)?])?;
    }
    trace(AnchorWritePhase::HardCapacity);
    anyhow::ensure!(
        if let Some(p)=prepared.as_deref_mut(){p.proof.allows(&tx,HARD_BUDGET_BYTES,true)?}else{bytes(&tx)? <= HARD_BUDGET_BYTES},
        "context_research_budget_exceeded"
    );
    trace(AnchorWritePhase::Commit);
    let changes=tx.total_changes();let epoch=ArchiveBudgetProof::epoch(&tx)?;
    tx.commit()?;
    if let Some(p)=prepared.as_deref_mut(){p.total_changes=changes;p.epoch=epoch;}
    Ok(AnchorWriteStatus::Written)
}
pub fn load_anchor(
    c: &Connection,
    platform: &str,
    message: &str,
) -> anyhow::Result<Option<ContextAnchor>> {
    let row=c.query_row("SELECT CASE WHEN length(CAST(payload_json AS BLOB))<=65536 THEN payload_json ELSE NULL END FROM contract_trader_context_anchors WHERE platform=?1 AND message_id=?2",params![platform,message],|r|r.get::<_,Option<String>>(0)).optional()?;
    let Some(json) = row else { return Ok(None) };
    let json = json.ok_or_else(|| anyhow::anyhow!("context_receipt_payload_limit"))?;
    let a: ContextAnchor = serde_json::from_str(&json)?;
    validate_anchor(&a)?;
    anyhow::ensure!(
        a.platform == platform && a.message_id == message,
        "context_receipt_identity_mismatch"
    );
    Ok(Some(a))
}

/// Bounded independent path reads. A malformed anchor only invalidates its own horizons.
pub fn prepare_due(
    c: &Connection,
    now: i64,
    end: std::time::Instant,
) -> anyhow::Result<Vec<crate::contract_whale_monitor::trader_context::types::ContextOutcome>> {
    use crate::contract_whale_monitor::trader_context::types::{ContextOutcome, Direction, Metric};
    let mut st=c.prepare("SELECT o.platform,o.message_id,o.horizon_sec,o.horizon_end_ms,a.delivery_ack_at_ms,CASE WHEN length(CAST(a.payload_json AS BLOB))<=65536 THEN a.payload_json ELSE NULL END FROM contract_trader_context_outcomes o JOIN contract_trader_context_anchors a USING(platform,message_id) WHERE o.status='pending' AND o.horizon_end_ms<=?1 ORDER BY o.horizon_end_ms,o.message_id LIMIT 24")?;
    let jobs = st
        .query_map([now.saturating_sub(5000)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(st);
    let legacy = exists(c, "tof_alert_price_observations")?;
    let mut result = Vec::<ContextOutcome>::new();
    for (platform, message, h, horizon_end, ack, json) in jobs {
        anyhow::ensure!(
            std::time::Instant::now() < end,
            "context_read_budget_exceeded"
        );
        let parsed = json
            .as_deref()
            .and_then(|s| serde_json::from_str::<ContextAnchor>(s).ok())
            .filter(|a| {
                validate_anchor(a).is_ok()
                    && a.platform == platform
                    && a.message_id == message
                    && a.delivery_ack_at_ms == ack
                    && a.delivery_ack_at_ms.checked_add(h.saturating_mul(1000)) == Some(horizon_end)
            });
        let Some(a) = parsed else {
            // Only immutable identity/clock columns survive corruption; no reconstructed evidence.
            let empty = ContextAnchor {
                platform: platform.clone(),
                message_id: message.clone(),
                channel_id: String::new(),
                route_key: String::new(),
                case_id: String::new(),
                source_event_id: String::new(),
                stage: "unassociated".into(),
                rule_version: super::super::contract_whale_monitor::trader_context::types::VERSION
                    .into(),
                delivery_ack_at_ms: ack,
                context_as_of_ms: None,
                direction: Direction::Unknown,
                reference_price: Metric::unavailable("USD", "corrupt_anchor"),
                case_identity_version: String::new(),
                grade_process_id: None,
                execution_process_id: None,
                association_status: "unavailable".into(),
                source_event_at_ms: 0,
                send_started_at_ms: 0,
                delivery_rule_version: String::new(),
                direction_basis: String::new(),
                context_at_delivery: None,
                message_embeds: vec![],
            };
            let mut o = outcome::evaluate(&empty, &[], now, h as u64);
            o.status = "unknown".into();
            o.horizon_end_ms = horizon_end;
            o.reason_codes
                .push("corrupt_anchor_evidence_unavailable".into());
            result.push(o);
            continue;
        };
        let sql = if legacy {
            "SELECT source,source_at_ms,received_at_ms,price,conflict FROM contract_trader_context_prices WHERE source='monitor_btc_composite_mid' AND source_at_ms>?1 AND source_at_ms<=?2 AND received_at_ms<=?2 UNION ALL SELECT reference_source,source_ts_ms,received_at_ms,price,0 FROM tof_alert_price_observations WHERE reference_source='monitor_btc_composite_mid' AND source_ts_ms>?1 AND source_ts_ms<=?2 AND received_at_ms<=?2 LIMIT 2001"
        } else {
            "SELECT source,source_at_ms,received_at_ms,price,conflict FROM contract_trader_context_prices WHERE source='monitor_btc_composite_mid' AND source_at_ms>?1 AND source_at_ms<=?2 AND received_at_ms<=?2 LIMIT 2001"
        };
        let mut st = c.prepare(sql)?;
        let mut rows = st.query(params![ack, horizon_end])?;
        let mut prices = Vec::new();
        let mut conflict = false;
        let mut malformed = false;
        while let Some(r) = rows.next()? {
            anyhow::ensure!(
                std::time::Instant::now() < end,
                "context_read_budget_exceeded"
            );
            let row = (|| -> rusqlite::Result<(ClockedPrice, bool)> {
                Ok((
                    ClockedPrice {
                        source: r.get(0)?,
                        source_at_ms: r.get(1)?,
                        received_at_ms: r.get(2)?,
                        price: r.get(3)?,
                    },
                    r.get::<_, i64>(4)? != 0,
                ))
            })();
            match row {
                Ok((p, b)) => {
                    prices.push(p);
                    conflict |= b;
                }
                Err(
                    rusqlite::Error::InvalidColumnType(..)
                    | rusqlite::Error::FromSqlConversionFailure(..)
                    | rusqlite::Error::IntegralValueOutOfRange(..),
                ) => {
                    malformed = true;
                }
                Err(e) => return Err(e.into()),
            }
        }
        let mut o = outcome::evaluate(&a, &prices, now, h as u64);
        if conflict || malformed {
            o.status = "unknown".into();
            o.mfe_usd = None;
            o.mae_usd = None;
            o.end_change_usd = None;
            o.favorable_500 = None;
            o.adverse_500 = None;
            o.first_touch = "ambiguous".into();
            o.favorable_first_at_ms = None;
            o.adverse_first_at_ms = None;
            o.reason_codes.push(
                if malformed {
                    "malformed_price_path_row"
                } else {
                    "archived_price_conflict"
                }
                .into(),
            );
        }
        result.push(o);
    }
    Ok(result)
}
pub fn commit_outcomes(
    c: &Connection,
    outcomes: &[crate::contract_whale_monitor::trader_context::types::ContextOutcome],
    end: std::time::Instant,
) -> anyhow::Result<usize> {
    anyhow::ensure!(outcomes.len() <= 24, "context_outcome_batch_limit");
    let tx = c.unchecked_transaction()?;
    let mut count = 0;
    for o in outcomes {
        anyhow::ensure!(
            std::time::Instant::now() < end,
            "context_write_budget_exceeded"
        );
        anyhow::ensure!(
            matches!(o.status.as_str(), "complete" | "unknown")
                && matches!(o.horizon_sec, 60 | 300 | 900)
                && o.rule_version == outcome::EVALUATION_VERSION,
            "context_outcome_invalid"
        );
        let json = serde_json::to_string(o)?;
        anyhow::ensure!(json.len() <= 65536, "context_outcome_payload_limit");
        count+=tx.execute("UPDATE contract_trader_context_outcomes SET status=?1,payload_json=?2,evaluated_at_ms=?7 WHERE platform=?3 AND message_id=?4 AND horizon_sec=?5 AND horizon_end_ms=?6 AND status='pending'",params![o.status,json,o.platform,o.message_id,o.horizon_sec as i64,o.horizon_end_ms,o.evaluated_at_ms])?;
    }
    anyhow::ensure!(
        bytes(&tx)? <= HARD_BUDGET_BYTES,
        "context_research_budget_exceeded"
    );
    tx.commit()?;
    Ok(count)
}
pub fn evaluate_due(c: &Connection, now: i64, end: std::time::Instant) -> anyhow::Result<usize> {
    let outcomes = prepare_due(c, now, end)?;
    commit_outcomes(c, &outcomes, end)
}
pub fn claim_update_intent(c: &Connection, a: &ContextAnchor, at: i64) -> anyhow::Result<bool> {
    validate_anchor(a)?;
    anyhow::ensure!(
        at >= a.delivery_ack_at_ms
            && a.context_at_delivery.is_some()
            && a.execution_process_id.as_deref() == Some(a.case_id.as_str()),
        "context_update_without_bound_receipt"
    );
    let Some(stored) = load_anchor(c, &a.platform, &a.message_id)? else {
        return Ok(false);
    };
    anyhow::ensure!(
        stored.channel_id == a.channel_id
            && stored.route_key == a.route_key
            && stored.case_id == a.case_id
            && stored.execution_process_id == a.execution_process_id
            && stored.source_event_id == a.source_event_id
            && stored.delivery_ack_at_ms == a.delivery_ack_at_ms
            && stored.rule_version == a.rule_version,
        "context_update_receipt_mismatch"
    );
    let tx = c.unchecked_transaction()?;
    let wrote=tx.execute("INSERT OR IGNORE INTO contract_trader_context_message_updates(platform,message_id,kind,status,observed_at_ms,updated_at_ms)VALUES(?1,?2,'invalidation','prepared',?3,?3)",params![a.platform,a.message_id,at])?;
    anyhow::ensure!(
        bytes(&tx)? <= HARD_BUDGET_BYTES,
        "context_research_budget_exceeded"
    );
    tx.commit()?;
    Ok(wrote > 0)
}
pub fn finish_update(
    c: &Connection,
    a: &ContextAnchor,
    status: &str,
    at: i64,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        matches!(status, "applied" | "unavailable" | "update_unknown")
            && at >= a.delivery_ack_at_ms,
        "context_update_status_invalid"
    );
    let tx = c.unchecked_transaction()?;
    tx.execute("UPDATE contract_trader_context_message_updates SET status=?1,updated_at_ms=?2 WHERE platform=?3 AND message_id=?4 AND kind='invalidation' AND status='prepared'",params![status,at,a.platform,a.message_id])?;
    anyhow::ensure!(
        bytes(&tx)? <= HARD_BUDGET_BYTES,
        "context_research_budget_exceeded"
    );
    tx.commit()?;
    Ok(())
}
pub fn message_update(
    c: &Connection,
    case: &str,
    cutoff: i64,
    invalidated: bool,
) -> anyhow::Result<crate::contract_whale_monitor::trader_context::types::MessageUpdateView> {
    use crate::contract_whale_monitor::trader_context::types::MessageUpdateView;
    let row=c.query_row("SELECT CASE WHEN typeof(u.status)='text' AND length(u.status)<=32 THEN u.status ELSE 'unavailable' END,CASE WHEN typeof(u.observed_at_ms)='integer' AND u.observed_at_ms>0 THEN u.observed_at_ms ELSE NULL END,CASE WHEN typeof(u.updated_at_ms)='integer' AND u.updated_at_ms>0 THEN u.updated_at_ms ELSE NULL END FROM contract_trader_context_message_updates u JOIN contract_trader_context_anchors a USING(platform,message_id) WHERE a.case_id=?1 AND a.delivery_ack_at_ms<=?2 AND u.observed_at_ms<=?2 ORDER BY CASE WHEN typeof(u.updated_at_ms)='integer' AND u.updated_at_ms<=?2 THEN u.updated_at_ms ELSE u.observed_at_ms END DESC,a.delivery_ack_at_ms DESC,a.message_id DESC LIMIT 1",params![case,cutoff],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<i64>>(2)?))).optional()?;
    let Some((status, observed, updated)) = row else {
        return Ok(MessageUpdateView {
            status: if invalidated {
                "unavailable"
            } else {
                "not_requested"
            }
            .into(),
            observed_at_ms: invalidated.then_some(cutoff),
            updated_at_ms: None,
        });
    };
    let status = if observed.is_none_or(|at| at > cutoff) {
        "unavailable"
    } else if status == "prepared" || updated.is_none_or(|at| at > cutoff) {
        "update_unknown"
    } else {
        match status.as_str() {
            "applied" => "applied",
            "update_unknown" => "update_unknown",
            _ => "unavailable",
        }
    };
    Ok(MessageUpdateView {
        status: status.into(),
        observed_at_ms: observed.filter(|at| *at <= cutoff),
        updated_at_ms: updated.filter(|at| *at <= cutoff),
    })
}
pub fn pending_update_anchors(
    c: &Connection,
    case: &str,
    boot: i64,
) -> anyhow::Result<Vec<ContextAnchor>> {
    let mut st=c.prepare("SELECT CASE WHEN length(CAST(a.payload_json AS BLOB))<=65536 THEN a.payload_json ELSE NULL END FROM contract_trader_context_anchors a WHERE case_id=?1 AND delivery_ack_at_ms>=?2 AND NOT EXISTS(SELECT 1 FROM contract_trader_context_message_updates u WHERE u.platform=a.platform AND u.message_id=a.message_id AND u.kind='invalidation') ORDER BY delivery_ack_at_ms DESC LIMIT 2")?;
    let rows = st
        .query_map(params![case, boot], |r| r.get::<_, Option<String>>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .flatten()
        .filter_map(|s| serde_json::from_str::<ContextAnchor>(&s).ok())
        .filter(|a| {
            validate_anchor(a).is_ok()
                && a.association_status == "context_attached_at_send"
                && a.execution_process_id.as_deref() == Some(case)
        })
        .collect())
}

#[cfg(test)]
mod r19_archive_tests {
    use super::*;
    use crate::contract_whale_monitor::trader_context::types::*;
    use std::time::{Duration, Instant};
    const NOW: i64 = 1_800_000_030_000;

    struct OverflowBudget { hard_allowed:bool, checks:Vec<(i64,bool)>, invalidated:bool }
    impl ArchiveBudget for OverflowBudget {
        fn allows(&mut self,_c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
            self.checks.push((limit,inclusive));
            Ok(limit==HARD_BUDGET_BYTES && inclusive && self.hard_allowed)
        }
        fn invalidate(&mut self){self.invalidated=true;}
    }
    fn assert_overflow_hard_limit(case_write:bool) {
        for hard_allowed in [false,true] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
            let mut budget=OverflowBudget{hard_allowed,checks:vec![],invalidated:false};
            let before=c.query_row("SELECT value FROM contract_trader_context_meta WHERE key='intake_overflow'",[],|r|r.get::<_,i64>(0)).unwrap();
            let result=if case_write {
                remember_context_with_budget(&c,&case(0),NOW,NOW,&mut budget).map(|_|())
            }else {
                archive_context_observations_with_budget(&c,&[baseline()],&[],NOW,NOW,Instant::now()+Duration::from_secs(5),&mut budget)
            };
            assert_eq!(result.is_ok(),hard_allowed,"overflow is a write and must satisfy the final hard cap before COMMIT");
            assert_eq!(budget.checks,vec![(INTAKE_BUDGET_BYTES,false),(HARD_BUDGET_BYTES,true)]);
            assert_eq!(budget.invalidated,!hard_allowed);
            assert!(c.is_autocommit());
            let after=c.query_row("SELECT value FROM contract_trader_context_meta WHERE key='intake_overflow'",[],|r|r.get::<_,i64>(0)).unwrap();
            assert_eq!(after,before+i64::from(hard_allowed),"failed hard check must roll back the overflow counter itself");
            assert!(current_rows(&c).is_empty());assert!(history_rows(&c).is_empty());
        }
    }
    #[test]
    fn r40_case_overflow_cannot_commit_without_hard_capacity(){assert_overflow_hard_limit(true);}
    #[test]
    fn r40_baseline_overflow_cannot_commit_without_hard_capacity(){assert_overflow_hard_limit(false);}

    #[test]
    fn r40_legacy_intake_overflow_checks_hard_limit_and_preserves_equality() {
        for hard_allowed in [false,true] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
            c.execute_batch("CREATE TABLE contract_trader_context_overflow_cleanup(n INTEGER);INSERT INTO contract_trader_context_overflow_cleanup VALUES(1)").unwrap();
            let exact=bytes(&c).unwrap();
            c.pragma_update(None,"query_only",true).unwrap();
            let prepared=IntakeCapacity::prepare_legacy(&c,Instant::now()+Duration::from_secs(5)).unwrap();
            assert!(prepared.native.is_none());
            c.pragma_update(None,"query_only",false).unwrap();
            let result=prepared.write_bounded(Instant::now()+Duration::from_secs(5),1,exact-i64::from(!hard_allowed),
                |tx|{tx.execute("DELETE FROM contract_trader_context_overflow_cleanup",[])?;Ok(())},
                |_|panic!("overflow must not admit body"));
            assert_eq!(result.is_ok(),hard_allowed,"legacy overflow must check actual hard capacity before committing cleanup/counter");
            if let Ok(value)=result {assert!(!value,"committed overflow is not successful intake");}
            assert!(c.is_autocommit());
            assert_eq!(bytes(&c).unwrap(),exact,"this fixture changes rows without changing physical namespace pages");
            assert_eq!(c.query_row("SELECT value FROM contract_trader_context_meta WHERE key='intake_overflow'",[],|r|r.get::<_,i64>(0)).unwrap(),i64::from(hard_allowed));
            assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_overflow_cleanup",[],|r|r.get::<_,i64>(0)).unwrap(),i64::from(!hard_allowed));
        }
    }

    fn r40_retained_intake(c:&Connection)->IntakeCapacity<'_> {
        c.pragma_update(None,"query_only",true).unwrap();
        let prepared=IntakeCapacity::prepare(c,Instant::now()+Duration::from_secs(5)).unwrap();
        #[cfg(target_os="linux")]
        assert!(prepared.native.is_some(),"Linux regression must exercise the real native baseline");
        c.pragma_update(None,"query_only",false).unwrap();
        let(prepared,admitted)=prepared.write_retained(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            tx.execute("INSERT INTO contract_trader_context_swap VALUES(77,zeroblob(1024))",[])?;Ok(())
        }).unwrap();
        assert!(admitted);prepared
    }
    #[test]
    fn r40_retained_archive_matches_exact_and_next_job_prepares_again() {
        let(path,a,external)=wal_pair();let(other_path,b,other_external)=wal_pair();
        R19_EXACT_SCANS.with(|n|n.set(0));
        let prepared=r40_retained_intake(&a);
        let cases=(0..20).map(case).collect::<Vec<_>>();
        prepared.archive(&[baseline()],&cases,NOW,NOW,Instant::now()+Duration::from_secs(5)).unwrap();
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"actual intake and twenty independently committed cases share one exact baseline");
        a.pragma_update(None,"query_only",true).unwrap();
        let fresh=IntakeCapacity::prepare(&a,Instant::now()+Duration::from_secs(5)).unwrap();
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),2,"another job cannot reuse the previous exact baseline");
        drop(fresh);
        b.pragma_update(None,"query_only",true).unwrap();
        let control=IntakeCapacity::prepare_legacy(&b,Instant::now()+Duration::from_secs(5)).unwrap();
        b.pragma_update(None,"query_only",false).unwrap();
        assert!(control.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{tx.execute("INSERT INTO contract_trader_context_swap VALUES(77,zeroblob(1024))",[])?;Ok(())}).unwrap());
        archive_context_observations_with_budget(&b,&[baseline()],&cases,NOW,NOW,Instant::now()+Duration::from_secs(5),&mut ExactArchiveBudget).unwrap();
        assert_eq!(current_rows(&a),current_rows(&b));assert_eq!(history_rows(&a),history_rows(&b));
        let baselines=|c:&Connection|c.prepare("SELECT source,window_ms,end_ms,known_at_ms,payload_json FROM contract_trader_context_pressure_windows ORDER BY source,window_ms,end_ms").unwrap().query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(baselines(&a),baselines(&b));
        drop(a);drop(b);drop(external);drop(other_external);std::fs::remove_file(path).unwrap();std::fs::remove_file(other_path).unwrap();
    }
    #[test]
    fn r40_failed_archive_commit_keeps_prefix_and_never_advances_authority() {
        let(path,c,external)=wal_pair();
        c.execute_batch("PRAGMA foreign_keys=OFF;CREATE TABLE contract_trader_context_allowed_case(n TEXT PRIMARY KEY);INSERT INTO contract_trader_context_allowed_case VALUES('case:0');ALTER TABLE contract_trader_context_current ADD COLUMN required_parent TEXT GENERATED ALWAYS AS (case_id) VIRTUAL REFERENCES contract_trader_context_allowed_case(n) DEFERRABLE INITIALLY DEFERRED;PRAGMA foreign_keys=ON").unwrap();
        let prepared=r40_retained_intake(&c);
        let mut budget=OperationArchiveBudget{prepared,pending_commit:None,valid:true};
        let error=archive_context_observations_with_budget(&c,&[baseline()],&[case(0),case(1)],NOW,NOW,Instant::now()+Duration::from_secs(5),&mut budget).unwrap_err();
        assert!(matches!(error.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(e,_)) if e.code==rusqlite::ErrorCode::ConstraintViolation));
        assert_eq!(current_rows(&c).iter().map(|r|r.0.as_str()).collect::<Vec<_>>(),vec!["case:0"]);
        assert_eq!(history_rows(&c).len(),1);
        assert!(c.is_autocommit());assert!(!budget.valid);assert!(budget.pending_commit.is_none());
        assert!(budget.prepared.total_changes<c.total_changes(),"failed COMMIT must not advance expected changes to include rolled-back suffix");
        assert!(budget.before_transaction(&c).is_err(),"failed archive cannot grant another write");
        drop(budget);drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r40_native_archive_external_commits_and_resets_keep_original_bound() {
        // The lifetime-generic wrapper never owns or leaks a connection.
        struct Budget<'a> {inner:OperationArchiveBudget<'a>,external:std::rc::Rc<Connection>,commits:usize,mode:usize}
        impl ArchiveBudget for Budget<'_> {
            fn transaction_behavior(&self)->rusqlite::TransactionBehavior {self.inner.transaction_behavior()}
            fn before_transaction(&mut self,c:&Connection)->rusqlite::Result<()> {self.inner.before_transaction(c)}
            fn after_begin(&mut self,c:&Connection)->anyhow::Result<()> {self.inner.after_begin(c)}
            fn allows(&mut self,c:&Connection,l:i64,i:bool)->rusqlite::Result<bool> {self.inner.allows(c,l,i)}
            fn before_commit(&mut self,c:&Connection)->anyhow::Result<()> {self.inner.before_commit(c)}
            fn after_transaction(&mut self,c:&Connection)->rusqlite::Result<bool> {
                let result=self.inner.after_transaction(c)?;self.commits+=1;
                if self.commits==2 {
                    match self.mode {
                        0=>{self.external.execute("INSERT INTO unrelated_swap VALUES(2,zeroblob(1024))",[])?;},
                        1=>swap_pages(&self.external),
                        2=>self.external.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);INSERT INTO unrelated_swap VALUES(2,zeroblob(1))")?,
                        3=>self.external.execute_batch("CREATE TABLE changed_schema(n INTEGER)")?,
                        _=>c.execute_batch("ATTACH ':memory:' AS changed_layout")?,
                    }
                }
                Ok(result)
            }
            fn invalidate(&mut self){self.inner.invalidate();}
        }
        for mode in 0..5 {
            let(path,c,external)=wal_pair();R19_EXACT_SCANS.with(|n|n.set(0));
            let prepared=r40_retained_intake(&c);let original=prepared.native.as_ref().unwrap().namespace_bytes;
            let mut budget=Budget{inner:OperationArchiveBudget{prepared,pending_commit:None,valid:true},external,commits:0,mode};
            let result=archive_context_observations_with_budget(&c,&[baseline()],&[case(0),case(1)],NOW,NOW,Instant::now()+Duration::from_secs(5),&mut budget);
            assert_eq!(result.is_ok(),mode<2);
            assert_eq!(current_rows(&c).len(),if mode<2{2}else{1},"later failure must retain the committed case prefix");
            assert_eq!(budget.inner.prepared.native.as_ref().unwrap().namespace_bytes,original,"whole-WAL rebases must never replace the original exact namespace");
            assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"supported whole-WAL checks do not rescan into a newer baseline");
            drop(budget);drop(c);std::fs::remove_file(path).unwrap();
        }
    }

    fn native_ledger_anchor(message: &str) -> ContextAnchor {
        let ack=1_800_000_000_000;
        ContextAnchor {
            platform:"discord".into(),message_id:message.into(),channel_id:"223456789012345678".into(),route_key:"route:323456789012345678".into(),
            case_id:"grade-btc:1".into(),source_event_id:"source:1".into(),stage:"waiting".into(),rule_version:VERSION.into(),delivery_ack_at_ms:ack,context_as_of_ms:None,
            direction:Direction::Bullish,reference_price:Metric::observed(100000.0,"USD","monitor_btc_composite_mid",ack-1000,ack-500,ack),
            case_identity_version:"cwm_behavior_process_v1".into(),grade_process_id:Some("grade-btc:1".into()),execution_process_id:None,association_status:"context_unavailable".into(),
            source_event_at_ms:ack-10000,send_started_at_ms:ack-100,delivery_rule_version:"btc_behavior_grade_v1".into(),direction_basis:"delivered_pressure_hypothesis".into(),context_at_delivery:None,message_embeds:vec![],
        }
    }
    #[test]
    #[cfg(target_os="linux")]
    fn native_ledger_multiple_commits_keep_original_bound_and_reset_defers_suffix() {
        let(path,c,external)=wal_pair();
        c.pragma_update(None,"query_only",true).unwrap();
        let mut prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();
        let original=prepared.native.as_ref().expect("must exercise actual Native proof").namespace_bytes;
        c.pragma_update(None,"query_only",false).unwrap();
        for message in ["123456789012345071","123456789012345072","123456789012345073"] {
            let read=c.unchecked_transaction().unwrap();
            read.query_row("SELECT COUNT(*) FROM sqlite_schema",[],|r|r.get::<_,i64>(0)).unwrap();
            let wal=super::super::trader_context_capacity_native::observe_owned_wal(&read).unwrap().file_size;
            read.commit().unwrap();
            assert_eq!(prepared.record_anchor(&native_ledger_anchor(message),|_|{}).unwrap(),AnchorWriteStatus::Written);
            assert_eq!(prepared.native.as_ref().unwrap().namespace_bytes,original);
            assert_eq!(prepared.proof.token.as_ref().unwrap().namespace_bytes,original+wal as i64,"never cumulatively add old whole-WAL bounds");
        }
        let mut duplicate=native_ledger_anchor("123456789012345071");duplicate.rule_version="invalid-payload".into();
        assert_eq!(prepared.record_anchor(&duplicate,|_|{}).unwrap(),AnchorWriteStatus::Duplicate);
        external.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);INSERT INTO unrelated_swap VALUES(9,zeroblob(1))").unwrap();
        assert!(prepared.record_anchor(&native_ledger_anchor("123456789012345074"),|_|{}).is_err());
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_anchors",[],|r|r.get::<_,i64>(0)).unwrap(),3);
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes WHERE status='pending'",[],|r|r.get::<_,i64>(0)).unwrap(),9);
        drop(prepared);drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn native_ledger_reserved_equality_uses_exact_before_overflow() {
        for native in [false,true] {for delta in [0,1] {
            let(path,c,external)=wal_pair();let anchor=native_ledger_anchor("123456789012345081");
            let limit=bytes(&c).unwrap()+serde_json::to_string(&anchor).unwrap().len() as i64+65536+delta;
            c.pragma_update(None,"query_only",true).unwrap();
            let mut p=IntakeCapacity::prepare_inner(&c,Instant::now()+Duration::from_secs(5),native).unwrap();
            assert_eq!(p.native.is_some(),native);c.pragma_update(None,"query_only",false).unwrap();
            R19_EXACT_SCANS.with(|n|n.set(0));
            let result=record_anchor_traced_impl(&c,&anchor,limit,|_|{},Some(&mut p)).unwrap();
            assert_eq!(result,if delta==0{AnchorWriteStatus::IntakeOverflow}else{AnchorWriteStatus::Written});
            if native {assert!(R19_EXACT_SCANS.with(|n|n.get())>0,"an overestimated WAL bound must use exact before rejecting");}
            assert_eq!(load_anchor(&c,"discord",&anchor.message_id).unwrap().is_some(),delta==1);
            drop(p);drop(c);drop(external);std::fs::remove_file(path).unwrap();
        }}
    }
    #[test]
    #[cfg(target_os="linux")]
    fn native_ledger_failed_commit_never_advances_expected_state() {
        let(path,c,external)=wal_pair();
        c.execute_batch("PRAGMA foreign_keys=OFF;CREATE TABLE contract_trader_context_required_parent(n INTEGER PRIMARY KEY);ALTER TABLE contract_trader_context_outcomes ADD COLUMN required_parent INTEGER DEFAULT 77 REFERENCES contract_trader_context_required_parent(n) DEFERRABLE INITIALLY DEFERRED;PRAGMA foreign_keys=ON").unwrap();
        c.pragma_update(None,"query_only",true).unwrap();
        let mut p=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();assert!(p.native.is_some());
        let expected=(p.total_changes,p.epoch);c.pragma_update(None,"query_only",false).unwrap();
        let a=native_ledger_anchor("123456789012345082");
        let error=p.record_anchor(&a,|_|{}).unwrap_err();
        assert!(matches!(error.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(e,_)) if e.code==rusqlite::ErrorCode::ConstraintViolation));
        assert_eq!((p.total_changes,p.epoch),expected);
        assert!(c.is_autocommit());assert!(load_anchor(&c,"discord",&a.message_id).unwrap().is_none());
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_outcomes",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        assert!(p.record_anchor(&a,|_|{}).is_err(),"rolled-back own DML invalidates this operation proof");
        drop(p);drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    fn r35_prepare(c:&Connection)->ArchiveCapacity<'_> {
        c.pragma_update(None,"query_only",true).unwrap();
        ArchiveCapacity::prepare(c,Instant::now()+Duration::from_secs(5)).unwrap()
    }
    fn r35_frozen(p:IntakeCapacity<'_>)->FrozenArchiveBudget {
        FrozenArchiveBudget{proof:p.proof,epoch:p.epoch,schema:p.schema,temp_schema:p.temp_schema}
    }
    #[test]
    fn r35_epoch_change_during_read_check_defers_without_a_lock_held_rescan() {
        let(path,c,external)=wal_pair();
        let p=r35_prepare(&c);c.pragma_update(None,"query_only",false).unwrap();
        let mut budget=r35_frozen(p.prepared);
        budget.proof.after_read_snapshot=Some(Box::new(move||{
            external.execute("INSERT INTO unrelated_swap VALUES(2,zeroblob(1))",[]).unwrap();
        }));
        R19_EXACT_SCANS.with(|n|n.set(0));
        let error=budget.allows(&c,INTAKE_BUDGET_BYTES,false).unwrap_err();
        assert!(matches!(error,rusqlite::Error::SqliteFailure(e,_) if e.code==rusqlite::ErrorCode::DatabaseBusy));
        let scans=R19_EXACT_SCANS.with(|n|n.get());
        drop(budget);drop(c);std::fs::remove_file(path).unwrap();
        assert_eq!(scans,0,"changed frozen epoch must defer before any fresh exact rescan under writer");
    }
    #[test]
    fn r35_external_change_after_preparation_never_writes_or_refreshes_proof() {
        let(path,c,external)=wal_pair();let p=r35_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();
        external.execute("INSERT INTO unrelated_swap VALUES(2,zeroblob(1))",[]).unwrap();
        R19_EXACT_SCANS.with(|n|n.set(0));
        let error=p.write(&[baseline()],&[case(0)],NOW,NOW,Instant::now()+Duration::from_secs(5)).unwrap_err();
        assert!(error.downcast_ref::<rusqlite::Error>().is_some());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),0);
        assert!(current_rows(&c).is_empty());assert!(history_rows(&c).is_empty());
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_pressure_windows",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(external);drop(c);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r35_prepared_archive_matches_original_full_payloads_and_transitions() {
        let a=Connection::open_in_memory().unwrap();let b=Connection::open_in_memory().unwrap();initialize(&a).unwrap();initialize(&b).unwrap();
        let mut cases=(0..20).map(case).collect::<Vec<_>>();
        for step in 0..3 {
            if step==2 {cases[0].behavior_stage="confirmed".into();}
            let at=NOW+step*1000;
            archive_context_observations(&a,&[baseline()],&cases,at,at,Instant::now()+Duration::from_secs(5)).unwrap();
            let p=r35_prepare(&b);b.pragma_update(None,"query_only",false).unwrap();
            p.write(&[baseline()],&cases,at,at,Instant::now()+Duration::from_secs(5)).unwrap();
            assert_eq!(current_rows(&a),current_rows(&b));assert_eq!(history_rows(&a),history_rows(&b));
            let rows=|c:&Connection|c.prepare("SELECT source,window_ms,end_ms,known_at_ms,payload_json FROM contract_trader_context_pressure_windows ORDER BY source,window_ms,end_ms").unwrap().query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,String>(4)?))).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
            assert_eq!(rows(&a),rows(&b));
        }
        assert_eq!(history_rows(&b).len(),21);
    }
    #[test]
    fn r35_external_change_between_cases_keeps_committed_prefix() {
        struct Interleave {inner:FrozenArchiveBudget,external:std::rc::Rc<Connection>,commits:usize}
        impl ArchiveBudget for Interleave {
            fn allows(&mut self,c:&Connection,l:i64,i:bool)->rusqlite::Result<bool>{self.inner.allows(c,l,i)}
            fn before_transaction(&mut self,c:&Connection)->rusqlite::Result<()>{self.inner.before_transaction(c)}
            fn after_transaction(&mut self,c:&Connection)->rusqlite::Result<bool>{
                let result=self.inner.after_transaction(c)?;self.commits+=1;
                if self.commits==2 {self.external.execute("INSERT INTO unrelated_swap VALUES(2,zeroblob(1))",[])?;}
                Ok(result)
            }
            fn invalidate(&mut self){self.inner.invalidate();}
        }
        let(path,c,external)=wal_pair();let p=r35_prepare(&c);c.pragma_update(None,"query_only",false).unwrap();
        let mut budget=Interleave{inner:r35_frozen(p.prepared),external,commits:0};
        let error=archive_context_observations_with_budget(&c,&[baseline()],&[case(0),case(1)],NOW,NOW,Instant::now()+Duration::from_secs(5),&mut budget).unwrap_err();
        assert!(error.downcast_ref::<rusqlite::Error>().is_some());
        assert_eq!(budget.commits,2,"baseline and first case must commit independently");
        assert_eq!(current_rows(&c).iter().map(|r|r.0.as_str()).collect::<Vec<_>>(),vec!["case:0"]);
        assert_eq!(history_rows(&c).len(),1);
        drop(budget);drop(c);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r35_prepared_archive_rejects_same_connection_mutations_and_open_transaction() {
        for mutation in ["INSERT INTO unrelated_probe VALUES(1)","CREATE TABLE changed_main(n INTEGER)","CREATE TEMP TABLE changed_temp(n INTEGER)","BEGIN DEFERRED"] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
            c.execute_batch("CREATE TABLE unrelated_probe(n INTEGER)").unwrap();
            let p=r35_prepare(&c);c.pragma_update(None,"query_only",false).unwrap();
            c.execute_batch(mutation).unwrap();
            assert!(p.write(&[baseline()],&[case(0)],NOW,NOW,Instant::now()+Duration::from_secs(5)).is_err(),"must reject {mutation}");
            assert!(current_rows(&c).is_empty());assert!(history_rows(&c).is_empty());
            assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_pressure_windows",[],|r|r.get::<_,i64>(0)).unwrap(),0);
            if !c.is_autocommit(){c.execute_batch("ROLLBACK").unwrap();}
        }
    }
    #[test]
    fn r35_frozen_capacity_matches_exact_across_layout_transaction_growth_and_boundaries() {
        for unsupported in [false,true] {for transaction in [false,true] {for growth in [false,true] {
            for delta in [-1,0,1] {for inclusive in [false,true] {
                let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
                c.execute_batch("CREATE TABLE contract_trader_context_matrix(n INTEGER PRIMARY KEY,p BLOB);CREATE INDEX matrix_payload ON contract_trader_context_matrix(p);CREATE TABLE unrelated_probe(n INTEGER)").unwrap();
                if unsupported {c.execute_batch("CREATE TRIGGER matrix_trigger AFTER INSERT ON unrelated_probe BEGIN SELECT 1;END").unwrap();}
                let p=r35_prepare(&c);c.pragma_update(None,"query_only",false).unwrap();
                let mut budget=r35_frozen(p.prepared);
                if transaction {c.execute_batch("BEGIN DEFERRED").unwrap();}
                if growth {c.execute_batch("INSERT INTO contract_trader_context_matrix VALUES(1,zeroblob(50000))").unwrap();}
                let exact=bytes(&c).unwrap();let limit=exact+delta;
                assert_eq!(budget.allows(&c,limit,inclusive).unwrap(),within(exact,limit,inclusive),"unsupported={unsupported} transaction={transaction} growth={growth} delta={delta} inclusive={inclusive}");
                if transaction {c.execute_batch("ROLLBACK").unwrap();}
            }}
        }}}
    }
    fn r31_prepare(c:&Connection)->IntakeCapacity<'_> {
        c.pragma_update(None,"query_only",true).unwrap();
        // Keep explicit coverage of the strict unsupported-platform fallback.
        IntakeCapacity::prepare_legacy(c,Instant::now()+Duration::from_secs(5)).unwrap()
    }
    #[test]
    fn r34_warm_initializer_reuses_preflight_without_writer_namespace_scan() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        R19_EXACT_SCANS.with(|n|n.set(0));
        let prepared=r31_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();
        let prepared=prepared.initialize(Instant::now()+Duration::from_secs(5)).unwrap();
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"warm-case","source",&"a".repeat(64),NOW,None)?;Ok(())
        }).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"unchanged warm schema must retain the exact preflight rather than rescan under the writer");
    }
    #[test]
    fn r34_prior_and_transition_history_cannot_cross_an_external_commit() {
        let(path,c,external)=wal_pair();
        remember_context(&c,&case(0),NOW-1000,NOW-1000).unwrap();
        let mut next=case(0);next.behavior_stage="confirmed".into();
        struct RaceBudget<'a>{external:&'a Connection,next:TraderCaseContext,fire:bool}
        impl ArchiveBudget for RaceBudget<'_> {
            fn allows(&mut self,_c:&Connection,_limit:i64,_inclusive:bool)->rusqlite::Result<bool>{
                if self.fire {
                    self.fire=false;
                    remember_context(self.external,&self.next,NOW+1,NOW+1).unwrap();
                }
                Ok(true)
            }
        }
        let mut budget=RaceBudget{external:&external,next:next.clone(),fire:true};
        let result=remember_context_with_budget(&c,&next,NOW,NOW,&mut budget);
        assert!(result.is_err(),"a pinned old prior must fail its WAL write upgrade after the competing commit");
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_snapshots WHERE observed_at_ms=?1",[NOW],|r|r.get::<_,i64>(0)).unwrap(),0);
        assert_eq!(c.query_row("SELECT observed_at_ms FROM contract_trader_context_current WHERE case_id='case:0'",[],|r|r.get::<_,i64>(0)).unwrap(),NOW+1);
        drop(budget);drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_accepts_bounded_growth_without_reopening_main_or_rescanning() {
        let(path,c,external)=wal_pair();
        c.pragma_update(None,"query_only",true).unwrap();
        R19_EXACT_SCANS.with(|n|n.set(0));
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();
        assert!(prepared.native.is_some(),"Linux fixture must actually use native capacity");
        swap_pages(&external);
        c.pragma_update(None,"query_only",false).unwrap();
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"native-case","source",&"a".repeat(64),NOW,None)?;Ok(())
        }).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"same-generation bound must reuse the original exact scan");
        assert_eq!(c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations WHERE case_id='native-case'",[],|r|r.get::<_,i64>(0)).unwrap(),NOW);
        assert!(bytes(&c).unwrap()<=HARD_BUDGET_BYTES);
        drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_commit_during_preflight_keeps_original_exact_baseline() {
        let(path,c,external)=wal_pair();let original=bytes(&c).unwrap();let writer=external.clone();
        R31_DURING_PREFLIGHT.with(|h|*h.borrow_mut()=Some(Box::new(move||swap_pages(&writer))));
        c.pragma_update(None,"query_only",true).unwrap();R19_EXACT_SCANS.with(|n|n.set(0));
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();
        assert_eq!(prepared.native.as_ref().expect("actual Linux native path").namespace_bytes,original,"the concurrent commit cannot replace the pinned exact baseline");
        c.pragma_update(None,"query_only",false).unwrap();
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"one pinned preparation scan");
        assert!(bytes(&c).unwrap()>original,"the competing commit must actually grow the context namespace");
        let observed_scans=R19_EXACT_SCANS.with(|n|n.get());
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"native-during-preflight","source",&"a".repeat(64),NOW,None)?;Ok(())
        }).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),observed_scans,"whole-WAL bound, never silently rescan into a newer baseline");
        assert_eq!(c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations WHERE case_id='native-during-preflight'",[],|r|r.get::<_,i64>(0)).unwrap(),NOW);
        assert!(bytes(&c).unwrap()<=HARD_BUDGET_BYTES);
        drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_generation_reset_defers_without_body_or_rescan() {
        let(path,c,external)=wal_pair();
        c.pragma_update(None,"query_only",true).unwrap();
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();
        assert!(prepared.native.is_some());
        external.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);INSERT INTO unrelated_swap VALUES(2,zeroblob(1))").unwrap();
        c.pragma_update(None,"query_only",false).unwrap();R19_EXACT_SCANS.with(|n|n.set(0));
        let entered=std::cell::Cell::new(false);
        let error=prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|_|{entered.set(true);Ok(())}).unwrap_err();
        assert_eq!(error.to_string(),"context_capacity_preflight_changed");assert!(!entered.get());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),0);assert!(c.is_autocommit());
        drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_warm_initialize_rebases_from_immutable_original() {
        let(path,c,external)=wal_pair();
        c.pragma_update(None,"query_only",true).unwrap();R19_EXACT_SCANS.with(|n|n.set(0));
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();
        assert!(prepared.native.is_some());swap_pages(&external);
        c.pragma_update(None,"query_only",false).unwrap();
        let prepared=prepared.initialize(Instant::now()+Duration::from_secs(5)).unwrap();
        assert!(prepared.native.is_some());
        external.execute("INSERT INTO unrelated_swap VALUES(2,zeroblob(1))",[]).unwrap();
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"native-warm","source",&"a".repeat(64),NOW,None)?;Ok(())
        }).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1);
        drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_near_limit_is_exact_and_hard_overrun_rolls_back() {
        let(path,c,external)=wal_pair();let original=bytes(&c).unwrap();
        c.pragma_update(None,"query_only",true).unwrap();
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();assert!(prepared.native.is_some());
        swap_pages(&external);c.pragma_update(None,"query_only",false).unwrap();R19_EXACT_SCANS.with(|n|n.set(0));
        let entered=std::cell::Cell::new(false);
        assert!(!prepared.write_bounded(Instant::now()+Duration::from_secs(5),original,HARD_BUDGET_BYTES,|_|Ok(()),|_|{entered.set(true);Ok(())}).unwrap());
        assert!(!entered.get());assert!(R19_EXACT_SCANS.with(|n|n.get())>=1,"near-limit upper must be checked exactly");
        let before=bytes(&c).unwrap();c.pragma_update(None,"query_only",true).unwrap();
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();assert!(prepared.native.is_some());
        c.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.write_bounded(Instant::now()+Duration::from_secs(5),HARD_BUDGET_BYTES,before+4096,|_|Ok(()),|tx|{
            tx.execute("INSERT INTO contract_trader_context_swap VALUES(99,zeroblob(65536))",[])?;Ok(())
        }).unwrap_err();
        assert_eq!(error.to_string(),"context_research_budget_exceeded");
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_swap WHERE id=99",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_failed_commit_does_not_record_first_observation() {
        let(path,c,external)=wal_pair();
        c.execute_batch("PRAGMA foreign_keys=ON;CREATE TABLE unrelated_parent(k INTEGER PRIMARY KEY);CREATE TABLE contract_trader_context_deferred(k INTEGER REFERENCES unrelated_parent(k) DEFERRABLE INITIALLY DEFERRED)").unwrap();
        c.pragma_update(None,"query_only",true).unwrap();
        let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();assert!(prepared.native.is_some());
        c.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"failed-commit","source",&"a".repeat(64),NOW,None)?;
            tx.execute("INSERT INTO contract_trader_context_deferred VALUES(77)",[])?;Ok(())
        }).unwrap_err();
        assert!(matches!(error.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(e,_)) if e.code==rusqlite::ErrorCode::ConstraintViolation));
        assert!(c.is_autocommit());
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE case_id='failed-commit'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(c);drop(external);std::fs::remove_file(path).unwrap();
    }
    #[test]
    #[cfg(target_os="linux")]
    fn r34_native_intake_attach_after_prepare_rejects_both_writers() {
        for initialize_first in [false,true] {
            let(path,c,external)=wal_pair();
            c.pragma_update(None,"query_only",true).unwrap();
            let prepared=IntakeCapacity::prepare(&c,Instant::now()+Duration::from_secs(5)).unwrap();assert!(prepared.native.is_some());
            let changes=c.total_changes();c.execute_batch("ATTACH ':memory:' AS other").unwrap();assert_eq!(c.total_changes(),changes);
            c.pragma_update(None,"query_only",false).unwrap();
            let entered=std::cell::Cell::new(false);
            let error=if initialize_first {prepared.initialize(Instant::now()+Duration::from_secs(5)).err().unwrap()}else{
                prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|_|{entered.set(true);Ok(())}).unwrap_err()
            };
            assert_eq!(error.to_string(),"context_capacity_preflight_changed");assert!(!entered.get());assert!(c.is_autocommit());
            drop(c);drop(external);std::fs::remove_file(path).unwrap();
        }
    }
    #[test]
    fn r31_stable_preflight_reuses_one_exact_scan_and_accounts_freelist_growth() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        c.execute_batch("CREATE TABLE contract_trader_context_cost(k TEXT PRIMARY KEY,p BLOB);CREATE INDEX capacity_cost_index ON contract_trader_context_cost(p);CREATE TABLE unrelated_space(p BLOB);INSERT INTO unrelated_space VALUES(zeroblob(1000000));DELETE FROM unrelated_space").unwrap();
        let pages=ArchiveBudgetProof::pragma(&c,"page_count").unwrap();
        R19_EXACT_SCANS.with(|n|n.set(0));let prepared=r31_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            tx.execute("INSERT INTO contract_trader_context_cost VALUES('x',zeroblob(50000))",[])?;Ok(())
        }).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"all stable checks retain the same exact preparation and bounded page-growth proof");
        assert_eq!(ArchiveBudgetProof::pragma(&c,"page_count").unwrap(),pages,"must exercise real freelist reuse with index/overflow pages");
        assert!(bytes(&c).unwrap()<=HARD_BUDGET_BYTES);
    }
    #[test]
    fn schema_upgrade_expired_deadline_uses_existing_deferred_budget_classification() {
        let c=Connection::open_in_memory().unwrap();let prepared=r31_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.initialize(Instant::now()-Duration::from_secs(1)).err().unwrap();
        assert_eq!(error.to_string(),"context_write_budget_exceeded");
        assert!(c.is_autocommit());
        assert_eq!(c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name='contract_trader_context_first_observations'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]
    fn schema_upgrade_over_hard_quota_rolls_back_all_ddl() {
        let c=Connection::open_in_memory().unwrap();
        c.pragma_update(None,"page_size",65536).unwrap();
        c.execute_batch("CREATE TABLE contract_trader_context_quota_fixture(payload BLOB)").unwrap();
        let payload=HARD_BUDGET_BYTES-4*65536;
        c.execute("INSERT INTO contract_trader_context_quota_fixture VALUES(zeroblob(?1))",[payload]).unwrap();
        let before=bytes(&c).unwrap();
        assert!(before<=HARD_BUDGET_BYTES && before>HARD_BUDGET_BYTES-8*65536);
        let prepared=r31_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.initialize(Instant::now()+Duration::from_secs(5)).err().expect("schema allocation must obey hard quota");
        assert_eq!(error.to_string(),"context_schema_budget_exceeded");
        assert!(c.is_autocommit());
        assert_eq!(bytes(&c).unwrap(),before);
        assert_eq!(c.query_row("SELECT length(payload) FROM contract_trader_context_quota_fixture",[],|r|r.get::<_,i64>(0)).unwrap(),payload);
        assert_eq!(c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name='contract_trader_context_first_observations'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]
    fn r31_fixed_cold_initializer_revokes_fast_proof_and_keeps_first_intake() {
        let c=Connection::open_in_memory().unwrap();let prepared=r31_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();let prepared=prepared.initialize(Instant::now()+Duration::from_secs(5)).unwrap();
        assert!(prepared.proof.token.is_none(),"new schema requires original exact checks, never a refreshed allowance");
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"cold-case","cold-source",&"a".repeat(64),NOW,None)?;Ok(())
        }).unwrap());
        assert_eq!(c.query_row("SELECT observed_at_ms FROM contract_trader_context_first_observations",[],|r|r.get::<_,i64>(0)).unwrap(),NOW);
    }
    #[test]
    fn r31_initializer_cannot_refresh_an_external_commit_into_its_own_epoch() {
        let path=std::env::temp_dir().join(format!("r31-bootstrap-{}.sqlite",uuid::Uuid::new_v4()));
        let a=Connection::open(&path).unwrap();a.execute_batch("PRAGMA journal_mode=WAL;CREATE TABLE unrelated(n INTEGER)").unwrap();
        let b=std::rc::Rc::new(Connection::open(&path).unwrap());let writer=b.clone();let prepared=r31_prepare(&a);
        R31_AFTER_INITIALIZE.with(|h|*h.borrow_mut()=Some(Box::new(move||{writer.execute("INSERT INTO unrelated VALUES(1)",[]).unwrap();})));
        a.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.initialize(Instant::now()+Duration::from_secs(5)).err().unwrap();assert_eq!(error.to_string(),"context_capacity_preflight_changed");
        assert_eq!(a.query_row("SELECT COUNT(*)FROM contract_trader_context_first_observations",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r31_external_growth_and_unrelated_shrink_reject_preflight_before_any_body() {
        let(path,a,b)=wal_pair();let pages=used(&a);let prepared=r31_prepare(&a);swap_pages(&b);
        assert_eq!(used(&a),pages,"exercise dangerous net-zero whole-DB growth");
        a.pragma_update(None,"query_only",false).unwrap();let entered=std::cell::Cell::new(false);
        let error=prepared.write(Instant::now()+Duration::from_secs(5),|_|{entered.set(true);Ok(())},|_|panic!("body must not run")).unwrap_err();
        assert_eq!(error.to_string(),"context_capacity_preflight_changed");assert!(!entered.get());assert!(a.is_autocommit());
        drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r31_external_commit_during_pinned_preflight_cannot_become_a_new_epoch() {
        let(path,a,b)=wal_pair();let writer=b.clone();
        R31_DURING_PREFLIGHT.with(|h|*h.borrow_mut()=Some(Box::new(move||swap_pages(&writer))));
        a.pragma_update(None,"query_only",true).unwrap();
        let result=IntakeCapacity::prepare_legacy(&a,Instant::now()+Duration::from_secs(5));
        assert_eq!(result.err().unwrap().to_string(),"context_capacity_preflight_changed");assert!(a.is_autocommit());
        drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r31_immediate_write_blocks_external_commit_during_verified_body() {
        let(path,a,b)=wal_pair();b.busy_timeout(Duration::ZERO).unwrap();let prepared=r31_prepare(&a);
        a.pragma_update(None,"query_only",false).unwrap();
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|{
            let error=b.execute("INSERT INTO unrelated_swap VALUES(2,zeroblob(100))",[]).unwrap_err();
            assert!(matches!(error,rusqlite::Error::SqliteFailure(e,_)if e.code==rusqlite::ErrorCode::DatabaseBusy));Ok(())
        },|tx|{tx.execute("INSERT INTO contract_trader_context_swap VALUES(2,zeroblob(100))",[])?;Ok(())}).unwrap());
        assert!(a.is_autocommit());drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r31_same_connection_mutation_or_schema_change_revokes_preparation() {
        for sql in ["INSERT INTO contract_trader_context_meta VALUES('own_change',1)","CREATE TABLE changed_schema(k INTEGER)","CREATE TEMP TABLE changed_temp_schema(k INTEGER)"] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let prepared=r31_prepare(&c);
            c.pragma_update(None,"query_only",false).unwrap();c.execute_batch(sql).unwrap();
            assert_eq!(prepared.write(Instant::now()+Duration::from_secs(5),|_|panic!("no cleanup"),|_|panic!("no body")).unwrap_err().to_string(),"context_capacity_preflight_changed");
            assert!(c.is_autocommit());
        }
    }
    #[test]
    fn r31_initializer_cannot_accept_prior_same_connection_mutations() {
        for sql in ["INSERT INTO contract_trader_context_meta VALUES('before_init',1)","CREATE TABLE prior_schema(k INTEGER)","CREATE TEMP TABLE prior_temp_schema(k INTEGER)","BEGIN"] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let prepared=r31_prepare(&c);
            c.pragma_update(None,"query_only",false).unwrap();c.execute_batch(sql).unwrap();
            let error=prepared.initialize(Instant::now()+Duration::from_secs(5)).err().expect("fixed initializer must reject an earlier same-connection mutation or transaction");
            assert_eq!(error.to_string(),"context_capacity_preflight_changed");
            if !c.is_autocommit(){c.execute_batch("ROLLBACK").unwrap();}
        }
    }
    #[test]
    fn r31_body_failure_rolls_back_new_first_observation() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let prepared=r31_prepare(&c);
        c.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|tx|{
            remember_source(tx,"new-case","new-source",&"a".repeat(64),NOW,None)?;
            anyhow::bail!("r31_body_failure")
        }).unwrap_err();
        assert_eq!(error.to_string(),"r31_body_failure");assert!(c.is_autocommit());
        assert_eq!(c.query_row("SELECT COUNT(*)FROM contract_trader_context_first_observations",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]
    fn r31_exact_check_boundaries_prune_recovery_and_hard_rollback_remain() {
        for offset in [0,1] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let exact=bytes(&c).unwrap();let prepared=r31_prepare(&c);
            c.pragma_update(None,"query_only",false).unwrap();let entered=std::cell::Cell::new(false);
            let admitted=prepared.write_bounded(Instant::now()+Duration::from_secs(5),exact+offset,HARD_BUDGET_BYTES,|_|Ok(()),|_|{entered.set(true);Ok(())}).unwrap();
            assert_eq!(admitted,offset==1);assert_eq!(entered.get(),admitted);
        }
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        c.execute_batch("CREATE TABLE contract_trader_context_cost(k INTEGER PRIMARY KEY,p BLOB);INSERT INTO contract_trader_context_cost VALUES(1,zeroblob(65536))").unwrap();
        let before=bytes(&c).unwrap();let prepared=r31_prepare(&c);c.pragma_update(None,"query_only",false).unwrap();
        assert!(prepared.write_bounded(Instant::now()+Duration::from_secs(5),before-1,HARD_BUDGET_BYTES,|tx|{tx.execute("DELETE FROM contract_trader_context_cost",[])?;Ok(())},|_|Ok(())).unwrap(),"cleanup can restore exact intake space");
        let exact=bytes(&c).unwrap();let prepared=r31_prepare(&c);c.pragma_update(None,"query_only",false).unwrap();
        let error=prepared.write_bounded(Instant::now()+Duration::from_secs(5),exact+1,exact+8192,|_|Ok(()),|tx|{tx.execute("INSERT INTO contract_trader_context_cost VALUES(2,zeroblob(65536))",[])?;Ok(())}).unwrap_err();
        assert_eq!(error.to_string(),"context_research_budget_exceeded");
        assert_eq!(c.query_row("SELECT COUNT(*)FROM contract_trader_context_cost",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]
    fn r31_unsupported_layout_keeps_exact_quota_checks() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        c.execute_batch("CREATE TRIGGER existing_trigger AFTER INSERT ON contract_trader_context_meta BEGIN SELECT 1;END").unwrap();
        R19_EXACT_SCANS.with(|n|n.set(0));let prepared=r31_prepare(&c);assert!(prepared.proof.token.is_none());
        c.pragma_update(None,"query_only",false).unwrap();
        assert!(prepared.write(Instant::now()+Duration::from_secs(5),|_|Ok(()),|_|Ok(())).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),3,"unsupported layout must not receive a cached allowance");
    }

    fn case(n: usize) -> TraderCaseContext {
        let unknown=Metric::unavailable("USD","storage_fixture");
        TraderCaseContext {
            behavior_explanation: None,
            case_id:format!("case:{n}"),source_event_id:format!("source:{n}"),grade_process_id:None,
            execution_process_id:format!("case:{n}"),canonical_grade:None,event_at_ms:NOW-2000,
            first_seen_at_ms:NOW-1000,first_seen_price:unknown.clone(),source_known_at_ms:NOW-1000,
            behavior_confirmed_at_ms:None,confirmation_price:unknown.clone(),delivery_ack_at_ms:None,
            delivery_reference_price:unknown,behavior:"persistent_buy_pressure".into(),behavior_stage:"waiting".into(),
            direction:Direction::Unknown,current_price_validation:"unknown".into(),expires_at_ms:NOW+15000,
            pressure:None,structure:None,opportunity:None,confluence:None,invalidation:None,timeline:vec![],
            evaluation_summary:None,receipt_outcomes:vec![],message_update:MessageUpdateView::default(),missing_reasons:vec![],
        }
    }

    fn source(id: &str) -> crate::contract_whale_monitor::types::ContractWhaleSignal {
        let mut v:serde_json::Value=serde_json::from_str(r#"{
            "id":"fixture","ts":1,"symbol":"BTC","windowSec":60,"signalType":"aggressive_buy",
            "direction":"buy","severity":"medium","score":50,"totalVolumeBtc":100.0,"netVolumeBtc":20.0,
            "totalNotionalUsd":10000.0,"dominance":0.2,"orderPriceUsd":100.0,"priceMovePct":0.15,
            "priceResponseType":"no_clear_response","flowDirection":"balanced",
            "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},"mainExchange":"binance",
            "activeContractSources":["binance"],"exchanges":[],"dataQuality":95,"discordEligible":false,
            "discordSent":false,"discordReason":"candidate","finalResult":"candidate",
            "readOnly":true,"analysisOnly":true,"executionEnabled":false,
            "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction","direction":"buy","score":80,"latestSignalAt":1}
        }"#).unwrap();
        v["id"]=id.into();v["ts"]=(NOW-1).into();
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn r19_archive_twenty_cases_uses_bounded_quota_scans() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        c.execute_batch("CREATE TABLE contract_trader_context_cost(k INTEGER PRIMARY KEY,p BLOB);INSERT INTO contract_trader_context_cost VALUES(1,zeroblob(1000000))").unwrap();
        let cases=(0..20).map(case).collect::<Vec<_>>();
        R19_EXACT_SCANS.with(|n|n.set(0));
        archive_context_observations(&c,&[],&cases,NOW,NOW,Instant::now()+Duration::from_secs(10)).unwrap();
        let count:i64=c.query_row("SELECT COUNT(*) FROM contract_trader_context_current",[],|r|r.get(0)).unwrap();
        assert_eq!(count,20,"exercise the full production archive entry");
        let scans=R19_EXACT_SCANS.with(|n|n.get());
        assert!(scans<=2,"same-connection guarded archive must avoid repeated full namespace scans; actual={scans}");
    }

    #[test]
    fn r19_repeated_capture_skips_already_frozen_payload_derivation() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        capture_research_sources(&c,&[],NOW-10000,Instant::now()+Duration::from_secs(5)).unwrap();
        let sources=vec![source("a"),source("b")];
        R19_CAPTURE_DERIVATIONS.with(|n|n.set(0));
        let tx=c.unchecked_transaction().unwrap();
        capture_research_sources(&tx,&sources,NOW,Instant::now()+Duration::from_secs(5)).unwrap();
        tx.commit().unwrap();
        let original=c.query_row("SELECT observed_at_ms,payload_json FROM contract_trader_context_research_sources WHERE source_event_id='a'",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).unwrap();
        let tx=c.unchecked_transaction().unwrap();
        capture_research_sources(&tx,&sources,NOW+15000,Instant::now()+Duration::from_secs(5)).unwrap();
        tx.commit().unwrap();
        let repeated=c.query_row("SELECT observed_at_ms,payload_json FROM contract_trader_context_research_sources WHERE source_event_id='a'",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).unwrap();
        assert_eq!(original,repeated,"first observation and compact evidence remain immutable");
        let capture=c.query_row("SELECT last_ms,gaps FROM contract_trader_context_research_capture WHERE id=1",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).unwrap();
        assert_eq!(capture,(NOW+15000,1),"even deduplicated scans keep real gap tracking");
        assert_eq!(R19_CAPTURE_DERIVATIONS.with(|n|n.get()),2,"existing immutable PK rows must not rerun admission/public text/serialization");
    }

    struct Traced<B> {inner:B,points:Vec<(i64,bool,bool,i64)>}
    impl<B:ArchiveBudget> ArchiveBudget for Traced<B> {
        fn allows(&mut self,c:&Connection,limit:i64,inclusive:bool)->rusqlite::Result<bool> {
            let result=self.inner.allows(c,limit,inclusive)?;
            self.points.push((limit,inclusive,result,bytes(c)?));Ok(result)
        }
        fn before_transaction(&mut self,c:&Connection)->rusqlite::Result<()> {self.inner.before_transaction(c)}
        fn after_transaction(&mut self,c:&Connection)->rusqlite::Result<bool> {self.inner.after_transaction(c)}
        fn invalidate(&mut self) {self.inner.invalidate();}
    }
    fn baseline()->PressureBaseline {
        let price=|at|ClockedPrice{source:"monitor_btc_composite_mid".into(),source_at_ms:at,received_at_ms:at,price:100.0};
        PressureBaseline{flow:WindowFlow{source:"binance_perp_execution".into(),venue:"binance".into(),market:"perp".into(),start_ms:NOW-65000,end_ms:NOW-5000,known_at_ms:NOW,buy_btc:2.0,sell_btc:1.0,buy_usd:200.0,sell_usd:100.0,coverage:1.0},start:price(NOW-65000),end:price(NOW-5000)}
    }
    fn current_rows(c:&Connection)->Vec<(String,i64,i64,String,String)> {
        c.prepare("SELECT case_id,observed_at_ms,evidence_cutoff_ms,transition_key,payload_json FROM contract_trader_context_current ORDER BY case_id").unwrap()
            .query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
    fn history_rows(c:&Connection)->Vec<(String,String,i64,String,String)> {
        c.prepare("SELECT case_id,source_event_id,observed_at_ms,transition_key,payload_json FROM contract_trader_context_snapshots ORDER BY case_id,observed_at_ms").unwrap()
            .query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
    }
    #[test]
    fn r19_archive_matches_exact_check_positions_payloads_and_transitions() {
        let a=Connection::open_in_memory().unwrap();let b=Connection::open_in_memory().unwrap();
        initialize(&a).unwrap();initialize(&b).unwrap();
        let mut exact=Traced{inner:ExactArchiveBudget,points:vec![]};
        let mut proof=Traced{inner:ArchiveBudgetProof::default(),points:vec![]};
        let mut cases=(0..20).map(case).collect::<Vec<_>>();
        for step in 0..3 {
            if step==2 {cases[0].behavior_stage="confirmed".into();}
            let at=NOW+step*1000;
            archive_context_observations_with_budget(&a,&[baseline()],&cases,at,at,Instant::now()+Duration::from_secs(10),&mut exact).unwrap();
            archive_context_observations_with_budget(&b,&[baseline()],&cases,at,at,Instant::now()+Duration::from_secs(10),&mut proof).unwrap();
            assert_eq!(exact.points,proof.points,"all original < / <= checks in original order");
            assert_eq!(current_rows(&a),current_rows(&b));assert_eq!(history_rows(&a),history_rows(&b));
        }
        assert_eq!(exact.points.len(),126);assert_eq!(history_rows(&a).len(),21);
    }

    fn wal_pair()->(std::path::PathBuf,Connection,std::rc::Rc<Connection>) {
        let path=std::env::temp_dir().join(format!("r19-budget-{}.sqlite",uuid::Uuid::new_v4()));
        let a=Connection::open(&path).unwrap();a.execute_batch("PRAGMA journal_mode=WAL").unwrap();initialize(&a).unwrap();
        a.execute_batch("CREATE TABLE contract_trader_context_swap(id INTEGER PRIMARY KEY,p BLOB);CREATE TABLE unrelated_swap(id INTEGER PRIMARY KEY,p BLOB);INSERT INTO unrelated_swap VALUES(1,zeroblob(65536))").unwrap();
        let b=std::rc::Rc::new(Connection::open(&path).unwrap());(path,a,b)
    }
    fn swap_pages(c:&Connection) {
        c.execute_batch("BEGIN;DELETE FROM unrelated_swap;INSERT INTO contract_trader_context_swap VALUES(1,zeroblob(65536));COMMIT").unwrap();
    }
    fn used(c:&Connection)->i64 {ArchiveBudgetProof::pragma(c,"page_count").unwrap()-ArchiveBudgetProof::pragma(c,"freelist_count").unwrap()}
    #[test]
    fn r19_external_namespace_growth_with_net_zero_used_pages_invalidates_proof() {
        let (path,a,b)=wal_pair();let before=bytes(&a).unwrap();let pages=used(&a);let limit=before+32768;
        let mut proof=ArchiveBudgetProof::default();assert!(proof.allows(&a,limit,false).unwrap());
        let old_epoch=proof.token.as_ref().unwrap().epoch;swap_pages(&b);
        assert_eq!(used(&a),pages,"the dangerous cancellation must actually occur");
        assert!(bytes(&a).unwrap()>limit);assert!(!proof.allows(&a,limit,false).unwrap());
        assert_ne!(proof.token.as_ref().unwrap().epoch,old_epoch);
        drop(proof);drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r19_external_commit_between_entry_epoch_and_begin_cannot_allow_old_bound() {
        let (path,a,b)=wal_pair();let limit=bytes(&a).unwrap()+32768;
        let mut proof=ArchiveBudgetProof::default();assert!(proof.allows(&a,limit,false).unwrap());
        let writer=b.clone();proof.before_read_snapshot=Some(Box::new(move||swap_pages(&writer)));
        assert!(!proof.allows(&a,limit,false).unwrap(),"discard this attempt, not only its future token");
        assert!(proof.token.is_none());
        drop(proof);drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r19_external_commit_during_read_proof_requires_fresh_exact_answer() {
        let (path,a,b)=wal_pair();let limit=bytes(&a).unwrap()+32768;
        let mut proof=ArchiveBudgetProof::default();assert!(proof.allows(&a,limit,false).unwrap());
        let writer=b.clone();proof.after_read_snapshot=Some(Box::new(move||swap_pages(&writer)));
        assert!(!proof.allows(&a,limit,false).unwrap(),"the old WAL view must not be returned as the new epoch");
        assert!(proof.token.is_none());
        drop(proof);drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r19_old_wal_snapshot_is_not_carried_past_its_transaction() {
        let (path,a,b)=wal_pair();let limit=bytes(&a).unwrap()+32768;
        let mut proof=ArchiveBudgetProof::default();assert!(proof.allows(&a,limit,false).unwrap());
        proof.before_transaction(&a).unwrap();a.execute_batch("BEGIN").unwrap();
        let frozen=bytes(&a).unwrap();swap_pages(&b);assert_eq!(bytes(&a).unwrap(),frozen);
        assert!(proof.allows(&a,limit,false).unwrap(),"within this actual old read view only");
        a.execute_batch("COMMIT").unwrap();assert!(!proof.after_transaction(&a).unwrap());
        assert!(proof.token.is_none());assert!(!proof.allows(&a,limit,false).unwrap());
        drop(proof);drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r19_busy_snapshot_rolls_back_baseline_and_discards_token() {
        let (path,a,b)=wal_pair();let mut proof=ArchiveBudgetProof::default();
        let writer=b.clone();proof.after_read_snapshot=Some(Box::new(move||swap_pages(&writer)));
        let error=archive_context_observations_with_budget(&a,&[baseline()],&[case(0)],NOW,NOW,Instant::now()+Duration::from_secs(5),&mut proof).unwrap_err();
        assert!(matches!(error.downcast_ref::<rusqlite::Error>(),Some(rusqlite::Error::SqliteFailure(e,_)) if e.code==rusqlite::ErrorCode::DatabaseBusy));
        assert!(proof.token.is_none());assert!(a.is_autocommit());assert!(current_rows(&a).is_empty());
        assert_eq!(a.query_row("SELECT COUNT(*) FROM contract_trader_context_pressure_windows",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        drop(proof);drop(a);drop(b);std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn r19_case_failure_preserves_only_previously_committed_prefix() {
        for optimized in [false,true] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
            c.execute_batch("CREATE TRIGGER fail_second BEFORE INSERT ON contract_trader_context_current WHEN NEW.case_id='case:1' BEGIN SELECT RAISE(ABORT,'case_fixture');END").unwrap();
            let cases=(0..3).map(case).collect::<Vec<_>>();
            if optimized {
                let mut proof=ArchiveBudgetProof::default();
                assert!(archive_context_observations_with_budget(&c,&[],&cases,NOW,NOW,Instant::now()+Duration::from_secs(5),&mut proof).is_err());
                assert!(proof.token.is_none());
            } else {
                assert!(archive_context_observations_with_budget(&c,&[],&cases,NOW,NOW,Instant::now()+Duration::from_secs(5),&mut ExactArchiveBudget).is_err());
            }
            assert_eq!(current_rows(&c).iter().map(|x|x.0.as_str()).collect::<Vec<_>>(),vec!["case:0"]);
            assert_eq!(history_rows(&c).iter().map(|x|x.0.as_str()).collect::<Vec<_>>(),vec!["case:0"]);
            assert!(c.is_autocommit());
        }
    }
    #[test]
    fn r19_freelist_reuse_indexes_overflow_and_limits_match_exact() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        c.execute_batch("CREATE TABLE unrelated_space(p BLOB);INSERT INTO unrelated_space VALUES(zeroblob(1000000));DELETE FROM unrelated_space;CREATE TABLE contract_trader_context_cost(k TEXT PRIMARY KEY,p BLOB);CREATE INDEX unrelated_index_name ON contract_trader_context_cost(p)").unwrap();
        let pages=ArchiveBudgetProof::pragma(&c,"page_count").unwrap();let mut proof=ArchiveBudgetProof::default();
        assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());
        proof.before_transaction(&c).unwrap();let tx=c.unchecked_transaction().unwrap();
        tx.execute("INSERT INTO contract_trader_context_cost VALUES('x',zeroblob(200000))",[]).unwrap();
        assert_eq!(ArchiveBudgetProof::pragma(&tx,"page_count").unwrap(),pages,"actual freelist reuse");
        let exact=bytes(&tx).unwrap();
        for limit in [exact-1,exact,exact+1] {for inclusive in [false,true] {
            assert_eq!(proof.allows(&tx,limit,inclusive).unwrap(),within(bytes(&tx).unwrap(),limit,inclusive));
        }}
        tx.commit().unwrap();proof.after_transaction(&c).unwrap();
        proof.before_transaction(&c).unwrap();let tx=c.unchecked_transaction().unwrap();tx.execute("DELETE FROM contract_trader_context_cost",[]).unwrap();
        let exact=bytes(&tx).unwrap();assert!(proof.allows(&tx,exact+1,false).unwrap(),"conservative old bound must fall back after shrink");
        tx.commit().unwrap();proof.after_transaction(&c).unwrap();
    }
    #[test]
    fn r19_unknown_layouts_retain_exact_accounting() {
        for setup in [
            "CREATE TRIGGER unrelated_trigger AFTER INSERT ON contract_trader_context_meta BEGIN SELECT 1;END",
            "CREATE TEMP TRIGGER temporary_trigger AFTER INSERT ON main.contract_trader_context_meta BEGIN SELECT 1;END",
            "CREATE TABLE external_child(k TEXT REFERENCES contract_trader_context_current(case_id) ON DELETE CASCADE)",
            "CREATE TABLE contract_trader_context_increment(id INTEGER PRIMARY KEY AUTOINCREMENT)",
            "CREATE VIRTUAL TABLE contract_trader_context_virtual USING dbstat(main)",
            "ATTACH ':memory:' AS other",
            "CREATE TEMP TABLE contract_trader_context_current(k TEXT)",
        ] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();c.execute_batch(setup).unwrap();
            let mut proof=ArchiveBudgetProof::default();R19_EXACT_SCANS.with(|n|n.set(0));
            assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());
            assert!(proof.token.is_none(),"unsupported layout must not get a token: {setup}");
            assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),2);
        }
        let c=Connection::open_in_memory().unwrap();c.execute_batch("PRAGMA auto_vacuum=FULL").unwrap();initialize(&c).unwrap();
        let mut proof=ArchiveBudgetProof::default();assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());assert!(proof.token.is_none());
    }
    #[test]
    fn r19_temp_schema_change_revokes_existing_token() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let mut proof=ArchiveBudgetProof::default();
        assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());assert!(proof.token.is_some());
        c.execute_batch("CREATE TEMP TRIGGER temporary_trigger AFTER INSERT ON main.contract_trader_context_meta BEGIN SELECT 1;END").unwrap();
        assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());assert!(proof.token.is_none());
    }
    #[test]
    fn r19_pending_byte_overestimate_falls_back_and_arithmetic_is_checked() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let mut proof=ArchiveBudgetProof::default();
        assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());let mut token=proof.token.clone().unwrap();
        let upper=ArchiveBudgetProof::upper_bound(&token,token.page_size,token.page_count+2,token.used_pages+2).unwrap();
        assert_eq!(upper,token.namespace_bytes+2*token.page_size,"a skipped lock page overestimates, never underestimates");
        let exact=bytes(&c).unwrap();token.used_pages-=1;proof.token=Some(token.clone());
        R19_EXACT_SCANS.with(|n|n.set(0));assert!(proof.allows(&c,exact+1,false).unwrap());
        assert_eq!(R19_EXACT_SCANS.with(|n|n.get()),1,"an upper bound outside the limit must use exact, not deny");
        token.namespace_bytes=i64::MAX;
        assert!(ArchiveBudgetProof::upper_bound(&token,token.page_size,token.page_count+2,token.used_pages+2).is_none());
        assert!(ArchiveBudgetProof::upper_bound(&token,token.page_size,token.page_count-1,token.used_pages).is_none());
    }
    #[test]
    fn r19_sql_interrupt_clears_proof_and_preserves_other_connection() {
        unsafe extern "C" fn interrupt(_: *mut std::ffi::c_void)->std::ffi::c_int {1}
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let mut proof=ArchiveBudgetProof::default();
        assert!(proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap());
        unsafe {rusqlite::ffi::sqlite3_progress_handler(c.handle(),1,Some(interrupt),std::ptr::null_mut())};
        let error=proof.allows(&c,HARD_BUDGET_BYTES,true).unwrap_err();
        unsafe {rusqlite::ffi::sqlite3_progress_handler(c.handle(),0,None,std::ptr::null_mut())};
        assert!(matches!(error,rusqlite::Error::SqliteFailure(e,_) if e.code==rusqlite::ErrorCode::OperationInterrupted));
        assert!(proof.token.is_none());
        assert_eq!(Connection::open_in_memory().unwrap().query_row("SELECT 1",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
    #[test]
    fn r19_capture_prepared_keys_keep_order_new_versions_and_deadlines() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();capture_research_sources(&c,&[],NOW-10000,Instant::now()+Duration::from_secs(5)).unwrap();
        let sources=vec![source("z"),source("a"),source("z")];R19_KEY_DERIVATIONS.with(|n|n.set(0));
        let prepared=sources.iter().map(PreparedResearchSource::new).collect::<Vec<_>>();
        let tx=c.unchecked_transaction().unwrap();capture_prepared_research_sources(&tx,&prepared,NOW,Instant::now()+Duration::from_secs(5)).unwrap();tx.commit().unwrap();
        let tx=c.unchecked_transaction().unwrap();capture_prepared_research_sources(&tx,&prepared,NOW+1000,Instant::now()+Duration::from_secs(5)).unwrap();tx.commit().unwrap();
        assert_eq!(R19_KEY_DERIVATIONS.with(|n|n.get()),3,"no second cohort hashing inside the write transaction");
        let ids=c.prepare("SELECT source_event_id FROM contract_trader_context_research_sources ORDER BY rowid").unwrap().query_map([],|r|r.get::<_,String>(0)).unwrap().collect::<rusqlite::Result<Vec<_>>>().unwrap();
        assert_eq!(ids,vec!["z","a"],"do not iterate a sorted key map");
        let tx=c.unchecked_transaction().unwrap();assert!(capture_prepared_research_sources(&tx,&prepared,NOW+2000,Instant::now()-Duration::from_millis(1)).is_err());tx.rollback().unwrap();
        let mut changed=source("z");changed.net_volume_btc=40.0;
        let prepared=vec![PreparedResearchSource::new(&changed)];let tx=c.unchecked_transaction().unwrap();capture_prepared_research_sources(&tx,&prepared,NOW+3000,Instant::now()+Duration::from_secs(5)).unwrap();tx.commit().unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_research_sources WHERE source_event_id='z'",[],|r|r.get::<_,i64>(0)).unwrap(),2);
    }
    #[test]
    fn r19_capture_autocommit_and_trigger_paths_keep_original_attempts() {
        for explicit in [false,true] {
            let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();capture_research_sources(&c,&[],NOW-10000,Instant::now()+Duration::from_secs(5)).unwrap();
            c.execute_batch("CREATE TABLE insert_attempts(n INTEGER);INSERT INTO insert_attempts VALUES(0);CREATE TRIGGER count_attempts BEFORE INSERT ON contract_trader_context_research_sources BEGIN UPDATE insert_attempts SET n=n+1;END").unwrap();
            let sources=vec![source("a")];
            for at in [NOW,NOW+1000] {if explicit {
                let tx=c.unchecked_transaction().unwrap();capture_research_sources(&tx,&sources,at,Instant::now()+Duration::from_secs(5)).unwrap();tx.commit().unwrap();
            } else {capture_research_sources(&c,&sources,at,Instant::now()+Duration::from_secs(5)).unwrap();}}
            assert_eq!(c.query_row("SELECT n FROM insert_attempts",[],|r|r.get::<_,i64>(0)).unwrap(),2,"BEFORE INSERT still runs even for ignored PK");
        }
    }
}

#[cfg(test)]
mod r18_accounting_tests {
    use super::*;
    const LEGACY: &str = "SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')";
    const AGGREGATE_ORACLE: &str = "SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE aggregate=TRUE AND name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')";
    fn measured(c: &Connection, sql: &str) -> (i64, i32) {
        let mut st=c.prepare(sql).unwrap();
        let value=st.query_row([],|r|r.get(0)).unwrap();
        (value,st.get_status(rusqlite::StatementStatus::VmStep))
    }
    fn populate(c: &Connection) {
        initialize(c).unwrap();
        c.execute_batch("CREATE TABLE contract_trader_context_cost(id INTEGER PRIMARY KEY,v TEXT UNIQUE,payload BLOB);CREATE INDEX unrelated_index_name ON contract_trader_context_cost(payload);CREATE TABLE contract_trader_context_no_rowid(k TEXT PRIMARY KEY,p BLOB) WITHOUT ROWID;CREATE TABLE unrelated_large(p BLOB);").unwrap();
        let tx=c.unchecked_transaction().unwrap();
        for n in 0..256 {
            tx.execute("INSERT INTO contract_trader_context_cost VALUES(?1,?2,zeroblob(12000))",params![n,format!("key:{n}")]).unwrap();
            tx.execute("INSERT INTO contract_trader_context_no_rowid VALUES(?1,zeroblob(8000))",[format!("row:{n}")]).unwrap();
        }
        tx.execute("INSERT INTO unrelated_large VALUES(zeroblob(1000000))",[]).unwrap();
        tx.commit().unwrap();
    }
    #[cfg(all(target_os="linux",target_arch="x86_64"))]
    #[test]
    fn r60_exact_namespace_scan_checks_cancellation_between_bounded_page_work() {
        use std::sync::{Arc,atomic::{AtomicI32,Ordering}};
        fn misses(handle:usize)->i32 {
            let(mut current,mut high)=(0,0);
            // Test-only observation: the live connection owns this handle;
            // sqlite3_db_status performs no SQL or page reads in this callback.
            let rc=unsafe{rusqlite::ffi::sqlite3_db_status(handle as *mut _,rusqlite::ffi::SQLITE_DBSTATUS_CACHE_MISS,&mut current,&mut high,0)};
            if rc==rusqlite::ffi::SQLITE_OK{current}else{-1}
        }
        let path=std::env::temp_dir().join(format!("r60-accounting-{}.sqlite",uuid::Uuid::new_v4()));
        let c=Connection::open(&path).unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL;PRAGMA cache_size=-32;PRAGMA mmap_size=0").unwrap();
        populate(&c);
        c.execute_batch("CREATE TABLE contract_trader_context_cancel(k INTEGER PRIMARY KEY,p BLOB);BEGIN").unwrap();
        for k in 0..2048 {c.execute("INSERT INTO contract_trader_context_cancel VALUES(?1,zeroblob(3000))",[k]).unwrap();}
        c.execute_batch("COMMIT;PRAGMA wal_checkpoint(TRUNCATE);PRAGMA shrink_memory").unwrap();
        let raw=unsafe{c.handle()}as usize;
        let previous=Arc::new(AtomicI32::new(misses(raw)));let gap=Arc::new(AtomicI32::new(0));
        let(p,g)=(previous.clone(),gap.clone());
        c.progress_handler(1,Some(move||{let n=misses(raw);let old=p.swap(n,Ordering::Relaxed);g.fetch_max(n-old,Ordering::Relaxed);n<0}));
        let actual=bytes(&c).unwrap();c.progress_handler(0,None::<fn()->bool>);
        let tail=misses(raw)-previous.load(Ordering::Relaxed);
        let max_gap=gap.load(Ordering::Relaxed).max(tail);assert!(misses(raw)>=0);
        let oracle=measured(&c,AGGREGATE_ORACLE).0;assert_eq!(actual,oracle);
        c.execute_batch("PRAGMA shrink_memory").unwrap();let start=misses(raw);
        let calls=Arc::new(AtomicI32::new(0));let observed=calls.clone();
        c.progress_handler(1000,Some(move||{observed.fetch_add(1,Ordering::Relaxed);misses(raw)-start>=64}));
        let cancelled=bytes(&c);c.progress_handler(0,None::<fn()->bool>);
        let read_pages=misses(raw)-start;let interrupted=matches!(cancelled,Err(rusqlite::Error::SqliteFailure(ref e,_))if e.code==rusqlite::ErrorCode::OperationInterrupted);
        println!("R60_ACCOUNTING {}",serde_json::json!({"bytes":actual,"oracleBytes":oracle,"maxMissesBetweenProgress":max_gap,"cancelMisses":read_pages,"cancelCallbacks":calls.load(Ordering::Relaxed),"interrupted":interrupted,"productionProgressInterval":1000}));
        drop(c);std::fs::remove_file(path).unwrap();
        // A decoded page can also follow its cells' overflow chains. The
        // cancellation-work regression budget therefore covers that work,
        // rather than assuming one cache miss for every dbstat output row.
        assert!(max_gap<=512,"checks must not hide a whole fixture B-tree traversal: {max_gap}");
        assert!(interrupted,"the existing progress interval must be able to cancel an exact scan");
        assert!(read_pages<=512,"cancellation must not traverse the remaining B-tree: {read_pages}");
    }
    #[test]
    fn r60_accounting_preserves_both_exact_physical_namespace_oracles() {
        let c=Connection::open_in_memory().unwrap();populate(&c);
        let page=measured(&c,LEGACY);let aggregate=measured(&c,AGGREGATE_ORACLE);let current=measured(&c,NAMESPACE_BYTES_SQL);
        assert_eq!(bytes(&c).unwrap(),page.0);assert_eq!(current.0,page.0);assert_eq!(current.0,aggregate.0);
        assert!(current.0>5_000_000,"exercise index and overflow pages");
        // Fewer VM steps hid the aggregate traversal's cancellation gap.
        // Physical bytes and the R60 cancellation regression are the contract.
        println!("R60_EXACT_ORACLES {}",serde_json::json!({"bytes":current.0,"perPageVmSteps":page.1,"aggregateVmSteps":aggregate.1,"currentVmSteps":current.1}));
    }
    #[test]
    fn r18_accounting_preserves_empty_uncommitted_deleted_and_rollback_bytes() {
        let c=Connection::open_in_memory().unwrap();
        assert_eq!(bytes(&c).unwrap(),0);
        populate(&c);let before=bytes(&c).unwrap();
        assert_eq!(before,measured(&c,AGGREGATE_ORACLE).0);
        let tx=c.unchecked_transaction().unwrap();
        tx.execute("INSERT INTO contract_trader_context_cost VALUES(9999,'new',zeroblob(200000))",[]).unwrap();
        assert!(bytes(&tx).unwrap()>before);assert_eq!(bytes(&tx).unwrap(),measured(&tx,AGGREGATE_ORACLE).0);
        tx.execute("DELETE FROM contract_trader_context_cost WHERE id<100",[]).unwrap();
        assert_eq!(bytes(&tx).unwrap(),measured(&tx,AGGREGATE_ORACLE).0);
        tx.rollback().unwrap();assert_eq!(bytes(&c).unwrap(),before);
        assert_eq!(INTAKE_BUDGET_BYTES,242*1024*1024);assert_eq!(HARD_BUDGET_BYTES,250*1024*1024);
    }
    #[test]
    fn r18_accounting_retains_read_only_transaction_snapshot() {
        let path=std::env::temp_dir().join(format!("context-accounting-{}.sqlite",uuid::Uuid::new_v4()));
        let writer=Connection::open(&path).unwrap();writer.execute_batch("PRAGMA journal_mode=WAL").unwrap();populate(&writer);
        let reader=Connection::open_with_flags(&path,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        reader.execute_batch("BEGIN").unwrap();let before=bytes(&reader).unwrap();
        writer.execute("INSERT INTO contract_trader_context_cost VALUES(9999,'new',zeroblob(200000))",[]).unwrap();
        assert_eq!(bytes(&reader).unwrap(),before);assert_eq!(bytes(&reader).unwrap(),measured(&reader,AGGREGATE_ORACLE).0);
        reader.execute_batch("ROLLBACK").unwrap();assert!(bytes(&reader).unwrap()>before);
        assert_eq!(bytes(&reader).unwrap(),measured(&reader,AGGREGATE_ORACLE).0);
        drop(reader);drop(writer);std::fs::remove_file(path).unwrap();
    }
}

#[cfg(test)]
mod r22_member_observation_tests {
    use super::*;
    use std::time::{Duration,Instant};
    fn key(c: char)->String {std::iter::repeat(c).take(64).collect()}
    #[test]
    fn r22_all_exact_members_require_known_time_and_preserve_original_reference() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();
        let a=key('a');let b=key('b');let changed=key('c');
        let reference=ClockedPrice{source:"monitor_btc_composite_mid".into(),source_at_ms:95,received_at_ms:95,price:100.0};
        remember_source(&c,"case","b",&b,100,Some(&reference)).unwrap();
        let original=first_observation(&c,"case","b",&b,300).unwrap();
        remember_source(&c,"case","a",&a,200,None).unwrap();
        let total=c.total_changes();let end=Instant::now()+Duration::from_secs(1);
        assert_eq!(cohort_known_at(&c,"case",&[("a",&a),("b",&b)],200,end).unwrap(),Some(200));
        assert_eq!(cohort_known_at(&c,"case",&[("b",&b),("a",&a)],200,end).unwrap(),Some(200));
        for members in [vec![("a",a.as_str()),("b",b.as_str())],vec![("missing",a.as_str())],vec![("a",changed.as_str())],vec![("a",a.as_str()),("a",a.as_str())],vec![]] {
            let cutoff=if members.len()==2&&members[0].0=="a"&&members[1].0=="b"{199}else{300};
            assert_eq!(cohort_known_at(&c,"case",&members,cutoff,end).unwrap(),None);
        }
        assert_eq!(serde_json::to_value(first_observation(&c,"case","b",&b,300).unwrap()).unwrap(),serde_json::to_value(original).unwrap());
        assert_eq!(c.total_changes(),total,"checking a cohort must never write observations");
    }
    #[test]
    fn r22_member_intake_failure_rolls_back_the_whole_case_and_never_backdates() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let a=key('a');let b=key('b');
        remember_source(&c,"existing","b",&b,100,None).unwrap();
        c.execute_batch("CREATE TRIGGER r22_member_abort BEFORE INSERT ON contract_trader_context_first_observations WHEN NEW.source_event_id='a' BEGIN SELECT RAISE(ABORT,'r22_member_abort'); END").unwrap();
        {
            let tx=c.unchecked_transaction().unwrap();
            remember_source(&tx,"new-case","b",&b,200,None).unwrap();
            assert!(remember_source(&tx,"new-case","a",&a,200,None).is_err());
            // Drop exactly as the real intake transaction does on error.
        }
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_first_observations WHERE case_id='new-case'",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        let end=Instant::now()+Duration::from_secs(1);
        assert_eq!(cohort_known_at(&c,"existing",&[("b",&b)],300,end).unwrap(),Some(100));
        c.execute_batch("DROP TRIGGER r22_member_abort").unwrap();
        remember_source(&c,"new-case","a",&a,300,None).unwrap();
        remember_source(&c,"new-case","a",&a,200,None).unwrap();
        assert_eq!(cohort_known_at(&c,"new-case",&[("a",&a)],299,end).unwrap(),None);
        assert_eq!(cohort_known_at(&c,"new-case",&[("a",&a)],300,end).unwrap(),Some(300));
    }
    #[test]
    fn r22_member_lookup_has_explicit_size_and_elapsed_budget_bounds() {
        let c=Connection::open_in_memory().unwrap();initialize(&c).unwrap();let k=key('a');
        let ids=(0..2248).map(|n|format!("member-{n}")).collect::<Vec<_>>();
        let tx=c.unchecked_transaction().unwrap();
        for id in &ids {remember_source(&tx,"bounded",id,&k,100,None).unwrap();}
        tx.commit().unwrap();
        let mut members=ids.iter().map(|id|(id.as_str(),k.as_str())).collect::<Vec<_>>();
        assert_eq!(cohort_known_at(&c,"bounded",&members,100,Instant::now()+Duration::from_secs(1)).unwrap(),Some(100));
        let expired=cohort_known_at(&c,"bounded",&members,100,Instant::now()-Duration::from_millis(1)).unwrap_err();
        assert_eq!(expired.to_string(),"context_input_budget_exceeded");
        members.push(("excess",&k));
        assert_eq!(cohort_known_at(&c,"bounded",&members,100,Instant::now()+Duration::from_secs(1)).unwrap_err().to_string(),"context_input_cohort_overflow");
    }
}

#[cfg(test)]
mod venue_price_schema_tests {
    #[test]
    fn real_initialization_owns_immutable_batch_identity_and_confirmation_tables(){
        let c=rusqlite::Connection::open_in_memory().unwrap();super::initialize(&c).unwrap();
        for suffix in ["batches","identities","confirmations"] {
            let count=c.query_row(&format!("SELECT COUNT(*) FROM contract_trader_context_venue_price_{suffix}"),[],|r|r.get::<_,i64>(0));
            assert_eq!(count.unwrap(),0);
        }
    }
}
