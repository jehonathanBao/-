use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_gate::impact_grade_v3_discord_eligible;
use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_baseline::{
    build_robust_impact_baseline, score_event_impact, ImpactBaselineKey,
};
use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_episode::{
    aggregate_shock_episodes, ImpactBucketContribution, ImpactEventFragment,
};
use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::{
    assess_contract_impact_episode, AssessmentStatus, ContractEventImpactGrade,
    ContractImpactEpisode, ImpactGradeState,
};
use btc_toxic_flow_monitor_rs::contract_whale_monitor::ContractWhaleRuntimeConfig;

fn base_episode() -> ContractImpactEpisode {
    ContractImpactEpisode {
        episode_id: "episode-test".to_string(),
        symbol: "BTC".to_string(),
        start_time_ms: 1_700_000_000_000,
        end_time_ms: 1_700_000_060_000,
        source_event_ids: vec!["source-test".to_string()],
        peak_window_volume_btc: 975.407,
        total_volume_btc: 975.407,
        total_notional_usd: 62_540_360.75,
        net_volume_btc: 537.175,
        unique_turnover_btc: None,
        unique_turnover_notional_usd: None,
        live_liquidation_btc: None,
        live_liquidation_notional_usd: None,
        peak_abs_price_move_pct: Some(0.2077),
        peak_abs_oi_change_pct: Some(0.1425),
        confirmed_sources: vec!["binance".to_string(), "bitfinex".to_string()],
        data_quality: 85,
        robust_percentile: Some(99.5),
        robust_z: Some(4.5),
        baseline_sample_count: 20_000,
        baseline_context: None,
        volume_basis: None,
    }
}

#[test]
fn explanation_saves_exact_inputs_and_only_missing_a_z_for_material_b() {
    let config = ContractWhaleRuntimeConfig::default();
    let mut episode = base_episode();
    episode.total_volume_btc = 2_000.0;
    episode.total_notional_usd = 160_000_000.0;
    episode.net_volume_btc = 900.0;
    episode.robust_percentile = Some(99.7);
    episode.robust_z = Some(3.9);
    episode.peak_abs_price_move_pct = Some(0.8);
    let assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    assert_eq!(assessment.grade, ContractEventImpactGrade::B);
    let evidence = serde_json::to_value(&assessment.evidence).unwrap();
    assert_eq!(evidence["assessmentInputs"]["totalVolumeNative"], 2_000.0);
    assert_eq!(evidence["assessmentInputs"]["netVolumeNative"], 900.0);
    assert_eq!(
        evidence["assessmentInputs"]["episodeStartMs"],
        episode.start_time_ms
    );
    assert_eq!(
        evidence["assessmentInputs"]["volumeBasis"],
        serde_json::Value::Null
    );
    assert_eq!(evidence["nextTierMissing"]["grade"], "A");
    let missing = evidence["nextTierMissing"]["checks"]
        .as_array()
        .expect("saved missing gates");
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0]["code"], "robust_z");
    assert_eq!(missing[0]["actual"], 3.9);
    assert_eq!(missing[0]["threshold"], 4.0);
}

#[test]
fn explanation_keeps_direction_or_and_unknown_price_evidence_distinct() {
    let config = ContractWhaleRuntimeConfig::default();
    let mut episode = base_episode();
    episode.total_volume_btc = 3_000.0;
    episode.total_notional_usd = 160_000_000.0;
    episode.net_volume_btc = 1_800.0;
    episode.robust_percentile = Some(99.7);
    episode.robust_z = Some(5.0);
    episode.peak_abs_price_move_pct = Some(0.01);
    let assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    assert_eq!(assessment.grade, ContractEventImpactGrade::A);
    let evidence = serde_json::to_value(&assessment.evidence).unwrap();
    let checks = evidence["gradeChecks"][1]["checks"]
        .as_array()
        .expect("saved A checks");
    let price = checks
        .iter()
        .find(|check| check["code"] == "price_or_directional_flow")
        .unwrap();
    assert_eq!(price["passed"], true);
    assert!(price["basis"].as_str().unwrap().contains("directional"));
    assert_eq!(
        evidence["assessmentInputs"]["directionalFlowScoreThreshold"],
        80.0
    );
    assert_eq!(evidence["assessmentInputs"]["netDominanceRatio"], 0.6);
    assert_eq!(evidence["assessmentInputs"]["netDominanceThreshold"], 0.3);
    episode.peak_abs_price_move_pct = None;
    let missing = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    assert_eq!(missing.state, ImpactGradeState::EvidenceInsufficient);
    let evidence = serde_json::to_value(&missing.evidence).unwrap();
    assert_eq!(evidence["gradeChecks"][1]["eligible"], false);
    assert_eq!(evidence["nextTierMissing"], serde_json::Value::Null);
    let checks = evidence["gradeChecks"][1]["checks"].as_array().unwrap();
    assert_eq!(
        checks
            .iter()
            .find(|c| c["code"] == "price_response_present")
            .unwrap()["passed"],
        serde_json::Value::Null
    );
}

