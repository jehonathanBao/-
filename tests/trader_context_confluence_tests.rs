use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::{confluence::build_confluence,types::*};
fn flow(market:&str,buy:f64,sell:f64)->WindowFlow {WindowFlow{source:format!("binance_{market}"),venue:"binance".into(),market:market.into(),start_ms:100000,end_ms:160000,known_at_ms:160001,buy_btc:buy,sell_btc:sell,buy_usd:buy*100000.0,sell_usd:sell*100000.0,coverage:1.0}}
#[test]fn actual_spot_perp_conflict_and_missing_are_distinct(){let mut i=ContextInputs::observation(160002,"s",160000).unwrap();i.flow=Some(flow("perp",20.0,5.0));i.venues=vec![flow("perp",20.0,5.0),flow("spot",5.0,20.0)];let c=build_confluence(&i);assert_eq!(c.status,EvidenceStatus::Conflicting);assert!(!c.contradicting_evidence.is_empty());assert_eq!(c.lead_lag_status,"unknown");i.venues.pop();let c=build_confluence(&i);assert_ne!(c.status,EvidenceStatus::Available);assert!(c.missing_reasons.contains(&"aligned_spot_flow_missing".into()));}
#[test]fn incompatible_oi_units_and_late_flow_never_aggregate(){let mut i=ContextInputs::observation(160002,"s",160000).unwrap();i.flow=Some(flow("perp",20.0,5.0));i.oi=vec![Metric::observed(10.0,"BTC","binance_oi_quantity",160000,160001,160002),Metric::observed(1000000.0,"USD","okx_oi_notional",160000,160001,160002)];let mut late=flow("spot",20.0,5.0);late.known_at_ms=160003;i.venues=vec![late];let c=build_confluence(&i);assert_eq!(c.oi.value,None);assert_eq!(c.oi_sources.len(),2);assert!(c.sources.is_empty());assert_eq!(c.liquidation_sample_btc.value,None);assert!(c.funding.reason_codes.contains(&"funding_kind_and_period_not_preserved".into()));}

#[test]fn neutral_spot_is_not_directional_confirmation(){let mut i=ContextInputs::observation(160002,"s",160000).unwrap();i.flow=Some(flow("perp",20.0,5.0));i.venues=vec![flow("perp",20.0,5.0),flow("spot",10.0,10.0)];assert_ne!(build_confluence(&i).status,EvidenceStatus::Available);}

#[test]fn typed_funding_preserves_actual_period_and_causal_known_clock(){
 use btc_toxic_flow_monitor_rs::aggregated_funding::model::{aggregate,VenueSnapshot};
 let mut i=ContextInputs::observation(160002,"s",160000).unwrap();i.flow=Some(flow("perp",20.0,5.0));
 i.funding_observations.push(aggregate(&[VenueSnapshot{exchange:"binance".into(),rate:0.0001,interval_hours:4.0,oi_notional_usd:1e8,source_time_ms:159000,received_at_ms:159500,oi_time_ms:159000,next_funding_time_ms:1000000}],159900));
 let c=build_confluence(&i);assert_eq!(c.funding_details.len(),1);assert_eq!(c.funding_details[0].rate.value,Some(0.0001));assert_eq!(c.funding_details[0].interval_hours.value,Some(4.0));assert_eq!(c.funding_details[0].kind,"current_observation_settlement_unverified");assert_eq!(c.funding_details[0].rate.received_at_ms,Some(159900));
 i.funding_observations[0].observed_at_ms=160003;assert!(build_confluence(&i).funding_details.is_empty());
}
#[test]fn same_venue_same_window_last_price_basis_response_is_explicit(){
 let mut i=ContextInputs::observation(160002,"s",160000).unwrap();i.flow=Some(flow("perp",20.0,5.0));i.venues=vec![flow("perp",20.0,5.0)];i.venue_price_responses.push(("binance".into(),"perp".into(),Metric::observed(10.0,"bps","binance_perp_last_price_basis_not_mid",160000,160001,160002)));
 assert_eq!(build_confluence(&i).sources[0].price_response_bps.value,Some(10.0));i.venue_price_responses[0].0="okx".into();assert_eq!(build_confluence(&i).sources[0].price_response_bps.value,None);
}
