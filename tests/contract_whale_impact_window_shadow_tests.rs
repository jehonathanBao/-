use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    discord_gate::impact_grade_v3_discord_eligible,
    impact_baseline::{
        build_robust_impact_baseline, score_event_impact, ImpactBaselineKey, RobustImpactBaseline,
    },
    impact_grade::{
        assess_contract_impact_episode, ContractEventImpactGrade, ContractImpactEpisode,
        ImpactBaselineContext, ImpactGradeState, IMPACT_BASELINE_POLICY_VERSION,
    },
    impact_window_shadow::attach_window_calibrated_shadow,
    ContractWhaleRuntimeConfig,
};

fn fixture(
    window: u64,
    peak: f64,
    z: f64,
    notional: f64,
    price: f64,
) -> (
    ContractWhaleRuntimeConfig,
    ContractImpactEpisode,
    RobustImpactBaseline,
) {
    let config = ContractWhaleRuntimeConfig::default();
    let profile = config.threshold_profile_resolution().profile_name;
    let n = if window == 900 { 1344 } else { 4032 };
    let key = ImpactBaselineKey {
        symbol: "BTC".into(),
        window_sec: window,
        threshold_profile: format!("{profile}:raw_market_windows_v1"),
    };
    let samples = (0..n)
        .map(|i| {
            let fraction = i as f64 / (n - 1) as f64;
            if fraction < 0.99 {
                (fraction / 0.99).exp()
            } else {
                (1.44 + (fraction - 0.99) * 5.0).exp()
            }
        })
        .collect::<Vec<_>>();
    let unscaled = build_robust_impact_baseline(key.clone(), samples.clone(), 2).unwrap();
    let shift = peak.ln() - unscaled.median_log_volume - z * 1.4826 * unscaled.mad_log_volume;
    let baseline =
        build_robust_impact_baseline(key, samples.into_iter().map(|v| v * shift.exp()), 2).unwrap();
    let score = score_event_impact(peak, &baseline).unwrap();
    let start = 1_791_400_000_000_i64;
    let cutoff = (start - window as i64 * 1000).div_euclid(300_000) * 300_000;
    let episode = ContractImpactEpisode {
        episode_id: "shadow-fixture".into(),
        symbol: "BTC".into(),
        start_time_ms: start,
        end_time_ms: start + 60_000,
        source_event_ids: vec!["test-event".into()],
        peak_window_volume_btc: peak,
        volume_basis: None,
        total_volume_btc: peak,
        total_notional_usd: notional,
        net_volume_btc: peak * 0.2,
        unique_turnover_btc: None,
        unique_turnover_notional_usd: None,
        live_liquidation_btc: None,
        live_liquidation_notional_usd: None,
        peak_abs_price_move_pct: Some(price),
        peak_abs_oi_change_pct: None,
        confirmed_sources: vec!["binance".into(), "bitfinex".into()],
        data_quality: 95,
        robust_percentile: Some(score.percentile),
        robust_z: Some(score.robust_z),
        baseline_sample_count: n,
        baseline_context: Some(ImpactBaselineContext {
            window_sec: window,
            threshold_profile: profile,
            required_samples: config
                .impact_grade_v3
                .baseline_min_samples_for_window(window),
            lookback_from_ms: cutoff
                - config
                    .impact_grade_v3
                    .baseline_lookback_days
                    .min(config.retention.flow_1s_days)
                    * 86_400_000,
            lookback_to_ms: cutoff,
            policy_version: IMPACT_BASELINE_POLICY_VERSION.into(),
        }),
    };
    (config, episode, baseline)
}