#[test]
fn explanation_reports_fourteen_day_hourly_tail_capacity_without_relaxing_confirmation() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::ImpactBaselineContext;
    let mut config = ContractWhaleRuntimeConfig::default();
    config.retention.flow_1s_days = 14;
    let mut episode = base_episode();
    episode.baseline_context = Some(ImpactBaselineContext {
        window_sec: 3600,
        threshold_profile: "test".into(),
        required_samples: 168,
        lookback_from_ms: episode.start_time_ms - 14 * 86_400_000,
        lookback_to_ms: episode.start_time_ms - 1,
        policy_version: "test".into(),
    });
    episode.baseline_sample_count = 336;
    let assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    assert_eq!(assessment.grade, ContractEventImpactGrade::B);
    assert_eq!(assessment.state, ImpactGradeState::Provisional);
    let evidence = serde_json::to_value(&assessment.evidence).unwrap();
    assert_eq!(evidence["tailSupport"]["maxWindowSamples"], 336);
    assert_eq!(
        evidence["tailSupport"]["tiers"][0]["targetTailSamples"],
        500
    );
    assert_eq!(evidence["tailSupport"]["tiers"][0]["reachable"], false);
    assert_eq!(
        evidence["tailSupport"]["tiers"][0]["reasonCode"],
        "tail_target_exceeds_retained_window_capacity"
    );
}

#[test]
fn explanation_native_usd_alternatives_and_old_json_keep_exact_policy() {
    let config = ContractWhaleRuntimeConfig::default();
    for (symbol, volume, usd, expected) in [
        ("BTC", 3000.0, 1_000_000.0, ContractEventImpactGrade::A),
        ("BTC", 100.0, 160_000_000.0, ContractEventImpactGrade::A),
        ("ETH", 100_000.0, 1_000_000.0, ContractEventImpactGrade::C),
        ("ETH", 100.0, 120_000_000.0, ContractEventImpactGrade::A),
    ] {
        let mut episode = base_episode();
        episode.symbol = symbol.into();
        episode.total_volume_btc = volume;
        episode.total_notional_usd = usd;
        episode.net_volume_btc = 0.0;
        episode.robust_percentile = Some(99.7);
        episode.robust_z = Some(5.0);
        episode.peak_abs_price_move_pct = Some(0.8);
        let assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        assert_eq!(assessment.grade, expected, "{symbol}, {volume}, {usd}");
        let json = serde_json::to_value(&assessment.evidence).unwrap();
        assert_eq!(json["assessmentInputs"]["nativeUnit"], symbol);
        assert_eq!(
            json["materialityPolicy"]["aMinEventVolumeNative"],
            if symbol == "BTC" {
                serde_json::json!(2500.0)
            } else {
                serde_json::Value::Null
            }
        );
        let checks = json["gradeChecks"][1]["checks"].as_array().unwrap();
        let money = checks
            .iter()
            .find(|c| c["code"] == "materiality_or")
            .unwrap();
        assert_eq!(money["passed"], expected == ContractEventImpactGrade::A);
        assert_eq!(json["assessmentInputs"]["totalNotionalUsd"], usd);
        assert_eq!(
            money["basis"],
            if expected == ContractEventImpactGrade::C {
                "neither"
            } else if symbol == "BTC" && volume >= 2500.0 {
                "native_btc"
            } else {
                "usd"
            }
        );
    }
    let mut legacy =
        serde_json::to_value(assess_contract_impact_episode(&base_episode(), &config, 0).evidence)
            .unwrap();
    for field in [
        "assessmentInputs",
        "gradeChecks",
        "nextTierMissing",
        "tailSupport",
        "shadowAssessment",
    ] {
        legacy.as_object_mut().unwrap().remove(field);
    }
    let old: btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::ImpactGradeEvidence =
        serde_json::from_value(legacy).unwrap();
    assert!(old.assessment_inputs.is_none());
    assert!(old.grade_checks.is_none());
    assert!(old.tail_support.is_none());
    assert!(old.shadow_assessment.is_none());
}

