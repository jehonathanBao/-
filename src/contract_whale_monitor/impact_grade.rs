//! Versioned, fail-closed impact grading for contract-whale episodes.
//!
//! The grade is deliberately based on absolute evidence as well as robust
//! relative statistics.  A page cohort or a one-off relative burst can never
//! promote an event to S without liquidation or extraordinary unique-turnover
//! evidence.

use serde::{Deserialize, Serialize};

use super::{config::ContractWhaleRuntimeConfig, types::ContractWhaleSignal};

pub const CONTRACT_EVENT_IMPACT_GRADE_VERSION: &str = "cwm_impact_v3_5";
pub const IMPACT_BASELINE_POLICY_VERSION: &str = "window_population_7d_v1";
pub const MATERIALITY_POLICY_VERSION: &str = "symbol_materiality_v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactBaselineContext {
    pub window_sec: u64,
    pub threshold_profile: String,
    pub required_samples: usize,
    pub lookback_from_ms: i64,
    pub lookback_to_ms: i64,
    pub policy_version: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ContractEventImpactGrade {
    C,
    B,
    A,
    S,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactGradeState {
    EvidenceInsufficient,
    Provisional,
    Confirmed,
}

/// Public V3.2 assessment lifecycle.  `ImpactGradeState` is retained for
/// backwards compatibility with Discord gating and older clients; this field
/// is the authoritative reason why a row is or is not graded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssessmentStatus {
    AssessmentPending,
    BaselineWarmingUp,
    HistoricalBaselineUnavailable,
    BaselineInsufficient,
    EvidenceMissing,
    AssessmentFailed,
    Graded,
}

impl AssessmentStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AssessmentPending => "assessment_pending",
            Self::BaselineWarmingUp => "baseline_warming_up",
            Self::HistoricalBaselineUnavailable => "historical_baseline_unavailable",
            Self::BaselineInsufficient => "baseline_insufficient",
            Self::EvidenceMissing => "evidence_missing",
            Self::AssessmentFailed => "assessment_failed",
            Self::Graded => "graded",
        }
    }

    pub fn from_parts(state: &str, reason_codes: &[String]) -> Self {
        if reason_codes
            .iter()
            .any(|code| code == "v3_assessment_failed")
        {
            Self::AssessmentFailed
        } else if reason_codes.iter().any(|code| code == "evidence_missing") {
            Self::EvidenceMissing
        } else if reason_codes
            .iter()
            .any(|code| code == "historical_baseline_unavailable")
        {
            Self::HistoricalBaselineUnavailable
        } else if reason_codes
            .iter()
            .any(|code| code == "baseline_warming_up")
        {
            Self::BaselineWarmingUp
        } else if state.eq_ignore_ascii_case("confirmed") {
            Self::Graded
        } else if state.eq_ignore_ascii_case("provisional")
            || reason_codes
                .iter()
                .any(|code| code == "v3_assessment_unavailable")
        {
            Self::AssessmentPending
        } else {
            Self::BaselineInsufficient
        }
    }
}

const UNRATED_GRADE: &str = "UNRATED";
const UNRATED_SIGNAL_LEVEL: &str = "N/A";
const UNRATED_STRENGTH: &str = "PENDING";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractImpactEpisode {
    pub episode_id: String,
    pub symbol: String,
    pub start_time_ms: i64,
    pub end_time_ms: i64,
    pub source_event_ids: Vec<String>,
    /// Peak lifecycle/window volume. This is the quantity ranked against the
    /// historical per-window baseline; episode turnover remains separate.
    #[serde(default)]
    pub peak_window_volume_btc: f64,
    pub total_volume_btc: f64,
    pub total_notional_usd: f64,
    pub net_volume_btc: f64,
    pub unique_turnover_btc: Option<f64>,
    pub unique_turnover_notional_usd: Option<f64>,
    pub live_liquidation_btc: Option<f64>,
    pub live_liquidation_notional_usd: Option<f64>,
    pub peak_abs_price_move_pct: Option<f64>,
    pub peak_abs_oi_change_pct: Option<f64>,
    /// Distinct perp venues with actual fresh trade evidence at the episode
    /// cutoff. Producers must exclude stale/missing trades; stream names (spot,
    /// OI, funding) are not venue confirmations. Historical cutoffs are causal.
    pub confirmed_sources: Vec<String>,
    pub data_quality: u8,
    pub robust_percentile: Option<f64>,
    pub robust_z: Option<f64>,
    pub baseline_sample_count: usize,
    #[serde(default)]
    pub baseline_context: Option<ImpactBaselineContext>,
    /// Recorded by the aggregator; historical/manual episodes remain unknown.
    #[serde(default)]
    pub volume_basis: Option<String>,
}

