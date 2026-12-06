//! BTC-only diagnostic calibration; never an execution or notification input.
use serde::{Deserialize, Serialize};

use super::{
    config::ContractWhaleRuntimeConfig,
    impact_baseline::{score_event_impact, RobustImpactBaseline},
    impact_grade::{
        assess_contract_impact_episode, AssessmentStatus, ContractEventImpactAssessment,
        ContractEventImpactGrade, ContractImpactEpisode, ImpactGradeState,
        IMPACT_BASELINE_POLICY_VERSION,
    },
};

pub const WINDOW_SHADOW_VERSION: &str = "btc_window_a_shadow_v1";
// Match the causal raw-window snapshot producer. An incompatible population or
// bucket policy must block this version, never silently mix populations.
const POPULATION_VERSION: &str = "raw_market_windows_v1";
const REUSE_BUCKET_MS: i64 = 300_000;
const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowShadowAssessment {
    pub version: String,
    pub status: String,
    pub current_a_min_robust_z: Option<f64>,
    pub candidate_a_min_robust_z: Option<f64>,
    pub quantile_robust_z: Option<f64>,
    pub a_min_robust_percentile: f64,
    pub source_window_sec: Option<u64>,
    pub source_threshold_profile: Option<String>,
    pub causal_cutoff_ms: Option<i64>,
    pub baseline_sample_count: usize,
    pub required_baseline_samples: Option<usize>,
    pub candidate_grade: Option<ContractEventImpactGrade>,
    pub candidate_state: Option<ImpactGradeState>,
    pub candidate_status: Option<AssessmentStatus>,
    pub reason_codes: Vec<String>,
    pub promotion_allowed: bool,
}

pub fn attach_window_calibrated_shadow(
    assessment: &mut ContractEventImpactAssessment,
    episode: &ContractImpactEpisode,
    config: &ContractWhaleRuntimeConfig,
    baseline: Option<&RobustImpactBaseline>,
    assessed_at_ms: i64,
) {
    // This is the only mutation: no canonical letter, lifecycle, saved input,
    // reason, signal projection or notification qualification is overwritten.
    assessment.evidence.shadow_assessment = Some(evaluate_shadow(
        assessment,
        episode,
        config,
        baseline,
        assessed_at_ms,
    ));
}

