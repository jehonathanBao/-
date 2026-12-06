use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    impact_grade::{
        assess_contract_impact_episode, AssessmentStatus, ContractEventImpactGrade,
        ContractImpactEpisode, ImpactGradeEvidence, ImpactGradeState,
    },
    ContractWhaleRuntimeConfig,
};

fn episode(symbol: &str, notional: f64) -> ContractImpactEpisode {
    ContractImpactEpisode {
        episode_id: "materiality-policy-test".into(),
        symbol: symbol.into(),
        start_time_ms: 1_800_000_000_000,
        end_time_ms: 1_800_000_060_000,
        source_event_ids: vec!["materiality-source".into()],
        peak_window_volume_btc: 400.0,
        total_volume_btc: 400.0,
        total_notional_usd: notional,
        net_volume_btc: 20.0,
        unique_turnover_btc: None,
        unique_turnover_notional_usd: None,
        live_liquidation_btc: None,
        live_liquidation_notional_usd: None,
        peak_abs_price_move_pct: Some(0.2),
        peak_abs_oi_change_pct: Some(0.1),
        confirmed_sources: vec!["binance".into(), "bitfinex".into()],
        data_quality: 90,
        robust_percentile: Some(99.1),
        robust_z: Some(3.0),
        baseline_sample_count: 20_000,
        baseline_context: None,
        volume_basis: None,
    }
}

fn assess(
    value: &ContractImpactEpisode,
) -> btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::ContractEventImpactAssessment
{
    assess_contract_impact_episode(
        value,
        &ContractWhaleRuntimeConfig::default(),
        value.end_time_ms,
    )
}

#[test]
fn eth_and_btc_can_assign_different_grades_to_equal_dollar_flow() {
    assert_eq!(
        assess(&episode("ETH", 45_000_000.0)).grade,
        ContractEventImpactGrade::B
    );
    assert_eq!(
        assess(&episode("BTC", 45_000_000.0)).grade,
        ContractEventImpactGrade::C
    );
}

#[test]
fn changing_eth_policy_cannot_change_btc_grades_or_scores() {
    let original = ContractWhaleRuntimeConfig::default();
    let mut changed = original.clone();
    let eth = changed
        .impact_grade_v3
        .symbol_materiality
        .get_mut("ETH")
        .unwrap();
    eth.b_min_event_notional_usd = 60_000_000.0;
    eth.a_min_event_notional_usd = 180_000_000.0;
    eth.s_min_live_liquidation_notional_usd = 300_000_000.0;
    eth.s_min_unique_turnover_notional_usd = 1_000_000_000.0;
    for notional in [10_000_000.0, 60_000_000.0, 180_000_000.0, 1_500_000_000.0] {
        let mut value = episode("BTC", notional);
        value.robust_percentile = Some(99.99);
        value.robust_z = Some(8.0);
        value.peak_abs_price_move_pct = Some(2.5);
        value.unique_turnover_notional_usd = Some(notional);
        let before = assess_contract_impact_episode(&value, &original, value.end_time_ms);
        let after = assess_contract_impact_episode(&value, &changed, value.end_time_ms);
        assert_eq!(
            serde_json::to_value(before).unwrap(),
            serde_json::to_value(after).unwrap()
        );
    }
    let value = episode("ETH", 45_000_000.0);
    assert_eq!(
        assess_contract_impact_episode(&value, &original, value.end_time_ms).grade,
        ContractEventImpactGrade::B
    );
    assert_eq!(
        assess_contract_impact_episode(&value, &changed, value.end_time_ms).grade,
        ContractEventImpactGrade::C
    );
}

#[test]
fn eth_b_and_a_dollar_floors_are_inclusive_and_separate() {
    for (notional, grade) in [
        (39_999_999.0, ContractEventImpactGrade::C),
        (40_000_000.0, ContractEventImpactGrade::B),
    ] {
        assert_eq!(assess(&episode("ETH", notional)).grade, grade);
    }
    for (notional, grade) in [
        (119_999_999.0, ContractEventImpactGrade::B),
        (120_000_000.0, ContractEventImpactGrade::A),
    ] {
        let mut value = episode("ETH", notional);
        value.robust_percentile = Some(99.7);
        value.robust_z = Some(4.5);
        value.peak_abs_price_move_pct = Some(0.6);
        assert_eq!(assess(&value).grade, grade);
    }
}

