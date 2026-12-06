//! BTC's canonical letters describe causal anonymous behavior evidence. Legacy
//! market-importance scores remain diagnostics and cannot create a behavior.

use serde::{Deserialize, Serialize};

use super::{
    behavior_process::{build_behavior_processes, BehaviorProcessState},
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
        ImpactGradeEvidence, ImpactGradeState,
    },
    types::ContractWhaleSignal,
};

pub const BTC_BEHAVIOR_GRADE_POLICY: &str = "btc_behavior_grade_v1";
const VERSION_SUFFIX: &str = "_btc_behavior_v1";
const LOOKBACK_MS: i64 = 14_400_000;

pub fn canonical_grade_version(symbol: &str, configured_version: &str) -> String {
    if symbol.eq_ignore_ascii_case("BTC") && !configured_version.ends_with(VERSION_SUFFIX) {
        format!("{configured_version}{VERSION_SUFFIX}")
    } else {
        configured_version.to_string()
    }
}

/// Prepare the actual source and phase before the final notification gate.
/// A projected peak's grade or receipt must never authorize a newer phase.
pub fn prepare_behavior_phase_for_delivery(
    projected: &ContractWhaleSignal,
    transition: &super::behavior_process::BehaviorProcessTransition,
    raw: &ContractWhaleSignal,
    assessment: Option<&ContractEventImpactAssessment>,
    now_ms: i64,
) -> Option<ContractWhaleSignal> {
    let mut signal = super::behavior_process::behavior_phase_source(projected, transition, raw)?;
    if let Some(assessment) = assessment {
        if assessment.event_id != raw.id || assessment.symbol != raw.symbol {
            return None;
        }
        super::impact_grade::apply_impact_assessment_to_signal(&mut signal, assessment);
    }
    if super::discord_notifier::c_grade_is_display_only(&signal)
        || !super::behavior_process::decorate_behavior_transition(&mut signal, transition, now_ms)
    {
        return None;
    }
    signal.discord_sent = false;
    signal.discord_sent_at = None;
    Some(signal)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BehaviorRatingEvidence {
    pub policy_version: String,
    pub source_event_id: String,
    pub causal_cutoff_ms: i64,
    pub process_id: Option<String>,
    pub behavior: String,
    pub process_state: String,
    pub qualified_independent_windows: usize,
    pub closed_minute_bins: usize,
    pub latest_window_qualified: bool,
    pub qualified_window_ids: Vec<String>,
    pub context_loaded_rows: usize,
    pub context_truncated: bool,
    pub supporting_evidence: Vec<String>,
    pub contradicting_evidence: Vec<String>,
    pub missing_evidence: Vec<String>,
    pub market_impact_grade: Option<Grade>,
    pub market_impact_state: Option<String>,
    pub market_impact_is_causal: bool,
    pub grade_semantics: String,
}

/// Source cutoff owns the grade permanently. Later confirmations, current
/// prices, forecasts and post-event markouts cannot promote an earlier source.
pub fn assess_btc_behavior_grade(
    market: &ContractEventImpactAssessment,
    source: &ContractWhaleSignal,
    history: &[ContractWhaleSignal],
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    if !source.symbol.eq_ignore_ascii_case("BTC") {
        return market.clone();
    }
    let cutoff = source.ts.saturating_add(1);
    let diagnostic_causal = market.symbol.eq_ignore_ascii_case("BTC")
        && market.evidence.assessment_inputs.as_ref().is_some_and(|v| {
            v.episode_start_ms > 0
                && v.episode_start_ms < cutoff
                && (source.ts..=cutoff).contains(&v.episode_end_ms)
        });
    let mut value = market.clone();
    value.event_id = source.id.clone();
    value.episode_id = format!("btc-behavior:{}", source.id);
    value.symbol = "BTC".into();
    value.grade_version = canonical_grade_version("BTC", &market.grade_version);
    value.grade = Grade::C;
    value.state = ImpactGradeState::Confirmed;
    value.status = AssessmentStatus::Graded;
    value.assessed_at_ms = assessed_at_ms;
    // Legacy baseline/error reasons must not override the new behavior state
    // when storage reconstructs AssessmentStatus from state and reason codes.
    value.reason_codes = vec!["btc_behavior_no_qualified_pattern".into()];
    value.evidence = if diagnostic_causal {
        market.evidence.clone()
    } else {
        ImpactGradeEvidence::default()
    };
    value.evidence.data_quality = source.data_quality;
    let mut rating = BehaviorRatingEvidence {
        policy_version: BTC_BEHAVIOR_GRADE_POLICY.into(),
        source_event_id: source.id.clone(),
        causal_cutoff_ms: cutoff,
        process_id: None,
        behavior: "unclear_public_flow".into(),
        process_state: "observed".into(),
        qualified_independent_windows: 0,
        closed_minute_bins: 0,
        latest_window_qualified: false,
        qualified_window_ids: Vec::new(),
        context_loaded_rows: 0,
        context_truncated: false,
        supporting_evidence: Vec::new(),
        contradicting_evidence: Vec::new(),
        missing_evidence: Vec::new(),
        market_impact_grade: diagnostic_causal.then_some(market.grade),
        market_impact_state: diagnostic_causal.then(|| market.state.as_str().to_string()),
        market_impact_is_causal: diagnostic_causal,
        grade_semantics: "event_time_anonymous_behavior_evidence_not_actor_identity_or_forecast"
            .into(),
    };
    if source.ts <= 0
        || source.ts >= assessed_at_ms
        || !source.read_only
        || source.execution_enabled
    {
        value.reason_codes = vec![
            "evidence_missing".into(),
            "btc_behavior_source_invalid".into(),
        ];
        value.state = ImpactGradeState::EvidenceInsufficient;
        value.status = AssessmentStatus::EvidenceMissing;
        rating
            .missing_evidence
            .push("valid_causal_readonly_source".into());
        value.evidence.behavior_rating = Some(rating);
        return value;
    }
    let mut rows = history
        .iter()
        .filter(|row| {
            row.symbol.eq_ignore_ascii_case("BTC")
                && row.ts >= cutoff.saturating_sub(LOOKBACK_MS)
                && (row.ts < source.ts || row.id == source.id)
                && row.ts <= source.ts
        })
        .cloned()
        .collect::<Vec<_>>();
    rows.sort_by(|a, b| (b.ts, b.window_sec, &b.id).cmp(&(a.ts, a.window_sec, &a.id)));
    rating.context_truncated = rows.len() > 200;
    rows.truncate(200);
    rating.context_loaded_rows = rows.len();
    rows.push(source.clone());
    let process = build_behavior_processes(&rows, cutoff)
        .into_iter()
        .find(|p| p.latest_source_event_id == source.id && p.source_event_ids.contains(&source.id));
    if let Some(process) = process {
        // independent_windows counts admitted sources, which is weaker than a
        // qualified behavior confirmation. Count actual trailing qualified bins.
        let qualified = process
            .windows
            .iter()
            .rev()
            .take_while(|w| w.qualified)
            .count();
        let known = process.behavior != "unclear_public_flow";
        let active = matches!(
            process.state,
            BehaviorProcessState::Waiting
                | BehaviorProcessState::Confirmed
                | BehaviorProcessState::Strengthened
        );
        let usable = known
            && active
            && process.latest_window_qualified
            && process.contradicting_evidence.is_empty();
        if usable {
            value.grade = Grade::B;
            value.reason_codes = vec!["btc_behavior_candidate_single_qualified_window".into()];
            if matches!(
                process.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            ) && (qualified >= 2 || process.latest_closed_minute_bins >= 15)
            {
                value.grade = Grade::A;
                value.reason_codes = vec!["btc_behavior_confirmed_independent_execution".into()];
                if process.state == BehaviorProcessState::Strengthened
                    && qualified >= 3
                    && source.data_quality >= 90
                    && diagnostic_causal
                    && market.grade == Grade::S
                    && market.state == ImpactGradeState::Confirmed
                    && market.status == AssessmentStatus::Graded
                {
                    value.grade = Grade::S;
                    value.reason_codes =
                        vec!["btc_behavior_strengthened_with_causal_extreme_impact".into()];
                }
            }
        }
        rating.process_id = Some(process.process_id);
        rating.behavior = process.behavior;
        rating.process_state = serde_json::to_value(process.state)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_else(|| "observed".into());
        rating.qualified_independent_windows = qualified;
        rating.qualified_window_ids = process
            .windows
            .iter()
            .rev()
            .take_while(|w| w.qualified)
            .map(|w| w.source_event_id.clone())
            .collect();
        rating.closed_minute_bins = process.latest_closed_minute_bins;
        rating.latest_window_qualified = process.latest_window_qualified;
        rating.supporting_evidence = process.supporting_evidence;
        rating.contradicting_evidence = process.contradicting_evidence;
        rating.missing_evidence = process.missing_evidence;
    }
    value.evidence.behavior_rating = Some(rating);
    value
}