/// Snapshot of the resolved money thresholds used for this assessment. Keeping
/// this separate from the storage version preserves historical confirmations
/// while distinguishing newly calibrated assessments from historical policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactMaterialityPolicy {
    pub policy_version: String,
    pub symbol: String,
    pub b_min_event_notional_usd: Option<f64>,
    pub a_min_event_notional_usd: Option<f64>,
    pub s_min_live_liquidation_notional_usd: Option<f64>,
    pub s_min_unique_turnover_notional_usd: Option<f64>,
    pub total_notional_usd: Option<f64>,
    /// Whether the existing BTC native-volume alternative is enabled. This is
    /// not a claim that this particular assessment needed that alternative.
    pub native_btc_fallback: bool,
    #[serde(default)]
    pub b_min_event_volume_native: Option<f64>,
    #[serde(default)]
    pub a_min_event_volume_native: Option<f64>,
    #[serde(default)]
    pub s_min_live_liquidation_native: Option<f64>,
    #[serde(default)]
    pub s_min_unique_turnover_native: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactAssessmentInputs {
    pub episode_start_ms: i64,
    pub episode_end_ms: i64,
    pub total_volume_native: Option<f64>,
    pub total_notional_usd: Option<f64>,
    pub net_volume_native: Option<f64>,
    pub native_unit: String,
    pub volume_basis: Option<String>,
    pub eligible_sources: Vec<String>,
    pub confirmed_sources: Vec<String>,
    pub required_source_count: usize,
    #[serde(default)]
    pub directional_flow_score: Option<f64>,
    #[serde(default)]
    pub directional_flow_score_threshold: Option<f64>,
    #[serde(default)]
    pub net_dominance_ratio: Option<f64>,
    #[serde(default)]
    pub net_dominance_threshold: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactGradeCheck {
    pub code: String,
    pub passed: Option<bool>,
    pub actual: Option<f64>,
    pub threshold: Option<f64>,
    pub unit: String,
    pub basis: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactTierChecks {
    pub grade: ContractEventImpactGrade,
    /// Includes evidence readiness and tail confirmation; a provisional main
    /// letter can therefore have eligible=false without changing that letter.
    pub eligible: bool,
    pub checks: Vec<ImpactGradeCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactNextTierMissing {
    pub grade: ContractEventImpactGrade,
    pub checks: Vec<ImpactGradeCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactTailTierSupport {
    pub grade: ContractEventImpactGrade,
    pub target_tail_samples: usize,
    pub reachable: Option<bool>,
    pub reason_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactTailSupport {
    pub baseline_sample_count: usize,
    pub effective_lookback_days: f64,
    pub retained_days: i64,
    pub window_sec: Option<u64>,
    pub max_window_samples: Option<u64>,
    pub tiers: Vec<ImpactTailTierSupport>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImpactGradeEvidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_rating: Option<super::volume_grade::VolumeRatingEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behavior_rating: Option<super::behavior_grade::BehaviorRatingEvidence>,
    #[serde(default)]
    pub assessment_inputs: Option<ImpactAssessmentInputs>,
    #[serde(default)]
    pub grade_checks: Option<Vec<ImpactTierChecks>>,
    #[serde(default)]
    pub next_tier_missing: Option<ImpactNextTierMissing>,
    #[serde(default)]
    pub tail_support: Option<ImpactTailSupport>,
    #[serde(default)]
    pub shadow_assessment: Option<super::impact_window_shadow::WindowShadowAssessment>,
    pub data_quality: u8,
    #[serde(default)]
    pub peak_window_volume_btc: Option<f64>,
    pub robust_percentile: Option<f64>,
    pub robust_z: Option<f64>,
    pub abs_price_move_pct: Option<f64>,
    pub oi_change_pct: Option<f64>,
    pub live_liquidation_btc: Option<f64>,
    pub live_liquidation_notional_usd: Option<f64>,
    pub unique_turnover_btc: Option<f64>,
    pub unique_turnover_notional_usd: Option<f64>,
    pub confirmed_source_count: usize,
    pub baseline_sample_count: usize,
    #[serde(default)]
    pub baseline_context: Option<ImpactBaselineContext>,
    #[serde(default)]
    pub materiality_policy: Option<ImpactMaterialityPolicy>,
    /// Conservative tail-support policy, not a calibrated confidence interval.
    #[serde(default)]
    pub tail_required_samples: Option<usize>,
    /// V3.2 dual-axis scores in the normalized 0..100 range.
    #[serde(default)]
    pub flow_anomaly_score: Option<f64>,
    #[serde(default)]
    pub market_impact_score: Option<f64>,
    #[serde(default)]
    pub confidence_score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractEventImpactAssessment {
    pub event_id: String,
    pub episode_id: String,
    pub symbol: String,
    pub grade_version: String,
    pub grade: ContractEventImpactGrade,
    pub state: ImpactGradeState,
    #[serde(default = "default_assessment_status")]
    pub status: AssessmentStatus,
    pub reason_codes: Vec<String>,
    pub assessed_at_ms: i64,
    pub evidence: ImpactGradeEvidence,
}

const fn default_assessment_status() -> AssessmentStatus {
    AssessmentStatus::AssessmentPending
}

impl ContractEventImpactGrade {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::C => "C",
            Self::B => "B",
            Self::A => "A",
            Self::S => "S",
        }
    }

    pub const fn signal_level(self) -> &'static str {
        match self {
            Self::C => "L1",
            Self::B => "L2",
            Self::A => "L3",
            Self::S => "S",
        }
    }

    pub const fn signal_label(self) -> &'static str {
        match self {
            Self::C => "LOW IMPACT EVENT",
            Self::B => "MEDIUM IMPACT EVENT",
            Self::A => "HIGH IMPACT EVENT",
            Self::S => "SHOCK IMPACT EVENT",
        }
    }

    pub const fn normalized_strength(self) -> &'static str {
        match self {
            Self::C => "LOW",
            Self::B => "MEDIUM",
            Self::A => "HIGH",
            Self::S => "EXTREME",
        }
    }
}

impl ImpactGradeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EvidenceInsufficient => "evidence_insufficient",
            Self::Provisional => "provisional",
            Self::Confirmed => "confirmed",
        }
    }
}

/// Mirror the canonical event assessment into compatibility/display fields.
/// The assessment row remains authoritative; this snapshot prevents nested
/// signal payloads and Discord cards from showing a legacy detector grade.
pub fn apply_impact_assessment_to_signal(
    signal: &mut ContractWhaleSignal,
    assessment: &ContractEventImpactAssessment,
) {
    if assessment.status != AssessmentStatus::Graded
        && assessment.state != ImpactGradeState::Provisional
    {
        apply_unavailable_impact_assessment_to_signal(
            signal,
            &assessment.grade_version,
            assessment
                .reason_codes
                .first()
                .map(String::as_str)
                .unwrap_or("baseline_insufficient"),
        );
        signal.impact_evidence = Some(assessment.evidence.clone());
        signal.impact_reason_codes = assessment.reason_codes.clone();
        if assessment.evidence.volume_rating.is_some() {
            signal.signal_label = Some("量能未评级 · 参考量或数据条件不足".into());
        }
        return;
    }
    signal.impact_level = Some(assessment.grade.as_str().to_string());
    signal.signal_level = Some(assessment.grade.signal_level().to_string());
    signal.signal_label = Some(if assessment.state == ImpactGradeState::Provisional {
        if assessment
            .reason_codes
            .iter()
            .any(|code| code == "tail_sample_support_insufficient")
        {
            "初评 · 尾部样本不足".to_string()
        } else {
            "PROVISIONAL · PENDING HARD EVIDENCE".to_string()
        }
    } else if let Some(volume) = assessment.evidence.volume_rating.as_ref() {
        format!("量能评级 {} · {}{} · 粗估",assessment.grade.as_str(),
            volume.reference_timeframe.as_deref().unwrap_or("周期待定"),
            if volume.is_candidate {"候选"} else {""})
    } else if assessment.evidence.behavior_rating.is_some() {
        match assessment.grade {
            ContractEventImpactGrade::C => "普通成交记录 · 行为证据不足",
            ContractEventImpactGrade::B => "行为候选 · 待独立窗口确认",
            ContractEventImpactGrade::A => "行为已确认 · 不代表账户身份确认",
            ContractEventImpactGrade::S => "行为增强 · 强市场影响证据",
        }.to_string()
    } else {
        assessment.grade.signal_label().to_string()
    });
    signal.normalized_strength = Some(assessment.grade.normalized_strength().to_string());
    signal.impact_z_score = assessment.evidence.robust_z;
    signal.percentile_level = assessment.evidence.robust_percentile;
    signal.impact_grade_state = Some(assessment.state.as_str().to_string());
    signal.impact_grade_version = Some(assessment.grade_version.clone());
    signal.impact_reason_codes = assessment.reason_codes.clone();
    signal.impact_evidence = Some(assessment.evidence.clone());
    // Keep the combined score available to legacy consumers while the API
    // exposes the two component scores in `impactEvidence`.
    signal.impact_score = assessment
        .evidence
        .flow_anomaly_score
        .zip(assessment.evidence.market_impact_score)
        .map(|(flow, impact)| (flow * 0.5 + impact * 0.5) / 100.0);
}