#[test]
fn eth_native_units_never_use_btc_volume_or_hard_evidence_floors() {
    let mut value = episode("ETH", 10_000_000.0);
    value.total_volume_btc = 30_000.0;
    value.unique_turnover_btc = Some(25_000.0);
    value.live_liquidation_btc = Some(3_000.0);
    value.robust_percentile = Some(99.99);
    value.robust_z = Some(8.0);
    value.peak_abs_price_move_pct = Some(2.5);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::C);
}

#[test]
fn btc_native_unit_fallback_remains_available() {
    let mut value = episode("BTC", 10_000_000.0);
    value.total_volume_btc = 800.0;
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::B);
    value.total_volume_btc = 2_500.0;
    value.robust_percentile = Some(99.7);
    value.robust_z = Some(4.5);
    value.peak_abs_price_move_pct = Some(0.6);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::A);
    value.live_liquidation_btc = Some(2_500.0);
    value.robust_percentile = Some(99.99);
    value.peak_abs_price_move_pct = Some(2.5);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::S);
}

#[test]
fn eth_s_unique_turnover_uses_its_own_eight_hundred_million_floor() {
    let mut value = episode("ETH", 900_000_000.0);
    value.robust_percentile = Some(99.99);
    value.robust_z = Some(8.0);
    value.peak_abs_price_move_pct = Some(2.5);
    value.unique_turnover_notional_usd = Some(800_000_000.0);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::S);
    value.unique_turnover_notional_usd = Some(799_999_999.0);
    let below = assess(&value);
    assert_eq!(below.grade, ContractEventImpactGrade::A);
    assert_eq!(below.state, ImpactGradeState::Provisional);
    value.symbol = "BTC".into();
    value.unique_turnover_notional_usd = Some(800_000_000.0);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::A);
    assert_eq!(assess(&value).state, ImpactGradeState::Confirmed);
}

#[test]
fn eth_s_liquidation_floor_remains_two_hundred_fifty_million() {
    let mut value = episode("ETH", 300_000_000.0);
    value.robust_percentile = Some(99.99);
    value.robust_z = Some(8.0);
    value.peak_abs_price_move_pct = Some(2.5);
    value.live_liquidation_notional_usd = Some(250_000_000.0);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::S);
    value.live_liquidation_notional_usd = Some(249_999_999.0);
    assert_eq!(assess(&value).grade, ContractEventImpactGrade::A);
}

#[test]
fn market_score_uses_symbol_specific_hard_evidence_normalization() {
    let mut value = episode("ETH", 400_000_000.0);
    value.unique_turnover_notional_usd = Some(400_000_000.0);
    assert!((assess(&value).evidence.market_impact_score.unwrap() - 28.5).abs() < 1e-9);
    value.symbol = "BTC".into();
    assert!((assess(&value).evidence.market_impact_score.unwrap() - 25.0).abs() < 1e-9);
}

#[test]
fn large_eth_event_below_historical_percentile_reports_only_that_c_failure() {
    let mut value = episode("ETH", 443_000_000.0);
    value.robust_percentile = Some(97.98);
    value.robust_z = Some(2.60);
    value.peak_abs_price_move_pct = Some(0.47);
    let result = assess(&value);
    assert_eq!(result.grade, ContractEventImpactGrade::C);
    let failures: Vec<_> = result
        .reason_codes
        .iter()
        .filter(|code| code.starts_with("c_"))
        .map(String::as_str)
        .collect();
    assert_eq!(failures, vec!["c_below_percentile_floor"]);
}

