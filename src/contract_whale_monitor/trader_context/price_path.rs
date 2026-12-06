//! Same-venue executed-price evidence, separate from composite mid/VWAP.
use super::{types::{Metric,EvidenceStatus},venue_prices::{TradePriceObservation,PriceGap}};
#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(rename_all="camelCase")]
pub struct VenuePriceEndpoint {
    pub price:f64,pub transaction_at_ms:i64,pub event_at_ms:i64,pub received_at_ms:i64,
    pub observed_at_ms:i64,pub sample_commit_witness_at_ms:i64,pub activation_fence_ms:i64,
    pub boundary_distance_ms:i64,
}
#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(rename_all="camelCase")]
pub struct VenuePriceResponse {
    #[serde(default)]
    pub return_convention:Option<String>,
    #[serde(default)]
    pub price_eligibility:Option<String>,
    pub venue:String,pub market:String,pub basis:String,pub window_start_at_ms:i64,pub window_end_at_ms:i64,
    pub start:Option<VenuePriceEndpoint>,pub end:Option<VenuePriceEndpoint>,
    pub native_slot_coverage:Option<f64>,pub observed_native_slots:usize,pub expected_native_slots:usize,
    pub max_native_gap_ms:Option<i64>,pub response_bps:Metric,pub sampling_semantics:String,
}
impl VenuePriceResponse {
    pub(crate) fn metric_at(&self,cutoff:i64)->Metric {
        if self.response_bps.status!=EvidenceStatus::Available{return self.response_bps.clone()}
        let bad=||Metric::unavailable("bps","venue_price_path_contract_invalid");
        let (Some(a),Some(b))=(&self.start,&self.end)else{return bad()};
        let width=self.window_end_at_ms.saturating_sub(self.window_start_at_ms);
        if self.return_convention.as_deref().is_some_and(|v|v!="simple_bps")
            ||self.price_eligibility.as_deref().is_some_and(|v|v!="validated_aggtrade_including_zero_normal_quantity")
            ||self.venue!="binance"||self.market!="perp"||self.basis!="last_executed_trade_price"
            ||self.window_start_at_ms<=0||width<=0||width>3600000||self.window_end_at_ms>cutoff
            ||self.expected_native_slots!=((width+2499)/2500) as usize||self.observed_native_slots>self.expected_native_slots
            ||!self.native_slot_coverage.is_some_and(|n|n.is_finite()&&n>=0.95&&n<=1.0&&(n-self.observed_native_slots as f64/self.expected_native_slots as f64).abs()<1e-9)
            ||!self.max_native_gap_ms.is_some_and(|g|(0..=10000).contains(&g)) {return bad()}
        for (p,target) in [(a,self.window_start_at_ms),(b,self.window_end_at_ms)] {
            if !p.price.is_finite()||p.price<=0.0||p.transaction_at_ms<=0||p.event_at_ms<=0
                ||p.transaction_at_ms>p.received_at_ms||p.event_at_ms>p.received_at_ms
                ||p.received_at_ms-p.transaction_at_ms>5000||p.received_at_ms-p.event_at_ms>5000
                ||p.observed_at_ms<p.received_at_ms||p.observed_at_ms-p.received_at_ms>5000
                ||p.sample_commit_witness_at_ms<p.observed_at_ms||p.activation_fence_ms<=p.sample_commit_witness_at_ms
                ||p.activation_fence_ms>cutoff||p.activation_fence_ms%5000!=0
                ||p.boundary_distance_ms!=(p.transaction_at_ms-target).abs()||p.boundary_distance_ms>5000 {return bad()}
        }
        let m=&self.response_bps;let response=(b.price/a.price-1.0)*10000.0;
        if a.transaction_at_ms>=b.transaction_at_ms||m.unit!="bps"||m.source!="binance_perp_last_price_basis_not_mid"
            ||m.source_at_ms!=Some(b.transaction_at_ms)||!m.value.is_some_and(|v|v.is_finite()&&(v-response).abs()<1e-8)
            ||!m.received_at_ms.is_some_and(|t|t>=a.activation_fence_ms.max(b.activation_fence_ms)&&t<=cutoff) {return bad()}
        m.clone()
    }
    pub(crate) fn unavailable(start:i64,end:i64,reason:&str)->Self {Self{
        return_convention:Some("simple_bps".into()),
        price_eligibility:Some("validated_aggtrade_including_zero_normal_quantity".into()),
        venue:"binance".into(),market:"perp".into(),basis:"last_executed_trade_price".into(),
        window_start_at_ms:start,window_end_at_ms:end,start:None,end:None,
        native_slot_coverage:None,observed_native_slots:0,expected_native_slots:0,max_native_gap_ms:None,
        response_bps:Metric::unavailable("bps",reason),
        sampling_semantics:"first_observed_trade_per_2500ms_rx_slot_native_slot_coverage".into(),
    }}
}
#[derive(Clone,Debug)]
pub(crate) struct ConfirmedPricePoint {pub observation:TradePriceObservation,pub sample_commit_witness_at_ms:i64,pub activation_fence_ms:i64}
pub(crate) fn build_response(start:i64,end:i64,cutoff:i64,points:&[ConfirmedPricePoint],gaps:&[PriceGap])->VenuePriceResponse {
    let mut out=VenuePriceResponse::unavailable(start,end,"venue_specific_comparable_price_path_missing");
    if start<=0||end<=start||end>cutoff||end-start>3600000||points.len()>2000||gaps.len()>8192 {return out}
    out.expected_native_slots=((end-start+2499)/2500) as usize;
    let reject=|mut out:VenuePriceResponse,reason:&str|{out.response_bps=Metric::unavailable("bps",reason);out};
    let mut rows:Vec<_>=points.iter().filter(|p|p.observation.transaction_at_ms>=start.saturating_sub(5000)
        &&p.observation.transaction_at_ms<=end.saturating_add(5000)).collect();
    if rows.len()<2 {return out}
    rows.sort_by_key(|p|(p.observation.transaction_at_ms,p.observation.received_at_ms));
    if rows.iter().any(|p|{
        let r=&p.observation;
        r.provider_symbol!="BTCUSDT"||r.epoch==0||!r.price.is_finite()||r.price<=0.0
            ||r.transaction_at_ms<=0||r.event_at_ms<=0||r.transaction_at_ms>r.received_at_ms||r.event_at_ms>r.received_at_ms
            ||r.received_at_ms-r.transaction_at_ms>5000||r.received_at_ms-r.event_at_ms>5000
            ||r.observed_at_ms<r.received_at_ms||r.observed_at_ms-r.received_at_ms>5000
            ||p.sample_commit_witness_at_ms<r.observed_at_ms||p.activation_fence_ms<=p.sample_commit_witness_at_ms
            ||p.activation_fence_ms>cutoff||p.activation_fence_ms%5000!=0
    }) {return reject(out,"venue_price_clock_or_activation_invalid")}
    let nearest=|target:i64|rows.iter().min_by_key(|p|((p.observation.transaction_at_ms-target).abs(),p.observation.transaction_at_ms)).copied();
    let (Some(a),Some(b))=(nearest(start),nearest(end))else{return out};
    let ar=&a.observation;let br=&b.observation;
    if (ar.transaction_at_ms-start).abs()>5000||(br.transaction_at_ms-end).abs()>5000||ar.transaction_at_ms>=br.transaction_at_ms {
        return reject(out,"venue_price_endpoint_missing")
    }
    let path:Vec<_>=rows.iter().copied().filter(|p|p.observation.transaction_at_ms>=ar.transaction_at_ms
        &&p.observation.transaction_at_ms<=br.transaction_at_ms).collect();
    let mut identities=std::collections::HashSet::new();
    if path.iter().any(|p|p.observation.run_id!=ar.run_id||p.observation.segment!=ar.segment||p.observation.epoch!=ar.epoch
        ||!identities.insert((p.observation.epoch,p.observation.trade_id.as_str()))) {
        return reject(out,"venue_price_continuity_or_identity_conflict")
    }
    // Gap times are local observation clocks: native -> RX and RX -> observed
    // each allow 5s. Include the actual endpoint, which may itself be up to
    // 5s after the requested boundary. SQL prefetch must cover that 15s envelope.
    let gap_start=start.min(ar.transaction_at_ms);
    let gap_end=end.max(br.transaction_at_ms).saturating_add(10000);
    if gaps.iter().any(|g|g.first_observed_ms<=cutoff&&g.first_observed_ms<=gap_end
        &&g.last_observed_ms>=gap_start) {
        return reject(out,"venue_price_observed_continuity_gap")
    }
    let slots:std::collections::HashSet<_>=path.iter().filter_map(|p|{
        let at=p.observation.transaction_at_ms;
        (at>=start&&at<end).then(||(at-start)/2500)
    }).collect();
    out.observed_native_slots=slots.len();
    let coverage=slots.len() as f64/out.expected_native_slots as f64;out.native_slot_coverage=Some(coverage);
    let max_gap=path.windows(2).map(|p|p[1].observation.transaction_at_ms-p[0].observation.transaction_at_ms)
        .chain([(ar.transaction_at_ms-start).abs(),(br.transaction_at_ms-end).abs()]).max().unwrap_or(i64::MAX);
    out.max_native_gap_ms=Some(max_gap);
    let endpoint=|p:&ConfirmedPricePoint,target:i64|VenuePriceEndpoint{price:p.observation.price,
        transaction_at_ms:p.observation.transaction_at_ms,event_at_ms:p.observation.event_at_ms,
        received_at_ms:p.observation.received_at_ms,observed_at_ms:p.observation.observed_at_ms,
        sample_commit_witness_at_ms:p.sample_commit_witness_at_ms,activation_fence_ms:p.activation_fence_ms,
        boundary_distance_ms:(p.observation.transaction_at_ms-target).abs()};
    out.start=Some(endpoint(a,start));out.end=Some(endpoint(b,end));
    if coverage<0.95 {return reject(out,"venue_price_native_slot_coverage_below_95pct")}
    if max_gap>10000 {return reject(out,"venue_price_native_gap_over_10s")}
    let response=(br.price/ar.price-1.0)*10000.0;
    let known=path.iter().map(|p|p.activation_fence_ms).max().unwrap();
    out.response_bps=Metric::observed(response,"bps","binance_perp_last_price_basis_not_mid",br.transaction_at_ms,known,cutoff);
    out.response_bps.reason_codes.push("known_at_activation_fence_not_network_receipt".into());
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    fn points(start:i64,end:i64)->Vec<ConfirmedPricePoint> {
        (start..=end).step_by(2500).map(|at|ConfirmedPricePoint{
            observation:TradePriceObservation{run_id:"11111111-1111-4111-8111-111111111111".into(),segment:0,epoch:1,
                trade_id:at.to_string(),provider_symbol:"BTCUSDT".into(),transaction_at_ms:at,event_at_ms:at,
                received_at_ms:at+10,observed_at_ms:at+20,price:100000.0+(at-start) as f64/600.0},
            sample_commit_witness_at_ms:end+1000,activation_fence_ms:(end+1000).div_euclid(5000)*5000+5000,
        }).collect()
    }
    #[test]
    fn explicit_return_and_price_eligibility_contract_is_compatible_and_conflicts_fail_closed() {
        let result=build_response(100000,160000,180000,&points(100000,160000),&[]);
        let encoded=serde_json::to_value(&result).unwrap();
        assert_eq!(encoded["returnConvention"],"simple_bps");
        assert_eq!(encoded["priceEligibility"],"validated_aggtrade_including_zero_normal_quantity");
        let input=super::super::types::ContextInputs::observation(180000,"metadata-contract",160000).unwrap();
        let pressure=super::super::pressure::build_pressure(&input);
        let mut pressure_json=serde_json::to_value(&pressure).unwrap();
        assert_eq!(pressure_json["returnConvention"],"log_bps");
        pressure_json.as_object_mut().unwrap().remove("returnConvention");
        let legacy_pressure:super::super::types::PressureContext=serde_json::from_value(pressure_json).unwrap();
        assert!(legacy_pressure.return_convention.is_none());
        let mut old=encoded.clone();old.as_object_mut().unwrap().remove("returnConvention");old.as_object_mut().unwrap().remove("priceEligibility");
        let old:VenuePriceResponse=serde_json::from_value(old).unwrap();
        assert_eq!(old.metric_at(180000).value,result.response_bps.value);
        for (key,value) in [("returnConvention","log_bps"),("priceEligibility","normal_quantity_positive_only"),("returnConvention","future_unknown")] {
            let mut forged=encoded.clone();forged[key]=value.into();
            let forged:VenuePriceResponse=serde_json::from_value(forged).unwrap();
            assert_eq!(forged.metric_at(180000).status,EvidenceStatus::Unavailable);
        }
    }
    #[test]
    fn real_native_endpoints_may_be_near_boundaries_and_are_not_relabelled() {
        let p=points(100500,160500);let result=build_response(100000,160000,180000,&p,&[]);
        assert_eq!(result.response_bps.status,EvidenceStatus::Available);
        assert!((result.response_bps.value.unwrap()-10.0).abs()<1e-8);
        assert_eq!(result.response_bps.source_at_ms,Some(160500));
        assert_eq!(result.end.unwrap().boundary_distance_ms,500);
        assert_eq!(result.native_slot_coverage,Some(1.0));
        assert_eq!(result.expected_native_slots,24);
    }
    #[test]
    fn missing_coverage_gap_and_cross_segment_never_produce_a_response() {
        let full=points(100000,160000);
        let mut low=full.clone();low.drain(4..7);
        assert_ne!(build_response(100000,160000,180000,&low,&[]).response_bps.status,EvidenceStatus::Available);
        let mut crossed=full.clone();crossed[10].observation.segment=1;
        assert_ne!(build_response(100000,160000,180000,&crossed,&[]).response_bps.status,EvidenceStatus::Available);
        let gap=PriceGap{sequence:1,first_observed_ms:120000,last_observed_ms:120000,epoch:1,reason:"stream_reset_or_lag".into(),count:1};
        assert_ne!(build_response(100000,160000,180000,&full,&[gap]).response_bps.status,EvidenceStatus::Available);
        let mut late=full.clone();late.last_mut().unwrap().activation_fence_ms=185000;
        assert_ne!(build_response(100000,160000,180000,&late,&[]).response_bps.status,EvidenceStatus::Available);
    }
    #[test]
    fn actual_native_clocks_commit_fences_and_run_identity_are_required() {
        let full=points(100000,160000);
        for variant in 0..5 {
            let mut p=full.clone();
            match variant {
                0=>p[5].observation.transaction_at_ms=p[5].observation.received_at_ms+1,
                1=>p[5].sample_commit_witness_at_ms=p[5].observation.observed_at_ms-1,
                2=>p[5].activation_fence_ms=160000,
                3=>p[5].observation.run_id="another-run".into(),
                _=>p[5].observation.price=f64::NAN,
            }
            assert_ne!(build_response(100000,160000,180000,&p,&[]).response_bps.status,EvidenceStatus::Available);
        }
        let mut missing=full;missing.drain(0..4);
        assert_eq!(build_response(100000,160000,180000,&missing,&[]).response_bps.reason_codes,vec!["venue_price_endpoint_missing"]);
    }
    #[test]
    fn high_slot_coverage_does_not_hide_a_long_interior_gap() {
        let mut p=points(100000,3700000);p.drain(400..405);
        let out=build_response(100000,3700000,3720000,&p,&[]);
        assert!(out.native_slot_coverage.unwrap()>0.95);
        assert!(out.max_native_gap_ms.unwrap()>10000);
        assert_eq!(out.response_bps.reason_codes,vec!["venue_price_native_gap_over_10s"]);
    }
}