pub fn apply_unavailable_impact_assessment_to_signal(
    signal: &mut ContractWhaleSignal,
    grade_version: &str,
    reason_code: &str,
) {
    let signal_label = match reason_code {
        "v3_assessment_unavailable" => "RATING PENDING",
        "v3_assessment_failed" => "RATING ERROR",
        "baseline_warming_up" => "BASELINE WARMING UP",
        "historical_baseline_unavailable" => "HISTORICAL BASELINE UNAVAILABLE",
        "evidence_missing" => "EVIDENCE MISSING",
        "baseline_insufficient" => "BASELINE INSUFFICIENT",
        _ => "RATING UNAVAILABLE",
    };
    signal.impact_level = Some(UNRATED_GRADE.to_string());
    signal.signal_level = Some(UNRATED_SIGNAL_LEVEL.to_string());
    signal.signal_label = Some(signal_label.to_string());
    signal.normalized_strength = Some(UNRATED_STRENGTH.to_string());
    signal.impact_z_score = None;
    signal.percentile_level = None;
    signal.impact_grade_state = Some(ImpactGradeState::EvidenceInsufficient.as_str().to_string());
    signal.impact_grade_version = Some(grade_version.to_string());
    signal.impact_reason_codes = vec![reason_code.to_string()];
    signal.impact_evidence = None;
    signal.impact_score = None;
}

pub fn assess_contract_impact_episode(
    episode: &ContractImpactEpisode,
    config: &ContractWhaleRuntimeConfig,
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    let mut value = assess_contract_impact_episode_canonical(episode, config, assessed_at_ms);
    attach_assessment_explanation(&mut value, episode, config);
    value
}

fn assess_contract_impact_episode_canonical(
    episode: &ContractImpactEpisode,
    config: &ContractWhaleRuntimeConfig,
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    let mut value = assess_contract_impact_episode_evidence(episode, config, assessed_at_ms);
    if value.state == ImpactGradeState::EvidenceInsufficient {
        return value;
    }
    let percentile = match value.grade {
        ContractEventImpactGrade::C => return value,
        ContractEventImpactGrade::B => config.impact_grade_v3.b.min_robust_percentile,
        ContractEventImpactGrade::A => config.impact_grade_v3.a.min_robust_percentile,
        ContractEventImpactGrade::S => config.impact_grade_v3.s.min_robust_percentile,
    };
    // Five expected observations in the configured upper tail is a conservative
    // product policy, not a calibrated probability or confidence interval.
    // An empirical rank of 100 from a small population cannot bypass it.
    let required = if percentile < 100.0 {
        ((500.0 / (100.0 - percentile) - 1e-7).ceil().max(2.0)) as usize
    } else {
        usize::MAX
    };
    value.evidence.tail_required_samples = Some(required);
    if episode.baseline_sample_count < required {
        value.state = ImpactGradeState::Provisional;
        value.status = AssessmentStatus::AssessmentPending;
        value
            .reason_codes
            .push("tail_sample_support_insufficient".into());
    }
    value
}

