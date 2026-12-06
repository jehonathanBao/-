//! Immutable venue-price batches. Only called inside the existing bounded intake transaction.
use crate::contract_whale_monitor::trader_context::venue_prices::{SampleBatch,PersistenceWork};
use rusqlite::{Connection,params,OptionalExtension};
use std::time::Instant;
const SCHEMA:&str=r#"
CREATE TABLE IF NOT EXISTS contract_trader_context_venue_price_gap_cursor(id INTEGER PRIMARY KEY CHECK(id=1),at_ms INTEGER NOT NULL,run_id TEXT NOT NULL,sequence TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS contract_trader_context_venue_price_gaps(run_id TEXT NOT NULL,sequence TEXT NOT NULL,first_observed_ms INTEGER NOT NULL,last_observed_ms INTEGER NOT NULL,epoch TEXT NOT NULL,reason TEXT NOT NULL,event_count TEXT NOT NULL,PRIMARY KEY(run_id,sequence));
CREATE INDEX IF NOT EXISTS idx_trader_context_venue_price_gaps_run ON contract_trader_context_venue_price_gaps(run_id,last_observed_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_venue_price_gaps_age ON contract_trader_context_venue_price_gaps(last_observed_ms,run_id,sequence);
CREATE TABLE IF NOT EXISTS contract_trader_context_venue_price_retention_cursor(id INTEGER PRIMARY KEY CHECK(id=1),at_ms INTEGER NOT NULL,run_id TEXT NOT NULL,batch_id TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS contract_trader_context_venue_price_batches(run_id TEXT NOT NULL,batch_id TEXT NOT NULL,min_native_ms INTEGER NOT NULL,max_native_ms INTEGER NOT NULL,max_observed_ms INTEGER NOT NULL,payload_json TEXT NOT NULL,sha256 TEXT NOT NULL,PRIMARY KEY(run_id,batch_id));
CREATE INDEX IF NOT EXISTS idx_trader_context_venue_price_native_end ON contract_trader_context_venue_price_batches(run_id,max_native_ms,min_native_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_venue_price_window ON contract_trader_context_venue_price_batches(run_id,min_native_ms,max_native_ms);
CREATE INDEX IF NOT EXISTS idx_trader_context_venue_price_prune_order ON contract_trader_context_venue_price_batches(max_observed_ms,run_id,batch_id);
CREATE TABLE IF NOT EXISTS contract_trader_context_venue_price_identities(run_id TEXT NOT NULL,epoch TEXT NOT NULL,trade_id TEXT NOT NULL,batch_id TEXT NOT NULL,PRIMARY KEY(run_id,epoch,trade_id),FOREIGN KEY(run_id,batch_id) REFERENCES contract_trader_context_venue_price_batches(run_id,batch_id) ON DELETE CASCADE);
CREATE INDEX IF NOT EXISTS idx_trader_context_venue_price_identity_batch ON contract_trader_context_venue_price_identities(run_id,batch_id);
CREATE TABLE IF NOT EXISTS contract_trader_context_venue_price_confirmations(run_id TEXT NOT NULL,batch_id TEXT NOT NULL,sample_commit_witness_at_ms INTEGER NOT NULL,PRIMARY KEY(run_id,batch_id),FOREIGN KEY(run_id,batch_id) REFERENCES contract_trader_context_venue_price_batches(run_id,batch_id) ON DELETE CASCADE);
"#;
pub(crate) fn initialize(c:&Connection)->rusqlite::Result<()> {c.execute_batch(SCHEMA)}
fn checked_batch(batch:&SampleBatch,run:&str,at:i64)->anyhow::Result<(String,String,i64,i64,i64)> {
    checked_rows(batch.rows(),batch.id(),run,at)
}
fn checked_rows(rows:&[crate::contract_whale_monitor::trader_context::venue_prices::TradePriceObservation],batch_id:&str,run:&str,at:i64)->anyhow::Result<(String,String,i64,i64,i64)> {
    use sha2::{Digest,Sha256};
    anyhow::ensure!(!rows.is_empty()&&rows.len()<=64,"context_venue_price_batch_bound");
    let prefix=format!("{run}:");
    let suffix=batch_id.strip_prefix(&prefix).ok_or_else(||anyhow::anyhow!("context_venue_price_identity"))?;
    anyhow::ensure!(suffix.parse::<u64>().is_ok_and(|n|n>0&&n.to_string()==suffix),"context_venue_price_identity");
    let mut identities=std::collections::HashSet::new();
    for row in rows {
        let id=row.trade_id.parse::<u64>().ok().filter(|id|*id>0);
        anyhow::ensure!(row.run_id==run&&row.epoch>0&&row.provider_symbol=="BTCUSDT"
            &&0<row.transaction_at_ms&&0<row.event_at_ms
            &&row.transaction_at_ms<=row.received_at_ms&&row.event_at_ms<=row.received_at_ms
            &&row.received_at_ms-row.transaction_at_ms<=5000&&row.received_at_ms-row.event_at_ms<=5000
            &&row.received_at_ms<=row.observed_at_ms&&row.observed_at_ms<=at
            &&row.observed_at_ms-row.received_at_ms<=5000
            &&row.price.is_finite()&&row.price>0.0&&row.trade_id.len()<=20&&id.is_some()
            &&identities.insert((row.epoch,id.unwrap())),"context_venue_price_observation_invalid");
    }
    let payload=serde_json::to_string(&rows)?;
    anyhow::ensure!(payload.len()<=65536,"context_venue_price_payload_bound");
    let digest=format!("{:x}",Sha256::digest(payload.as_bytes()));
    Ok((payload,digest,rows.iter().map(|r|r.transaction_at_ms).min().unwrap(),
        rows.iter().map(|r|r.transaction_at_ms).max().unwrap(),rows.iter().map(|r|r.observed_at_ms).max().unwrap()))
}
fn check(end:Instant)->anyhow::Result<()> {anyhow::ensure!(Instant::now()<end,"context_write_budget_exceeded");Ok(())}
fn existing(c:&Connection,batch:&SampleBatch,run:&str,at:i64)->anyhow::Result<bool> {
    let expected=checked_batch(batch,run,at)?;
    let old=c.query_row("SELECT payload_json,sha256,min_native_ms,max_native_ms,max_observed_ms FROM contract_trader_context_venue_price_batches WHERE run_id=?1 AND batch_id=?2",params![run,batch.id()],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?))).optional()?;
    let Some(old)=old else{return Ok(false)};
    anyhow::ensure!(old==expected,"context_venue_price_batch_conflict");
    let count:i64=c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_identities WHERE run_id=?1 AND batch_id=?2",params![run,batch.id()],|r|r.get(0))?;
    anyhow::ensure!(count==batch.rows().len() as i64,"context_venue_price_identity_conflict");
    for row in batch.rows() {
        let owner=c.query_row("SELECT batch_id FROM contract_trader_context_venue_price_identities WHERE run_id=?1 AND epoch=?2 AND trade_id=?3",params![run,row.epoch.to_string(),row.trade_id.parse::<u64>()?.to_string()],|r|r.get::<_,String>(0)).optional()?;
        anyhow::ensure!(owner.as_deref()==Some(batch.id()),"context_venue_price_identity_conflict");
    }
    Ok(true)
}
/// Savepoint protects the caller's other intake rows on ordinary SQL failures.
/// Caller still owns commit, quota checks and the post-commit witness callback.
pub(crate) fn write_work(c:&Connection,work:&PersistenceWork,staged_at:i64,end:Instant)->anyhow::Result<()> {
    check(end)?;
    anyhow::ensure!(!c.is_autocommit()&&c.pragma_query_value(None,"foreign_keys",|r|r.get::<_,i64>(0))?==1,"context_venue_price_transaction_required");
    anyhow::ensure!(staged_at>0&&uuid::Uuid::parse_str(&work.run_id()).is_ok_and(|id|id.to_string()==work.run_id())
        &&work.confirmations().len()<=64,"context_venue_price_work_invalid");
    anyhow::ensure!(work.gaps().len()<=64,"context_venue_price_gap_bound");
    let mut previous=0;
    for gap in work.gaps() {
        anyhow::ensure!(gap.sequence>previous && gap.count>0 && gap.first_observed_ms>0
            &&gap.first_observed_ms<=gap.last_observed_ms&&gap.last_observed_ms<=staged_at
            &&matches!(gap.reason.as_str(),"stream_reset_or_lag"|"epoch_changed"|"identity_conflict"|"unverified_identity_or_capacity"|"identity_capacity"|"gap_queue_overflow"),"context_venue_price_gap_invalid");
        previous=gap.sequence;
    }
    let mut ids=std::collections::HashSet::new();let mut confirmed_rows=0;
    for w in work.confirmations() {
        let (_,_,_,_,observed)=checked_batch(w.batch(),&work.run_id(),staged_at)?;
        confirmed_rows+=w.batch().rows().len();
        anyhow::ensure!(confirmed_rows<=64&&observed<=w.witnessed_at_ms()&&w.witnessed_at_ms()<=staged_at
            &&ids.insert(w.batch().id()),"context_venue_price_witness_invalid");
    }
    if let Some(batch)=&work.samples() {
        checked_batch(batch,&work.run_id(),staged_at)?;
        anyhow::ensure!(!ids.contains(batch.id()),"context_venue_price_same_transaction_witness");
    }
    c.execute_batch("SAVEPOINT trader_context_venue_price_write")?;
    let result=(||->anyhow::Result<()> {
        for gap in work.gaps() {
            check(end)?;
            let expected=(gap.first_observed_ms,gap.last_observed_ms,gap.epoch.to_string(),gap.reason.clone(),gap.count.to_string());
            c.execute("INSERT OR IGNORE INTO contract_trader_context_venue_price_gaps VALUES(?1,?2,?3,?4,?5,?6,?7)",params![work.run_id(),gap.sequence.to_string(),expected.0,expected.1,expected.2,expected.3,expected.4])?;
            let stored=c.query_row("SELECT first_observed_ms,last_observed_ms,epoch,reason,event_count FROM contract_trader_context_venue_price_gaps WHERE run_id=?1 AND sequence=?2",params![work.run_id(),gap.sequence.to_string()],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)))?;
            anyhow::ensure!(stored==expected,"context_venue_price_gap_conflict");
        }
        for w in work.confirmations() {
            check(end)?;
            anyhow::ensure!(existing(c,w.batch(),&work.run_id(),staged_at)?,"context_venue_price_uncommitted_batch");
            c.execute("INSERT OR IGNORE INTO contract_trader_context_venue_price_confirmations VALUES(?1,?2,?3)",params![work.run_id(),w.batch().id(),w.witnessed_at_ms()])?;
            let old:i64=c.query_row("SELECT sample_commit_witness_at_ms FROM contract_trader_context_venue_price_confirmations WHERE run_id=?1 AND batch_id=?2",params![work.run_id(),w.batch().id()],|r|r.get(0))?;
            anyhow::ensure!(old==w.witnessed_at_ms(),"context_venue_price_witness_conflict");
        }
        if let Some(batch)=&work.samples() {
            check(end)?;
            if !existing(c,batch,&work.run_id(),staged_at)? {
                let (payload,digest,min,max,observed)=checked_batch(batch,&work.run_id(),staged_at)?;
                c.execute("INSERT INTO contract_trader_context_venue_price_batches VALUES(?1,?2,?3,?4,?5,?6,?7)",params![work.run_id(),batch.id(),min,max,observed,payload,digest])?;
                for row in batch.rows() {
                    check(end)?;
                    c.execute("INSERT INTO contract_trader_context_venue_price_identities VALUES(?1,?2,?3,?4)",params![work.run_id(),row.epoch.to_string(),row.trade_id.parse::<u64>()?.to_string(),batch.id()])?;
                }
            }
        }
        check(end)?;c.execute_batch("RELEASE trader_context_venue_price_write")?;Ok(())
    })();
    if result.is_err()&&!c.is_autocommit(){let _=c.execute_batch("ROLLBACK TO trader_context_venue_price_write; RELEASE trader_context_venue_price_write");}
    result
}
/// Read-only: authority comes only from this live observer's successful commit
/// callbacks. SQL visibility alone cannot grant sample activation.
pub(crate) fn read_response(c:&Connection,authority:&crate::contract_whale_monitor::trader_context::venue_prices::PriceReadAuthority,start:i64,end:i64,deadline:Instant)->anyhow::Result<crate::contract_whale_monitor::trader_context::price_path::VenuePriceResponse> {
    use crate::contract_whale_monitor::trader_context::{price_path::{build_response,ConfirmedPricePoint,VenuePriceResponse},venue_prices::{PriceGap,TradePriceObservation}};
    check(deadline)?;
    anyhow::ensure!(start>0&&start<end&&end<=authority.cutoff()&&end-start<=3600000,"context_venue_price_window_invalid");
    let mut points=Vec::new();let mut count=0;
    {
        let mut st=c.prepare("SELECT b.batch_id,CASE WHEN length(b.payload_json)<=65536 THEN b.payload_json ELSE NULL END,b.sha256,b.min_native_ms,b.max_native_ms,b.max_observed_ms,c.sample_commit_witness_at_ms FROM contract_trader_context_venue_price_batches b INDEXED BY idx_trader_context_venue_price_native_end LEFT JOIN contract_trader_context_venue_price_confirmations c ON c.run_id=b.run_id AND c.batch_id=b.batch_id WHERE b.run_id=?1 AND b.max_native_ms>=?2 AND b.min_native_ms<=?3 ORDER BY b.max_native_ms,b.min_native_ms LIMIT 2049")?;
        let mut rows=st.query(params![authority.run_id(),start.saturating_sub(5000),end.saturating_add(5000)])?;
        while let Some(row)=rows.next()? {
            check(deadline)?;count+=1;
            if count>2048 {return Ok(VenuePriceResponse::unavailable(start,end,"venue_price_batch_read_bound"))}
            let id:String=row.get(0)?;
            let Some(fence)=authority.fence(&id)else{continue};
            let Some(witness)=row.get::<_,Option<i64>>(6)?else{continue};
            let payload=row.get::<_,Option<String>>(1)?.ok_or_else(||anyhow::anyhow!("context_venue_price_payload_bound"))?;
            let observations:Vec<TradePriceObservation>=serde_json::from_str(&payload)?;
            let actual=checked_rows(&observations,&id,authority.run_id(),authority.cutoff())?;
            let stored=(payload,row.get::<_,String>(2)?,row.get::<_,i64>(3)?,row.get::<_,i64>(4)?,row.get::<_,i64>(5)?);
            anyhow::ensure!(actual==stored,"context_venue_price_batch_conflict");
            for observation in observations {
                if observation.transaction_at_ms>=start.saturating_sub(5000)&&observation.transaction_at_ms<=end.saturating_add(5000) {
                    if points.len()>=2000 {return Ok(VenuePriceResponse::unavailable(start,end,"venue_price_point_read_bound"))}
                    points.push(ConfirmedPricePoint{observation,sample_commit_witness_at_ms:witness,activation_fence_ms:fence});
                }
            }
        }
    }
    let mut gaps=authority.pending_gaps().to_vec();
    {
        let mut st=c.prepare("SELECT sequence,first_observed_ms,last_observed_ms,epoch,reason,event_count FROM contract_trader_context_venue_price_gaps INDEXED BY idx_trader_context_venue_price_gaps_run WHERE run_id=?1 AND last_observed_ms>=?2 AND first_observed_ms<=?3 ORDER BY last_observed_ms LIMIT 8193")?;
        let mut rows=st.query(params![authority.run_id(),start.saturating_sub(5000),end.saturating_add(15000).min(authority.cutoff())])?;
        while let Some(row)=rows.next()? {
            check(deadline)?;
            if gaps.len()>=8192 {return Ok(VenuePriceResponse::unavailable(start,end,"venue_price_gap_read_bound"))}
            let gap=PriceGap{sequence:row.get::<_,String>(0)?.parse()?,first_observed_ms:row.get(1)?,last_observed_ms:row.get(2)?,epoch:row.get::<_,String>(3)?.parse()?,reason:row.get(4)?,count:row.get::<_,String>(5)?.parse()?};
            anyhow::ensure!(gap.sequence>0&&gap.count>0&&gap.first_observed_ms>0&&gap.first_observed_ms<=gap.last_observed_ms,"context_venue_price_gap_invalid");
            gaps.push(gap);
        }
    }
    check(deadline)?;
    let response=build_response(start,end,authority.cutoff(),&points,&gaps);
    check(deadline)?;
    Ok(response)
}
/// At most 64 parent batches, up to 4096 identity children and 64 confirmations.
/// Protect the active observer's outstanding lower bound, including SQL-confirmed
/// batches whose post-commit callback has not yet been consumed.
pub(crate) fn prune(c:&Connection,now:i64,protected:Option<(&str,i64)>,end:Instant)->anyhow::Result<usize> {
    check(end)?;
    anyhow::ensure!(now>0&&!c.is_autocommit()
        &&c.pragma_query_value(None,"foreign_keys",|r|r.get::<_,i64>(0))?==1,"context_venue_price_transaction_required");
    if let Some((run,floor))=protected {
        anyhow::ensure!(floor>0&&uuid::Uuid::parse_str(run).is_ok_and(|id|id.to_string()==run),"context_venue_price_retention_guard_invalid");
    }
    let cursor=c.query_row("SELECT at_ms,run_id,batch_id FROM contract_trader_context_venue_price_retention_cursor WHERE id=1",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?.unwrap_or((i64::MIN,String::new(),String::new()));
    // Select at most 64 parents before applying protection. The persisted keyset
    // advances over protected rows too, so an old protected prefix cannot starve
    // eligible rows behind it. All cursor changes share the caller's transaction.
    let candidates={
        let mut st=c.prepare("SELECT rowid,max_observed_ms,run_id,batch_id FROM contract_trader_context_venue_price_batches INDEXED BY idx_trader_context_venue_price_prune_order WHERE max_observed_ms<?1 AND (max_observed_ms,run_id,batch_id)>(?2,?3,?4) ORDER BY max_observed_ms,run_id,batch_id LIMIT 64")?;
        let rows=st.query_map(params![now.saturating_sub(2*86400000),cursor.0,cursor.1,cursor.2],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    check(end)?;let mut count=0;
    for (rowid,at,run,_) in &candidates {
        check(end)?;
        if protected.is_none_or(|(owner,floor)|run!=owner||*at<floor) {
            count+=c.execute("DELETE FROM contract_trader_context_venue_price_batches WHERE rowid=?1",[rowid])?;
        }
    }
    check(end)?;
    if let Some((_,at,run,batch))=candidates.last() {
        c.execute("INSERT INTO contract_trader_context_venue_price_retention_cursor VALUES(1,?1,?2,?3) ON CONFLICT(id) DO UPDATE SET at_ms=excluded.at_ms,run_id=excluded.run_id,batch_id=excluded.batch_id",params![at,run,batch])?;
    }else{
        // One bounded empty pass resets the cursor; next pass wraps to the start.
        c.execute("DELETE FROM contract_trader_context_venue_price_retention_cursor WHERE id=1",[])?;
    }
    check(end)?;
    let gap_cursor=c.query_row("SELECT at_ms,run_id,sequence FROM contract_trader_context_venue_price_gap_cursor WHERE id=1",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).optional()?.unwrap_or((i64::MIN,String::new(),String::new()));
    let expired={
        let mut st=c.prepare("SELECT rowid,run_id,last_observed_ms,sequence FROM contract_trader_context_venue_price_gaps INDEXED BY idx_trader_context_venue_price_gaps_age WHERE last_observed_ms<?1 AND (last_observed_ms,run_id,sequence)>(?2,?3,?4) ORDER BY last_observed_ms,run_id,sequence LIMIT 64")?;
        let rows=st.query_map(params![now.saturating_sub(2*86400000),gap_cursor.0,gap_cursor.1,gap_cursor.2],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?)))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    for (id,run,at,_) in &expired {
        check(end)?;
        if protected.is_none_or(|(owner,floor)|run!=owner||*at<floor) {
            c.execute("DELETE FROM contract_trader_context_venue_price_gaps WHERE rowid=?1",[id])?;
        }
    }
    check(end)?;
    if let Some((_,run,at,sequence))=expired.last() {
        c.execute("INSERT INTO contract_trader_context_venue_price_gap_cursor VALUES(1,?1,?2,?3) ON CONFLICT(id) DO UPDATE SET at_ms=excluded.at_ms,run_id=excluded.run_id,sequence=excluded.sequence",params![at,run,sequence])?;
    }else{
        c.execute("DELETE FROM contract_trader_context_venue_price_gap_cursor WHERE id=1",[])?;
    }
    check(end)?;Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract_whale_monitor::trader_context::venue_prices::TradePriceObservation;
    fn work()->PersistenceWork {
        let run="11111111-1111-4111-8111-111111111111".to_string();
        PersistenceWork::test_sample(run.clone(),vec![TradePriceObservation{run_id:run,segment:0,epoch:1,trade_id:"100".into(),provider_symbol:"BTCUSDT".into(),transaction_at_ms:100000,event_at_ms:100000,received_at_ms:100000,observed_at_ms:100000,price:100000.0}])
    }

    fn database()->Connection {let c=Connection::open_in_memory().unwrap();c.execute_batch("PRAGMA foreign_keys=ON").unwrap();crate::storage::trader_context_repo::initialize(&c).unwrap();c}
    fn deadline()->Instant {Instant::now()+std::time::Duration::from_secs(2)}
    #[test]
    fn gap_retention_cursor_bounds_protected_prefix_and_rolls_back_progress() {
        let mut c=database();let run="11111111-1111-4111-8111-111111111111";
        for seq in 1..=128 {
            c.execute("INSERT INTO contract_trader_context_venue_price_gaps VALUES(?1,?2,100000,100000,'1','stream_reset_or_lag','1')",params![run,seq.to_string()]).unwrap();
        }
        c.execute("INSERT INTO contract_trader_context_venue_price_gaps VALUES('22222222-2222-4222-8222-222222222222','1',100001,100001,'1','stream_reset_or_lag','1')",[]).unwrap();
        let now=100100+2*86400000;
        {let tx=c.transaction().unwrap();prune(&tx,now,Some((run,100000)),deadline()).unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_gap_cursor",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        for _ in 0..2 {
            let tx=c.transaction().unwrap();prune(&tx,now,Some((run,100000)),deadline()).unwrap();tx.commit().unwrap();
            assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_gaps",[],|r|r.get::<_,i64>(0)).unwrap(),129);
        }
        {let tx=c.transaction().unwrap();prune(&tx,now,Some((run,100000)),deadline()).unwrap();tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_gaps",[],|r|r.get::<_,i64>(0)).unwrap(),128);
    }
    #[test]
    fn real_commit_retry_and_confirmation_preserve_immutable_first_batch(){
        let mut c=database();let work=work();
        {let tx=c.transaction().unwrap();write_work(&tx,&work,100000,deadline()).unwrap();tx.commit().unwrap();}
        {let tx=c.transaction().unwrap();write_work(&tx,&work,100001,deadline()).unwrap();tx.commit().unwrap();}
        let confirm=work.test_confirmation(100001);
        {let tx=c.transaction().unwrap();write_work(&tx,&confirm,100002,deadline()).unwrap();tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert_eq!(c.query_row("SELECT sample_commit_witness_at_ms FROM contract_trader_context_venue_price_confirmations",[],|r|r.get::<_,i64>(0)).unwrap(),100001);
        let changed=work.test_changed_price(1.0);
        let tx=c.transaction().unwrap();assert!(write_work(&tx,&changed,100003,deadline()).is_err());
        assert_eq!(tx.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),1);
    }
    #[test]
    fn identity_failure_rolls_back_new_batch_but_preserves_outer_caller_rows(){
        let mut c=database();let work=work();
        {let tx=c.transaction().unwrap();write_work(&tx,&work,100000,deadline()).unwrap();tx.commit().unwrap();}
        c.execute_batch("CREATE TABLE caller(v INTEGER)").unwrap();let tx=c.transaction().unwrap();tx.execute("INSERT INTO caller VALUES(1)",[]).unwrap();
        let duplicate=work.test_duplicate_batch();
        assert!(write_work(&tx,&duplicate,100001,deadline()).is_err());
        assert_eq!(tx.query_row("SELECT COUNT(*) FROM caller",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        assert_eq!(tx.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),1);
        tx.commit().unwrap();
    }
    #[test]
    fn rollback_leaves_no_rows_and_confirmation_cannot_create_missing_sample(){
        let mut c=database();let work=work();
        {let tx=c.transaction().unwrap();write_work(&tx,&work,100000,deadline()).unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        let confirm=work.test_confirmation(100001);
        let tx=c.transaction().unwrap();assert!(write_work(&tx,&confirm,100002,deadline()).is_err());
        assert_eq!(tx.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_confirmations",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }
    #[test]
    fn actual_sql_commit_then_core_callback_then_next_transaction_controls_activation(){
        use crate::{contract_whale_monitor::trader_context::venue_prices::PriceObserver,
            market_data::execution_stream::{VisibleExecutionTrade,ExecutionProvenance,ExecutionMarket},
            types::market::{NormalizedTrade,Venue,AggressorSide}};
        let mut observer=PriceObserver::default();
        let trade=VisibleExecutionTrade{trade:NormalizedTrade{venue:Venue::Binance,symbol:"BTC-PERP".into(),ts:100000,
            price:100000.0,size_btc:1.0,size_usd:100000.0,aggressor_side:AggressorSide::Buy,trade_id:Some("100".into())},
            provenance:ExecutionProvenance{market:ExecutionMarket::BinanceUsdsPerpetual,provider_symbol:"BTCUSDT".into(),
                epoch:1,received_at_ms:100000,event_time_ms:100000,transaction_time_ms:100000},total_quantity:1.0,normal_quantity:1.0};
        assert!(observer.observe(&trade,100000));let samples=observer.work_if_active().unwrap();let mut c=database();
        // Real rollback: no success callback, so the exact frozen prefix survives.
        {let tx=c.transaction().unwrap();write_work(&tx,&samples,100000,deadline()).unwrap();}
        assert_eq!(observer.work_if_active().unwrap(),samples);assert!(observer.activated_batches(200000).is_empty());
        {let tx=c.transaction().unwrap();write_work(&tx,&samples,100000,deadline()).unwrap();tx.commit().unwrap();}
        assert!(observer.committed(&samples,100001));let confirm=observer.work_if_active().unwrap();
        assert!(observer.activated_batches(200000).is_empty());
        {let tx=c.transaction().unwrap();write_work(&tx,&confirm,100002,deadline()).unwrap();}
        assert_eq!(observer.work_if_active().unwrap(),confirm);assert!(observer.activated_batches(200000).is_empty());
        {let tx=c.transaction().unwrap();write_work(&tx,&confirm,100003,deadline()).unwrap();tx.commit().unwrap();}
        assert!(observer.committed(&confirm,105000));
        assert!(observer.activated_batches(109999).is_empty());assert_eq!(observer.activated_batches(110000).len(),1);
        assert_eq!(c.query_row("SELECT sample_commit_witness_at_ms FROM contract_trader_context_venue_price_confirmations",[],|r|r.get::<_,i64>(0)).unwrap(),100001);
    }

    #[test]
    fn retention_is_two_days_bounded_and_protects_active_unconfirmed_batches(){
        let mut c=database();let run="11111111-1111-4111-8111-111111111111";
        let now=100001+2*86400000;let cutoff=now-2*86400000;
        for n in 0..85 {
            let owner=if n==82 {"22222222-2222-4222-8222-222222222222"}else{run};
            let at=if n==83{cutoff}else if n==84{now}else if n<80||n==82{90000}else{100000};
            let id=format!("{owner}:{}",n+1);
            c.execute("INSERT INTO contract_trader_context_venue_price_batches VALUES(?1,?2,1,1,?3,'[]','fixture')",params![owner,id,at]).unwrap();
            c.execute("INSERT INTO contract_trader_context_venue_price_identities VALUES(?1,'1',?2,?3)",params![owner,(n+1).to_string(),id]).unwrap();
            if n<80 {c.execute("INSERT INTO contract_trader_context_venue_price_confirmations VALUES(?1,?2,100001)",params![owner,id]).unwrap();}
        }
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,Some((run,100000)),deadline()).unwrap(),64);}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),85);
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_retention_cursor",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,Some((run,100000)),deadline()).unwrap(),64);tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_identities",[],|r|r.get::<_,i64>(0)).unwrap(),21);
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,Some((run,100000)),deadline()).unwrap(),17);tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),4);
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,None,deadline()).unwrap(),0);tx.commit().unwrap();}
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,None,deadline()).unwrap(),2);tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_identities",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_confirmations",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    }

    #[test]
    fn protected_prefix_has_bounded_candidates_and_cursor_reaches_deletable_tail(){
        let mut c=database();let run="11111111-1111-4111-8111-111111111111";let now=100001+2*86400000;
        for n in 0..129 {
            let owner=if n==128{"22222222-2222-4222-8222-222222222222"}else{run};
            c.execute("INSERT INTO contract_trader_context_venue_price_batches VALUES(?1,?2,1,1,?3,'[]','fixture')",params![owner,format!("{owner}:{}",n+1),if n==128{90001}else{90000}]).unwrap();
        }
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,Some((run,90000)),deadline()).unwrap(),0);}
        for _ in 0..2 {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,Some((run,90000)),deadline()).unwrap(),0);tx.commit().unwrap();}
        {let tx=c.transaction().unwrap();assert_eq!(prune(&tx,now,Some((run,90000)),deadline()).unwrap(),1);tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_batches",[],|r|r.get::<_,i64>(0)).unwrap(),128);
    }

}
