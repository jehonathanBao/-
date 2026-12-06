//! Source-owned, read-only native-volume reference grades. These thresholds
//! are rough estimates and never authorize execution or predict remaining moves.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::{
    impact_grade::{
        AssessmentStatus, ContractEventImpactAssessment, ContractEventImpactGrade as Grade,
        ImpactGradeState,
    },
    types::{
        ContractFlowBucket, ContractWhaleDirection, ContractWhaleMarketType, ContractWhaleSignal,
    },
};

pub const VOLUME_GRADE_POLICY: &str = "volume_timeframe_grade_v1";
const VERSION_SUFFIX: &str = "_volume_timeframe_v1";
const BEHAVIOR_SUFFIX: &str = "_btc_behavior_v1";
const MAX_GAP_MS: i64 = 15_000;
const QUANTITY_BASIS: &str = "observed_binance_perp_aggregate_base_not_proven_full_market_capture";
const AVAILABILITY_SEMANTICS: &str = "read_at_assessment_not_historical_receive_time";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeRatingEvidence {
    pub policy_version: String,
    pub source_event_id: String,
    pub symbol: String,
    pub source_cutoff_ms: i64,
    pub assessed_at_ms: i64,
    pub quantity_basis: String,
    pub calibration_status: String,
    pub selected_window_sec: Option<u64>,
    pub reference_timeframe: Option<String>,
    pub grade: Option<Grade>,
    pub is_candidate: bool,
    pub direction: Option<String>,
    pub total_volume_base: Option<f64>,
    pub net_volume_base: Option<f64>,
    pub abs_net_volume_base: Option<f64>,
    pub windows: Vec<VolumeWindowEvidence>,
    pub reason_codes: Vec<String>,
    pub availability_semantics: String,
    /// Frozen old-policy importance gate; never substitutes for the main grade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notification_diagnostic: Option<VolumeNotificationDiagnostic>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeNotificationDiagnostic {
    pub grade_version: String,
    pub grade: Grade,
    pub state: ImpactGradeState,
    pub status: AssessmentStatus,
    pub data_quality: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeWindowEvidence {
    pub window_sec: u64,
    pub start_ms: i64,
    pub end_ms: i64,
    pub buy_base: f64,
    pub sell_base: f64,
    pub total_base: f64,
    pub net_base: f64,
    pub observed_seconds: usize,
    pub expected_seconds: usize,
    pub max_gap_ms: i64,
    pub grade: Option<Grade>,
    pub status: String,
    pub reason_codes: Vec<String>,
}

pub fn canonical_grade_version(symbol: &str, configured: &str) -> String {
    if !supported_symbol(symbol) {
        return configured.to_string();
    }
    let mut base = configured;
    while let Some(stripped) = base
        .strip_suffix(VERSION_SUFFIX)
        .or_else(|| base.strip_suffix(BEHAVIOR_SUFFIX))
    {
        base = stripped;
    }
    format!("{base}{VERSION_SUFFIX}")
}

pub fn is_volume_grade_version(version: &str) -> bool {
    version.len() > VERSION_SUFFIX.len() && version.ends_with(VERSION_SUFFIX)
}

pub fn assess_volume_grade(
    source: &ContractWhaleSignal,
    buckets: &[ContractFlowBucket],
    assessed_at_ms: i64,
) -> VolumeRatingEvidence {
    let cutoff = source_cutoff(source);
    let complete_end = cutoff.div_euclid(1000).saturating_mul(1000);
    let mut value = VolumeRatingEvidence {
        policy_version: VOLUME_GRADE_POLICY.into(),
        source_event_id: source.id.clone(),
        symbol: source.symbol.to_ascii_uppercase(),
        source_cutoff_ms: cutoff,
        assessed_at_ms,
        quantity_basis: QUANTITY_BASIS.into(),
        calibration_status: "rough_estimate".into(),
        selected_window_sec: None,
        reference_timeframe: None,
        grade: None,
        is_candidate: false,
        direction: None,
        total_volume_base: None,
        net_volume_base: None,
        abs_net_volume_base: None,
        windows: Vec::new(),
        reason_codes: Vec::new(),
        availability_semantics: AVAILABILITY_SEMANTICS.into(),
        notification_diagnostic: None,
    };
    let source_reasons = source_reasons(source, assessed_at_ms);
    for seconds in [300, 900] {
        let mut window = assess_window(source, buckets, seconds, complete_end);
        // Source quality and readonly identity apply to both windows. Measured
        // quantities remain diagnostics; an invalid source cannot receive a tier.
        if !source_reasons.is_empty() {
            window.grade = None;
            window.status = "unavailable".into();
            window.reason_codes.extend(source_reasons.iter().cloned());
        }
        value.windows.push(window);
    }
    for window in &value.windows {
        for reason in &window.reason_codes {
            push_reason(&mut value.reason_codes, reason);
        }
    }
    if buckets
        .iter()
        .any(|bucket| bucket.ts_bucket >= complete_end)
    {
        push_reason(&mut value.reason_codes, "volume_rows_after_cutoff_ignored");
    }
    // Each window stands alone. No overlap is added twice. Stable iteration
    // prefers the first (300-second) window when both qualify for the same tier.
    let mut selected: Option<&VolumeWindowEvidence> = None;
    for window in &value.windows {
        if let Some(grade) = window.grade {
            if selected
                .and_then(|current| current.grade)
                .is_none_or(|current| rank(grade) > rank(current))
            {
                selected = Some(window);
            }
        }
    }
    if let Some(window) = selected {
        value.grade = window.grade;
        value.selected_window_sec = Some(window.window_sec);
        value.reference_timeframe = window.grade.map(|grade| timeframe(grade).into());
        value.is_candidate = window.grade == Some(Grade::S);
        value.direction = Some(direction(window.net_base).into());
        value.total_volume_base = Some(window.total_base);
        value.net_volume_base = Some(window.net_base);
        value.abs_net_volume_base = Some(window.net_base.abs());
        push_reason(&mut value.reason_codes, "volume_timeframe_thresholds_met");
    }
    value
}

pub fn apply_volume_grade(
    diagnostic: &ContractEventImpactAssessment,
    source: &ContractWhaleSignal,
    buckets: &[ContractFlowBucket],
    assessed_at_ms: i64,
) -> ContractEventImpactAssessment {
    if !supported_symbol(&source.symbol) {
        return diagnostic.clone();
    }
    let mut rating = assess_volume_grade(source, buckets, assessed_at_ms);
    if !is_volume_grade_version(&diagnostic.grade_version) {
        rating.notification_diagnostic = Some(VolumeNotificationDiagnostic {
            grade_version: diagnostic.grade_version.clone(),
            grade: diagnostic.grade,
            state: diagnostic.state,
            status: diagnostic.status,
            data_quality: diagnostic.evidence.data_quality,
        });
    }
    let mut value = diagnostic.clone();
    value.event_id = source.id.clone();
    value.episode_id = format!("volume-timeframe:{}", source.id);
    value.symbol = source.symbol.to_ascii_uppercase();
    value.grade_version = canonical_grade_version(&source.symbol, &diagnostic.grade_version);
    value.assessed_at_ms = assessed_at_ms;
    value.reason_codes = rating.reason_codes.clone();
    value.evidence.data_quality = source.data_quality;
    if let Some(grade) = rating.grade {
        value.grade = grade;
        // Confirmed means this version's deterministic threshold decision only.
        // All tiers remain rough_estimate, and S remains a candidate.
        value.state = ImpactGradeState::Confirmed;
        value.status = AssessmentStatus::Graded;
    } else {
        // The legacy storage enum has no UNRATED variant. The absent evidence
        // grade plus evidence-insufficient state is authoritative to projection.
        value.grade = Grade::C;
        value.state = ImpactGradeState::EvidenceInsufficient;
        value.status = AssessmentStatus::EvidenceMissing;
        push_reason(&mut value.reason_codes, "evidence_missing");
    }
    value.evidence.volume_rating = Some(rating);
    value
}

/// Admit only this policy's own source snapshot. Merged display can carry an
/// earlier native cutoff; delivery requires the exact source cutoff.
pub fn matches_source(
    assessment: &ContractEventImpactAssessment,
    source: &ContractWhaleSignal,
    exact_cutoff: bool,
) -> bool {
    let Some(rating) = assessment.evidence.volume_rating.as_ref() else {
        return false;
    };
    let cutoff = source_cutoff(source);
    if !supported_symbol(&source.symbol)
        || source.id.trim().is_empty()
        || source.ts <= 0
        || source.ts.checked_add(1).is_none()
        || assessment.event_id != source.id
        || rating.source_event_id != source.id
        || !assessment.symbol.eq_ignore_ascii_case(&source.symbol)
        || !rating.symbol.eq_ignore_ascii_case(&source.symbol)
        || rating.policy_version != VOLUME_GRADE_POLICY
        || !is_volume_grade_version(&assessment.grade_version)
        || canonical_grade_version(&source.symbol, &assessment.grade_version)
            != assessment.grade_version
        || rating.source_cutoff_ms <= 0
        || rating.source_cutoff_ms > cutoff
        || (exact_cutoff && rating.source_cutoff_ms != cutoff)
        || rating.assessed_at_ms != assessment.assessed_at_ms
        || rating.assessed_at_ms < rating.source_cutoff_ms
        || rating.calibration_status != "rough_estimate"
        || rating.quantity_basis != QUANTITY_BASIS
        || rating.availability_semantics != AVAILABILITY_SEMANTICS
        || rating.windows.len() != 2
    {
        return false;
    }
    // Display may retain the original decision after a merged source advances
    // its timestamp. Validate source safety without requiring a later display
    // timestamp to have existed at the original assessment time.
    let valid_source = source_reasons(source, rating.assessed_at_ms.max(cutoff)).is_empty();
    let complete_end = rating.source_cutoff_ms.div_euclid(1000) * 1000;
    if ![300, 900].iter().all(|seconds| {
        rating
            .windows
            .iter()
            .filter(|window| window.window_sec == *seconds)
            .count()
            == 1
    }) || rating
        .windows
        .iter()
        .any(|window| !coherent_window(window, source, complete_end, valid_source))
    {
        return false;
    }
    let selected = rating
        .windows
        .iter()
        .filter_map(|window| window.grade.map(|grade| (window, grade)))
        .max_by_key(|(window, grade)| (rank(*grade), std::cmp::Reverse(window.window_sec)));
    match (rating.grade, selected) {
        (Some(grade), Some((window, selected_grade))) => {
            let (Some(total), Some(net), Some(abs_net)) = (
                rating.total_volume_base,
                rating.net_volume_base,
                rating.abs_net_volume_base,
            ) else {
                return false;
            };
            assessment.grade == grade
                && grade == selected_grade
                && assessment.state == ImpactGradeState::Confirmed
                && assessment.status == AssessmentStatus::Graded
                && rating.is_candidate == (grade == Grade::S)
                && rating.selected_window_sec == Some(window.window_sec)
                && rating.reference_timeframe.as_deref() == Some(timeframe(grade))
                && rating.direction.as_deref() == Some(direction(window.net_base))
                && same_quantity(total, window.total_base)
                && same_quantity(net, window.net_base)
                && same_quantity(abs_net, window.net_base.abs())
        }
        (None, None) => {
            assessment.grade == Grade::C
                && assessment.state == ImpactGradeState::EvidenceInsufficient
                && assessment.status == AssessmentStatus::EvidenceMissing
                && !rating.is_candidate
                && rating.selected_window_sec.is_none()
                && rating.reference_timeframe.is_none()
                && rating.direction.is_none()
                && rating.total_volume_base.is_none()
                && rating.net_volume_base.is_none()
                && rating.abs_net_volume_base.is_none()
        }
        _ => false,
    }
}

fn coherent_window(
    window: &VolumeWindowEvidence,
    source: &ContractWhaleSignal,
    complete_end: i64,
    valid_source: bool,
) -> bool {
    // Check the identity before converting any externally supplied u64 to i64.
    if !matches!(window.window_sec, 300 | 900) {
        return false;
    }
    let duration_ms = window.window_sec as i64 * 1000;
    if window.end_ms != complete_end
        || complete_end.checked_sub(duration_ms) != Some(window.start_ms)
        || window.expected_seconds != window.window_sec as usize
        || window.observed_seconds > window.expected_seconds
        || !(1000..=duration_ms).contains(&window.max_gap_ms)
        || window.max_gap_ms % 1000 != 0
        || [window.buy_base, window.sell_base, window.total_base]
            .iter()
            .any(|quantity| !quantity.is_finite() || *quantity < 0.0)
        || !same_quantity(window.total_base, window.buy_base + window.sell_base)
        || !same_quantity(window.net_base, window.buy_base - window.sell_base)
    {
        return false;
    }
    let covered = window.observed_seconds * 100 >= window.expected_seconds * 80;
    let eligible = valid_source
        && window.start_ms >= 0
        && covered
        && window.max_gap_ms <= MAX_GAP_MS
        && !direction_conflict(source.direction, window.net_base);
    match window.status.as_str() {
        "graded" => {
            eligible
                && window.reason_codes.is_empty()
                && window.grade.is_some()
                && window.grade
                    == grade_for(&source.symbol, window.total_base, window.net_base.abs())
        }
        "unrated" => {
            eligible
                && window.grade.is_none()
                && grade_for(&source.symbol, window.total_base, window.net_base.abs()).is_none()
                && window.reason_codes.len() == 1
                && window.reason_codes[0] == "volume_below_minimum_reference_quantity"
        }
        "unavailable" => {
            // A warming or invalid secondary window is diagnostic, so its poor
            // coverage/gap and measured zero amounts cannot veto a valid 5m.
            window.grade.is_none() && !window.reason_codes.is_empty()
        }
        _ => false,
    }
}

fn same_quantity(actual: f64, expected: f64) -> bool {
    actual.is_finite()
        && expected.is_finite()
        && (actual - expected).abs()
            <= 1e-9_f64.max(actual.abs().max(expected.abs()) * f64::EPSILON * 8.0)
}

fn supported_symbol(symbol: &str) -> bool {
    symbol.eq_ignore_ascii_case("BTC") || symbol.eq_ignore_ascii_case("ETH")
}

fn source_cutoff(source: &ContractWhaleSignal) -> i64 {
    source.ts.saturating_add(1)
}

fn source_reasons(source: &ContractWhaleSignal, assessed_at_ms: i64) -> Vec<String> {
    let mut reasons = Vec::new();
    if !supported_symbol(&source.symbol) {
        reasons.push("volume_source_unsupported_symbol".into());
    }
    if source.id.trim().is_empty()
        || source.ts <= 0
        || source.ts >= assessed_at_ms
        || source.ts.checked_add(1).is_none()
    {
        reasons.push("volume_source_invalid_time_or_identity".into());
    }
    if !source.read_only || source.execution_enabled {
        reasons.push("volume_source_readonly_required".into());
    }
    if source.market_type != ContractWhaleMarketType::Perp {
        reasons.push("volume_source_perp_required".into());
    }
    if source.data_quality < 80 || source.data_quality > 100 {
        reasons.push("volume_source_quality_below_minimum_or_invalid".into());
    }
    if [
        source.total_volume,
        source.total_volume_btc,
        source.total_notional_usd,
    ]
    .iter()
    .any(|quantity| !quantity.is_finite() || *quantity < 0.0)
        || !source.net_volume.is_finite()
        || !source.net_volume_btc.is_finite()
    {
        reasons.push("volume_source_invalid_quantity".into());
    }
    if (!source.base_asset.is_empty() && !source.base_asset.eq_ignore_ascii_case(&source.symbol))
        || (!source.quantity_unit.is_empty()
            && !source.quantity_unit.eq_ignore_ascii_case(&source.symbol))
    {
        reasons.push("volume_source_native_unit_mismatch".into());
    }
    if [source.net_volume, source.net_volume_btc]
        .iter()
        .any(|net| direction_conflict(source.direction, *net))
    {
        reasons.push("volume_source_direction_conflict".into());
    }
    reasons
}

fn assess_window(
    source: &ContractWhaleSignal,
    buckets: &[ContractFlowBucket],
    window_sec: u64,
    cutoff: i64,
) -> VolumeWindowEvidence {
    let start = cutoff.saturating_sub(window_sec as i64 * 1000);
    let mut value = VolumeWindowEvidence {
        window_sec,
        start_ms: start,
        end_ms: cutoff,
        buy_base: 0.0,
        sell_base: 0.0,
        total_base: 0.0,
        net_base: 0.0,
        observed_seconds: 0,
        expected_seconds: window_sec as usize,
        max_gap_ms: window_sec as i64 * 1000,
        grade: None,
        status: "unavailable".into(),
        reason_codes: Vec::new(),
    };
    if start < 0 || cutoff <= 0 {
        push_reason(&mut value.reason_codes, "volume_window_incomplete");
        return value;
    }
    let mut seconds: BTreeMap<i64, &ContractFlowBucket> = BTreeMap::new();
    for row in buckets
        .iter()
        .filter(|row| row.ts_bucket >= start && row.ts_bucket < cutoff)
    {
        if row.ts_bucket % 1000 != 0 {
            push_reason(
                &mut value.reason_codes,
                "volume_bucket_not_complete_utc_second",
            );
            continue;
        }
        if !row.exchange.eq_ignore_ascii_case("binance")
            || !row.symbol.eq_ignore_ascii_case(&source.symbol)
            || row.market_type != ContractWhaleMarketType::Perp
        {
            push_reason(&mut value.reason_codes, "volume_bucket_source_mismatch");
            continue;
        }
        if !valid_bucket_quantities(row) {
            push_reason(&mut value.reason_codes, "volume_bucket_invalid_quantity");
            continue;
        }
        if let Some(previous) = seconds.get(&row.ts_bucket) {
            if !identical_bucket(previous, row) {
                push_reason(
                    &mut value.reason_codes,
                    "volume_conflicting_duplicate_second",
                );
            }
        } else {
            seconds.insert(row.ts_bucket, row);
        }
    }
    let mut previous = start;
    let mut max_gap = 0;
    for (&second, row) in &seconds {
        if row.buy_volume_btc + row.sell_volume_btc <= 0.0 || row.trade_count == 0 {
            continue;
        }
        max_gap = max_gap.max(second - previous);
        previous = second;
        value.observed_seconds += 1;
        value.buy_base += row.buy_volume_btc;
        value.sell_base += row.sell_volume_btc;
    }
    value.max_gap_ms = max_gap.max(cutoff - previous);
    value.total_base = value.buy_base + value.sell_base;
    value.net_base = value.buy_base - value.sell_base;
    if [
        value.buy_base,
        value.sell_base,
        value.total_base,
        value.net_base,
    ]
    .iter()
    .any(|quantity| !quantity.is_finite())
    {
        // Keep evidence JSON-safe even when individually finite rows overflow
        // their aggregate. Invalid quantities are never emitted as measurements.
        value.buy_base = 0.0;
        value.sell_base = 0.0;
        value.total_base = 0.0;
        value.net_base = 0.0;
        push_reason(&mut value.reason_codes, "volume_aggregate_nonfinite");
    }
    if value.observed_seconds * 100 < value.expected_seconds * 80 {
        push_reason(
            &mut value.reason_codes,
            "volume_window_coverage_below_minimum",
        );
    }
    if value.max_gap_ms > MAX_GAP_MS {
        push_reason(&mut value.reason_codes, "volume_window_gap_exceeds_limit");
    }
    if !value.reason_codes.is_empty() {
        return value;
    }
    if direction_conflict(source.direction, value.net_base) {
        push_reason(&mut value.reason_codes, "volume_window_direction_conflict");
        return value;
    }
    value.grade = grade_for(&source.symbol, value.total_base, value.net_base.abs());
    value.status = if value.grade.is_some() {
        "graded"
    } else {
        "unrated"
    }
    .into();
    if value.grade.is_none() {
        push_reason(
            &mut value.reason_codes,
            "volume_below_minimum_reference_quantity",
        );
    }
    value
}

fn valid_bucket_quantities(row: &ContractFlowBucket) -> bool {
    [
        row.buy_volume_btc,
        row.sell_volume_btc,
        row.buy_notional_usd,
        row.sell_notional_usd,
        row.max_single_trade_btc,
    ]
    .iter()
    .all(|quantity| quantity.is_finite() && *quantity >= 0.0)
        && row
            .vwap
            .is_none_or(|price| price.is_finite() && price > 0.0)
}

fn identical_bucket(a: &ContractFlowBucket, b: &ContractFlowBucket) -> bool {
    a.ts_bucket == b.ts_bucket
        && a.exchange == b.exchange
        && a.symbol == b.symbol
        && a.market_type == b.market_type
        && a.source_role == b.source_role
        && a.product_id == b.product_id
        && a.trade_count == b.trade_count
        && a.buy_volume_btc.to_bits() == b.buy_volume_btc.to_bits()
        && a.sell_volume_btc.to_bits() == b.sell_volume_btc.to_bits()
        && a.buy_notional_usd.to_bits() == b.buy_notional_usd.to_bits()
        && a.sell_notional_usd.to_bits() == b.sell_notional_usd.to_bits()
        && a.max_single_trade_btc.to_bits() == b.max_single_trade_btc.to_bits()
        && a.vwap.map(f64::to_bits) == b.vwap.map(f64::to_bits)
}

fn direction_conflict(source: ContractWhaleDirection, net: f64) -> bool {
    matches!(source, ContractWhaleDirection::Buy) && net < 0.0
        || matches!(source, ContractWhaleDirection::Sell) && net > 0.0
}

fn direction(net: f64) -> &'static str {
    if net > 0.0 {
        "buy"
    } else if net < 0.0 {
        "sell"
    } else {
        "neutral"
    }
}