fn assess_contract_impact_episode_evidence(
    episode: &ContractImpactEpisode,
    config: &ContractWhaleRuntimeConfig,
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    let grade_config = &config.impact_grade_v3;
    let materiality = grade_config.materiality_for_symbol(&episode.symbol);
    let is_btc = episode.symbol.eq_ignore_ascii_case("BTC");
    let finite = |value: f64| value.is_finite().then_some(value);
    let eligible = config.threshold_profile_resolution().eligible_keys();
    let confirmed = episode
        .confirmed_sources
        .iter()
        .map(|source| source.trim().to_ascii_lowercase())
        .filter(|source| eligible.contains(source))
        .collect::<std::collections::BTreeSet<_>>();
    let required_sources = config
        .impact_grade_v3
        .min_confirmed_sources
        .min(eligible.len())
        .max(1);
    let evidence = ImpactGradeEvidence {
        volume_rating: None,
        behavior_rating: None,
        assessment_inputs: None,
        grade_checks: None,
        next_tier_missing: None,
        tail_support: None,
        shadow_assessment: None,
        data_quality: episode.data_quality,
        peak_window_volume_btc: Some(episode.peak_window_volume_btc),
        robust_percentile: episode.robust_percentile,
        robust_z: episode.robust_z,
        abs_price_move_pct: episode.peak_abs_price_move_pct,
        oi_change_pct: episode.peak_abs_oi_change_pct,
        live_liquidation_btc: episode.live_liquidation_btc,
        live_liquidation_notional_usd: episode.live_liquidation_notional_usd,
        unique_turnover_btc: episode.unique_turnover_btc,
        unique_turnover_notional_usd: episode.unique_turnover_notional_usd,
        confirmed_source_count: confirmed.len(),
        baseline_sample_count: episode.baseline_sample_count,
        baseline_context: episode.baseline_context.clone(),
        materiality_policy: Some(ImpactMaterialityPolicy {
            policy_version: MATERIALITY_POLICY_VERSION.into(),
            symbol: episode.symbol.to_ascii_uppercase(),
            b_min_event_notional_usd: finite(materiality.b_min_event_notional_usd),
            a_min_event_notional_usd: finite(materiality.a_min_event_notional_usd),
            s_min_live_liquidation_notional_usd: finite(
                materiality.s_min_live_liquidation_notional_usd,
            ),
            s_min_unique_turnover_notional_usd: finite(
                materiality.s_min_unique_turnover_notional_usd,
            ),
            total_notional_usd: finite(episode.total_notional_usd),
            native_btc_fallback: is_btc,
            b_min_event_volume_native: is_btc
                .then_some(grade_config.b.min_event_volume_btc)
                .flatten()
                .and_then(finite),
            a_min_event_volume_native: is_btc
                .then_some(grade_config.a.min_event_volume_btc)
                .flatten()
                .and_then(finite),
            s_min_live_liquidation_native: is_btc
                .then_some(grade_config.s.min_live_liquidation_btc)
                .flatten()
                .and_then(finite),
            s_min_unique_turnover_native: is_btc
                .then_some(grade_config.s.min_unique_turnover_btc)
                .flatten()
                .and_then(finite),
        }),
        tail_required_samples: None,
        flow_anomaly_score: None,
        market_impact_score: None,
        confidence_score: None,
    };
    let mut reason_codes = Vec::new();

    let required_samples = episode
        .baseline_context
        .as_ref()
        .map(|context| grade_config.baseline_min_samples_for_window(context.window_sec))
        .unwrap_or(grade_config.baseline_min_samples);
    if episode.baseline_sample_count < required_samples
        || !episode
            .robust_percentile
            .is_some_and(|value| value.is_finite() && (0.0..=100.0).contains(&value))
        || !episode.robust_z.is_some_and(f64::is_finite)
    {
        reason_codes.push("baseline_insufficient".to_string());
        return assessment(
            episode,
            ContractEventImpactGrade::C,
            ImpactGradeState::EvidenceInsufficient,
            reason_codes,
            evidence,
            &grade_config.grade_version,
            assessed_at_ms,
        );
    }

    // Price response and configured-source confirmation are hard evidence.
    // Missing values must never be coerced to zero (which previously made an
    // absent price move look like perfect absorption).
    if !episode
        .peak_abs_price_move_pct
        .is_some_and(|value| value.is_finite() && value >= 0.0)
    {
        reason_codes.push("evidence_missing".to_string());
        reason_codes.push("price_response_missing".to_string());
        return assessment(
            episode,
            ContractEventImpactGrade::C,
            ImpactGradeState::EvidenceInsufficient,
            reason_codes,
            evidence,
            &grade_config.grade_version,
            assessed_at_ms,
        );
    }
    if confirmed.len() < required_sources {
        reason_codes.push("evidence_missing".to_string());
        reason_codes.push("confirmed_sources_insufficient".to_string());
        reason_codes.push(format!(
            "configured_eligible_sources:{}",
            eligible.join(",")
        ));
        reason_codes.push(format!("required_source_count:{required_sources}"));
        return assessment(
            episode,
            ContractEventImpactGrade::C,
            ImpactGradeState::EvidenceInsufficient,
            reason_codes,
            evidence,
            &grade_config.grade_version,
            assessed_at_ms,
        );
    }

    if episode.data_quality < grade_config.b.min_data_quality.max(70)
        || !episode.total_volume_btc.is_finite()
        || episode.total_volume_btc <= 0.0
        || !episode.total_notional_usd.is_finite()
        || episode.total_notional_usd <= 0.0
        || !episode.net_volume_btc.is_finite()
    {
        return assessment(
            episode,
            ContractEventImpactGrade::C,
            ImpactGradeState::EvidenceInsufficient,
            vec![
                "evidence_missing".into(),
                "market_evidence_quality_insufficient".into(),
            ],
            evidence,
            &grade_config.grade_version,
            assessed_at_ms,
        );
    }
    reason_codes.push(format!(
        "configured_eligible_sources:{}",
        eligible.join(",")
    ));
    reason_codes.push(format!("required_source_count:{required_sources}"));

    let percentile = episode.robust_percentile.unwrap_or_default();
    let robust_z = episode.robust_z.unwrap_or_default();
    let finite_positive = |value: Option<f64>| {
        value
            .filter(|value| value.is_finite() && *value >= 0.0)
            .unwrap_or_default()
    };
    let liquidation_btc = finite_positive(episode.live_liquidation_btc);
    let liquidation_usd = finite_positive(episode.live_liquidation_notional_usd);
    let unique_turnover_btc = finite_positive(episode.unique_turnover_btc);
    let unique_turnover_usd = finite_positive(episode.unique_turnover_notional_usd);
    let price_move_pct = episode
        .peak_abs_price_move_pct
        .expect("price evidence checked above");
    let flow_anomaly_score = dual_axis_flow_score(
        percentile,
        robust_z,
        episode.net_volume_btc,
        episode.total_volume_btc,
    );
    let s = &grade_config.s;
    // Normalize money evidence against the same symbol-specific S floors used
    // by grading. BTC retains its historical native-unit score fallback.
    let hard_score = if episode.live_liquidation_notional_usd.is_some()
        || episode.unique_turnover_notional_usd.is_some()
        || !is_btc
    {
        (liquidation_usd / materiality.s_min_live_liquidation_notional_usd)
            .max(unique_turnover_usd / materiality.s_min_unique_turnover_notional_usd)
    } else {
        (liquidation_btc / s.min_live_liquidation_btc.unwrap_or(f64::INFINITY))
            .max(unique_turnover_btc / s.min_unique_turnover_btc.unwrap_or(f64::INFINITY))
    } * 100.0;
    let market_impact_score = dual_axis_market_score(
        price_move_pct,
        episode
            .peak_abs_oi_change_pct
            .filter(|value| value.is_finite()),
        hard_score,
    );
    let confidence_score = ((episode.data_quality as f64) * 0.7
        + (confirmed.len() as f64 / eligible.len().max(1) as f64) * 30.0)
        .clamp(0.0, 100.0);
    let mut evidence = evidence;
    evidence.flow_anomaly_score = Some(flow_anomaly_score);
    evidence.market_impact_score = Some(market_impact_score);
    evidence.confidence_score = Some(confidence_score);
    // Event importance is not actor attribution. Exceptional directional flow
    // is material regardless of crossing a tiny fixed price boundary. Absolute
    // tier floors and baseline quality below still apply; balanced churn cannot
    // gain this alternative confirmation. Passive execution is assessed separately.
    let directional_flow_confirmed = flow_anomaly_score >= 80.0
        && episode.net_volume_btc.abs() / episode.total_volume_btc >= 0.30;
    let a = &grade_config.a;
    let b = &grade_config.b;
    // Base-unit thresholds are only meaningful for BTC. Other symbols use
    // their resolved money policy, never a BTC count in their native units.
    let has_s_hard_evidence = liquidation_usd >= materiality.s_min_live_liquidation_notional_usd
        || unique_turnover_usd >= materiality.s_min_unique_turnover_notional_usd
        || (is_btc
            && (liquidation_btc >= s.min_live_liquidation_btc.unwrap_or(f64::INFINITY)
                || unique_turnover_btc >= s.min_unique_turnover_btc.unwrap_or(f64::INFINITY)));

    let s_eligible = has_s_hard_evidence
        && episode.data_quality >= s.min_data_quality
        && percentile >= s.min_robust_percentile
        && (price_move_pct >= s.min_abs_price_move_pct || directional_flow_confirmed);
    if s_eligible {
        let reason = if (is_btc
            && liquidation_btc >= s.min_live_liquidation_btc.unwrap_or(f64::INFINITY))
            || liquidation_usd >= materiality.s_min_live_liquidation_notional_usd
        {
            "s_live_liquidation_extreme"
        } else {
            "s_unique_turnover_extreme"
        };
        reason_codes.push(reason.to_string());
        reason_codes.push(
            if directional_flow_confirmed && price_move_pct < s.min_abs_price_move_pct {
                "s_directional_flow_materiality"
            } else {
                "s_price_confirmation"
            }
            .to_string(),
        );
        return assessment(
            episode,
            ContractEventImpactGrade::S,
            ImpactGradeState::Confirmed,
            reason_codes,
            evidence,
            &grade_config.grade_version,
            assessed_at_ms,
        );
    }
    if !has_s_hard_evidence {
        reason_codes.push("s_hard_evidence_missing".to_string());
    } else {
        reason_codes.push("s_confirmation_requirements_missing".to_string());
    }

    let a_eligible = episode.data_quality >= a.min_data_quality
        && percentile >= a.min_robust_percentile
        && robust_z >= a.min_robust_z.unwrap_or(f64::INFINITY)
        && (price_move_pct >= a.min_abs_price_move_pct || directional_flow_confirmed)
        && materiality_gate(
            is_btc,
            episode.total_volume_btc,
            episode.total_notional_usd,
            a.min_event_volume_btc,
            Some(materiality.a_min_event_notional_usd),
        );
    if a_eligible {
        reason_codes.push("a_historical_outlier".to_string());
        reason_codes.push("a_major_confirmed_event".to_string());
        if directional_flow_confirmed && price_move_pct < a.min_abs_price_move_pct {
            reason_codes.push("directional_flow_materiality_not_actor_attribution".to_string());
        }
        let state = if !has_s_hard_evidence
            && percentile >= s.min_robust_percentile
            && (price_move_pct >= s.min_abs_price_move_pct || directional_flow_confirmed)
            && ((is_btc
                && episode.total_volume_btc >= s.min_unique_turnover_btc.unwrap_or(f64::INFINITY))
                || episode.total_notional_usd >= materiality.s_min_unique_turnover_notional_usd)
        {
            reason_codes.push("provisional_pending_s_hard_evidence".to_string());
            ImpactGradeState::Provisional
        } else {
            ImpactGradeState::Confirmed
        };
        return assessment(
            episode,
            ContractEventImpactGrade::A,
            state,
            reason_codes,
            evidence,
            &grade_config.grade_version,
            assessed_at_ms,
        );
    }

    let b_materiality_met = materiality_gate(
        is_btc,
        episode.total_volume_btc,
        episode.total_notional_usd,
        b.min_event_volume_btc,
        Some(materiality.b_min_event_notional_usd),
    );
    let b_percentile_met = percentile >= b.min_robust_percentile;
    let b_robust_z_met = robust_z >= b.min_robust_z.unwrap_or(f64::INFINITY);
    let b_price_met = price_move_pct >= b.min_abs_price_move_pct || directional_flow_confirmed;
    let b_eligible = episode.data_quality >= b.min_data_quality
        && b_materiality_met
        && b_percentile_met
        && b_robust_z_met
        && b_price_met;
    let grade = if b_eligible {
        reason_codes.push("b_material_confirmed_event".to_string());
        ContractEventImpactGrade::B
    } else {
        for (met, reason) in [
            (b_materiality_met, "c_below_materiality_floor"),
            (b_percentile_met, "c_below_percentile_floor"),
            (b_robust_z_met, "c_below_robust_z_floor"),
            (b_price_met, "c_price_confirmation_missing"),
        ] {
            if !met {
                reason_codes.push(reason.to_string());
            }
        }
        ContractEventImpactGrade::C
    };
    assessment(
        episode,
        grade,
        ImpactGradeState::Confirmed,
        reason_codes,
        evidence,
        &grade_config.grade_version,
        assessed_at_ms,
    )
}