#[test]
fn rating_policy_extreme_rank_without_tail_support_is_provisional() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::{
        ImpactBaselineContext, IMPACT_BASELINE_POLICY_VERSION,
    };
    for (window, threshold, expected) in [
        (3600, 500, ContractEventImpactGrade::B),
        (900, 1000, ContractEventImpactGrade::A),
        (300, 10000, ContractEventImpactGrade::S),
    ] {
        let config = ContractWhaleRuntimeConfig::default();
        let mut episode = base_episode();
        episode.baseline_context = Some(ImpactBaselineContext {
            window_sec: window,
            threshold_profile: config.threshold_profile_resolution().profile_name,
            required_samples: config
                .impact_grade_v3
                .baseline_min_samples_for_window(window),
            lookback_from_ms: episode.start_time_ms - 14 * 86_400_000,
            lookback_to_ms: episode.start_time_ms - 1,
            policy_version: IMPACT_BASELINE_POLICY_VERSION.into(),
        });
        if expected != ContractEventImpactGrade::B {
            episode.total_volume_btc = 3000.0;
            episode.total_notional_usd = 300_000_000.0;
            episode.peak_abs_price_move_pct = Some(0.7);
            episode.robust_percentile = Some(99.7);
            episode.robust_z = Some(5.0);
        }
        if expected == ContractEventImpactGrade::S {
            episode.live_liquidation_btc = Some(2500.0);
            episode.live_liquidation_notional_usd = Some(250_000_000.0);
            episode.peak_abs_price_move_pct = Some(2.0);
            episode.robust_percentile = Some(100.0);
        }
        episode.baseline_sample_count = threshold - 1;
        let initial = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        assert_eq!(initial.grade, expected);
        assert_eq!(
            initial.state,
            ImpactGradeState::Provisional,
            "window={window}"
        );
        assert!(!impact_grade_v3_discord_eligible(&initial));
        assert!(initial
            .reason_codes
            .iter()
            .any(|r| r == "tail_sample_support_insufficient"));
        assert_eq!(initial.evidence.tail_required_samples, Some(threshold));
        episode.baseline_sample_count = threshold;
        let mature = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        assert_eq!(mature.grade, expected);
        assert_eq!(mature.state, ImpactGradeState::Confirmed, "window={window}");
    }
}

#[test]
fn rating_policy_requirements_are_fixed_reachable_and_respect_boundaries() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::impact_grade::{
        ImpactBaselineContext, IMPACT_BASELINE_POLICY_VERSION,
    };
    let config = ContractWhaleRuntimeConfig::default();
    assert!(config
        .impact_grade_v3
        .validate_baseline_capacity(14)
        .is_ok());
    assert!(config
        .impact_grade_v3
        .validate_baseline_capacity(3)
        .is_err());
    for (window, required) in [
        (5, 10000),
        (15, 10000),
        (60, 10000),
        (300, 2016),
        (900, 672),
        (3600, 168),
    ] {
        assert_eq!(
            config
                .impact_grade_v3
                .baseline_min_samples_for_window(window),
            required
        );
        let mut value = base_episode();
        value.total_volume_btc = 10.0;
        value.total_notional_usd = 1_000_000.0;
        value.net_volume_btc = 2.0;
        value.robust_percentile = Some(50.0);
        value.robust_z = Some(0.0);
        value.baseline_context = Some(ImpactBaselineContext {
            window_sec: window,
            threshold_profile: "test".into(),
            required_samples: required,
            lookback_from_ms: 0,
            lookback_to_ms: value.start_time_ms - 1,
            policy_version: IMPACT_BASELINE_POLICY_VERSION.into(),
        });
        value.baseline_sample_count = required - 1;
        let missing = assess_contract_impact_episode(&value, &config, value.end_time_ms);
        assert_eq!(missing.state, ImpactGradeState::EvidenceInsufficient);
        assert_eq!(missing.evidence.baseline_sample_count, required - 1);
        value.baseline_sample_count = required;
        let ready = assess_contract_impact_episode(&value, &config, value.end_time_ms);
        assert_eq!(ready.grade, ContractEventImpactGrade::C);
        assert_eq!(ready.state, ImpactGradeState::Confirmed);
        value.peak_abs_price_move_pct = None;
        let missing_price = assess_contract_impact_episode(&value, &config, value.end_time_ms);
        assert_eq!(missing_price.status, AssessmentStatus::EvidenceMissing);
    }
}

