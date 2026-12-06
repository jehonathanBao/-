//! Bounded observations of the existing public execution stream. No network I/O.
use crate::market_data::execution_stream::VisibleExecutionTrade;
use std::collections::{HashMap,VecDeque};
const MAX_SEEN:usize=8192;
const SLOT_MS:i64=2500;
const MAX_PENDING:usize=4096;
#[derive(Clone,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub(crate) struct TradePriceObservation {
    pub run_id:String,
    pub segment:u64,
    pub epoch:u64,
    pub trade_id:String,
    pub provider_symbol:String,
    pub transaction_at_ms:i64,
    pub event_at_ms:i64,
    pub received_at_ms:i64,
    pub observed_at_ms:i64,
    #[serde(deserialize_with="deserialize_observed_price")]
    pub price:f64,
}
// Preserve only this stored price's original f64 bits. The ordinary JSON f64
// decoder may move a decimal by one ULP and invalidate an immutable batch hash.
// RawValue changes no other JSON number parsing; canonical payload/SHA and all
// existing clock, identity and source checks remain mandatory in storage.
fn deserialize_observed_price<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<f64,D::Error> {
    let raw=<Box<serde_json::value::RawValue> as serde::Deserialize>::deserialize(deserializer)?;
    let price=raw.get().parse::<f64>().map_err(serde::de::Error::custom)?;
    if !price.is_finite()||price<=0.0 {return Err(serde::de::Error::custom("invalid_observed_price"))}
    Ok(price)
}
#[derive(Clone,Debug,PartialEq,serde::Serialize,serde::Deserialize)]
pub(crate) struct PriceGap {
    pub sequence:u64,
    pub first_observed_ms:i64,
    pub last_observed_ms:i64,
    pub epoch:u64,
    pub reason:String,
    pub count:u64,
}
pub(crate) struct PriceObserver {
    run_id:String,
    active:bool,
    receive_floor:i64,
    pending:VecDeque<TradePriceObservation>,
    last_slot:Option<i64>,
    epoch:Option<u64>,
    highest_id:Option<u64>,
    seen:HashMap<u64,(i64,i64,u64)>,
    seen_order:VecDeque<(i64,u64)>,
    pub breaks:u64,
    inflight:Option<SampleBatch>,
    awaiting:VecDeque<CommitWitness>,
    activated:std::collections::BTreeMap<String,i64>,
    next_batch:u64,
    gaps:VecDeque<PriceGap>,
    awaiting_rows:usize,
}
impl Default for PriceObserver {
    fn default()->Self {Self{run_id:uuid::Uuid::new_v4().to_string(),active:true,receive_floor:0,
        pending:Default::default(),last_slot:None,epoch:None,highest_id:None,
        seen:Default::default(),seen_order:Default::default(),breaks:0,
        inflight:None,awaiting:Default::default(),activated:Default::default(),next_batch:1,gaps:Default::default(),awaiting_rows:0}}
}
impl PriceObserver {
    fn record_gap(&mut self,epoch:u64,now:i64,reason:&str) {
        self.breaks=self.breaks.saturating_add(1);
        if self.gaps.len()>=MAX_PENDING {
            // Only the tail beyond the frozen 64-entry write prefix is merged.
            // The entire merged interval remains unusable for price evidence.
            let tail=self.gaps.back_mut().unwrap();
            tail.first_observed_ms=tail.first_observed_ms.min(now);
            tail.last_observed_ms=tail.last_observed_ms.max(now);
            tail.count=tail.count.saturating_add(1);tail.reason="gap_queue_overflow".into();
        }else{
            self.gaps.push_back(PriceGap{sequence:self.breaks,first_observed_ms:now,last_observed_ms:now,
                epoch,reason:reason.into(),count:1});
        }
    }
    fn stream_break(&mut self,epoch:u64,now:i64) {
        self.record_gap(epoch,now,"stream_reset_or_lag");
        self.receive_floor=self.receive_floor.max(now);
        if self.epoch.is_none_or(|old|epoch>old) {
            self.epoch=Some(epoch);self.highest_id=None;self.seen.clear();self.seen_order.clear();
        }
    }
    pub fn observe(&mut self,trade:&VisibleExecutionTrade,now:i64)->bool {
        if !self.active || trade.provenance.received_at_ms<self.receive_floor || trade.trade.symbol!="BTC-PERP" || !trade.valid(now) {return false}
        let p=&trade.provenance;
        // Feed tolerance is not evidence that a future native event was known.
        if p.transaction_time_ms>p.received_at_ms || p.event_time_ms>p.received_at_ms {return false}
        if self.epoch.is_some_and(|e|p.epoch<e) {return false}
        if self.epoch!=Some(p.epoch) {
            if self.epoch.is_some(){self.record_gap(p.epoch,now,"epoch_changed");}
            self.epoch=Some(p.epoch);self.last_slot=None;self.seen.clear();self.seen_order.clear();self.highest_id=None;
        }
        // The feed only accepts native ages up to five seconds. Keep a bounded
        // identity witness beyond that range; never let RX retransmission add slots.
        while self.seen_order.front().is_some_and(|(at,_)|now.saturating_sub(*at)>10000) {
            let (_,id)=self.seen_order.pop_front().unwrap();self.seen.remove(&id);
        }
        let id=trade.trade.trade_id.as_ref().unwrap().parse::<u64>().unwrap();
        let fingerprint=(p.transaction_time_ms,p.event_time_ms,trade.trade.price.to_bits());
        if let Some(old)=self.seen.get(&id) {
            if *old!=fingerprint {self.record_gap(p.epoch,now,"identity_conflict");}
            return false
        }
        // Once a witness expires, an old identity cannot establish a new fact.
        // This intentionally rejects unknown out-of-order IDs too; a break is
        // conservative missing evidence, not proof of provider manipulation.
        if self.highest_id.is_some_and(|highest|id<=highest) {
            self.record_gap(p.epoch,now,"unverified_identity_or_capacity");return false
        }
        self.highest_id=Some(id);
        let slot=p.received_at_ms/SLOT_MS;
        if self.seen.len()==MAX_SEEN {
            self.record_gap(p.epoch,now,"identity_capacity");
            self.last_slot=Some(self.last_slot.map_or(slot,|old|old.max(slot)));
            return false
        }
        self.seen.insert(id,fingerprint);self.seen_order.push_back((now,id));
        if self.last_slot.is_some_and(|old|slot<=old){return false}
        self.last_slot=Some(slot);
        if self.pending.len()+self.awaiting_rows>=MAX_PENDING {
            self.record_gap(p.epoch,now,"unverified_identity_or_capacity");return false
        }
        self.pending.push_back(TradePriceObservation{run_id:self.run_id.clone(),segment:self.breaks,epoch:p.epoch,
            trade_id:trade.trade.trade_id.clone().unwrap(),provider_symbol:p.provider_symbol.clone(),
            transaction_at_ms:p.transaction_time_ms,event_at_ms:p.event_time_ms,
            received_at_ms:p.received_at_ms,observed_at_ms:now,price:trade.trade.price});
        true
    }
    pub fn batch(&self)->Vec<TradePriceObservation>{self.pending.iter().take(64).cloned().collect()}
}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct SampleBatch {id:String,rows:Vec<TradePriceObservation>}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct CommitWitness {batch:SampleBatch,witnessed_at_ms:i64}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct PersistenceWork {run_id:String,samples:Option<SampleBatch>,confirmations:Vec<CommitWitness>,gaps:Vec<PriceGap>}
impl SampleBatch {pub(crate) fn id(&self)->&str{&self.id} pub(crate) fn rows(&self)->&[TradePriceObservation]{&self.rows}}
impl CommitWitness {pub(crate) fn batch(&self)->&SampleBatch{&self.batch} pub(crate) fn witnessed_at_ms(&self)->i64{self.witnessed_at_ms}}
impl PersistenceWork {
    pub(crate) fn gaps(&self)->&[PriceGap]{&self.gaps}
    pub(crate) fn run_id(&self)->&str{&self.run_id}
    pub(crate) fn samples(&self)->Option<&SampleBatch>{self.samples.as_ref()}
    pub(crate) fn confirmations(&self)->&[CommitWitness]{&self.confirmations}
}
// Test-only invalid-input constructors are absent from release builds.
#[cfg(test)]
impl PersistenceWork {
    pub(crate) fn test_sample(run_id:String,rows:Vec<TradePriceObservation>)->Self {
        Self{samples:Some(SampleBatch{id:format!("{run_id}:1"),rows}),run_id,confirmations:vec![],gaps:vec![]}
    }
    pub(crate) fn test_confirmation(&self,at:i64)->Self {
        Self{run_id:self.run_id.clone(),samples:None,confirmations:vec![CommitWitness{batch:self.samples.clone().unwrap(),witnessed_at_ms:at}],gaps:vec![]}
    }
    pub(crate) fn test_changed_price(&self,delta:f64)->Self {let mut x=self.clone();x.samples.as_mut().unwrap().rows[0].price+=delta;x}
    pub(crate) fn test_duplicate_batch(&self)->Self {let mut x=self.clone();x.samples.as_mut().unwrap().id=format!("{}:2",self.run_id);x}
}
pub(crate) struct PriceReadAuthority {
    run_id:String,cutoff:i64,activated:std::collections::BTreeMap<String,i64>,pending_gaps:Vec<PriceGap>,
}
impl PriceReadAuthority {
    pub(crate) fn run_id(&self)->&str{&self.run_id}
    pub(crate) fn cutoff(&self)->i64{self.cutoff}
    pub(crate) fn fence(&self,batch:&str)->Option<i64>{self.activated.get(batch).copied()}
    pub(crate) fn pending_gaps(&self)->&[PriceGap]{&self.pending_gaps}
}
impl PriceObserver {
    pub(crate) fn read_authority(&self,cutoff:i64)->Option<PriceReadAuthority> {
        if !self.active||cutoff<=0{return None}
        Some(PriceReadAuthority{run_id:self.run_id.clone(),cutoff,
            activated:self.activated.iter().filter(|(_,at)|**at<=cutoff).map(|(id,at)|(id.clone(),*at)).collect(),
            pending_gaps:self.gaps.iter().cloned().collect()})
    }
    pub(crate) fn is_run_active(&self,run:&str)->bool {self.active&&self.run_id==run}
    pub(crate) fn retention_protection(&self)->Option<(String,i64)> {
        if !self.active{return None}
        self.pending.iter().chain(self.awaiting.iter().flat_map(|w|w.batch.rows.iter()))
            .map(|row|row.observed_at_ms).chain(self.gaps.iter().map(|gap|gap.first_observed_ms)).min().map(|floor|(self.run_id.clone(),floor))
    }
    pub(crate) fn work_if_active(&mut self)->Option<PersistenceWork> {if self.active{Some(self.persistence_work())}else{None}}
    fn persistence_work(&mut self)->PersistenceWork {
        if self.inflight.is_none() && !self.pending.is_empty() {
            self.inflight=Some(SampleBatch{id:format!("{}:{}",self.run_id,self.next_batch),rows:self.batch()});
        }
        PersistenceWork{run_id:self.run_id.clone(),samples:self.inflight.clone(),
            confirmations:self.confirmation_work(),gaps:self.gaps.iter().take(64).cloned().collect()}
    }
    fn confirmation_work(&self)->Vec<CommitWitness> {
        let mut remaining=64;
        self.awaiting.iter().take_while(|w|{
            if w.batch.rows.len()>remaining {false}else{remaining-=w.batch.rows.len();true}
        }).cloned().collect()
    }
    /// Called only after the caller observes successful completion of the SQL
    /// transaction. This witnesses samples, never the ACK row's own commit time.
    pub(crate) fn committed(&mut self,work:&PersistenceWork,now:i64)->bool {
        if !self.active || self.run_id!=work.run_id || now<=0
            || self.inflight!=work.samples || self.confirmation_work()!=work.confirmations {return false}
        if work.confirmations.iter().any(|w|w.witnessed_at_ms>now)
            || work.gaps.len()>64 || !self.gaps.iter().take(work.gaps.len()).eq(work.gaps.iter())
            || work.gaps.iter().any(|gap|gap.last_observed_ms>now) {return false}
        if let Some(batch)=&work.samples {
            if batch.rows.is_empty() || batch.rows.len()>64 || self.pending.len()<batch.rows.len()
                || batch.rows.iter().any(|row|row.observed_at_ms>now)
                || !self.pending.iter().take(batch.rows.len()).eq(batch.rows.iter()) {return false}
        }
        let Some(next_batch)=self.next_batch.checked_add(u64::from(work.samples.is_some())) else{return false};
        let Some(fence)=now.checked_div(5000).and_then(|v|v.checked_add(1)).and_then(|v|v.checked_mul(5000)) else{return false};
        let mut activated=self.activated.clone();
        activated.retain(|_,at|*at>=now.saturating_sub(2*3600000));
        for w in &work.confirmations {activated.insert(w.batch.id.clone(),fence);}
        if activated.len()>4096 {return false}
        // All checks precede queue mutation, preserving an exact retry on failure.
        for _ in &work.confirmations {
            let w=self.awaiting.pop_front().unwrap();self.awaiting_rows-=w.batch.rows.len();
        }
        self.activated=activated;
        self.gaps.drain(..work.gaps.len());
        if let Some(batch)=self.inflight.take() {
            self.pending.drain(..batch.rows.len());self.awaiting_rows+=batch.rows.len();
            self.awaiting.push_back(CommitWitness{batch,witnessed_at_ms:now});
        }
        self.next_batch=next_batch;true
    }
    pub(crate) fn activated_batches(&self,cutoff:i64)->Vec<String> {
        if !self.active {return Vec::new()}
        self.activated.iter().filter(|(_,fence)|**fence<=cutoff).map(|(key,_)|key.clone()).collect()
    }
}
/// Lifecycle owner for a read-only subscription to the already connected bus.
pub(crate) struct PriceObservationService {
    bus:crate::market_data::event_bus::MarketDataBus,
    pub(crate) observer:std::sync::Arc<parking_lot::Mutex<PriceObserver>>,
    task:parking_lot::Mutex<Option<tokio::task::JoinHandle<()>>>,
}
impl PriceObservationService {
    pub(crate) fn new(bus:crate::market_data::event_bus::MarketDataBus)->Self {
        Self{bus,observer:Default::default(),task:Default::default()}
    }
    pub(crate) fn start(&self) {self.start_with_clock(crate::normalizers::trade::now_ms)}
    fn start_with_clock(&self,clock:fn()->i64) {
        let mut task=self.task.lock();if task.is_some(){return}
        *self.observer.lock()=PriceObserver::default();
        let mut rx=self.bus.subscribe_execution();let observer=self.observer.clone();
        let run_id=observer.lock().run_id.clone();
        *task=Some(tokio::spawn(async move {
            loop {match rx.recv().await {
                Ok(crate::market_data::execution_stream::ExecutionStreamEvent::Trade(trade))=>{
                    let mut engine=observer.lock();
                    if engine.run_id==run_id {engine.observe(&trade,clock());}
                },
                Ok(crate::market_data::execution_stream::ExecutionStreamEvent::Reset{epoch,..})=>{
                    let mut engine=observer.lock();
                    if engine.run_id==run_id && engine.active {engine.stream_break(epoch,clock());}
                },
                Ok(_)=>{},
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_))=>{
                    let mut engine=observer.lock();let epoch=engine.epoch.unwrap_or(0);
                    if engine.run_id==run_id && engine.active {engine.stream_break(epoch,clock());}
                },
                Err(tokio::sync::broadcast::error::RecvError::Closed)=>break,
            }}
        }));
    }
    pub(crate) fn stop(&self) {
        let mut task=self.task.lock();self.observer.lock().active=false;
        if let Some(task)=task.take(){task.abort();}
    }
}
impl Drop for PriceObservationService {fn drop(&mut self){self.stop();}}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{market_data::execution_stream::{ExecutionMarket,ExecutionProvenance},types::market::{AggressorSide,NormalizedTrade,Venue}};
    pub(super) fn trade(at:i64)->VisibleExecutionTrade {
        VisibleExecutionTrade{trade:NormalizedTrade{venue:Venue::Binance,symbol:"BTC-PERP".into(),ts:at,
            price:100000.0,size_btc:1.0,size_usd:100000.0,aggressor_side:AggressorSide::Buy,trade_id:Some(at.to_string())},
            provenance:ExecutionProvenance{market:ExecutionMarket::BinanceUsdsPerpetual,provider_symbol:"BTCUSDT".into(),
                epoch:1,received_at_ms:at,event_time_ms:at,transaction_time_ms:at},total_quantity:1.0,normal_quantity:1.0}
    }
    #[test]
    fn late_endpoint_identity_conflict_rejects_pending_and_persisted_gap_paths() {
        use crate::storage::trader_context_venue_prices::{write_work,read_response};
        let mut results=Vec::new();
        for persist in [false,true] {
            let mut c=rusqlite::Connection::open_in_memory().unwrap();c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
            crate::storage::trader_context_repo::initialize(&c).unwrap();
            let end=||std::time::Instant::now()+std::time::Duration::from_secs(2);
            let mut observer=PriceObserver::default();
            for at in (100500..=160500).step_by(2500){assert!(observer.observe(&trade(at),at));}
            let first=observer.work_if_active().unwrap();
            {let tx=c.transaction().unwrap();write_work(&tx,&first,165000,end()).unwrap();tx.commit().unwrap();}
            assert!(observer.committed(&first,165001));
            let ack=observer.work_if_active().unwrap();
            {let tx=c.transaction().unwrap();write_work(&tx,&ack,165002,end()).unwrap();tx.commit().unwrap();}
            assert!(observer.committed(&ack,165003));
            assert_eq!(read_response(&c,&observer.read_authority(170000).unwrap(),100000,160000,end()).unwrap().response_bps.status,super::super::types::EvidenceStatus::Available);
            let mut conflict=trade(160500);conflict.trade.price+=100.0;conflict.trade.size_usd=conflict.trade.price;
            conflict.provenance.received_at_ms=165500;
            assert!(conflict.valid(170500));assert!(!observer.observe(&conflict,170500));assert_eq!(observer.breaks,1);
            if persist {
                let work=observer.work_if_active().unwrap();
                {let tx=c.transaction().unwrap();write_work(&tx,&work,170501,end()).unwrap();tx.commit().unwrap();}
                assert!(observer.committed(&work,170502));assert!(observer.gaps.is_empty());
            }
            assert_eq!(read_response(&c,&observer.read_authority(170000).unwrap(),100000,160000,end()).unwrap().response_bps.status,super::super::types::EvidenceStatus::Available,"future conflict gap cannot rewrite earlier active cutoff");
            results.push(read_response(&c,&observer.read_authority(175000).unwrap(),100000,160000,end()).unwrap().response_bps.status);
        }
        assert_eq!(results,vec![super::super::types::EvidenceStatus::Unavailable;2],"late conflicts must revoke pending and persisted paths");
    }
    #[test]
    fn persisted_prices_require_real_confirm_callback_and_next_cutoff_before_reading() {
        use crate::storage::trader_context_venue_prices::{write_work,read_response};
        let mut c=rusqlite::Connection::open_in_memory().unwrap();c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        crate::storage::trader_context_repo::initialize(&c).unwrap();
        let end=||std::time::Instant::now()+std::time::Duration::from_secs(2);
        let mut observer=PriceObserver::default();
        for at in (100000..=160000).step_by(2500){assert!(observer.observe(&trade(at),at));}
        let first=observer.work_if_active().unwrap();
        {let tx=c.transaction().unwrap();write_work(&tx,&first,170000,end()).unwrap();tx.commit().unwrap();}
        assert!(observer.committed(&first,170001));
        let confirmation=observer.work_if_active().unwrap();
        {let tx=c.transaction().unwrap();write_work(&tx,&confirmation,170002,end()).unwrap();tx.commit().unwrap();}
        let read=|cutoff|read_response(&c,&observer.read_authority(cutoff).unwrap(),100000,160000,end()).unwrap();
        assert_ne!(read(175000).response_bps.status,super::super::types::EvidenceStatus::Available,"SQL confirmation alone is not activation authority");
        assert!(observer.committed(&confirmation,170003));
        assert_ne!(read_response(&c,&observer.read_authority(174999).unwrap(),100000,160000,end()).unwrap().response_bps.status,super::super::types::EvidenceStatus::Available);
        let changes=c.total_changes();
        let actual=read_response(&c,&observer.read_authority(175000).unwrap(),100000,160000,end()).unwrap();
        assert_eq!(actual.response_bps.status,super::super::types::EvidenceStatus::Available);
        assert_eq!(actual.response_bps.value,Some(0.0));
        assert_eq!(actual.end.unwrap().sample_commit_witness_at_ms,170001);
        let flow=super::super::types::WindowFlow{source:"binance_perp_execution".into(),venue:"binance".into(),market:"perp".into(),start_ms:99500,end_ms:159500,known_at_ms:160001,buy_btc:2.0,sell_btc:1.0,buy_usd:200000.0,sell_usd:100000.0,coverage:1.0};
        let mut input=super::super::types::ContextInputs::observation(175000,"actual-price-input",160000).unwrap();
        input.flow=Some(flow.clone());let mut missing_venue=flow.clone();missing_venue.venue="okx".into();missing_venue.source="okx_perp_execution".into();input.venues=vec![flow,missing_venue];
        let mut cache=std::collections::HashMap::new();
        super::super::inputs::attach_venue_price_paths(&c,&mut input,observer.read_authority(175000).as_ref(),end(),&mut cache).unwrap();
        let confluence=super::super::confluence::build_confluence(&input);
        assert_eq!(confluence.sources[0].price_response_bps.status,super::super::types::EvidenceStatus::Available,"real SQL path must reach production input adapter and confluence");
        assert_eq!(confluence.sources[0].price_response_bps.source_at_ms,Some(160000));
        assert_eq!(confluence.sources[0].window_end_at_ms,159500,"actual native endpoint is not relabelled to target window end");
        assert_eq!(confluence.sources[1].price_response_bps.status,super::super::types::EvidenceStatus::Unavailable);
        assert!(confluence.sources[1].price_path.is_none());
        let public=serde_json::to_string(&confluence).unwrap();
        assert!(public.contains("pricePath"));assert!(!public.contains(&observer.run_id));assert!(!public.contains("trade_id"));
        assert_eq!(cache.len(),1);

        assert_eq!(c.total_changes(),changes,"price-path reads cannot write or enqueue");
        assert!(read_response(&c,&observer.read_authority(175000).unwrap(),100000,160000,std::time::Instant::now()-std::time::Duration::from_secs(1)).is_err());
        let another_run=PriceObserver::default();
        assert_ne!(read_response(&c,&another_run.read_authority(175000).unwrap(),100000,160000,end()).unwrap().response_bps.status,super::super::types::EvidenceStatus::Available);
        c.execute("UPDATE contract_trader_context_venue_price_batches SET payload_json=payload_json||' '",[]).unwrap();
        let error=read_response(&c,&observer.read_authority(175000).unwrap(),100000,160000,end()).unwrap_err();
        assert_eq!(error.to_string(),"context_venue_price_batch_conflict");
        observer.active=false;
        assert!(observer.read_authority(175000).is_none());
    }
    #[test]
    fn gap_only_sql_rollback_retry_and_concurrent_gap_preserve_the_exact_prefix() {
        let mut c=rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        crate::storage::trader_context_repo::initialize(&c).unwrap();
        let mut observer=PriceObserver::default();observer.stream_break(1,100000);
        let first=observer.work_if_active().unwrap();
        let end=||std::time::Instant::now()+std::time::Duration::from_secs(2);
        {let tx=c.transaction().unwrap();crate::storage::trader_context_venue_prices::write_work(&tx,&first,100001,end()).unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_gaps",[],|r|r.get::<_,i64>(0)).unwrap(),0);
        assert_eq!(observer.work_if_active().unwrap(),first);
        observer.stream_break(2,100002);
        {let tx=c.transaction().unwrap();crate::storage::trader_context_venue_prices::write_work(&tx,&first,100003,end()).unwrap();tx.commit().unwrap();}
        assert!(observer.committed(&first,100004));
        let second=observer.work_if_active().unwrap();assert_eq!(second.gaps().len(),1);assert_eq!(second.gaps()[0].epoch,2);
        {let tx=c.transaction().unwrap();crate::storage::trader_context_venue_prices::write_work(&tx,&second,100005,end()).unwrap();tx.commit().unwrap();}
        {let tx=c.transaction().unwrap();crate::storage::trader_context_venue_prices::write_work(&tx,&second,100006,end()).unwrap();tx.commit().unwrap();}
        assert_eq!(c.query_row("SELECT COUNT(*) FROM contract_trader_context_venue_price_gaps",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        let mut changed=first.clone();changed.gaps[0].last_observed_ms+=1;
        {let tx=c.transaction().unwrap();
            let error=crate::storage::trader_context_venue_prices::write_work(&tx,&changed,100006,end()).unwrap_err();
            assert_eq!(error.to_string(),"context_venue_price_gap_conflict");
            tx.commit().unwrap();
        }
        assert_eq!(c.query_row("SELECT last_observed_ms FROM contract_trader_context_venue_price_gaps WHERE sequence='1'",[],|r|r.get::<_,i64>(0)).unwrap(),100000);
        assert!(observer.committed(&second,100007));assert!(observer.work_if_active().unwrap().gaps().is_empty());
    }
    #[test]
    fn gap_overflow_keeps_frozen_prefix_and_a_conservative_tail_interval() {
        let mut observer=PriceObserver::default();
        for i in 0..MAX_PENDING {observer.stream_break(1,100000+i as i64);}
        let work=observer.work_if_active().unwrap();
        observer.stream_break(2,200000);observer.stream_break(3,210000);
        assert_eq!(observer.gaps.len(),MAX_PENDING);
        assert_eq!(observer.gaps.back().unwrap().last_observed_ms,210000);
        assert_eq!(observer.gaps.back().unwrap().count,3);
        assert_eq!(observer.gaps.back().unwrap().reason,"gap_queue_overflow");
        assert!(observer.committed(&work,210001));
        assert_eq!(observer.gaps.len(),MAX_PENDING-64);
    }
    #[test]
    fn reset_without_a_later_trade_changes_durable_work_and_retries_until_commit() {
        let mut observer=PriceObserver::default();
        let before=observer.work_if_active().unwrap();
        observer.stream_break(2,100000);
        let gap=observer.work_if_active().unwrap();
        assert_ne!(gap,before,"a reset must be persistable even without another trade");
        assert_eq!(observer.work_if_active().unwrap(),gap,"failed writes keep exact gap identity");
        assert!(observer.committed(&gap,100001));
        assert_eq!(observer.work_if_active().unwrap(),before,"only successful commit drains the gap");
    }
    #[test]
    fn future_native_clock_cannot_be_a_price_fact_even_when_feed_allows_it(){
        let mut t=trade(100000);t.trade.ts+=1;t.provenance.transaction_time_ms+=1;
        assert!(t.valid(100000));
        let mut observer=PriceObserver::default();assert!(!observer.observe(&t,100000));
        assert!(observer.batch().is_empty());
    }
    #[test]
    fn slots_are_actual_observations_not_quiet_fill_and_batch_is_bounded(){
        let mut observer=PriceObserver::default();
        for n in 0..100 {assert!(observer.observe(&trade(100000+n*2500),100000+n*2500));}
        let first=observer.batch();assert_eq!(first.len(),64);
        assert!(!observer.observe(&trade(100001),100001));assert_eq!(first,observer.batch());
    }
    #[test]
    fn overflow_drops_new_without_overwriting_pending_prefix(){
        let mut observer=PriceObserver::default();
        for n in 0..MAX_PENDING as i64 {assert!(observer.observe(&trade(100000+n*2500),100000+n*2500));}
        let first=observer.batch();
        assert!(!observer.observe(&trade(100000+MAX_PENDING as i64*2500),100000+MAX_PENDING as i64*2500));
        assert_eq!(observer.pending.len(),MAX_PENDING);assert_eq!(observer.batch(),first);assert_eq!(observer.breaks,1);
    }
    #[test]
    fn newer_epoch_splits_continuity_and_old_epoch_cannot_return(){
        let mut observer=PriceObserver::default();assert!(observer.observe(&trade(100000),100000));
        let mut newer=trade(102500);newer.provenance.epoch=2;
        assert!(observer.observe(&newer,102500));assert_eq!(observer.breaks,1);
        assert!(!observer.observe(&trade(105000),105000));assert_eq!(observer.pending.len(),2);
    }
    #[test]
    fn event_future_wrong_market_and_late_observation_are_rejected(){
        let mut observer=PriceObserver::default();
        let mut t=trade(100000);t.provenance.event_time_ms+=1;
        assert!(!observer.observe(&t,100000));
        let mut t=trade(100000);t.provenance.market=ExecutionMarket::Spot;
        assert!(!observer.observe(&t,100000));
        assert!(!observer.observe(&trade(100000),105001));
        assert!(observer.pending.is_empty());
    }

    #[test]
    fn repeated_trade_identity_cannot_fill_another_receive_slot(){
        let mut observer=PriceObserver::default();let t=trade(100000);assert!(observer.observe(&t,100000));
        let mut repeated=t.clone();repeated.provenance.received_at_ms=102500;
        assert!(!observer.observe(&repeated,102500));assert_eq!(observer.pending.len(),1);
    }
    #[test]
    fn same_trade_identity_changed_price_records_a_break_in_both_slots(){
        for rx in [100001,102500] {
            let mut observer=PriceObserver::default();let t=trade(100000);assert!(observer.observe(&t,100000));
            let mut changed=t;changed.provenance.received_at_ms=rx;changed.trade.price+=1.0;changed.trade.size_usd+=1.0;
            assert!(!observer.observe(&changed,rx));assert_eq!(observer.pending.len(),1);assert_eq!(observer.breaks,1);
        }
    }
    #[test]
    fn overflowed_slot_cannot_be_replaced_after_capacity_is_released(){
        let mut observer=PriceObserver::default();
        for n in 0..MAX_PENDING as i64 {assert!(observer.observe(&trade(100000+n*2500),100000+n*2500));}
        let at=100000+MAX_PENDING as i64*2500;
        assert!(!observer.observe(&trade(at),at));observer.pending.pop_front();
        assert!(!observer.observe(&trade(at+1),at+1));assert_eq!(observer.pending.len(),MAX_PENDING-1);
    }

    #[test]
    fn expired_identity_witness_cannot_admit_rewritten_old_id(){
        let mut observer=PriceObserver::default();assert!(observer.observe(&trade(100000),100000));
        let mut changed=trade(112500);changed.trade.trade_id=Some("100000".into());
        assert!(changed.valid(112500));assert!(!observer.observe(&changed,112500));
        assert_eq!(observer.pending.len(),1);assert_eq!(observer.breaks,1);
    }

    #[tokio::test]
    async fn existing_bus_reset_must_create_a_continuity_break(){
        let bus=crate::market_data::event_bus::MarketDataBus::new(32);
        let service=PriceObservationService::new(bus.clone());service.start();service.start();
        let now=crate::normalizers::trade::now_ms();
        bus.publish_execution(crate::market_data::execution_stream::ExecutionStreamEvent::Trade(trade(now)));
        tokio::time::timeout(std::time::Duration::from_secs(1),async {
            while service.observer.lock().pending.is_empty(){tokio::task::yield_now().await;}
        }).await.unwrap();
        bus.publish_execution(crate::market_data::execution_stream::ExecutionStreamEvent::Reset{epoch:1,received_at_ms:now,reason:"test_reset"});
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100),async {
            while service.observer.lock().breaks==0{tokio::task::yield_now().await;}
        }).await.is_ok(),"a same-epoch reset cannot silently preserve continuity");
        service.stop();assert!(service.task.lock().is_none());
    }

    #[test]
    fn reset_preserves_pending_but_rejects_prebreak_receive_time(){
        let mut observer=PriceObserver::default();assert!(observer.observe(&trade(100000),100000));
        observer.stream_break(1,102500);
        assert!(!observer.observe(&trade(102499),102500));
        assert!(observer.observe(&trade(102500),102500));
        let rows=observer.batch();assert_eq!(rows.len(),2);assert_ne!(rows[0].segment,rows[1].segment);
        assert_eq!(rows[0].run_id,rows[1].run_id);
    }
    #[tokio::test]
    async fn stop_and_restart_replaces_run_identity_and_blocks_stopped_observer(){
        let bus=crate::market_data::event_bus::MarketDataBus::new(32);
        let service=PriceObservationService::new(bus);service.start();let first=service.observer.lock().run_id.clone();
        service.stop();let now=crate::normalizers::trade::now_ms();
        assert!(!service.observer.lock().observe(&trade(now),now));
        service.start();assert_ne!(service.observer.lock().run_id,first);service.stop();
    }

    #[tokio::test]
    async fn lagged_existing_bus_is_a_continuity_break(){
        let bus=crate::market_data::event_bus::MarketDataBus::new(1);
        let service=PriceObservationService::new(bus.clone());service.start();
        let now=crate::normalizers::trade::now_ms();
        // No yield between sends: the subscribed receiver must observe lag.
        for n in 0..4 {
            let mut t=trade(now);t.trade.trade_id=Some((now+n).to_string());
            bus.publish_execution(crate::market_data::execution_stream::ExecutionStreamEvent::Trade(t));
        }
        tokio::time::timeout(std::time::Duration::from_secs(1),async {
            while service.observer.lock().breaks==0 {tokio::task::yield_now().await;}
        }).await.unwrap();
        assert!(service.observer.lock().receive_floor>=now);service.stop();
    }

    #[test]
    fn commit_confirmation_is_two_phase_and_activation_strictly_after_commit(){
        let mut observer=PriceObserver::default();assert!(observer.observe(&trade(100000),100000));
        let first=observer.persistence_work();assert_eq!(first.samples.as_ref().unwrap().rows.len(),1);
        assert!(first.confirmations.is_empty());assert!(observer.activated_batches(200000).is_empty());
        // Failure needs no mutation; retries keep the exact frozen batch.
        assert!(observer.observe(&trade(102500),102500));assert_eq!(observer.persistence_work(),first);
        assert!(observer.committed(&first,102501));
        let second=observer.persistence_work();assert_eq!(second.confirmations.len(),1);
        assert_eq!(second.confirmations[0].witnessed_at_ms,102501);
        assert!(observer.activated_batches(200000).is_empty());
        assert!(observer.committed(&second,105000));
        assert!(observer.activated_batches(109999).is_empty());
        assert_eq!(observer.activated_batches(110000),vec![first.samples.unwrap().id]);
        assert!(!observer.committed(&second,110001),"one committed work cannot acknowledge twice");
    }

    #[test]
    fn invalid_commit_clock_and_prior_run_cannot_drain_or_activate_a_batch(){
        let mut observer=PriceObserver::default();assert!(observer.observe(&trade(100000),100000));
        let first=observer.persistence_work();assert!(!observer.committed(&first,99999));
        assert_eq!(observer.persistence_work(),first);assert_eq!(observer.pending.len(),1);
        let mut other=PriceObserver::default();assert!(!other.committed(&first,100001));
        assert!(other.activated_batches(200000).is_empty());
    }
    #[test]
    fn committed_but_unconfirmed_rows_still_consume_pending_capacity(){
        let mut observer=PriceObserver::default();
        for n in 0..MAX_PENDING as i64 {assert!(observer.observe(&trade(100000+n*2500),100000+n*2500));}
        let work=observer.persistence_work();let now=100000+MAX_PENDING as i64*2500;
        assert!(observer.committed(&work,now));assert_eq!(observer.pending.len(),MAX_PENDING-64);
        assert!(!observer.observe(&trade(now),now));assert_eq!(observer.pending.len()+observer.awaiting_rows,MAX_PENDING);
    }

    #[tokio::test]
    async fn stopped_service_cannot_expose_previously_activated_batches(){
        let service=PriceObservationService::new(crate::market_data::event_bus::MarketDataBus::new(32));
        service.start();{
            let mut observer=service.observer.lock();assert!(observer.observe(&trade(100000),100000));
            let work=observer.persistence_work();assert!(observer.committed(&work,100001));
            let confirm=observer.persistence_work();assert!(observer.committed(&confirm,105000));
            assert_eq!(observer.activated_batches(110000).len(),1);
        }
        service.stop();assert!(service.observer.lock().activated_batches(110000).is_empty());
    }

    #[test]
    fn confirmed_sql_batch_without_callback_stays_protected_until_retry_consumed(){
        use crate::storage::trader_context_venue_prices as sql;
        let mut c=rusqlite::Connection::open_in_memory().unwrap();c.execute_batch("PRAGMA foreign_keys=ON").unwrap();
        crate::storage::trader_context_repo::initialize(&c).unwrap();let mut observer=PriceObserver::default();
        assert!(observer.observe(&trade(100000),100000));let samples=observer.persistence_work();
        let end=||std::time::Instant::now()+std::time::Duration::from_secs(2);
        {let tx=c.transaction().unwrap();sql::write_work(&tx,&samples,100000,end()).unwrap();tx.commit().unwrap();}
        assert!(observer.committed(&samples,100001));let confirm=observer.persistence_work();
        {let tx=c.transaction().unwrap();sql::write_work(&tx,&confirm,100002,end()).unwrap();tx.commit().unwrap();}
        // SQL confirmation exists; deliberately no successful observer callback yet.
        let now=100001+2*86400000;let protection=observer.retention_protection().unwrap();
        {let tx=c.transaction().unwrap();assert_eq!(sql::prune(&tx,now,Some((&protection.0,protection.1)),end()).unwrap(),0);tx.commit().unwrap();}
        {let tx=c.transaction().unwrap();sql::write_work(&tx,&confirm,now,end()).unwrap();tx.commit().unwrap();}
        assert!(observer.committed(&confirm,now));assert!(observer.retention_protection().is_none());
        {let tx=c.transaction().unwrap();assert_eq!(sql::prune(&tx,now,None,end()).unwrap(),0);tx.commit().unwrap();}
        {let tx=c.transaction().unwrap();assert_eq!(sql::prune(&tx,now,None,end()).unwrap(),1);tx.commit().unwrap();}
    }

}

#[cfg(test)]
#[path="price_contract_tests.rs"]
mod price_contract_tests;