/// Append diagnostics after the canonical evaluator has finished. Nothing in
/// this report participates in choosing the grade, state or notification gate.
fn attach_assessment_explanation(
    value: &mut ContractEventImpactAssessment,
    episode: &ContractImpactEpisode,
    config: &ContractWhaleRuntimeConfig,
) {
    let finite = |v: f64| v.is_finite().then_some(v);
    let nonnegative = |v: Option<f64>| v.filter(|v| v.is_finite() && *v >= 0.0);
    let grades = &config.impact_grade_v3;
    let materiality = grades.materiality_for_symbol(&episode.symbol);
    let is_btc = episode.symbol.eq_ignore_ascii_case("BTC");
    let eligible_sources = config.threshold_profile_resolution().eligible_keys();
    let confirmed_sources = episode
        .confirmed_sources
        .iter()
        .map(|source| source.trim().to_ascii_lowercase())
        .filter(|source| eligible_sources.contains(source))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let required_sources = grades
        .min_confirmed_sources
        .min(eligible_sources.len())
        .max(1);
    value.evidence.assessment_inputs = Some(ImpactAssessmentInputs {
        episode_start_ms: episode.start_time_ms,
        episode_end_ms: episode.end_time_ms,
        total_volume_native: finite(episode.total_volume_btc),
        total_notional_usd: finite(episode.total_notional_usd),
        net_volume_native: finite(episode.net_volume_btc),
        native_unit: episode.symbol.to_ascii_uppercase(),
        volume_basis: episode.volume_basis.clone(),
        eligible_sources,
        confirmed_sources: confirmed_sources.clone(),
        required_source_count: required_sources,
        directional_flow_score: None,
        directional_flow_score_threshold: Some(80.0),
        net_dominance_ratio: None,
        net_dominance_threshold: Some(0.30),
    });
    let window = episode
        .baseline_context
        .as_ref()
        .map(|c| c.window_sec)
        .filter(|w| *w > 0);
    let retained_days = config.retention.flow_1s_days;
    let configured_days = grades.baseline_lookback_days.min(retained_days).max(0) as f64;
    let context_days = episode.baseline_context.as_ref().map(|c| {
        c.lookback_to_ms
            .saturating_sub(c.lookback_from_ms)
            .saturating_add(1)
            .max(0) as f64
            / 86_400_000.0
    });
    let effective_days = context_days
        .map(|d| d.min(configured_days))
        .unwrap_or(configured_days);
    let capacity = window.map(|w| (effective_days * 86_400.0 / w as f64).floor() as u64);
    let mut tail_tiers = Vec::new();
    let mut tier_checks = Vec::new();
    let percentile = episode
        .robust_percentile
        .filter(|p| p.is_finite() && (0.0..=100.0).contains(p));
    let robust_z = episode.robust_z.and_then(finite);
    let price = nonnegative(episode.peak_abs_price_move_pct);
    let volume = finite(episode.total_volume_btc);
    let notional = finite(episode.total_notional_usd);
    let net = finite(episode.net_volume_btc);
    let flow_score = percentile
        .zip(robust_z)
        .zip(net.zip(volume))
        .filter(|(_, (_, total))| *total > 0.0)
        .map(|((p, z), (net, total))| dual_axis_flow_score(p, z, net, total));
    let dominance = net
        .zip(volume)
        .filter(|(_, total)| *total > 0.0)
        .map(|(net, total)| net.abs() / total);
    let directional = flow_score
        .zip(dominance)
        .map(|(score, ratio)| score >= 80.0 && ratio >= 0.30);
    if let Some(inputs) = &mut value.evidence.assessment_inputs {
        inputs.directional_flow_score = flow_score;
        inputs.net_dominance_ratio = dominance;
    }
    let required_baseline = episode
        .baseline_context
        .as_ref()
        .map(|c| grades.baseline_min_samples_for_window(c.window_sec))
        .unwrap_or(grades.baseline_min_samples);
    for (grade, tier, money_threshold) in [
        (
            ContractEventImpactGrade::B,
            &grades.b,
            materiality.b_min_event_notional_usd,
        ),
        (
            ContractEventImpactGrade::A,
            &grades.a,
            materiality.a_min_event_notional_usd,
        ),
        (ContractEventImpactGrade::S, &grades.s, f64::INFINITY),
    ] {
        let tail_required = tail_required_samples(tier.min_robust_percentile);
        let reachable = capacity.map(|max| max >= tail_required as u64);
        tail_tiers.push(ImpactTailTierSupport {
            grade,
            target_tail_samples: tail_required,
            reachable,
            reason_code: match reachable {
                Some(false) => Some("tail_target_exceeds_retained_window_capacity".into()),
                None => Some("baseline_window_unrecorded".into()),
                _ => None,
            },
        });
        let mut checks = vec![
            threshold_check(
                "baseline_samples",
                Some(episode.baseline_sample_count as f64),
                Some(required_baseline as f64),
                "samples",
            ),
            threshold_check(
                "data_quality",
                Some(episode.data_quality as f64),
                Some(tier.min_data_quality.max(grades.b.min_data_quality.max(70)) as f64),
                "score/100",
            ),
            threshold_check(
                "confirmed_sources",
                Some(confirmed_sources.len() as f64),
                Some(required_sources as f64),
                "venues",
            ),
            ImpactGradeCheck {
                code: "market_evidence".into(),
                passed: Some(
                    volume.is_some_and(|v| v > 0.0)
                        && notional.is_some_and(|v| v > 0.0)
                        && net.is_some(),
                ),
                actual: None,
                threshold: None,
                unit: "validity".into(),
                basis: Some("valid_positive_totals_and_finite_net".into()),
            },
            ImpactGradeCheck {
                code: "price_response_present".into(),
                passed: price.map(|_| true),
                actual: price,
                threshold: Some(0.0),
                unit: "%".into(),
                basis: Some("observed_finite_nonnegative_price".into()),
            },
            threshold_check(
                "robust_percentile",
                percentile,
                finite(tier.min_robust_percentile),
                "%",
            ),
            threshold_check(
                "tail_samples",
                Some(episode.baseline_sample_count as f64),
                Some(tail_required as f64),
                "samples",
            ),
        ];
        if grade != ContractEventImpactGrade::S {
            checks.push(threshold_check(
                "robust_z",
                robust_z,
                tier.min_robust_z.and_then(finite),
                "z",
            ));
            let native_floor = is_btc
                .then_some(tier.min_event_volume_btc)
                .flatten()
                .and_then(finite);
            let usd_floor = finite(money_threshold);
            let native_met = native_floor
                .map(|floor| volume.map(|v| v >= floor))
                .unwrap_or(Some(false));
            let usd_met = usd_floor.and_then(|floor| notional.map(|v| v >= floor));
            checks.push(ImpactGradeCheck {
                code: "materiality_or".into(),
                passed: alternative_result(&[native_met, usd_met]),
                actual: None,
                threshold: None,
                unit: "OR".into(),
                basis: Some(alternative_basis(&[
                    ("native_btc", native_met),
                    ("usd", usd_met),
                ])),
            });
        } else {
            // S has no Z floor, but the canonical evaluator still requires a
            // finite baseline Z before considering any tier.
            checks.push(ImpactGradeCheck {
                code: "robust_z_present".into(),
                passed: robust_z.map(|_| true),
                actual: robust_z,
                threshold: None,
                unit: "z".into(),
                basis: Some("finite_baseline_z_required".into()),
            });
            let native_liq = is_btc
                .then_some(tier.min_live_liquidation_btc)
                .flatten()
                .and_then(finite);
            let native_turnover = is_btc
                .then_some(tier.min_unique_turnover_btc)
                .flatten()
                .and_then(finite);
            let usd_liq = finite(materiality.s_min_live_liquidation_notional_usd);
            let usd_turnover = finite(materiality.s_min_unique_turnover_notional_usd);
            let liq = nonnegative(episode.live_liquidation_btc);
            let liq_usd = nonnegative(episode.live_liquidation_notional_usd);
            let turnover = nonnegative(episode.unique_turnover_btc);
            let turnover_usd = nonnegative(episode.unique_turnover_notional_usd);
            let hard_branches = [
                (
                    "live_liquidation_native_btc",
                    native_liq
                        .map(|floor| liq.map(|v| v >= floor))
                        .unwrap_or(Some(false)),
                ),
                (
                    "unique_turnover_native_btc",
                    native_turnover
                        .map(|floor| turnover.map(|v| v >= floor))
                        .unwrap_or(Some(false)),
                ),
                (
                    "live_liquidation_usd",
                    usd_liq.and_then(|floor| liq_usd.map(|v| v >= floor)),
                ),
                (
                    "unique_turnover_usd",
                    usd_turnover.and_then(|floor| turnover_usd.map(|v| v >= floor)),
                ),
            ];
            checks.push(ImpactGradeCheck {
                code: "s_hard_evidence_or".into(),
                passed: alternative_result(&hard_branches.map(|(_, result)| result)),
                actual: None,
                threshold: None,
                unit: "OR".into(),
                basis: Some(alternative_basis(&hard_branches)),
            });
        }
        checks.push(ImpactGradeCheck {
            code: "price_or_directional_flow".into(),
            passed: alternative_result(&[
                price.map(|p| p >= tier.min_abs_price_move_pct),
                directional,
            ]),
            actual: price,
            threshold: finite(tier.min_abs_price_move_pct),
            unit: "% OR flow".into(),
            basis: Some(alternative_basis(&[
                (
                    "price_response",
                    price.map(|p| p >= tier.min_abs_price_move_pct),
                ),
                ("directional_flow", directional),
            ])),
        });
        let eligible = checks.iter().all(|c| c.passed == Some(true));
        tier_checks.push(ImpactTierChecks {
            grade,
            eligible,
            checks,
        });
    }
    let next_grade = if value.state == ImpactGradeState::EvidenceInsufficient {
        None
    } else {
        match value.grade {
            ContractEventImpactGrade::C => Some(ContractEventImpactGrade::B),
            ContractEventImpactGrade::B => Some(ContractEventImpactGrade::A),
            ContractEventImpactGrade::A => Some(ContractEventImpactGrade::S),
            ContractEventImpactGrade::S => None,
        }
    };
    value.evidence.next_tier_missing = next_grade
        .and_then(|grade| tier_checks.iter().find(|tier| tier.grade == grade))
        .map(|tier| ImpactNextTierMissing {
            grade: tier.grade,
            checks: tier
                .checks
                .iter()
                .filter(|c| c.passed != Some(true))
                .cloned()
                .collect(),
        });
    value.evidence.grade_checks = Some(tier_checks);
    value.evidence.tail_support = Some(ImpactTailSupport {
        baseline_sample_count: episode.baseline_sample_count,
        effective_lookback_days: effective_days,
        retained_days,
        window_sec: window,
        max_window_samples: capacity,
        tiers: tail_tiers,
    });
}