#[test]
fn four_large_b_type_fixtures_can_be_shadow_a_without_changing_canonical_or_notification() {
    for (window, peak, z, notional, price) in [
        (900, 10758.048, 2.7327, 914_250_000.0, 0.5384),
        (300, 5769.237, 3.1285, 688_530_000.0, 0.6126),
        (300, 7482.644, 3.2934, 770_040_000.0, 0.9274),
        (300, 3739.624, 2.7836, 374_120_000.0, 0.5058),
    ] {
        let (config, episode, baseline) = fixture(window, peak, z, notional, price);
        let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        assert_eq!(assessment.grade, ContractEventImpactGrade::B);
        let before = serde_json::to_value(&assessment).unwrap();
        let eligible = impact_grade_v3_discord_eligible(&assessment);
        attach_window_calibrated_shadow(
            &mut assessment,
            &episode,
            &config,
            Some(&baseline),
            episode.end_time_ms,
        );
        let shadow = assessment
            .evidence
            .shadow_assessment
            .as_ref()
            .expect("shadow evidence required");
        assert_eq!(shadow.status, "evaluated");
        assert_eq!(shadow.candidate_grade, Some(ContractEventImpactGrade::A));
        assert_eq!(shadow.candidate_state, Some(ImpactGradeState::Confirmed));
        assert!(
            shadow.candidate_a_min_robust_z.unwrap()
                >= config.impact_grade_v3.b.min_robust_z.unwrap()
        );
        assert!(shadow.candidate_a_min_robust_z.unwrap() < 4.0);
        assert!(!shadow.promotion_allowed);
        let mut after = serde_json::to_value(&assessment).unwrap();
        after["evidence"]["shadowAssessment"] = before["evidence"]["shadowAssessment"].clone();
        assert_eq!(before, after, "all canonical data preserved");
        assert_eq!(eligible, impact_grade_v3_discord_eligible(&assessment));
    }
}

#[test]
fn large_balanced_churn_cannot_gain_a_from_money_alone() {
    let (config, mut episode, baseline) = fixture(300, 6000.0, 3.0, 700_000_000.0, 0.16);
    episode.net_volume_btc = 0.0;
    let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    attach_window_calibrated_shadow(
        &mut assessment,
        &episode,
        &config,
        Some(&baseline),
        episode.end_time_ms,
    );
    assert_eq!(
        assessment
            .evidence
            .shadow_assessment
            .unwrap()
            .candidate_grade,
        Some(ContractEventImpactGrade::B)
    );
}

#[test]
fn shadow_keeps_a_quality_money_percentile_and_directional_alternative() {
    for case in ["quality", "money", "percentile", "direction"] {
        let (peak, notional) = if case == "money" {
            (1000.0, 100_000_000.0)
        } else {
            (6000.0, 700_000_000.0)
        };
        let (config, mut episode, baseline) = fixture(300, peak, 3.0, notional, 0.6);
        match case {
            "quality" => episode.data_quality = 79,
            "money" => {
                episode.total_volume_btc = 1000.0;
                episode.net_volume_btc = 200.0;
                episode.total_notional_usd = 100_000_000.0;
            }
            "percentile" => {
                let idx = (baseline.sample_count as f64 * 0.993) as usize;
                episode.peak_window_volume_btc = baseline.sorted_log_samples[idx].exp();
                let score = score_event_impact(episode.peak_window_volume_btc, &baseline).unwrap();
                episode.robust_percentile = Some(score.percentile);
                episode.robust_z = Some(score.robust_z);
            }
            "direction" => {
                episode.peak_abs_price_move_pct = Some(0.001);
                episode.net_volume_btc = episode.total_volume_btc;
            }
            _ => unreachable!(),
        }
        let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        attach_window_calibrated_shadow(
            &mut assessment,
            &episode,
            &config,
            Some(&baseline),
            episode.end_time_ms,
        );
        let shadow = assessment.evidence.shadow_assessment.unwrap();
        assert_eq!(shadow.status, "evaluated", "{case}");
        assert_eq!(
            shadow.candidate_grade,
            Some(if case == "direction" {
                ContractEventImpactGrade::A
            } else {
                ContractEventImpactGrade::B
            }),
            "{case}"
        );
    }
}

#[test]
fn eth_is_explicitly_not_applicable() {
    let (config, mut episode, baseline) = fixture(300, 6000.0, 3.0, 700_000_000.0, 0.6);
    episode.symbol = "ETH".into();
    let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    attach_window_calibrated_shadow(
        &mut assessment,
        &episode,
        &config,
        Some(&baseline),
        episode.end_time_ms,
    );
    let shadow = assessment.evidence.shadow_assessment.unwrap();
    assert_eq!(shadow.status, "not_applicable");
    assert!(shadow.candidate_grade.is_none());
    assert!(!shadow.promotion_allowed);
}