fn grade_for(symbol: &str, total: f64, abs_net: f64) -> Option<Grade> {
    let floors = if symbol.eq_ignore_ascii_case("BTC") {
        [
            (Grade::S, 6000.0, 2500.0),
            (Grade::A, 3000.0, 1200.0),
            (Grade::B, 1000.0, 400.0),
            (Grade::C, 200.0, 80.0),
        ]
    } else if symbol.eq_ignore_ascii_case("ETH") {
        [
            (Grade::S, 160000.0, 55000.0),
            (Grade::A, 80000.0, 25000.0),
            (Grade::B, 30000.0, 9000.0),
            (Grade::C, 6000.0, 2000.0),
        ]
    } else {
        return None;
    };
    floors.into_iter().find_map(|(grade, min_total, min_net)| {
        (total >= min_total && abs_net >= min_net).then_some(grade)
    })
}

fn rank(grade: Grade) -> u8 {
    match grade {
        Grade::C => 0,
        Grade::B => 1,
        Grade::A => 2,
        Grade::S => 3,
    }
}

fn timeframe(grade: Grade) -> &'static str {
    match grade {
        Grade::C => "1m-5m",
        Grade::B => "15m",
        Grade::A => "1h",
        Grade::S => "4h",
    }
}

fn push_reason(reasons: &mut Vec<String>, reason: &str) {
    if !reasons.iter().any(|existing| existing == reason) {
        reasons.push(reason.into());
    }
}