fn threshold_check(
    code: &str,
    actual: Option<f64>,
    threshold: Option<f64>,
    unit: &str,
) -> ImpactGradeCheck {
    ImpactGradeCheck {
        code: code.into(),
        passed: actual.zip(threshold).map(|(v, t)| v >= t),
        actual,
        threshold,
        unit: unit.into(),
        basis: None,
    }
}

fn alternative_result(branches: &[Option<bool>]) -> Option<bool> {
    if branches.iter().any(|branch| *branch == Some(true)) {
        Some(true)
    } else if branches.iter().all(Option::is_some) {
        Some(false)
    } else {
        None
    }
}

fn alternative_basis(branches: &[(&str, Option<bool>)]) -> String {
    let passing = branches
        .iter()
        .filter_map(|(code, result)| (*result == Some(true)).then_some(*code))
        .collect::<Vec<_>>();
    if !passing.is_empty() {
        passing.join("+")
    } else if branches.iter().all(|(_, result)| result.is_some()) {
        "neither".into()
    } else {
        "unavailable".into()
    }
}

fn tail_required_samples(percentile: f64) -> usize {
    if percentile < 100.0 {
        ((500.0 / (100.0 - percentile) - 1e-7).ceil().max(2.0)) as usize
    } else {
        usize::MAX
    }
}