#[test]
fn c_reasons_report_each_failed_requirement_without_inventing_a_money_failure() {
    let mut value = episode("ETH", 45_000_000.0);
    value.robust_z = Some(2.0);
    value.peak_abs_price_move_pct = Some(0.1);
    let result = assess(&value);
    assert!(result
        .reason_codes
        .iter()
        .any(|code| code == "c_below_robust_z_floor"));
    assert!(result
        .reason_codes
        .iter()
        .any(|code| code == "c_price_confirmation_missing"));
    assert!(!result
        .reason_codes
        .iter()
        .any(|code| code == "c_below_materiality_floor"));
    assert!(!result
        .reason_codes
        .iter()
        .any(|code| code == "c_below_percentile_floor"));
}

#[test]
fn directional_confirmation_does_not_report_missing_price_confirmation() {
    let mut value = episode("ETH", 30_000_000.0);
    value.robust_percentile = Some(99.8);
    value.robust_z = Some(8.0);
    value.net_volume_btc = 240.0;
    value.peak_abs_price_move_pct = Some(0.01);
    let result = assess(&value);
    assert_eq!(result.grade, ContractEventImpactGrade::C);
    assert!(result
        .reason_codes
        .iter()
        .any(|code| code == "c_below_materiality_floor"));
    assert!(!result
        .reason_codes
        .iter()
        .any(|code| code == "c_price_confirmation_missing"));
}

#[test]
fn policy_evidence_records_resolved_symbol_thresholds_and_current_amount() {
    let evidence = serde_json::to_value(assess(&episode("eth", 45_000_000.0)).evidence).unwrap();
    let policy = &evidence["materialityPolicy"];
    assert_eq!(policy["policyVersion"], "symbol_materiality_v1");
    assert_eq!(policy["symbol"], "ETH");
    assert_eq!(policy["bMinEventNotionalUsd"], 40_000_000.0);
    assert_eq!(policy["aMinEventNotionalUsd"], 120_000_000.0);
    assert_eq!(policy["sMinLiveLiquidationNotionalUsd"], 250_000_000.0);
    assert_eq!(policy["sMinUniqueTurnoverNotionalUsd"], 800_000_000.0);
    assert_eq!(policy["totalNotionalUsd"], 45_000_000.0);
    assert_eq!(policy["nativeBtcFallback"], false);
    assert_eq!(
        assess(&episode("ETH", 45_000_000.0)).grade_version,
        "cwm_impact_v3_5"
    );
}

#[test]
fn legacy_evidence_without_materiality_policy_still_deserializes() {
    let mut old = serde_json::to_value(assess(&episode("BTC", 60_000_000.0)).evidence).unwrap();
    old.as_object_mut().unwrap().remove("materialityPolicy");
    let parsed: ImpactGradeEvidence = serde_json::from_value(old).unwrap();
    let serialized = serde_json::to_value(parsed).unwrap();
    assert!(serialized["materialityPolicy"].is_null());
}

#[test]
fn missing_quality_is_still_unrated_and_policy_evidence_remains_json_safe() {
    let mut value = episode("ETH", f64::NAN);
    value.data_quality = 10;
    let result = assess(&value);
    assert_eq!(result.status, AssessmentStatus::EvidenceMissing);
    assert_eq!(result.state, ImpactGradeState::EvidenceInsufficient);
    let evidence = serde_json::to_value(&result.evidence).unwrap();
    assert!(evidence["materialityPolicy"]["totalNotionalUsd"].is_null());
    assert_eq!(evidence["materialityPolicy"]["symbol"], "ETH");
}

fn signal() -> btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":"policy-signal", "ts":1800000060000_i64, "symbol":"ETH", "windowSec":60,
        "signalType":"aggressive_buy", "direction":"buy", "severity":"high",
        "score":90, "totalVolumeBtc":400.0, "netVolumeBtc":20.0,
        "totalNotionalUsd":45000000.0, "dominance":0.05, "priceMovePct":0.2,
        "mainExchange":"binance", "exchanges":[], "dataQuality":90,
        "discordEligible":true, "discordSent":false, "discordReason":"event_tape_visible",
        "finalResult":"test", "readOnly":true, "analysisOnly":true, "executionEnabled":false
    }))
    .unwrap()
}