fn evaluate_shadow(
    assessment: &ContractEventImpactAssessment,
    episode: &ContractImpactEpisode,
    config: &ContractWhaleRuntimeConfig,
    baseline: Option<&RobustImpactBaseline>,
    assessed_at_ms: i64,
) -> WindowShadowAssessment {
    let context = episode.baseline_context.as_ref();
    let mut shadow = WindowShadowAssessment {
        version: WINDOW_SHADOW_VERSION.into(),
        status: "blocked".into(),
        current_a_min_robust_z: config
            .impact_grade_v3
            .a
            .min_robust_z
            .filter(|v| v.is_finite()),
        candidate_a_min_robust_z: None,
        quantile_robust_z: None,
        a_min_robust_percentile: config.impact_grade_v3.a.min_robust_percentile,
        source_window_sec: context.map(|c| c.window_sec),
        source_threshold_profile: context.map(|c| c.threshold_profile.clone()),
        causal_cutoff_ms: context.map(|c| c.lookback_to_ms),
        baseline_sample_count: baseline.map_or(episode.baseline_sample_count, |b| b.sample_count),
        required_baseline_samples: context.map(|c| c.required_samples),
        candidate_grade: None,
        candidate_state: None,
        candidate_status: None,
        reason_codes: Vec::new(),
        promotion_allowed: false,
    };
    if !episode.symbol.eq_ignore_ascii_case("BTC") {
        shadow.status = "not_applicable".into();
        shadow.reason_codes.push("symbol_not_btc".into());
        return shadow;
    }
    let Some(context) = context else {
        return blocked(shadow, "baseline_context_missing");
    };
    let Some(baseline) = baseline else {
        return blocked(shadow, "baseline_missing");
    };
    let evidence = &assessment.evidence;
    if assessment.symbol != episode.symbol
        || assessment.episode_id != episode.episode_id
        || evidence.baseline_context.as_ref() != Some(context)
        || evidence.baseline_sample_count != episode.baseline_sample_count
    {
        return blocked(shadow, "assessment_context_mismatch");
    }
    if !baseline.key.symbol.eq_ignore_ascii_case("BTC")
        || baseline.key.window_sec != context.window_sec
        || context.window_sec == 0
    {
        return blocked(shadow, "baseline_window_mismatch");
    }
    if context.threshold_profile.trim().is_empty()
        || baseline.key.threshold_profile
            != format!("{}:{POPULATION_VERSION}", context.threshold_profile)
    {
        return blocked(shadow, "baseline_profile_mismatch");
    }
    if context.policy_version != IMPACT_BASELINE_POLICY_VERSION {
        return blocked(shadow, "baseline_policy_mismatch");
    }
    let Some(window_ms) = i64::try_from(context.window_sec)
        .ok()
        .and_then(|v| v.checked_mul(1000))
    else {
        return blocked(shadow, "baseline_window_mismatch");
    };
    // The supplied baseline must be the snapshot associated with this context.
    // RobustImpactBaseline has no timestamps itself: integration passes the
    // exact causal snapshot, and score/context consistency is checked below.
    if episode.start_time_ms <= 0
        || episode.end_time_ms < episode.start_time_ms
        || assessed_at_ms < episode.end_time_ms
    {
        return blocked(shadow, "baseline_cutoff_mismatch");
    }
    let cutoff = episode
        .start_time_ms
        .saturating_sub(window_ms)
        .div_euclid(REUSE_BUCKET_MS)
        .saturating_mul(REUSE_BUCKET_MS);
    let days = config
        .impact_grade_v3
        .baseline_lookback_days
        .min(config.retention.flow_1s_days.max(1));
    if days <= 0
        || context.lookback_to_ms != cutoff
        || context.lookback_from_ms != cutoff.saturating_sub(days.saturating_mul(DAY_MS))
    {
        return blocked(shadow, "baseline_cutoff_mismatch");
    }
    let required = config
        .impact_grade_v3
        .baseline_min_samples_for_window(context.window_sec);
    if context.required_samples != required {
        return blocked(shadow, "baseline_required_samples_mismatch");
    }
    if baseline.sample_count != baseline.sorted_log_samples.len()
        || baseline.sample_count != episode.baseline_sample_count
    {
        return blocked(shadow, "baseline_sample_count_mismatch");
    }
    if baseline.sample_count < required.max(2) {
        return blocked(shadow, "baseline_samples_insufficient");
    }
    if !baseline.median_log_volume.is_finite()
        || !baseline.mad_log_volume.is_finite()
        || baseline.mad_log_volume <= 0.0
    {
        return blocked(shadow, "baseline_distribution_degenerate");
    }
    let samples = &baseline.sorted_log_samples;
    // One linear validation pass, no sorting/recomputation of MAD per episode.
    // The causal producer owns the robust statistics; reject invalid persisted
    // sample arrays before using empirical rank or quantile indexing.
    if samples.iter().any(|v| !v.is_finite())
        || !samples.windows(2).all(|w| w[0] <= w[1])
        || samples.first() == samples.last()
    {
        return blocked(shadow, "baseline_distribution_invalid");
    }
    let middle = samples.len() / 2;
    let median = if samples.len() % 2 == 0 {
        (samples[middle - 1] + samples[middle]) / 2.0
    } else {
        samples[middle]
    };
    if !close(median, baseline.median_log_volume) {
        return blocked(shadow, "baseline_distribution_invalid");
    }
    let Some(score) = score_event_impact(episode.peak_window_volume_btc, baseline) else {
        return blocked(shadow, "baseline_score_mismatch");
    };
    if !matches_score(episode.robust_z, score.robust_z)
        || !matches_score(episode.robust_percentile, score.percentile)
        || !matches_score(evidence.robust_z, score.robust_z)
        || !matches_score(evidence.robust_percentile, score.percentile)
        || !matches_score(
            evidence.peak_window_volume_btc,
            episode.peak_window_volume_btc,
        )
    {
        return blocked(shadow, "baseline_score_mismatch");
    }
    let percentile = shadow.a_min_robust_percentile;
    let Some(b_z) = config
        .impact_grade_v3
        .b
        .min_robust_z
        .filter(|v| v.is_finite() && *v > 0.0)
    else {
        return blocked(shadow, "shadow_threshold_invalid");
    };
    if shadow.current_a_min_robust_z.is_none()
        || !percentile.is_finite()
        || !(0.0..=100.0).contains(&percentile)
    {
        return blocked(shadow, "shadow_threshold_invalid");
    }
    // score_event_impact uses (upper_bound - 1)/(n - 1). The least
    // order statistic meeting the requested percentile is therefore ceil(p*(n-1)).
    // Do not interpolate below that actual observed empirical rank.
    let index = (percentile / 100.0 * (samples.len() - 1) as f64).ceil() as usize;
    let quantile_z =
        (samples[index] - baseline.median_log_volume) / (1.4826 * baseline.mad_log_volume);
    if !quantile_z.is_finite() {
        return blocked(shadow, "baseline_distribution_degenerate");
    }
    let candidate_z = b_z.max(quantile_z);
    shadow.quantile_robust_z = Some(quantile_z);
    shadow.candidate_a_min_robust_z = Some(candidate_z);
    let mut candidate_config = config.clone();
    candidate_config.impact_grade_v3.a.min_robust_z = Some(candidate_z);
    // Reuse every canonical quality, source, money, percentile, price/direction,
    // S hard-evidence and tail-support gate; no second implementation can drift.
    let candidate = assess_contract_impact_episode(episode, &candidate_config, assessed_at_ms);
    if candidate.state == ImpactGradeState::EvidenceInsufficient {
        shadow.reason_codes.extend(candidate.reason_codes);
        return blocked(shadow, "evidence_missing");
    }
    shadow.status = "evaluated".into();
    shadow.candidate_grade = Some(candidate.grade);
    shadow.candidate_state = Some(candidate.state);
    shadow.candidate_status = Some(candidate.status);
    shadow.reason_codes = candidate.reason_codes;
    shadow.reason_codes.push("window_calibrated_a_z".into());
    shadow
}

fn blocked(mut shadow: WindowShadowAssessment, reason: &str) -> WindowShadowAssessment {
    shadow.reason_codes.push(reason.into());
    shadow
}

fn matches_score(actual: Option<f64>, expected: f64) -> bool {
    actual.is_some_and(|actual| close(actual, expected))
}

fn close(actual: f64, expected: f64) -> bool {
    actual.is_finite()
        && expected.is_finite()
        && (actual - expected).abs() <= 1e-9 * expected.abs().max(1.0)
}