fn materiality_gate(
    is_btc: bool,
    volume: f64,
    notional: f64,
    min_volume: Option<f64>,
    min_notional: Option<f64>,
) -> bool {
    let notional_ok = min_notional
        .map(|threshold| notional >= threshold)
        .unwrap_or(false);
    if !is_btc {
        return notional_ok;
    }
    volume >= min_volume.unwrap_or(f64::INFINITY) || notional_ok
}

fn dual_axis_flow_score(percentile: f64, robust_z: f64, net_volume: f64, total_volume: f64) -> f64 {
    let percentile_score = ((percentile - 50.0) * 2.0).clamp(0.0, 100.0);
    let z_score = (robust_z.max(0.0) / 6.0 * 100.0).clamp(0.0, 100.0);
    let dominance = if total_volume > f64::EPSILON {
        (net_volume.abs() / total_volume).clamp(0.0, 1.0) * 100.0
    } else {
        0.0
    };
    (percentile_score * 0.5 + z_score * 0.3 + dominance * 0.2).clamp(0.0, 100.0)
}

fn dual_axis_market_score(price_move_pct: f64, oi_change_pct: Option<f64>, hard_score: f64) -> f64 {
    let price = (price_move_pct.abs() / 1.0 * 100.0).clamp(0.0, 100.0);
    let oi = (oi_change_pct.unwrap_or_default().abs() / 1.0 * 100.0).clamp(0.0, 100.0);
    let hard = hard_score.clamp(0.0, 100.0);
    (price * 0.45 + oi * 0.2 + hard * 0.35).clamp(0.0, 100.0)
}

/// Assess an aggregated episode while retaining the source lifecycle event as
/// the lookup key. One episode can span several adjacent lifecycle fragments;
/// every source event must still resolve to the same persisted assessment.
pub fn assess_contract_impact_episode_for_event(
    episode: &ContractImpactEpisode,
    event_id: &str,
    config: &ContractWhaleRuntimeConfig,
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    let mut assessment = assess_contract_impact_episode(episode, config, assessed_at_ms);
    assessment.event_id = event_id.to_string();
    assessment
}

fn assessment(
    episode: &ContractImpactEpisode,
    grade: ContractEventImpactGrade,
    state: ImpactGradeState,
    reason_codes: Vec<String>,
    evidence: ImpactGradeEvidence,
    grade_version: &str,
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    let status = match state {
        ImpactGradeState::Confirmed => AssessmentStatus::Graded,
        ImpactGradeState::Provisional => AssessmentStatus::AssessmentPending,
        ImpactGradeState::EvidenceInsufficient => {
            if reason_codes.iter().any(|code| code == "evidence_missing") {
                AssessmentStatus::EvidenceMissing
            } else {
                AssessmentStatus::BaselineInsufficient
            }
        }
    };
    ContractEventImpactAssessment {
        event_id: episode.episode_id.clone(),
        episode_id: episode.episode_id.clone(),
        symbol: episode.symbol.clone(),
        grade_version: grade_version.to_string(),
        grade,
        state,
        status,
        reason_codes,
        assessed_at_ms,
        evidence,
    }
}

#[cfg(test)]
mod canonical_grade_tests {
    use super::*;