#[test]
fn canonical_assessment_carries_exact_policy_to_signal_payload_without_changing_delivery() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::apply_impact_assessment_to_signal;
    let mut signal = signal();
    let result = assess(&episode("ETH", 45_000_000.0));
    apply_impact_assessment_to_signal(&mut signal, &result);
    let payload = serde_json::to_value(&signal).unwrap();
    assert_eq!(
        payload["impactEvidence"],
        serde_json::to_value(&result.evidence).unwrap()
    );
    assert_eq!(
        payload["impactEvidence"]["materialityPolicy"]["bMinEventNotionalUsd"],
        40_000_000.0
    );
    assert_eq!(payload["impactLevel"], "B");
    assert!(!signal.discord_sent);
    assert!(signal.discord_eligible);
    assert_eq!(signal.discord_reason, "event_tape_visible");
}

#[test]
fn unrated_assessment_retains_actual_policy_and_full_missing_evidence_reasons() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::apply_impact_assessment_to_signal;
    let mut signal = signal();
    let mut value = episode("ETH", 45_000_000.0);
    value.peak_abs_price_move_pct = None;
    let result = assess(&value);
    assert_eq!(result.status, AssessmentStatus::EvidenceMissing);
    apply_impact_assessment_to_signal(&mut signal, &result);
    let payload = serde_json::to_value(&signal).unwrap();
    assert_eq!(payload["impactLevel"], "UNRATED");
    assert_eq!(
        payload["impactEvidence"],
        serde_json::to_value(&result.evidence).unwrap()
    );
    assert_eq!(signal.impact_reason_codes, result.reason_codes);
    assert!(signal
        .impact_reason_codes
        .iter()
        .any(|code| code == "price_response_missing"));
}

#[test]
fn unavailable_assessment_clears_previously_resolved_policy() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::{
        apply_impact_assessment_to_signal, apply_unavailable_impact_assessment_to_signal,
    };
    let mut signal = signal();
    apply_impact_assessment_to_signal(&mut signal, &assess(&episode("ETH", 45_000_000.0)));
    apply_unavailable_impact_assessment_to_signal(
        &mut signal,
        "cwm_impact_v3_5",
        "v3_assessment_unavailable",
    );
    let payload = serde_json::to_value(signal).unwrap();
    assert_eq!(payload["impactLevel"], "UNRATED");
    assert!(payload.get("impactEvidence").is_none());
}

#[test]
fn final_event_keeps_real_unrated_evidence_in_top_level_and_source_signal() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::impact_grade::apply_impact_assessment_to_signal,
        core_event::final_store::final_event_store::FinalEvent,
    };
    let mut signal = signal();
    let mut value = episode("ETH", 45_000_000.0);
    value.peak_abs_price_move_pct = None;
    let result = assess(&value);
    apply_impact_assessment_to_signal(&mut signal, &result);
    let event = FinalEvent::from_contract_signal(&signal);
    assert_eq!(event.impact_grade, "UNRATED");
    assert_eq!(event.assessment_status, "evidence_missing");
    assert_eq!(event.impact_reason_codes, result.reason_codes);
    let expected = serde_json::to_value(&result.evidence).unwrap();
    assert_eq!(event.impact_evidence, Some(expected.clone()));
    assert_eq!(
        serde_json::to_value(&event.source_signal).unwrap()["impactEvidence"],
        expected
    );
    assert!(!event.source_signal.discord_sent);
}

#[test]
fn final_event_does_not_restore_stale_evidence_from_a_rejected_grade() {
    use btc_toxic_flow_monitor_rs::{
        contract_whale_monitor::impact_grade::apply_impact_assessment_to_signal,
        core_event::final_store::final_event_store::FinalEvent,
    };
    let mut signal = signal();
    apply_impact_assessment_to_signal(&mut signal, &assess(&episode("ETH", 45_000_000.0)));
    signal.impact_level = Some("STALE".into());
    let event = FinalEvent::from_contract_signal(&signal);
    assert_eq!(event.impact_grade, "UNRATED");
    assert!(event.impact_evidence.is_none());
    assert!(event.source_signal.impact_evidence.is_none());
}
