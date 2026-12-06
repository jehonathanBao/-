use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::{pressure::build_pressure,types::*};
fn price(at:i64,p:f64)->ClockedPrice {ClockedPrice{source:"composite_mid".into(),source_at_ms:at,received_at_ms:at,price:p}}
fn inputs()->ContextInputs {
 let mut i=ContextInputs::observation(2_000_000,"same-source",1_999_999).unwrap();
 i.flow=Some(WindowFlow{source:"binance_perp_execution".into(),venue:"binance".into(),market:"perp".into(),start_ms:1_939_999,end_ms:1_999_999,known_at_ms:2_000_000,buy_btc:80.0,sell_btc:20.0,buy_usd:8_000_000.0,sell_usd:2_000_000.0,coverage:1.0});
 i.window_start_price=Some(price(1_939_999,100_000.0));i.window_end_price=Some(price(1_999_999,100_100.0));i
}
#[test] fn actual_pressure_response_and_stable_divisor() {
 let p=build_pressure(&inputs());assert_eq!(p.net_notional_usd.value,Some(6_000_000.0));assert_eq!(p.imbalance.value,Some(0.6));
 assert!((p.price_move_bps.value.unwrap()-9.99500333).abs()<1e-6);assert!((p.response_per_million_net.value.unwrap()-1.66583388).abs()<1e-6);
 let mut i=inputs();i.window_end_price.as_mut().unwrap().price=99_900.0;
 let p=build_pressure(&i);assert!(p.aligned_response_bps.value.unwrap()<0.0);assert_eq!(p.interpretation,"weak_or_opposed_response");
 i.flow.as_mut().unwrap().sell_usd=8_000_000.0;let p=build_pressure(&i);assert_eq!(p.response_per_million_net.value,None);assert_eq!(p.aligned_response_bps.value,Some(0.0));
}
#[test] fn future_and_mismatched_price_cannot_become_response() {
 let mut i=inputs();i.window_end_price.as_mut().unwrap().received_at_ms=i.cutoff_ms+1;assert_eq!(build_pressure(&i).price_move_bps.value,None);
 let mut i=inputs();i.window_end_price.as_mut().unwrap().source="mark".into();assert_eq!(build_pressure(&i).price_move_bps.value,None);
}
#[test] fn causal_independent_baseline_and_unknown_are_not_success() {
 let mut i=inputs();assert_eq!(build_pressure(&i).baseline_percentile.status,EvidenceStatus::InsufficientSamples);
 for n in 0..200 {let mut f=i.flow.clone().unwrap();f.start_ms=1+n*60000;f.end_ms=f.start_ms+60000;f.known_at_ms=f.end_ms;i.baseline.push(PressureBaseline{start:price(f.start_ms,100_000.0),end:price(f.end_ms,100_050.0),flow:f});}
 // Most fixtures lie in the future: cannot magically meet sample minimum.
 assert_eq!(build_pressure(&i).baseline_percentile.value,None);
 let mut i=inputs();i.cutoff_ms=30_000_000;i.calculated_at_ms=i.cutoff_ms;i.source_known_at_ms=i.cutoff_ms;i.first_seen_at_ms=i.cutoff_ms;
 for n in 0..200 {let mut f=i.flow.clone().unwrap();f.start_ms=1+n*60000;f.end_ms=f.start_ms+60000;f.known_at_ms=f.end_ms;i.baseline.push(PressureBaseline{start:price(f.start_ms,100_000.0),end:price(f.end_ms,100_050.0),flow:f});}
 // These are after the assessed event window, so also cannot rewrite its baseline.
 assert_eq!(build_pressure(&i).baseline_percentile.value,None);
}

#[test] fn complete_prior_baseline_is_frozen_before_event_not_read_time() {
 let mut i=inputs();i.cutoff_ms=30_000_000;i.calculated_at_ms=i.cutoff_ms;i.source_at_ms=29_999_999;i.source_known_at_ms=i.cutoff_ms;i.first_seen_at_ms=i.cutoff_ms;
 let f=i.flow.as_mut().unwrap();f.start_ms=29_939_999;f.end_ms=29_999_999;f.known_at_ms=30_000_000;
 i.window_start_price=Some(price(29_939_999,100_000.0));i.window_end_price=Some(price(29_999_999,100_100.0));
 for n in 0..200 {let mut f=i.flow.clone().unwrap();f.start_ms=1+n*60000;f.end_ms=f.start_ms+60000;f.known_at_ms=f.end_ms;i.baseline.push(PressureBaseline{start:price(f.start_ms,100_000.0),end:price(f.end_ms,100_050.0),flow:f});}
 let p=build_pressure(&i);assert_eq!(p.baseline_samples,200);assert_eq!(p.baseline_percentile.value,Some(100.0));
 let mut future=i.baseline[0].clone();future.flow.start_ms=30_000_000;future.flow.end_ms=30_060_000;future.flow.known_at_ms=30_060_000;future.end.price=1_000_000.0;i.baseline.push(future);assert_eq!(build_pressure(&i).baseline_percentile.value,p.baseline_percentile.value);
 let duplicate=i.baseline[0].clone();i.baseline.push(duplicate);assert_eq!(build_pressure(&i).baseline_samples,200);
 for b in &mut i.baseline {b.start.source="mark_price".into();b.end.source="mark_price".into();}assert_eq!(build_pressure(&i).baseline_samples,0);
}