#[test]
fn invalid_or_missing_baseline_context_blocks_without_inventing_a_candidate() {
    for case in [
        "missing",
        "context",
        "window",
        "profile",
        "cutoff",
        "samples",
        "degenerate",
        "score",
        "policy",
        "unsorted",
        "nonfinite",
        "sample_count",
        "required_samples",
        "lookback",
    ] {
        let (config, mut episode, mut baseline) = fixture(300, 6000.0, 3.0, 700_000_000.0, 0.6);
        match case {
            "context" => episode.baseline_context = None,
            "window" => baseline.key.window_sec = 60,
            "profile" => baseline.key.threshold_profile = "wrong".into(),
            "cutoff" => {
                episode.baseline_context.as_mut().unwrap().lookback_to_ms = episode.start_time_ms
            }
            "samples" => {
                baseline.sorted_log_samples.truncate(100);
                baseline.sample_count = 100;
                episode.baseline_sample_count = 100;
            }
            "degenerate" => baseline.mad_log_volume = 0.0,
            "score" => episode.robust_z = Some(3.5),
            "policy" => {
                episode.baseline_context.as_mut().unwrap().policy_version = "unknown".into()
            }
            "unsorted" => baseline.sorted_log_samples.swap(0, 1),
            "nonfinite" => baseline.sorted_log_samples[0] = f64::NAN,
            "sample_count" => baseline.sample_count -= 1,
            "required_samples" => episode.baseline_context.as_mut().unwrap().required_samples = 2,
            "lookback" => episode.baseline_context.as_mut().unwrap().lookback_from_ms += 86_400_000,
            _ => {}
        }
        let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        attach_window_calibrated_shadow(
            &mut assessment,
            &episode,
            &config,
            if case == "missing" {
                None
            } else {
                Some(&baseline)
            },
            episode.end_time_ms,
        );
        let shadow = assessment.evidence.shadow_assessment.unwrap();
        assert_eq!(shadow.status, "blocked", "{case}");
        assert!(shadow.candidate_grade.is_none(), "{case}");
        assert!(!shadow.promotion_allowed);
    }
}

#[test]
fn missing_price_source_or_quality_evidence_blocks_shadow() {
    for case in ["price", "sources", "quality"] {
        let (config, mut episode, baseline) = fixture(300, 6000.0, 3.0, 700_000_000.0, 0.6);
        match case {
            "price" => episode.peak_abs_price_move_pct = None,
            "sources" => episode.confirmed_sources.clear(),
            "quality" => episode.data_quality = 0,
            _ => unreachable!(),
        }
        let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
        attach_window_calibrated_shadow(
            &mut assessment,
            &episode,
            &config,
            Some(&baseline),
            episode.end_time_ms,
        );
        let shadow = assessment.evidence.shadow_assessment.unwrap();
        assert_eq!(shadow.status, "blocked", "{case}");
        assert!(shadow.candidate_grade.is_none());
    }
}

#[test]
fn calibrated_threshold_cannot_fall_below_b_z_floor() {
    let (config, mut episode, mut baseline) = fixture(300, 6000.0, 3.0, 700_000_000.0, 0.6);
    baseline = build_robust_impact_baseline(
        baseline.key,
        (0..4032).map(|i| (i as f64 / 4031.0).exp()),
        2,
    )
    .unwrap();
    episode.peak_window_volume_btc = 3.0;
    let score = score_event_impact(episode.peak_window_volume_btc, &baseline).unwrap();
    episode.robust_z = Some(score.robust_z);
    episode.robust_percentile = Some(score.percentile);
    let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    attach_window_calibrated_shadow(
        &mut assessment,
        &episode,
        &config,
        Some(&baseline),
        episode.end_time_ms,
    );
    let shadow = assessment.evidence.shadow_assessment.unwrap();
    assert!(shadow.quantile_robust_z.unwrap() < 2.5);
    assert_eq!(shadow.candidate_a_min_robust_z, Some(2.5));
}

#[test]
fn shadow_preserves_s_hard_evidence_and_tail_support() {
    let (config, mut episode, baseline) = fixture(300, 25000.0, 3.0, 1_200_000_000.0, 2.1);
    let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    attach_window_calibrated_shadow(
        &mut assessment,
        &episode,
        &config,
        Some(&baseline),
        episode.end_time_ms,
    );
    let shadow = assessment.evidence.shadow_assessment.unwrap();
    assert_eq!(shadow.candidate_grade, Some(ContractEventImpactGrade::A));
    assert_eq!(shadow.candidate_state, Some(ImpactGradeState::Provisional));
    episode.live_liquidation_btc = Some(2500.0);
    let mut assessment = assess_contract_impact_episode(&episode, &config, episode.end_time_ms);
    attach_window_calibrated_shadow(
        &mut assessment,
        &episode,
        &config,
        Some(&baseline),
        episode.end_time_ms,
    );
    let shadow = assessment.evidence.shadow_assessment.unwrap();
    assert_eq!(shadow.candidate_grade, Some(ContractEventImpactGrade::S));
    assert_eq!(shadow.candidate_state, Some(ImpactGradeState::Provisional));
}
