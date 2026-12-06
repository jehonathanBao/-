#![recursion_limit = "512"]
#[path = "support/trader_context_inputs.rs"]
mod inputs;
use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::structure::build_structure;
#[test]
fn all_closed_ranges_enforce_coverage_gap_and_frozen_knowledge_boundaries() {
    for width in [300_000i64, 900_000, 3_600_000, 86_400_000] {
        let mut i=inputs::input();
        let freeze=i.execution.as_ref().unwrap().process.started_at_ms;
        let end=freeze.div_euclid(width)*width;
        let start=end-width;
        let count=width/2500;
        let kind=format!("closed_utc_{}s_sampled_high",width/1000);
        let full=(start..end).step_by(2500).map(|t|inputs::price(t,100.0)).collect::<Vec<_>>();
        i.prices=full.iter().enumerate().filter(|(n,_)| !(*n>=10&&(*n-10)%20==0)).map(|(_,p)|p.clone()).collect();
        let s=build_structure(&i);
        let quality=s.zones.iter().find(|z|z.kind==kind).unwrap().sampling.as_ref().unwrap();
        assert!((quality.coverage-0.95).abs()<1e-12);
        assert_eq!(quality.observed_samples as i64,count-count/20);
        i.prices.retain(|p|p.source_at_ms!=start+2500);
        assert!(!build_structure(&i).zones.iter().any(|z|z.kind==kind));
        i.prices=full.iter().filter(|p| ![10,11,12].contains(&((p.source_at_ms-start)/2500))).cloned().collect();
        assert_eq!(build_structure(&i).zones.iter().find(|z|z.kind==kind).unwrap().sampling.as_ref().unwrap().max_gap_ms,10000);
        i.prices.retain(|p|p.source_at_ms!=start+13*2500);
        assert!(!build_structure(&i).zones.iter().any(|z|z.kind==kind));
        i.prices=full;
        for p in &mut i.prices {p.received_at_ms=freeze+1;}
        assert!(!build_structure(&i).zones.iter().any(|z|z.kind==kind));
    }
}
#[test]
fn old_structure_without_sampling_deserializes_as_unknown() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::StructuralZone;
    let mut old=serde_json::to_value(inputs::zone("old",100.0,inputs::NOW-10000)).unwrap();
    old.as_object_mut().unwrap().remove("sampling");
    let z:StructuralZone=serde_json::from_value(old).unwrap();
    assert!(z.sampling.is_none());
}
#[test]
fn closed_ranges_expose_actual_sampling_quality_for_all_supported_windows() {
    for width in [300_000i64, 900_000, 3_600_000, 86_400_000] {
        let mut i = inputs::input();
        let freeze = i.execution.as_ref().unwrap().process.started_at_ms;
        let end = freeze.div_euclid(width) * width;
        i.prices = (end-width..end).step_by(2500).map(|t| inputs::price(t,100.0)).collect();
        i.prices.push(inputs::price(i.cutoff_ms,100.0));
        let output = serde_json::to_value(build_structure(&i)).unwrap();
        let kind = format!("closed_utc_{}s_sampled_high",width/1000);
        let z = output["zones"].as_array().unwrap().iter().find(|z|z["kind"]==kind).unwrap();
        assert_eq!(z["sampling"]["coverage"],1.0,"{kind}");
        assert_eq!(z["sampling"]["observedSamples"],width/2500);
        assert_eq!(z["sampling"]["maxGapMs"],2500);
        i.prices.retain(|p|p.source_at_ms<end-30000||p.source_at_ms>=end);
        assert!(!build_structure(&i).zones.iter().any(|z|z.kind==kind));
    }
}
#[test]
fn frozen_structure_does_not_chase_later_price_and_profile_is_not_invented() {
    let mut i = inputs::input();
    let at = i.first_seen_at_ms;
    i.frozen_zones
        .push(inputs::zone("closed_5m_high", 100_200.0, at - 1));
    i.prices.retain(|p| p.source_at_ms != i.cutoff_ms);
    i.prices.push(inputs::price(i.cutoff_ms, 101_000.0));
    let s = build_structure(&i);
    assert!(s.zones.iter().any(|z| z.upper_usd == 100_200.0));
    assert_eq!(s.volume_profile_status, "price_level_history_insufficient");
    assert_eq!(s.vwap.value, None);
    i.frozen_zones
        .push(inputs::zone("future", 999_999.0, i.cutoff_ms + 1));
    assert!(!build_structure(&i).zones.iter().any(|z| z.kind == "future"));
}
#[test]
fn stale_current_price_does_not_support_direction() {
    let mut i = inputs::input();
    i.prices = vec![inputs::price(i.cutoff_ms - 10001, 100.0)];
    let s = build_structure(&i);
    assert_eq!(s.current_price.value, None);
    assert_eq!(s.price_validation_status, "stale");
}

