//! Fixed-label wall-clock costs only. No SQL, IDs, values or private errors.
use super::writer_diagnostics::WriterResult;
use serde::{Deserialize,Serialize};
use std::{cell::RefCell,collections::BTreeMap,time::Instant};

#[derive(Clone,Copy,Debug,Deserialize,Serialize,PartialEq,Eq,PartialOrd,Ord)]
#[serde(rename_all="snake_case")]
pub(crate) enum BehaviorWriteStep { Prepare, Begin, Load, Lookup, Build, Encode, Write, Retention, Commit, CaseLoopInclusive, StatementPrepare }

#[derive(Clone,Debug,Default,Deserialize,Serialize,PartialEq,Eq)]
#[serde(rename_all="camelCase")]
pub(crate) struct StepTotals { calls:u64, elapsed_us:u64, max_us:u64, errors:u64, panics:u64 }
#[derive(Clone,Debug,Deserialize,Serialize,PartialEq,Eq)]
#[serde(rename_all="camelCase")]
pub(crate) struct BehaviorWriteCost { step:BehaviorWriteStep, #[serde(flatten)] totals:StepTotals }
#[derive(Default)]
pub(crate) struct BehaviorWriteProfile { totals:RefCell<BTreeMap<BehaviorWriteStep,StepTotals>> }
impl BehaviorWriteProfile {
    pub(crate) fn measure<T,E>(&self,step:BehaviorWriteStep,op:impl FnOnce()->Result<T,E>)->Result<T,E> {
        let mut span=StepSpan{profile:self,step,began:Instant::now(),result:WriterResult::Error};
        let result=op();if result.is_ok(){span.result=WriterResult::Success;}result
    }
    pub(crate) fn snapshot(&self)->Vec<BehaviorWriteCost>{
        self.totals.borrow().iter().map(|(&step,totals)|BehaviorWriteCost{step,totals:totals.clone()}).collect()
    }
}
struct StepSpan<'a>{profile:&'a BehaviorWriteProfile,step:BehaviorWriteStep,began:Instant,result:WriterResult}
impl Drop for StepSpan<'_>{fn drop(&mut self){
    let us=self.began.elapsed().as_micros().min(u64::MAX as u128)as u64;
    let mut rows=self.profile.totals.borrow_mut();let row=rows.entry(self.step).or_default();
    row.calls=row.calls.saturating_add(1);row.elapsed_us=row.elapsed_us.saturating_add(us);row.max_us=row.max_us.max(us);
    if std::thread::panicking(){row.panics=row.panics.saturating_add(1);}else if self.result==WriterResult::Error{row.errors=row.errors.saturating_add(1);}
}}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn r57_profile_preserves_results_bounds_counts_and_redacts_errors(){
        let p=BehaviorWriteProfile::default();
        for _ in 0..100 {assert_eq!(p.measure(BehaviorWriteStep::Write,||Ok::<_,&str>(7)),Ok(7));}
        assert_eq!(p.measure(BehaviorWriteStep::Write,||Err::<(),_>("private-token")),Err("private-token"));
        let rows=p.snapshot();assert_eq!(rows.len(),1);assert_eq!(rows[0].totals.calls,101);assert_eq!(rows[0].totals.errors,1);
        assert!(rows[0].totals.elapsed_us>=rows[0].totals.max_us);assert!(!serde_json::to_string(&rows).unwrap().contains("private-token"));
        assert!(BehaviorWriteProfile::default().snapshot().is_empty());
    }
    #[test]fn r57_profile_keeps_prefix_on_panic(){
        let p=BehaviorWriteProfile::default();let _:Result<(),()>=p.measure(BehaviorWriteStep::Lookup,||Ok(()));
        let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(||{let _:Result<(),()>=p.measure(BehaviorWriteStep::Commit,||panic!("private"));}));
        assert!(result.is_err());let rows=p.snapshot();assert_eq!(rows.len(),2);assert_eq!(rows[1].totals.panics,1);assert_eq!(rows[0].totals.calls,1);
    }
}