#[test]
fn impact_grade_configuration_rejects_non_monotonic_or_missing_hard_evidence() {
    let default = ContractWhaleRuntimeConfig::default().impact_grade_v3;
    assert!(default.validate().is_ok());

    let mut too_few_samples = default.clone();
    too_few_samples.baseline_min_samples = 1;
    assert!(too_few_samples.validate().is_err());

    let mut inverted_price_floor = default.clone();
    inverted_price_floor.b.min_abs_price_move_pct = inverted_price_floor.a.min_abs_price_move_pct;
    assert!(inverted_price_floor.validate().is_err());

    let mut no_s_hard_evidence = default;
    no_s_hard_evidence.s.min_live_liquidation_btc = None;
    no_s_hard_evidence.s.min_live_liquidation_notional_usd = None;
    no_s_hard_evidence.s.min_unique_turnover_btc = None;
    no_s_hard_evidence.s.min_unique_turnover_notional_usd = None;
    assert!(no_s_hard_evidence.validate().is_err());
}

#[test]
fn ordinary_relative_burst_without_liquidation_or_turnover_is_never_s() {
    let assessment = assess_contract_impact_episode(
        &base_episode(),
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_ne!(assessment.grade, ContractEventImpactGrade::S);
    assert!(assessment
        .reason_codes
        .iter()
        .any(|reason| reason == "s_hard_evidence_missing"));
}

#[test]
fn missing_live_liquidation_and_unique_turnover_fail_s_closed() {
    let mut episode = base_episode();
    episode.total_volume_btc = 25_000.0;
    episode.total_notional_usd = 1_500_000_000.0;
    episode.peak_abs_price_move_pct = Some(3.0);
    episode.robust_percentile = Some(99.99);
    episode.robust_z = Some(8.0);

    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_ne!(assessment.grade, ContractEventImpactGrade::S);
    assert_ne!(assessment.state, ImpactGradeState::Confirmed);
}

#[test]
fn extreme_live_liquidation_confirms_s() {
    let mut episode = base_episode();
    episode.total_volume_btc = 8_000.0;
    episode.total_notional_usd = 500_000_000.0;
    episode.live_liquidation_btc = Some(2_500.0);
    episode.live_liquidation_notional_usd = Some(250_000_000.0);
    episode.peak_abs_price_move_pct = Some(2.0);
    episode.robust_percentile = Some(99.95);
    episode.robust_z = Some(6.0);

    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_eq!(assessment.grade, ContractEventImpactGrade::S);
    assert_eq!(assessment.state, ImpactGradeState::Confirmed);
    assert!(assessment
        .reason_codes
        .iter()
        .any(|reason| reason == "s_live_liquidation_extreme"));
}

#[test]
fn extraordinary_unique_turnover_confirms_s() {
    let mut episode = base_episode();
    episode.total_volume_btc = 25_000.0;
    episode.total_notional_usd = 1_500_000_000.0;
    episode.unique_turnover_btc = Some(20_000.0);
    episode.unique_turnover_notional_usd = Some(1_000_000_000.0);
    episode.peak_abs_price_move_pct = Some(2.5);
    episode.robust_percentile = Some(99.99);
    episode.robust_z = Some(7.0);

    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_eq!(assessment.grade, ContractEventImpactGrade::S);
    assert_eq!(assessment.state, ImpactGradeState::Confirmed);
    assert!(assessment
        .reason_codes
        .iter()
        .any(|reason| reason == "s_unique_turnover_extreme"));
}

#[test]
fn major_non_systemic_event_can_be_a() {
    let mut episode = base_episode();
    episode.total_volume_btc = 3_000.0;
    episode.total_notional_usd = 190_000_000.0;
    episode.peak_abs_price_move_pct = Some(0.6);
    episode.robust_percentile = Some(99.5);
    episode.robust_z = Some(4.1);

    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_eq!(assessment.grade, ContractEventImpactGrade::A);
    assert_eq!(assessment.state, ImpactGradeState::Confirmed);
}

#[test]
fn single_source_major_event_is_not_confirmed_a() {
    let mut episode = base_episode();
    episode.confirmed_sources = vec!["binance".to_string()];
    episode.total_volume_btc = 3_000.0;
    episode.total_notional_usd = 190_000_000.0;
    episode.peak_abs_price_move_pct = Some(0.6);
    episode.robust_percentile = Some(99.5);
    episode.robust_z = Some(4.1);

    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_ne!(assessment.grade, ContractEventImpactGrade::A);
}

#[test]
fn insufficient_baseline_is_evidence_insufficient_and_not_s() {
    let mut episode = base_episode();
    episode.baseline_sample_count = 10;
    episode.robust_percentile = None;
    episode.robust_z = None;
    episode.unique_turnover_btc = Some(50_000.0);
    episode.unique_turnover_notional_usd = Some(2_000_000_000.0);
    episode.peak_abs_price_move_pct = Some(4.0);

    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_ne!(assessment.grade, ContractEventImpactGrade::S);
    assert_eq!(assessment.state, ImpactGradeState::EvidenceInsufficient);
}

#[test]
fn robust_baseline_ignores_non_positive_and_rejects_zero_mad() {
    let key = ImpactBaselineKey {
        symbol: "BTC".to_string(),
        window_sec: 3600,
        threshold_profile: "binance_bitfinex".to_string(),
    };
    assert!(build_robust_impact_baseline(key.clone(), [0.0, -1.0, 1.0, 1.0], 2).is_none());
    assert!(build_robust_impact_baseline(key, [1.0; 10], 2).is_none());
}

#[test]
fn robust_baseline_score_is_stable_when_one_outlier_is_added() {
    let key = ImpactBaselineKey {
        symbol: "BTC".to_string(),
        window_sec: 3600,
        threshold_profile: "binance_bitfinex".to_string(),
    };
    let base: Vec<f64> = (1..=10_000).map(|value| value as f64).collect();
    let baseline = build_robust_impact_baseline(key.clone(), base.clone(), 10_000).unwrap();
    let with_outlier =
        build_robust_impact_baseline(key, base.into_iter().chain([1_000_000_000.0]), 10_000)
            .unwrap();
    let first = score_event_impact(50_000.0, &baseline).unwrap();
    let second = score_event_impact(50_000.0, &with_outlier).unwrap();
    assert!((first.robust_z - second.robust_z).abs() < 0.02);
    assert!((first.percentile - second.percentile).abs() < 0.02);
}

#[test]
fn adjacent_fragments_merge_and_overlapping_buckets_are_counted_once() {
    let fragment = |event_id: &str, start_time_ms: i64| ImpactEventFragment {
        event_id: event_id.to_string(),
        symbol: "BTC".to_string(),
        start_time_ms,
        end_time_ms: start_time_ms + 60_000,
        total_volume_btc: 999.0,
        total_notional_usd: 99_000_000.0,
        net_volume_btc: 100.0,
        unique_turnover_btc: Some(100.0),
        unique_turnover_notional_usd: Some(10_000_000.0),
        live_liquidation_btc: None,
        live_liquidation_notional_usd: None,
        peak_abs_price_move_pct: Some(0.4),
        peak_abs_oi_change_pct: Some(0.2),
        confirmed_sources: vec!["binance".to_string()],
        data_quality: 90,
        robust_percentile: Some(99.0),
        robust_z: Some(3.0),
        baseline_sample_count: 20_000,
        anchor_price: Some(100_000.0),
        flow_buckets: vec![ImpactBucketContribution {
            identity: "bucket-1".to_string(),
            source: "binance".to_string(),
            volume_btc: 500.0,
            net_volume_btc: Some(100.0),
            notional_usd: 50_000_000.0,
        }],
        liquidation_buckets: Vec::new(),
    };
    let episodes =
        aggregate_shock_episodes(vec![fragment("e1", 1_000), fragment("e2", 30_000)], 900);
    assert_eq!(episodes.len(), 1);
    assert_eq!(episodes[0].source_event_ids, vec!["e1", "e2"]);
    assert_eq!(episodes[0].peak_window_volume_btc, 999.0);
    assert_eq!(episodes[0].total_volume_btc, 500.0);
    assert_eq!(
        episodes[0].volume_basis.as_deref(),
        Some("raw_deduplicated")
    );
    assert_eq!(episodes[0].unique_turnover_btc, Some(100.0));
    assert_eq!(episodes[0].unique_turnover_notional_usd, Some(10_000_000.0));
    assert_eq!(episodes[0].data_quality, 90);
    assert!(episodes[0].robust_percentile.is_none());
    assert!(episodes[0].robust_z.is_none());
    assert!(episodes[0].episode_id.starts_with("episode-"));

    let mut fallback_first = fragment("fallback-1", 1_000);
    fallback_first.flow_buckets.clear();
    fallback_first.live_liquidation_btc = Some(120.0);
    let mut fallback_second = fragment("fallback-2", 30_000);
    fallback_second.flow_buckets.clear();
    fallback_second.live_liquidation_btc = Some(90.0);
    let fallback_episode =
        aggregate_shock_episodes(vec![fallback_first.clone(), fallback_second.clone()], 900)
            .remove(0);
    assert_eq!(fallback_episode.total_volume_btc, 999.0);
    assert_eq!(
        fallback_episode.volume_basis.as_deref(),
        Some("peak_fallback")
    );
    assert_eq!(fallback_episode.unique_turnover_btc, Some(100.0));
    assert_eq!(fallback_episode.live_liquidation_btc, Some(120.0));

    fallback_second.flow_buckets = fragment("raw-2", 30_000).flow_buckets;
    let partial_raw_episode =
        aggregate_shock_episodes(vec![fallback_first, fallback_second], 900).remove(0);
    assert_eq!(partial_raw_episode.total_volume_btc, 500.0);
    assert_eq!(
        partial_raw_episode.volume_basis.as_deref(),
        Some("raw_deduplicated")
    );
    assert_eq!(partial_raw_episode.unique_turnover_btc, Some(100.0));
}

#[test]
fn adjacent_opposite_flow_fragments_start_separate_episodes() {
    let fragment = |event_id: &str, net_volume_btc: f64| ImpactEventFragment {
        event_id: event_id.to_string(),
        symbol: "BTC".to_string(),
        start_time_ms: 1_000,
        end_time_ms: 61_000,
        total_volume_btc: 100.0,
        total_notional_usd: 8_000_000.0,
        net_volume_btc,
        unique_turnover_btc: None,
        unique_turnover_notional_usd: None,
        live_liquidation_btc: None,
        live_liquidation_notional_usd: None,
        peak_abs_price_move_pct: None,
        peak_abs_oi_change_pct: None,
        confirmed_sources: vec!["binance".to_string()],
        data_quality: 90,
        robust_percentile: Some(99.0),
        robust_z: Some(3.0),
        baseline_sample_count: 20_000,
        anchor_price: Some(100_000.0),
        flow_buckets: Vec::new(),
        liquidation_buckets: Vec::new(),
    };

    let episodes =
        aggregate_shock_episodes(vec![fragment("buy", 100.0), fragment("sell", -100.0)], 900);
    assert_eq!(episodes.len(), 2);
    assert_eq!(episodes[0].source_event_ids, vec!["buy"]);
    assert_eq!(episodes[1].source_event_ids, vec!["sell"]);
}

#[test]
fn impact_grade_defaults_are_conservative_and_validation_rejects_inverted_thresholds() {
    let defaults = ContractWhaleRuntimeConfig::default();
    assert_eq!(defaults.impact_grade_v3.grade_version, "cwm_impact_v3_5");
    assert_eq!(defaults.impact_grade_v3.s.min_robust_percentile, 99.95);
    assert!(defaults.impact_grade_v3.validate().is_ok());
    let mut invalid = defaults.impact_grade_v3.clone();
    invalid.a.min_robust_percentile = 100.0;
    assert!(invalid.validate().is_err());
    invalid = defaults.impact_grade_v3.clone();
    invalid.s.min_abs_price_move_pct = f64::NAN;
    assert!(invalid.validate().is_err());
}

#[test]
fn missing_price_response_is_never_treated_as_absorption() {
    let mut episode = base_episode();
    episode.peak_abs_price_move_pct = None;
    episode.robust_percentile = Some(99.9);
    episode.robust_z = Some(6.0);
    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_eq!(assessment.grade, ContractEventImpactGrade::C);
    assert_eq!(assessment.status, AssessmentStatus::EvidenceMissing);
    assert!(assessment
        .reason_codes
        .iter()
        .any(|code| code == "price_response_missing"));
}

#[test]
fn non_btc_symbols_use_usd_materiality_thresholds() {
    let mut episode = base_episode();
    episode.symbol = "ETH".to_string();
    episode.total_volume_btc = 3_000.0;
    episode.total_notional_usd = 160_000_000.0;
    episode.peak_abs_price_move_pct = Some(0.6);
    episode.robust_percentile = Some(99.5);
    episode.robust_z = Some(4.1);
    let assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_eq!(assessment.grade, ContractEventImpactGrade::A);
}

#[test]
fn historical_impact_fixtures_keep_ordinary_flow_below_s_and_confirm_systemic_anchors() {
    let config = ContractWhaleRuntimeConfig::default();
    let ordinary: ContractImpactEpisode = serde_json::from_str(include_str!(
        "fixtures/contract_whale_impact/ordinary-2026-07.json"
    ))
    .unwrap();
    let march_2020: ContractImpactEpisode = serde_json::from_str(include_str!(
        "fixtures/contract_whale_impact/btc-2020-03-12.json"
    ))
    .unwrap();
    let october_2025: ContractImpactEpisode = serde_json::from_str(include_str!(
        "fixtures/contract_whale_impact/btc-2025-10-10.json"
    ))
    .unwrap();

    let ordinary_assessment = assess_contract_impact_episode(&ordinary, &config, 1_800_000_000_000);
    assert_ne!(ordinary_assessment.grade, ContractEventImpactGrade::S);
    assert_eq!(ordinary_assessment.state, ImpactGradeState::Confirmed);

    for anchor in [march_2020, october_2025] {
        let assessment = assess_contract_impact_episode(&anchor, &config, 1_800_000_000_000);
        assert_eq!(assessment.grade, ContractEventImpactGrade::S);
        assert_eq!(assessment.state, ImpactGradeState::Confirmed);
        assert!(impact_grade_v3_discord_eligible(&assessment));
    }
}

#[test]
fn provisional_a_and_confirmed_c_never_enter_v3_discord_gate() {
    let mut episode = base_episode();
    episode.total_volume_btc = 25_000.0;
    episode.total_notional_usd = 1_500_000_000.0;
    episode.peak_abs_price_move_pct = Some(2.5);
    episode.robust_percentile = Some(99.99);
    episode.robust_z = Some(8.0);
    let mut assessment = assess_contract_impact_episode(
        &episode,
        &ContractWhaleRuntimeConfig::default(),
        1_700_000_100_000,
    );
    assert_eq!(assessment.grade, ContractEventImpactGrade::A);
    assert_eq!(assessment.state, ImpactGradeState::Provisional);
    assert!(!impact_grade_v3_discord_eligible(&assessment));
    assessment.grade = ContractEventImpactGrade::C;
    assessment.state = ImpactGradeState::Confirmed;
    assert!(!impact_grade_v3_discord_eligible(&assessment));
}