#[test]
fn closed_utc_ranges_require_real_complete_history_and_vwap_uses_execution_totals() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::*;
    let mut i = inputs::input();
    let freeze = i.execution.as_ref().unwrap().process.started_at_ms;
    let end = freeze.div_euclid(300000) * 300000;
    i.prices.extend(
        (end - 300000..end)
            .step_by(2500)
            .map(|t| inputs::price(t, if t == end - 300000 { 99.0 } else { 101.0 })),
    );
    let s = build_structure(&i);
    assert!(s
        .zones
        .iter()
        .any(|z| z.kind == "closed_utc_300s_sampled_high" && z.upper_usd == 101.0));
    i.prices.retain(|p| p.source_at_ms != end - 300000);
    i.prices
        .retain(|p| p.source_at_ms < end - 30000 || p.source_at_ms >= end);
    assert!(!build_structure(&i)
        .zones
        .iter()
        .any(|z| z.kind == "closed_utc_300s_sampled_high"));
    i.flow = Some(WindowFlow {
        source: "binance_perp".into(),
        venue: "binance".into(),
        market: "perp".into(),
        start_ms: i.cutoff_ms - 60000,
        end_ms: i.cutoff_ms,
        known_at_ms: i.cutoff_ms,
        buy_btc: 2.0,
        sell_btc: 1.0,
        buy_usd: 200.0,
        sell_usd: 110.0,
        coverage: 1.0,
    });
    assert_eq!(build_structure(&i).vwap.value, Some(310.0 / 3.0));
}

#[test]
fn late_prior_prices_cannot_be_backdated_as_known_at_first_seen() {
    let mut i = inputs::input();
    let freeze = i.execution.as_ref().unwrap().process.started_at_ms;
    i.prices = (freeze - 60000..freeze)
        .step_by(1000)
        .map(|t| {
            let mut p = inputs::price(t, 100.0);
            p.received_at_ms = i.first_seen_at_ms + 1;
            p
        })
        .collect();
    i.prices.push(inputs::price(i.cutoff_ms, 100.4));
    let s = build_structure(&i);
    assert!(
        !s.zones.iter().any(|z| z.kind.starts_with("prior_60s")),
        "later receipt was backdated into first-seen structure"
    );
    i.frozen_zones.push(
        btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::StructuralZone {
            sampling: None,
            kind: "frozen_before_known".into(),
            lower_usd: 100.0,
            upper_usd: 101.0,
            source: "monitor_btc_composite_mid".into(),
            source_at_ms: 100,
            known_at_ms: 300,
            frozen_at_ms: 200,
            window_sec: 60,
        },
    );
    assert!(!build_structure(&i)
        .zones
        .iter()
        .any(|z| z.kind == "frozen_before_known"));
}
#[test]
fn conflicting_same_timestamp_prices_are_order_independent_unknown() {
    let mut i = inputs::input();
    i.prices = vec![
        inputs::price(i.cutoff_ms, 100.0),
        inputs::price(i.cutoff_ms, 107.0),
    ];
    let a = build_structure(&i);
    i.prices.reverse();
    let b = build_structure(&i);
    assert_eq!(a.current_price.value, None);
    assert_eq!(b.current_price.value, None);
    assert_eq!(a.current_price.status,btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::types::EvidenceStatus::Conflicting);
}
#[test]
fn sorted_unique_and_reordered_duplicate_paths_produce_identical_structure() {
    let mut i = inputs::input();
    let expected = serde_json::to_value(build_structure(&i)).unwrap();
    i.prices.push(i.prices[0].clone());
    i.prices.reverse();
    assert_eq!(serde_json::to_value(build_structure(&i)).unwrap(), expected);
}
