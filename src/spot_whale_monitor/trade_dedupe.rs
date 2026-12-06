//! Internal ID retention; admission identity and source clocks stay unchanged.
use std::{collections::{BTreeMap, BTreeSet}, sync::Arc};

#[derive(Debug, Default)]
pub(super) struct SpotTradeDeduper {
    ids: BTreeMap<Arc<str>, i64>,
    expirations: BTreeSet<(i64, Arc<str>)>,
    #[cfg(test)]
    prune_visits: usize,
}
impl SpotTradeDeduper {
    pub(super) fn admit(&mut self, key: Option<&str>, ts: i64, cutoff: impl FnOnce() -> i64) -> bool {
        if let Some(key) = key {
            if self.ids.contains_key(key) { return false; }
            let key: Arc<str> = Arc::from(key);
            self.ids.insert(key.clone(), ts);
            self.expirations.insert((ts, key));
        }
        let cutoff = cutoff();
        while let Some((ts, _)) = self.expirations.first() {
            #[cfg(test)] { self.prune_visits += 1; }
            if *ts >= cutoff { break; }
            let (ts, key) = self.expirations.pop_first().expect("checked nonempty");
            if self.ids.get(key.as_ref()) == Some(&ts) {
                self.ids.remove(key.as_ref());
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn legacy(ids: &mut BTreeMap<String, i64>, key: Option<&str>, ts: i64, cutoff: i64) -> bool {
        if let Some(key)=key {
            if ids.contains_key(key) {return false;}
            ids.insert(key.into(),ts);
        }
        ids.retain(|_,ts|*ts>=cutoff);true
    }
    #[test]
    fn indexed_retention_matches_legacy_for_duplicates_disorder_and_clock_rollback() {
        let mut actual=SpotTradeDeduper::default();let mut expected=BTreeMap::new();
        let mut sequence=vec![(Some("a".to_string()),100,100),(Some("a".into()),150,101),(None,200,100),(Some("b".into()),100,100),(Some("c".into()),99,100),(None,201,101),(Some("a".into()),202,101),(Some("b".into()),203,50)];
        let mut seed=19_u64;
        for i in 0..2500 {
            seed=seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let cutoff=100+i/5-if i%17==0 {50}else{0};
            sequence.push((if i%11==0 {None}else{Some(format!("{}:{}",seed%3,seed%83))},cutoff+(seed%41)as i64-20,cutoff));
        }
        for(key,ts,cutoff)in sequence {
            assert_eq!(actual.admit(key.as_deref(),ts,||cutoff),legacy(&mut expected,key.as_deref(),ts,cutoff));
            assert_eq!(actual.ids.iter().map(|(k,v)|(k.to_string(),*v)).collect::<BTreeMap<_,_>>(),expected);
            assert_eq!(actual.expirations.len(), actual.ids.len());
        }
        assert!(actual.admit(Some("present"),500,||0));
        assert!(!actual.admit(Some("present"),999,||panic!("duplicates must return before pruning")));
    }
    #[test]
    fn fresh_trade_dedupe_does_not_rescan_retained_hour_on_each_tick() {
        let mut d=SpotTradeDeduper::default();
        for i in 0..4096 {assert!(d.admit(Some(&format!("id-{i}")),1000,||0));}
        d.prune_visits=0;
        assert!(d.admit(Some("next"),1001,||0));
        assert!(d.prune_visits<=1,"fresh admission scanned {} retained IDs",d.prune_visits);
        assert_eq!(d.ids.len(),4097);
    }
}