    #[test]
    fn explanation_preserves_all_canonical_fields_across_boundaries() {
        let config = config();
        for percentile in [None, Some(50.0), Some(99.0), Some(99.5), Some(99.95)] {
            for z in [None, Some(0.0), Some(2.5), Some(3.99), Some(4.0), Some(6.0)] {
                for price in [None, Some(0.0), Some(0.5), Some(2.0)] {
                    for samples in [0, 499, 500, 999, 1000, 9999, 10000, 20000] {
                        let mut episode = episode();
                        episode.robust_percentile = percentile;
                        episode.robust_z = z;
                        episode.peak_abs_price_move_pct = price;
                        episode.baseline_sample_count = samples;
                        let canonical =
                            assess_contract_impact_episode_canonical(&episode, &config, 0);
                        let mut explained = assess_contract_impact_episode(&episode, &config, 0);
                        explained.evidence.assessment_inputs = None;
                        explained.evidence.grade_checks = None;
                        explained.evidence.next_tier_missing = None;
                        explained.evidence.tail_support = None;
                        assert_eq!(
                            serde_json::to_value(explained).unwrap(),
                            serde_json::to_value(canonical).unwrap()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn main_force_material_flow_has_no_point_one_percent_grade_cliff() {
        let config = config();
        let mut value = episode();
        value.live_liquidation_btc = None;
        value.live_liquidation_notional_usd = None;
        for price_move in [0.05, 0.099, 0.100, 0.101, 0.12, 0.20, 0.50] {
            value.peak_abs_price_move_pct = Some(price_move);
            let assessment = assess_contract_impact_episode(&value, &config, value.end_time_ms);
            assert_eq!(
                assessment.grade,
                ContractEventImpactGrade::A,
                "move={price_move}"
            );
            assert!(
                !assessment
                    .reason_codes
                    .iter()
                    .any(|reason| reason.contains("absorption")),
                "material flow alone is not passive execution proof"
            );
        }
    }

    #[test]
    fn main_force_balanced_churn_does_not_receive_directional_flow_confirmation() {
        let config = config();
        let mut value = episode();
        value.live_liquidation_btc = None;
        value.live_liquidation_notional_usd = None;
        value.net_volume_btc = 0.0;
        value.peak_abs_price_move_pct = Some(0.05);
        assert_eq!(
            assess_contract_impact_episode(&value, &config, 0).grade,
            ContractEventImpactGrade::C
        );
    }

    fn config() -> ContractWhaleRuntimeConfig {
        let mut config = ContractWhaleRuntimeConfig::default();
        config.exchanges.bitfinex.enabled = false;
        config
    }

    fn episode() -> ContractImpactEpisode {
        ContractImpactEpisode {
            episode_id: "canonical-grade-episode".into(),
            symbol: "BTC".into(),
            start_time_ms: 1_700_000_000_000,
            end_time_ms: 1_700_000_060_000,
            source_event_ids: vec!["canonical-grade-source".into()],
            peak_window_volume_btc: 8_000.0,
            total_volume_btc: 8_000.0,
            total_notional_usd: 500_000_000.0,
            net_volume_btc: 6_000.0,
            unique_turnover_btc: None,
            unique_turnover_notional_usd: None,
            live_liquidation_btc: Some(2_500.0),
            live_liquidation_notional_usd: Some(250_000_000.0),
            peak_abs_price_move_pct: Some(2.0),
            peak_abs_oi_change_pct: Some(0.4),
            confirmed_sources: vec!["binance".into()],
            data_quality: 90,
            robust_percentile: Some(99.95),
            robust_z: Some(6.0),
            baseline_sample_count: 20_000,
            baseline_context: None,
            volume_basis: None,
        }
    }

    #[test]
    fn canonical_grade_binance_only_reaches_s_without_lowering_hard_floors() {
        let config = config();
        let value = assess_contract_impact_episode(&episode(), &config, 1_700_000_060_000);
        assert_eq!(value.grade, ContractEventImpactGrade::S);
        assert_eq!(value.status, AssessmentStatus::Graded);
        assert_eq!(value.grade_version, "cwm_impact_v3_5");
        assert_eq!(value.evidence.confirmed_source_count, 1);
        assert_eq!(value.evidence.confidence_score, Some(93.0));
        let mut ordinary = episode();
        ordinary.live_liquidation_btc = None;
        ordinary.live_liquidation_notional_usd = None;
        assert_ne!(
            assess_contract_impact_episode(&ordinary, &config, 0).grade,
            ContractEventImpactGrade::S
        );
    }

    #[test]
    fn canonical_grade_extra_expected_venue_cannot_be_replaced_by_duplicate_or_spot_oi() {
        let config = ContractWhaleRuntimeConfig::default();
        let mut episode = episode();
        episode.confirmed_sources = vec![
            "binance".into(),
            "BINANCE".into(),
            "binance_spot".into(),
            "binance_oi".into(),
            "coinbase".into(),
        ];
        let value = assess_contract_impact_episode(&episode, &config, 0);
        assert_eq!(value.status, AssessmentStatus::EvidenceMissing);
        assert_eq!(value.evidence.confirmed_source_count, 1);
        assert!(value
            .reason_codes
            .contains(&"configured_eligible_sources:binance,bitfinex".into()));
    }

    #[test]
    fn canonical_grade_missing_stale_or_invalid_evidence_stays_ungraded() {
        let config = config();
        for case in 0..7 {
            let mut episode = episode();
            // Stale trades must be excluded from confirmed_sources by the producer.
            match case {
                0 => episode.confirmed_sources.clear(),
                1 => episode.data_quality = 0,
                2 => episode.peak_abs_price_move_pct = None,
                3 => episode.peak_abs_price_move_pct = Some(f64::NAN),
                4 => episode.baseline_sample_count = 0,
                5 => episode.robust_percentile = Some(f64::NAN),
                _ => episode.robust_z = Some(f64::INFINITY),
            }
            let value = assess_contract_impact_episode(&episode, &config, 0);
            assert_ne!(value.status, AssessmentStatus::Graded, "case {case}");
            assert_eq!(
                value.state,
                ImpactGradeState::EvidenceInsufficient,
                "case {case}"
            );
        }
    }

    #[test]
    fn canonical_grade_uses_usd_for_non_btc_market_axis_and_materiality() {
        let config = config();
        let mut first = episode();
        first.symbol = "ETH".into();
        first.peak_abs_price_move_pct = Some(0.6);
        first.live_liquidation_notional_usd = Some(25_000_000.0);
        first.live_liquidation_btc = Some(20_000.0);
        let mut second = first.clone();
        second.symbol = "SOL".into();
        second.live_liquidation_btc = Some(200.0);
        let a = assess_contract_impact_episode(&first, &config, 0);
        let b = assess_contract_impact_episode(&second, &config, 0);
        assert_eq!(a.grade, ContractEventImpactGrade::A);
        assert_eq!(a.grade, b.grade);
        assert_eq!(
            a.evidence.market_impact_score,
            b.evidence.market_impact_score
        );
        first.total_notional_usd = 10_000_000.0;
        assert_eq!(
            assess_contract_impact_episode(&first, &config, 0).grade,
            ContractEventImpactGrade::C
        );
    }
}
