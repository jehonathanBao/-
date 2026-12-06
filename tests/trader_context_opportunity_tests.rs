#![recursion_limit="512"]
#[path="support/trader_context_inputs.rs"]mod inputs;
use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::{structure::build_structure,opportunity::build_opportunity,types::*};
#[test]fn observed_geometry_and_progress_never_become_profit_forecast(){
 let mut i=inputs::input();i.frozen_zones=vec![inputs::zone("resistance",106.0,i.first_seen_at_ms-1)];
 let p=i.execution.as_mut().unwrap();p.market_validation.active_invalidation_boundary_usd=Some(98.0);
 let mut s=build_structure(&i);s.current_price=Metric::observed(100.0,"USD","monitor_btc_composite_mid",i.cutoff_ms,i.cutoff_ms,i.cutoff_ms);s.price_validation_status="accepted".into();
 let o=build_opportunity(&i,&s);assert_eq!(o.distance_to_opposing_zone.value,Some(6.0));assert_eq!(o.distance_to_invalidation.value,Some(2.0));assert_eq!(o.structural_ratio.value,Some(3.0));assert_eq!(o.cost_adjusted_distance.value,None);
 i.frozen_zones=vec![inputs::zone("resistance",110.0,i.first_seen_at_ms-1)];let mut s=build_structure(&i);s.current_price=Metric::observed(107.0,"USD","monitor_btc_composite_mid",i.cutoff_ms,i.cutoff_ms,i.cutoff_ms);s.price_validation_status="accepted".into();assert_eq!(build_opportunity(&i,&s).state,OpportunityState::AlreadyExtended);
}
#[test]fn missing_structure_and_invalidation_do_not_mean_unlimited_space(){let i=inputs::input();let s=build_structure(&i);let o=build_opportunity(&i,&s);assert_eq!(o.state,OpportunityState::InsufficientEvidence);assert_eq!(o.structural_ratio.value,None);}

#[test]fn status_priority_and_dynamic_buffer_are_the_existing_engine_operands(){
 let mut i=inputs::input();let p=i.execution.as_ref().unwrap();let v=&p.market_validation;
 assert_eq!(v.adverse_boundary_usd,Some(v.prior_low_usd.unwrap()*(1.0-v.follow_threshold_pct.unwrap()/100.0)));
 assert_eq!(v.reentry_boundary_usd,Some(v.prior_high_usd.unwrap()*(1.0-v.follow_threshold_pct.unwrap()/100.0)));
 assert_eq!(v.active_invalidation_boundary_usd,if v.breakout_observed{v.reentry_boundary_usd}else{v.adverse_boundary_usd});
 i.frozen_zones=vec![inputs::zone("resistance",110.0,i.first_seen_at_ms-1)];
 i.execution.as_mut().unwrap().market_validation.active_invalidation_boundary_usd=Some(98.0);
 let mut s=build_structure(&i);s.current_price=Metric::observed(107.0,"USD","monitor_btc_composite_mid",i.cutoff_ms,i.cutoff_ms,i.cutoff_ms);
 i.execution.as_mut().unwrap().market_validation.status="invalidated".into();assert_eq!(build_opportunity(&i,&s).state,OpportunityState::Invalidated);
 s.current_price.value=None;s.current_price.status=EvidenceStatus::Stale;assert_eq!(build_opportunity(&i,&s).state,OpportunityState::InsufficientEvidence);
}

#[test]fn first_seen_mark_price_is_not_comparable_with_composite_mid(){let mut i=inputs::input();i.first_seen_price.as_mut().unwrap().source="mark_price".into();i.frozen_zones=vec![inputs::zone("resistance",110.0,i.first_seen_at_ms-1)];i.execution.as_mut().unwrap().market_validation.active_invalidation_boundary_usd=Some(98.0);let s=build_structure(&i);let o=build_opportunity(&i,&s);assert_eq!(o.structural_ratio.value,None);assert_eq!(o.state,OpportunityState::InsufficientEvidence);}

#[test]fn current_opposing_zone_and_first_target_are_separate(){let mut i=inputs::input();i.frozen_zones=vec![inputs::zone("first_target",110.0,i.first_seen_at_ms-1),inputs::zone("next_target",120.0,i.first_seen_at_ms-1)];i.execution.as_mut().unwrap().market_validation.active_invalidation_boundary_usd=Some(98.0);let mut s=build_structure(&i);s.current_price=Metric::observed(115.0,"USD","monitor_btc_composite_mid",i.cutoff_ms,i.cutoff_ms,i.cutoff_ms);let o=build_opportunity(&i,&s);assert_eq!(o.progress_to_frozen_zone.value,Some(1.5));assert_eq!(o.distance_to_opposing_zone.value,Some(5.0));assert_eq!(o.structural_ratio.value,Some(5.0/17.0));assert_eq!(o.state,OpportunityState::AlreadyExtended);}
#[test]fn future_validation_or_future_price_cannot_support_current_context(){let mut i=inputs::input();i.frozen_zones=vec![inputs::zone("resistance",110.0,i.first_seen_at_ms-1)];i.execution.as_mut().unwrap().market_validation.latest_price_at_ms=Some(i.cutoff_ms+1);assert!(i.validate().is_err());let s=build_structure(&i);assert_eq!(build_opportunity(&i,&s).state,OpportunityState::InsufficientEvidence);}
