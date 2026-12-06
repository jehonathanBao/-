use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
    time::Duration,
};

use crate::alerts::discord_delivery::{
    validate_webhook_url, DiscordDeliveryClient, DiscordDeliveryError,
};
use parking_lot::RwLock;
use super::volume_grade::canonical_grade_version;
use serde_json::Value;

use crate::{
    contract_whale_monitor::{
        config::contract_whale_runtime_config,
        discord::should_push_contract_whale_discord,
        discord_gate::classify_contract_whale_signal_semantic,
        impact_grade::ContractEventImpactAssessment,
        log_events,
        types::{
            ContractWhaleDirection, ContractWhaleSeverity, ContractWhaleSignal,
            ContractWhaleSignalType,
        },
        LOG_PREFIX, LOG_TARGET,
    },
    normalizers::trade::now_ms,
    storage::{contract_whale_repo::ContractWhaleRepo, SqliteStore},
};

const DEFAULT_TIMEOUT_MS: u64 = 5_000;
const DEFAULT_COOLDOWN_SEC: i64 = 30;

static GLOBAL_COOLDOWN_STORE: OnceLock<ContractWhaleDiscordCooldownStore> = OnceLock::new();

#[derive(Debug, Clone)]
pub struct ContractWhaleDiscordSettings {
    pub enabled: bool,
    pub dry_run: bool,
    pub webhook_url: Option<String>,
    pub timeout_ms: u64,
    pub max_attempts: usize,
    pub cooldown_sec: i64,
}

impl ContractWhaleDiscordSettings {
    pub fn from_env(dry_run: bool) -> Self {
        let configured_max_attempts = contract_whale_runtime_config().discord_outbox.max_attempts;
        Self {
            enabled: env_bool("CONTRACT_WHALE_DISCORD_ENABLED", true),
            dry_run,
            webhook_url: std::env::var("CONTRACT_WHALE_DISCORD_WEBHOOK_URL")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .or_else(|| {
                    std::env::var("DISCORD_WEBHOOK_URL")
                        .ok()
                        .filter(|value| !value.trim().is_empty())
                }),
            timeout_ms: env_u64("CONTRACT_WHALE_DISCORD_TIMEOUT_MS", DEFAULT_TIMEOUT_MS),
            max_attempts: env_usize(
                "CONTRACT_WHALE_DISCORD_MAX_ATTEMPTS",
                configured_max_attempts.max(1),
            )
            .clamp(1, 6),
            cooldown_sec: env_i64("CONTRACT_WHALE_DISCORD_COOLDOWN_SEC", DEFAULT_COOLDOWN_SEC)
                .clamp(30, 3600),
        }
    }

    pub fn dry_run_for_tests() -> Self {
        Self {
            enabled: true,
            dry_run: true,
            webhook_url: None,
            timeout_ms: DEFAULT_TIMEOUT_MS,
            max_attempts: 1,
            cooldown_sec: DEFAULT_COOLDOWN_SEC,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractWhaleDiscordGateDecision {
    pub allowed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContractWhaleDiscordOutcome {
    pub eligible: bool,
    pub sent: bool,
    pub dry_run: bool,
    pub reason: String,
    pub sent_at_ms: Option<i64>,
    pub payload: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractWhaleDiscordCooldownEntry {
    pub signal_id: String,
    pub symbol: String,
    pub direction: ContractWhaleDirection,
    pub signal_type: ContractWhaleSignalType,
    pub severity: ContractWhaleSeverity,
    pub sent_at_ms: i64,
    pub score: u8,
}

#[derive(Debug, Clone, Default)]
pub struct ContractWhaleDiscordCooldownStore {
    inner: Arc<RwLock<ContractWhaleDiscordCooldownState>>,
}

#[derive(Debug, Default)]
struct ContractWhaleDiscordCooldownState {
    by_key: BTreeMap<ContractWhaleDiscordCooldownKey, ContractWhaleDiscordCooldownEntry>,
    sent_signal_ids: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ContractWhaleDiscordCooldownKey {
    symbol: String,
    direction: ContractWhaleDirection,
    signal_type: ContractWhaleSignalType,
}

impl ContractWhaleDiscordCooldownStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_sent(&self, signal: &ContractWhaleSignal, sent_at_ms: i64) {
        let mut state = self.inner.write();
        state.sent_signal_ids.insert(signal.id.clone());
        state.by_key.insert(
            cooldown_key(signal),
            ContractWhaleDiscordCooldownEntry {
                signal_id: signal.id.clone(),
                symbol: signal.symbol.clone(),
                direction: signal.direction,
                signal_type: signal.signal_type,
                severity: signal.severity,
                sent_at_ms,
                score: signal.score,
            },
        );
    }

    fn skip_reason(
        &self,
        signal: &ContractWhaleSignal,
        cooldown_sec: i64,
        now_ms: i64,
    ) -> Option<&'static str> {
        let state = self.inner.read();
        if state.sent_signal_ids.contains(&signal.id) {
            return Some("duplicate");
        }
        let entry = state.by_key.get(&cooldown_key(signal))?;
        let cooldown_ms = cooldown_sec.saturating_mul(1000);
        let within_cooldown = now_ms.saturating_sub(entry.sent_at_ms) < cooldown_ms;
        if within_cooldown && signal.severity.rank() <= entry.severity.rank() {
            return Some("cooldown");
        }
        None
    }
}

pub fn global_contract_whale_discord_cooldown_store() -> &'static ContractWhaleDiscordCooldownStore
{
    GLOBAL_COOLDOWN_STORE.get_or_init(ContractWhaleDiscordCooldownStore::new)
}

/// Explicit notification preference; visibility and canonical grading are unchanged.
pub(crate) fn c_grade_is_display_only(signal: &ContractWhaleSignal) -> bool {
    (super::discord::is_btc_contract_symbol(&signal.symbol)
        || super::discord::is_eth_contract_symbol(&signal.symbol))
        && signal
            .impact_level
            .as_deref()
            .is_some_and(|grade| grade.trim().eq_ignore_ascii_case("C"))
}

pub fn evaluate_contract_whale_event_tape_gate(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
    new_after_ms: i64,
    now_ms: i64,
) -> ContractWhaleDiscordGateDecision {
    use crate::core_event::final_store::final_event_store::{
        build_volume_display_meta, VolumeDisplayContext,
    };
    if !settings.enabled {
        return gate(false, "disabled");
    }
    if signal.ts <= new_after_ms {
        return gate(false, "cached_before_boot_display_only");
    }
    if !super::discord::is_btc_contract_symbol(&signal.symbol)
        && !super::discord::is_eth_contract_symbol(&signal.symbol)
    {
        return gate(false, "event_tape_unsupported_symbol");
    }
    if signal.discord_reason == "warmup_collect_only" {
        return gate(false, "warmup_collect_only");
    }
    if super::discord::is_btc_contract_symbol(&signal.symbol) && c_grade_is_display_only(signal) { return gate(false,"c_grade_display_only"); }
    if signal.final_result.starts_with("[行为过程]") {
        let Some(phase)=super::behavior_process::behavior_phase_metadata(signal) else {return gate(false,"behavior_phase_invalid");};
        if now_ms>phase.expires_at_ms {return gate(false,"behavior_phase_expired");}
    }
    let runtime_config=contract_whale_runtime_config();
    let waiting_phase = super::behavior_process::behavior_phase_metadata(signal)
        .is_some_and(|p| p.state == super::behavior_process::BehaviorProcessState::Waiting);
    if super::discord::is_btc_contract_symbol(&signal.symbol)
        && (runtime_config.impact_grade_v3.enabled || waiting_phase)
    {
        let behavior_grade=signal.impact_evidence.as_ref().and_then(|value|value.behavior_rating.as_ref());
        let uses_volume=signal.impact_grade_version.as_deref().is_some_and(super::volume_grade::is_volume_grade_version);
        let version=if uses_volume {canonical_grade_version("BTC",&runtime_config.impact_grade_v3.grade_version)}
            else {super::behavior_grade::canonical_grade_version("BTC",&runtime_config.impact_grade_v3.grade_version)};
        let phase=super::behavior_process::behavior_phase_metadata(signal);
        let candidate_phase=phase.as_ref().is_some_and(|p|p.state==super::behavior_process::BehaviorProcessState::Waiting);
        let candidate_letter=if uses_volume {matches!(signal.impact_level.as_deref(),Some("B"|"A"|"S"))}
            else {signal.impact_level.as_deref()==Some("B")};
        let candidate_grade=candidate_letter && candidate_phase
            && signal.data_quality>=80
            && behavior_grade.is_some_and(|rating|rating.process_state=="waiting"
                && rating.process_id.as_deref()==phase.as_ref().map(|p|p.process_id.as_str())
                && rating.behavior!="unclear_public_flow" && rating.latest_window_qualified
                && rating.qualified_independent_windows>=1 && rating.contradicting_evidence.is_empty());
        let confirmed_behavior = !uses_volume || behavior_grade.is_some_and(|rating|
            matches!(rating.process_state.as_str(),"confirmed"|"strengthened")
            && rating.latest_window_qualified && rating.contradicting_evidence.is_empty()
            && (rating.qualified_independent_windows>=2 || rating.closed_minute_bins>=15));
        let confirmed_letter=if uses_volume {matches!(signal.impact_level.as_deref(),Some("B"|"A"|"S"))}
            else {matches!(signal.impact_level.as_deref(),Some("A"|"S"))};
        if signal.impact_grade_version.as_deref()!=Some(version.as_str())
            || (uses_volume && !super::volume_grade_runtime::volume_signal_is_valid(signal,true))
            || !(candidate_grade || (!candidate_phase && confirmed_behavior && confirmed_letter))
            || signal.impact_grade_state.as_deref()!=Some("confirmed")
            || !behavior_grade.is_some_and(|rating|rating.policy_version==super::behavior_grade::BTC_BEHAVIOR_GRADE_POLICY
                && rating.source_event_id==signal.id && rating.causal_cutoff_ms==signal.ts.saturating_add(1))
        {
            return gate(false,"btc_behavior_not_confirmed");
        }
        if super::behavior_process::behavior_phase_metadata(signal).is_none() {
            return gate(false,"btc_behavior_phase_required");
        }
    }
    let volume = build_volume_display_meta(signal, &[], VolumeDisplayContext::ContractEventStream)
        .display_volume_btc;
    let quality_checked =
        super::event_quality::decorate_contract_whale_event_quality(vec![signal.clone()]);
    if !quality_checked[0].event_quality.valid {
        return gate(false, "bad_quality");
    }
    if let Some(reason) = super::discord::contract_event_hidden_reason(signal, volume) {
        return gate(false, reason);
    }
    if c_grade_is_display_only(signal) { return gate(false,"c_grade_display_only"); }
    // Distinct tape rows must not be discarded by the old per-direction cooldown.
    // The durable outbox and successful-delivery set still deduplicate exact IDs.
    if signal.discord_sent
        || cooldown_store
            .inner
            .read()
            .sent_signal_ids
            .contains(&signal.id)
    {
        return gate(false, "duplicate");
    }
    gate(
        true,
        if settings.dry_run {
            "dry_run"
        } else {
            "event_tape_visible"
        },
    )
}

pub fn evaluate_contract_whale_discord_gate(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
    now_ms: i64,
) -> ContractWhaleDiscordGateDecision {
    if c_grade_is_display_only(signal) {
        return gate(false, "c_grade_display_only");
    }
    if signal.sustained_flow.is_some() {
        return gate(false, "sustained_candidate_display_only");
    }
    let primary_source_override = signal.discord_reason == "high_primary_source_extreme";
    let config = super::config::contract_whale_runtime_config();
    let impact_level_override = super::discord_gate::impact_level_discord_eligible(signal, &config);
    let btc_contract_override = matches!(signal.severity, ContractWhaleSeverity::High)
        && super::discord::is_btc_contract_symbol(&signal.symbol)
        && super::discord_gate::btc_high_fallback_allowed(
            signal.signal_type,
            signal.price_response_type,
            signal.score,
        );
    let min_score = match signal.severity {
        ContractWhaleSeverity::High if btc_contract_override => 0,
        ContractWhaleSeverity::High if primary_source_override => 0,
        ContractWhaleSeverity::High => 85,
        ContractWhaleSeverity::Critical | ContractWhaleSeverity::S => 70,
        ContractWhaleSeverity::Medium if impact_level_override => 0,
        ContractWhaleSeverity::Medium | ContractWhaleSeverity::Calm => 101,
    };
    if !settings.enabled {
        return gate(false, "disabled");
    }
    if signal.data_quality < 70 {
        return gate(false, "data_quality_low");
    }
    if signal.discord_reason == "warmup_collect_only" {
        return gate(false, "warmup_collect_only");
    }
    if super::discord_gate::inferred_liquidation_display_only(
        signal.liquidation_suspected,
        signal.liquidation_long_btc,
        signal.liquidation_short_btc,
    ) {
        return gate(false, "liquidation_inferred_display_only");
    }
    let semantic_tier = classify_contract_whale_signal_semantic(signal);
    if !semantic_tier.allows_discord() {
        return gate(false, "observe_only");
    }
    if signal.score < min_score {
        return gate(false, "low_score");
    }
    if !signal.discord_eligible || !should_push_contract_whale_discord(signal) {
        return gate(false, "low_score");
    }
    let cooldown_sec = semantic_tier
        .discord_cooldown_seconds()
        .unwrap_or(settings.cooldown_sec);
    if let Some(reason) = cooldown_store.skip_reason(signal, cooldown_sec, now_ms) {
        return gate(false, reason);
    }
    if settings.dry_run {
        return gate(true, "dry_run");
    }
    gate(true, "eligible")
}

/// Production V3 delivery decision. The grade assessment is the only
/// importance/rank input; settings, warmup and cooldown are operational
/// safeguards rather than an alternate rating path.
pub fn evaluate_contract_whale_discord_v3_gate(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    assessment: &ContractEventImpactAssessment,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
    now_ms: i64,
) -> ContractWhaleDiscordGateDecision {
    if signal.sustained_flow.is_some() {
        return gate(false, "sustained_candidate_display_only");
    }
    if !settings.enabled {
        return gate(false, "disabled");
    }
    let volume_policy=super::volume_grade::is_volume_grade_version(&assessment.grade_version)
        || assessment.evidence.volume_rating.is_some();
    let importance_eligible=if volume_policy {
        volume_notification_importance_eligible(signal,assessment)
    } else {super::discord_gate::impact_grade_v3_discord_eligible(assessment)};
    if !importance_eligible {
        return gate(false, "v3_grade_not_confirmed");
    }
    if signal.data_quality < 70 {
        return gate(false, "data_quality_low");
    }
    // New volume letters and the frozen old business gate have separate roles.
    // Detector score/severity must not silently re-grade either decision.
    if signal.discord_reason == "warmup_collect_only" {
        return gate(false, "warmup_collect_only");
    }
    if let Some(reason) = cooldown_store.skip_reason(signal, settings.cooldown_sec, now_ms) {
        return gate(false, reason);
    }
    if settings.dry_run {
        return gate(true, "dry_run");
    }
    gate(true, "v3_confirmed_grade")
}

fn volume_notification_importance_eligible(
    source:&ContractWhaleSignal,
    assessment:&ContractEventImpactAssessment,
) -> bool {
    use super::impact_grade::{AssessmentStatus,ContractEventImpactGrade as Grade,ImpactGradeState};
    if !super::volume_grade::matches_source(assessment,source,true)
        || !matches!(assessment.grade,Grade::B|Grade::A|Grade::S) {return false}
    let Some(diagnostic)=assessment.evidence.volume_rating.as_ref()
        .and_then(|value|value.notification_diagnostic.as_ref()) else {return false};
    // Preserve the old A/S decision independently of the new volume tier.
    if diagnostic.grade_version.is_empty()
        || super::volume_grade::is_volume_grade_version(&diagnostic.grade_version)
        || !matches!(diagnostic.grade,Grade::A|Grade::S)
        || diagnostic.state!=ImpactGradeState::Confirmed
        || diagnostic.status!=AssessmentStatus::Graded || diagnostic.data_quality<70 {return false}
    if source.symbol.eq_ignore_ascii_case("BTC") {
        return assessment.evidence.behavior_rating.as_ref().is_some_and(|rating|
            rating.policy_version==super::behavior_grade::BTC_BEHAVIOR_GRADE_POLICY
            && rating.source_event_id==source.id && rating.causal_cutoff_ms==source.ts.saturating_add(1)
            && matches!(rating.process_state.as_str(),"confirmed"|"strengthened")
            && rating.latest_window_qualified && rating.contradicting_evidence.is_empty()
            && (rating.qualified_independent_windows>=2 || rating.closed_minute_bins>=15));
    }
    source.symbol.eq_ignore_ascii_case("ETH")
}

pub fn build_contract_whale_discord_payload(signal: &ContractWhaleSignal) -> Value {
    let phase = super::behavior_process::behavior_phase_metadata(signal);
    let behavior_phase = phase.is_some();
    let candidate_phase = phase.is_some_and(|p| p.state == super::behavior_process::BehaviorProcessState::Waiting);
    let event_tape = signal.discord_reason == "event_tape_visible";
    let canonical = signal.impact_level.as_deref().filter(|grade| {
        matches!(*grade, "S" | "A" | "B" | "C" | "UNRATED")
            && (event_tape || signal.impact_grade_state.as_deref() == Some("confirmed"))
            && signal.impact_grade_version.is_some()
    });
    let severity = canonical.unwrap_or_else(|| {
        if event_tape {
            "UNRATED"
        } else {
            severity_label(signal.severity)
        }
    });
    let color_severity = match canonical {
        Some("S") => ContractWhaleSeverity::S,
        Some("A") => ContractWhaleSeverity::High,
        Some("B") => ContractWhaleSeverity::Medium,
        Some("C") => ContractWhaleSeverity::Calm,
        _ => signal.severity,
    };
    let direction = direction_label(signal.direction);
    let signal_type = signal_type_label(signal.signal_type);
    let volume_unit = quantity_unit_label(signal);
    let exchange_breakdown = signal
        .exchanges
        .iter()
        .map(|item| {
            format!(
                "{}: {:.0} {}",
                item.exchange,
                item.total_volume_btc.max(0.0),
                volume_unit
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let public_result = super::behavior_process::behavior_public_text(signal);
    let description =
        if !behavior_phase && signal.liquidation_suspected && !public_result.contains("强平") {
            format!("疑似强平推动，主力确定性降低：{}", public_result)
        } else {
            public_result.clone()
        };

    serde_json::json!({
        "content": if candidate_phase { format!("{} B 级行为候选预警（尚未确认）: {signal_type}", signal.symbol) } else { format!("{} {} {severity}: {signal_type}", signal.symbol, if behavior_phase { "合约行为过程" } else if event_tape { "合约市场事件" } else { "主力合约异动" }) },
        "embeds": [{
            "title": if candidate_phase { format!("{} B 级行为候选预警 · 尚未确认", signal.symbol) } else if behavior_phase { format!("{} 合约行为过程", signal.symbol) } else { format!("{} Contract Whale Flow", signal.symbol) },
            "description": description,
            "color": severity_color(color_severity),
            "fields": [
                {"name": "Symbol", "value": signal.symbol.clone(), "inline": true},
                {"name": "Event Type", "value": if behavior_phase { "contract_behavior_process" } else { "contract_whale_flow" }, "inline": true},
                {"name": "Detector Type", "value": signal_type, "inline": true},
                {"name": if canonical.is_some() || event_tape { "Event Grade" } else { "Signal Severity" }, "value": severity, "inline": true},
                {"name": "评级状态", "value": if candidate_phase { "B 级候选，行为尚未确认；等待后续独立窗口".to_string() } else { impact_assessment_label(signal) }, "inline": true},
                {"name": "Market Impact", "value": market_impact_label(signal), "inline": true},
                {"name": "Push Reason", "value": if candidate_phase { "首个合格行为窗口；仅候选预警".to_string() } else if behavior_phase { "行为阶段变化（使用来源事件的行为评级）".to_string() } else { push_reason_label(signal) }, "inline": true},
                {"name": if behavior_phase { "源事件主动方向" } else { "Direction" }, "value": direction, "inline": true},
                {"name": "Window", "value": format!("{}s", signal.window_sec), "inline": true},
                {"name": if canonical.is_some() { "Detector Score (diagnostic)" } else { "Risk Score" }, "value": format!("{}/100", signal.score), "inline": true},
                {"name": "Data Quality", "value": format!("{}/100", signal.data_quality), "inline": true},
                {"name": "Total Volume", "value": format!("{:.0} {}", signal.total_volume_btc, volume_unit), "inline": true},
                {"name": "Notional", "value": format!("${:.0}M", signal.total_notional_usd / 1_000_000.0), "inline": true},
                {"name": "Price", "value": trigger_price_label(signal.total_volume_btc, signal.total_notional_usd), "inline": true},
                {"name": "Net Direction", "value": format!("{:.0} {}", signal.net_volume_btc, volume_unit), "inline": true},
                {"name": "Dominance", "value": format!("{:.1}%", signal.dominance * 100.0), "inline": true},
                {"name": "Price Move", "value": signal.price_move_pct.map(|value| format!("{value:+.2}%")).unwrap_or_else(|| "n/a".to_string()), "inline": true},
                {"name": "Dynamic Multiple", "value": signal.dynamic_multiple.map(|value| format!("{value:.1}x")).unwrap_or_else(|| "n/a".to_string()), "inline": true},
                {"name": "Percentile", "value": signal.percentile_level.map(|value| format!("P{value:.1}")).unwrap_or_else(|| "n/a".to_string()), "inline": true},
                {"name": "Liquidation", "value": liquidation_label(signal), "inline": true},
                {"name": "OI Change", "value": oi_label(signal), "inline": true},
                {"name": "Funding", "value": funding_label(signal), "inline": true},
                {"name": "Main Exchange", "value": signal.main_exchange.clone().unwrap_or_else(|| "multi".to_string()), "inline": true},
                {"name": "Exchanges", "value": if exchange_breakdown.is_empty() { "n/a".to_string() } else { exchange_breakdown }, "inline": false},
                {"name": "Final Result", "value": public_result, "inline": false}
            ],
            "footer": {
                "text": format!("Candidate only | Signal: {}", signal.id)
            }
        }]
    })
}

fn trigger_price_label(total_volume_btc: f64, total_notional_usd: f64) -> String {
    if total_volume_btc <= 0.0 || total_notional_usd <= 0.0 {
        return "n/a".to_string();
    }
    format_price(total_notional_usd / total_volume_btc)
}

fn impact_assessment_label(signal: &ContractWhaleSignal) -> String {
    if let Some(volume)=signal.impact_evidence.as_ref().and_then(|e|e.volume_rating.as_ref()) {
        if volume.policy_version==super::volume_grade::VOLUME_GRADE_POLICY {
            let unit=signal.symbol.as_str();
            return format!("量能评级 {} · {}{} · 粗估\n{}分钟累计 · 总量 {} {} / 净差 {} {}\n量价参照，非提醒后的剩余空间",
                signal.impact_level.as_deref().unwrap_or("UNRATED"),
                volume.reference_timeframe.as_deref().unwrap_or("周期待定"),if volume.is_candidate{"候选"}else{""},
                volume.selected_window_sec.unwrap_or(0)/60,
                volume.total_volume_base.map(|v|format!("{v:.2}")).unwrap_or_else(||"未知".into()),unit,
                volume.abs_net_volume_base.map(|v|format!("{v:.2}")).unwrap_or_else(||"未知".into()),unit);
        }
    }
    let mut label = match signal.impact_grade_state.as_deref() {
        Some("confirmed") => "已确认",
        Some("provisional") => "初评",
        _ => "未评级 / 数据不足",
    }
    .to_string();
    if let Some(policy) = signal
        .impact_evidence
        .as_ref()
        .and_then(|e| e.materiality_policy.as_ref())
    {
        let amount = |value: Option<f64>| {
            value
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|value| format!("${:.0}M", value / 1_000_000.0))
                .unwrap_or_else(|| "未设置".into())
        };
        label.push_str(&format!(
            "\n{} 独立资金门槛 · B {} / A {}\nS 强平 {} / 去重换手 {}",
            policy.symbol,
            amount(policy.b_min_event_notional_usd),
            amount(policy.a_min_event_notional_usd),
            amount(policy.s_min_live_liquidation_notional_usd),
            amount(policy.s_min_unique_turnover_notional_usd),
        ));
        if policy.native_btc_fallback {
            label.push_str("\nBTC 原币门槛仍适用");
        }
    } else if signal.impact_grade_version.is_some() {
        label.push_str("\n历史规则 / 未记录资金门槛");
    }
    for code in &signal.impact_reason_codes {
        let reason = match code.as_str() {
            "c_below_materiality_floor" => "资金量未达 B 级",
            "c_below_percentile_floor" => "历史分位未达 B 级",
            "c_below_robust_z_floor" => "异常程度未达 B 级",
            "c_price_confirmation_missing" => "价格或方向流确认不足",
            "market_evidence_quality_insufficient" => "市场数据质量不足",
            "confirmed_sources_insufficient" => "有效来源不足",
            "price_response_missing" => "缺少价格反应数据",
            _ => continue,
        };
        label.push('\n');
        label.push_str(reason);
    }
    label
}

fn quantity_unit_label(signal: &ContractWhaleSignal) -> &str {
    if !signal.quantity_unit.trim().is_empty() {
        signal.quantity_unit.as_str()
    } else if !signal.base_asset.trim().is_empty() {
        signal.base_asset.as_str()
    } else {
        signal.symbol.as_str()
    }
}

fn format_price(price: f64) -> String {
    if !price.is_finite() || price <= 0.0 {
        return "n/a".to_string();
    }
    if price >= 1000.0 {
        format!("${price:.0}")
    } else if price >= 1.0 {
        format!("${price:.2}")
    } else {
        format!("${price:.4}")
    }
}

fn market_impact_label(signal: &ContractWhaleSignal) -> String {
    match (
        signal.impact_level.as_deref(),
        signal.signal_level.as_deref(),
    ) {
        (Some(impact), Some(level)) => format!("{impact} / {level}"),
        (Some(impact), None) => impact.to_string(),
        _ => "n/a".to_string(),
    }
}

fn push_reason_label(signal: &ContractWhaleSignal) -> String {
    match signal.discord_reason.as_str() {
        "event_tape_visible" => "事件列表订阅（C 级不推送；评级状态见上）".to_string(),
        "impact_level_gate" => signal
            .impact_level
            .as_deref()
            .map(|level| format!("impact level gate ({level})"))
            .unwrap_or_else(|| "impact level gate".to_string()),
        "critical_or_s_gate" => "severity gate".to_string(),
        "btc_high_gate" => "BTC high severity gate".to_string(),
        "high_score_multi_exchange" => "high score multi-exchange gate".to_string(),
        "high_primary_source_extreme" => "primary source extreme gate".to_string(),
        other => other.to_string(),
    }
}

pub fn build_contract_whale_discord_log_preview(signal: &ContractWhaleSignal) -> String {
    payload_preview(signal)
}

fn oi_label(signal: &ContractWhaleSignal) -> String {
    let volume_unit = quantity_unit_label(signal);
    let bias = match signal.oi_bias.as_deref() {
        Some("rising") => "OI 上升，偏新开仓",
        Some("falling") => "OI 下降，偏平仓/去杠杆",
        Some("flat") => "OI 横盘",
        _ => "OI n/a",
    };
    match (signal.oi_change_5m_btc, signal.oi_change_pct) {
        (Some(change), Some(pct)) => format!("{change:+.0} {volume_unit} / {pct:+.2}% - {bias}"),
        (Some(change), None) => format!("{change:+.0} {volume_unit} - {bias}"),
        _ => bias.to_string(),
    }
}

fn funding_label(signal: &ContractWhaleSignal) -> String {
    let bias = match signal.funding_bias.as_deref() {
        Some("long") => "偏多",
        Some("short") => "偏空",
        Some("neutral") => "中性",
        _ => "n/a",
    };
    signal
        .funding_rate
        .map(|rate| format!("{:+.4}% {bias}", rate * 100.0))
        .unwrap_or_else(|| bias.to_string())
}

fn liquidation_label(signal: &ContractWhaleSignal) -> String {
    let volume_unit = quantity_unit_label(signal);
    if signal.liquidation_suspected {
        format!(
            "suspected {:.0} {} / {:.1}%",
            signal.liquidation_long_btc + signal.liquidation_short_btc,
            volume_unit,
            signal.liquidation_ratio.unwrap_or(0.0) * 100.0
        )
    } else {
        "not suspected".to_string()
    }
}

pub async fn notify_contract_whale_event_tape(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    store: Option<SqliteStore>,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
    new_after_ms: i64,
) -> ContractWhaleDiscordOutcome {
    let mut outbound = signal.clone();
    let valid_phase = super::behavior_process::behavior_phase_metadata(&outbound).is_some();
    let runtime_config = contract_whale_runtime_config();
    let candidate_phase = super::behavior_process::behavior_phase_metadata(&outbound)
        .is_some_and(|p| p.state == super::behavior_process::BehaviorProcessState::Waiting);
    let grade_required = runtime_config.impact_grade_v3.enabled || candidate_phase;
    let strict_btc=super::discord::is_btc_contract_symbol(&outbound.symbol) && grade_required;
    let phase_grade_rejection = if (strict_btc || valid_phase) && grade_required {
        let version = if outbound.impact_grade_version.as_deref().is_some_and(|v|v.ends_with("_btc_behavior_v1")) {
            super::behavior_grade::canonical_grade_version(&outbound.symbol,&runtime_config.impact_grade_v3.grade_version)
        } else {canonical_grade_version(&outbound.symbol, &runtime_config.impact_grade_v3.grade_version)};
        let assessment = if let Some(store) = store.as_ref() {
            let repo = crate::storage::ContractEventGradeRepo::new(store.clone());
            let source = outbound.clone();
            let lookup_version = version.clone();
            tokio::task::spawn_blocking(move || {
                repo.get_assessment_for_source_signal(&source, &lookup_version)
            })
            .await
            .unwrap_or_else(|_| Err(anyhow::anyhow!("behavior source grade lookup failed")))
        } else {
            Ok(None)
        };
        match assessment {
            Ok(Some(assessment)) => {
                super::impact_grade::apply_impact_assessment_to_signal(&mut outbound, &assessment);
                None
            }
            result => {
                let failed = result.is_err();
                super::impact_grade::apply_unavailable_impact_assessment_to_signal(
                    &mut outbound,
                    &version,
                    if failed {
                        "v3_assessment_failed"
                    } else {
                        "v3_assessment_unavailable"
                    },
                );
                Some(if failed {
                    "behavior_source_grade_failed_display_only"
                } else {
                    "behavior_source_grade_unavailable_display_only"
                })
            }
        }
    } else {
        None
    };
    let receipt_check = if let Some(store) = store.as_ref() {
        if !valid_phase && !strict_btc {
            crate::api::contract_event_routes::decorate_v3_signal_grades(
                Some(store),
                std::slice::from_mut(&mut outbound),
            );
        }
        store.with_connection(|conn| {
            crate::storage::contract_whale_repo::existing_event_tape_process_delivery(
                conn, &outbound, true,
            )
        })
    } else {
        Ok(None)
    };
    let decision = match (phase_grade_rejection, receipt_check) {
        (_, Ok(Some(_))) => gate(false, "duplicate"),
        (Some(reason), _) => gate(false, reason),
        (None, Err(_)) => gate(false, "event_tape_delivery_lookup_failed"),
        (None, Ok(None)) => evaluate_contract_whale_event_tape_gate(
            settings,
            &outbound,
            cooldown_store,
            new_after_ms,
            now_ms(),
        ),
    };
    outbound.discord_reason = "event_tape_visible".into();
    notify_contract_whale_discord_with_gate(settings, &outbound, store, cooldown_store, decision)
        .await
}

pub async fn notify_contract_whale_discord(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    store: Option<SqliteStore>,
) -> ContractWhaleDiscordOutcome {
    notify_contract_whale_discord_with_cooldown(
        settings,
        signal,
        store,
        global_contract_whale_discord_cooldown_store(),
    )
    .await
}

pub async fn notify_contract_whale_discord_with_cooldown(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    store: Option<SqliteStore>,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
) -> ContractWhaleDiscordOutcome {
    let gate_decision =
        evaluate_contract_whale_discord_gate(settings, signal, cooldown_store, now_ms());
    notify_contract_whale_discord_with_gate(settings, signal, store, cooldown_store, gate_decision)
        .await
}

/// Send an already-confirmed v3 assessment without re-running the legacy
/// severity/score gate. The payload and transport safeguards remain shared.
pub async fn notify_contract_whale_discord_v3(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    assessment: &ContractEventImpactAssessment,
    store: Option<SqliteStore>,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
) -> ContractWhaleDiscordOutcome {
    let mut canonical_signal = signal.clone();
    super::impact_grade::apply_impact_assessment_to_signal(&mut canonical_signal, assessment);
    let signal = &canonical_signal;
    let gate_decision = evaluate_contract_whale_discord_v3_gate(
        settings,
        signal,
        assessment,
        cooldown_store,
        now_ms(),
    );
    notify_contract_whale_discord_with_gate(settings, signal, store, cooldown_store, gate_decision)
        .await
}

async fn notify_contract_whale_discord_with_gate(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    store: Option<SqliteStore>,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
    gate_decision: ContractWhaleDiscordGateDecision,
) -> ContractWhaleDiscordOutcome {
    let payload = build_contract_whale_discord_payload(signal);
    if !gate_decision.allowed {
        tracing::info!(
            target: LOG_TARGET,
            event = log_events::DISCORD_SKIPPED,
            signal_id = signal.id.as_str(),
            severity = ?signal.severity,
            score = signal.score,
            reason = gate_decision.reason.as_str(),
            "{} discord skipped: gate rejected",
            LOG_PREFIX
        );
        return skipped(signal, &gate_decision.reason, payload);
    }

    tracing::info!(
        target: LOG_TARGET,
        event = log_events::DISCORD_ELIGIBLE,
        signal_id = signal.id.as_str(),
        severity = ?signal.severity,
        score = signal.score,
        "{} discord eligible",
        LOG_PREFIX
    );

    if settings.dry_run {
        update_discord_status(store, signal.id.clone(), false, None).await;
        tracing::info!(
            target: LOG_TARGET,
            event = log_events::DISCORD_WOULD_SEND,
            signal_id = signal.id.as_str(),
            symbol = signal.symbol.as_str(),
            severity = ?signal.severity,
            message = %payload_preview(signal),
            "{} discord would_send",
            LOG_PREFIX
        );
        return ContractWhaleDiscordOutcome {
            eligible: true,
            sent: false,
            dry_run: true,
            reason: "dry_run".to_string(),
            sent_at_ms: None,
            payload: Some(payload),
        };
    }

    let Some(webhook_url) = settings.webhook_url.as_deref() else {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::DISCORD_SKIPPED,
            signal_id = signal.id.as_str(),
            "{} discord skipped: webhook missing",
            LOG_PREFIX
        );
        return skipped(signal, "webhook_missing", payload);
    };

    if let Err(reason) = validate_discord_webhook_url(webhook_url) {
        tracing::warn!(
            target: LOG_TARGET,
            event = log_events::DISCORD_SKIPPED,
            signal_id = signal.id.as_str(),
            reason = reason.as_str(),
            "{} discord skipped: invalid webhook",
            LOG_PREFIX
        );
        return skipped(signal, "webhook_invalid", payload);
    }

    let client = match DiscordDeliveryClient::new(Duration::from_millis(settings.timeout_ms)) {
        Ok(client) => client,
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                signal_id = signal.id.as_str(),
                error = %error,
                "{} discord client build failed",
                LOG_PREFIX
            );
            return skipped(signal, "client_build_failed", payload);
        }
    };

    deliver_confirmed_payload(settings, signal, store, cooldown_store, payload, |safe_payload| {
        let client=&client;
        async move{let delivery_payload=crate::alerts::discord_mentions::prepare_discord_delivery(safe_payload,true);client.send(webhook_url,&delivery_payload).await}
    })
    .await
}

async fn deliver_confirmed_payload<F, Fut>(
    settings: &ContractWhaleDiscordSettings,
    signal: &ContractWhaleSignal,
    store: Option<SqliteStore>,
    cooldown_store: &ContractWhaleDiscordCooldownStore,
    payload: Value,
    mut send: F,
) -> ContractWhaleDiscordOutcome
where
    F: FnMut(Value) -> Fut,
    Fut: std::future::Future<
        Output = Result<
            crate::alerts::discord_delivery::DiscordDeliveryReceipt,
            DiscordDeliveryError,
        >,
    >,
{
    let mut last_error = "send_failed".to_string();
    for attempt in 1..=settings.max_attempts {
        let send_started_at_ms=now_ms();
        let envelope=super::trader_context::delivery_envelope(store.as_ref(),signal,payload.clone(),send_started_at_ms);
        match send(envelope.payload.clone()).await {
            Ok(receipt) => {
                let sent_at_ms = now_ms();
                cooldown_store.record_sent(signal, sent_at_ms);
                if signal.symbol=="BTC" {if let (Some(store),Some(webhook))=(store.as_ref(),settings.webhook_url.as_deref()){if !super::trader_context::observe_delivery_envelope(store,signal,&receipt,webhook,send_started_at_ms,sent_at_ms,&envelope){tracing::warn!("trader_context_delivery_observation_unavailable");}}}
                super::behavior_evaluation_runtime::record_real_delivery(store.clone(),signal,&receipt.message_id,sent_at_ms).await;
                update_discord_status(store, signal.id.clone(), true, Some(sent_at_ms)).await;
                tracing::info!(
                    target: LOG_TARGET,
                    event = log_events::DISCORD_SENT,
                    signal_id = signal.id.as_str(),
                    message_id = receipt.message_id.as_str(),
                    channel_id = receipt.channel_id.as_str(),
                    status = 200,
                    "{} discord sent",
                    LOG_PREFIX
                );
                return ContractWhaleDiscordOutcome {
                    eligible: true,
                    sent: true,
                    dry_run: false,
                    reason: "sent".to_string(),
                    sent_at_ms: Some(sent_at_ms),
                    payload: Some(envelope.payload),
                };
            }
            Err(error) => {
                last_error = delivery_failure_reason(error);
                let retryable = error.retryable();
                tracing::warn!(
                    target: LOG_TARGET,
                    event = log_events::ERROR,
                    signal_id = signal.id.as_str(),
                    reason = %error,
                    attempt = attempt,
                    retryable = retryable,
                    "{} discord send failed",
                    LOG_PREFIX
                );
                if !retryable || attempt >= settings.max_attempts {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(500 * attempt as u64)).await;
            }
        }
    }

    update_discord_status(store, signal.id.clone(), false, None).await;
    ContractWhaleDiscordOutcome {
        eligible: true,
        sent: false,
        dry_run: false,
        reason: last_error,
        sent_at_ms: None,
        payload: Some(payload),
    }
}

fn cooldown_key(signal: &ContractWhaleSignal) -> ContractWhaleDiscordCooldownKey {
    ContractWhaleDiscordCooldownKey {
        symbol: signal.symbol.to_ascii_uppercase(),
        direction: signal.direction,
        signal_type: signal.signal_type,
    }
}

fn gate(allowed: bool, reason: &str) -> ContractWhaleDiscordGateDecision {
    ContractWhaleDiscordGateDecision {
        allowed,
        reason: reason.to_string(),
    }
}

pub fn validate_discord_webhook_url(webhook_url: &str) -> Result<(), String> {
    validate_webhook_url(webhook_url).map_err(|error| error.to_string())
}

fn delivery_failure_reason(_error: DiscordDeliveryError) -> String {
    // The persistent outbox uses this established reason as its retry contract.
    // Keep detailed (redacted) transport categories in logs, not in this key.
    // Unconfirmed skips the immediate loop but retains bounded deferred retries.
    // This is at-least-once: Discord may already have saved the first message,
    // so a later retry can duplicate it. Only a valid receipt establishes Sent.
    "send_failed".to_string()
}

async fn update_discord_status(
    store: Option<SqliteStore>,
    signal_id: String,
    sent: bool,
    sent_at_ms: Option<i64>,
) {
    let Some(store) = store else {
        return;
    };
    match tokio::task::spawn_blocking(move || {
        store.update_contract_whale_discord_status(&signal_id, sent, sent_at_ms)
    })
    .await
    {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                error = %error,
                "{} discord status update failed",
                LOG_PREFIX
            );
        }
        Err(error) => {
            tracing::warn!(
                target: LOG_TARGET,
                event = log_events::ERROR,
                error = %error,
                "{} discord status update task failed",
                LOG_PREFIX
            );
        }
    }
}

fn skipped(
    signal: &ContractWhaleSignal,
    reason: &str,
    payload: Value,
) -> ContractWhaleDiscordOutcome {
    ContractWhaleDiscordOutcome {
        eligible: false,
        sent: false,
        dry_run: false,
        reason: if reason.trim().is_empty() {
            signal.discord_reason.clone()
        } else {
            reason.to_string()
        },
        sent_at_ms: None,
        payload: Some(payload),
    }
}

fn payload_preview(signal: &ContractWhaleSignal) -> String {
    format!(
        "{} CWM {} {} score={}/100 dataQuality={}/100 result={}",
        signal.symbol,
        severity_label(signal.severity),
        signal_type_label(signal.signal_type),
        signal.score,
        signal.data_quality,
        signal.final_result
    )
}

fn severity_label(severity: ContractWhaleSeverity) -> &'static str {
    match severity {
        ContractWhaleSeverity::S => "S级",
        ContractWhaleSeverity::Critical => "Critical",
        ContractWhaleSeverity::High => "High",
        ContractWhaleSeverity::Medium => "Medium",
        ContractWhaleSeverity::Calm => "Calm",
    }
}

fn signal_type_label(signal_type: ContractWhaleSignalType) -> &'static str {
    match signal_type {
        ContractWhaleSignalType::AggressiveBuy => "主力拉盘 / Aggressive Buy",
        ContractWhaleSignalType::AggressiveSell => "主力砸盘 / Aggressive Sell",
        ContractWhaleSignalType::DownsideAbsorption => "空头打不动 / 下方吸收",
        ContractWhaleSignalType::UpsideSuppression => "多头打不动 / 上方压制",
    }
}

fn direction_label(direction: ContractWhaleDirection) -> &'static str {
    match direction {
        ContractWhaleDirection::Buy => "主动买入",
        ContractWhaleDirection::Sell => "主动卖出",
        ContractWhaleDirection::Absorption => "卖出被吸收",
        ContractWhaleDirection::Suppression => "买入被压制",
    }
}

fn severity_color(severity: ContractWhaleSeverity) -> u32 {
    match severity {
        ContractWhaleSeverity::S => 0xc026d3,
        ContractWhaleSeverity::Critical => 0xef4444,
        ContractWhaleSeverity::High => 0xf97316,
        ContractWhaleSeverity::Medium => 0xeab308,
        ContractWhaleSeverity::Calm => 0x64748b,
    }
}

fn env_bool(key: &str, default: bool) -> bool {
    std::env::var(key)
        .ok()
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(default)
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(default)
}

fn env_usize(key: &str, default: usize) -> usize {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(default)
}

fn env_i64(key: &str, default: i64) -> i64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse::<i64>().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod delivery_tests {
    use super::*;

    #[test]
    fn discord_retry_reason_contract_remains_compatible_with_persistent_outbox() {
        // app.rs schedules existing CWM outbox retries only for "send_failed".
        for error in [
            DiscordDeliveryError::HttpStatus(429),
            DiscordDeliveryError::HttpStatus(400),
            DiscordDeliveryError::HttpStatus(500),
            DiscordDeliveryError::Timeout,
            DiscordDeliveryError::ConnectFailed,
            DiscordDeliveryError::TransportFailed,
        ] {
            assert_eq!(delivery_failure_reason(error), "send_failed");
        }
        assert_eq!(
            delivery_failure_reason(DiscordDeliveryError::Unconfirmed),
            "send_failed"
        );
    }

    #[tokio::test]
    async fn behavior_phase_ledger_requires_actual_confirmed_receipt_and_keeps_legacy_version() {
        use crate::alerts::discord_delivery::test_support::{decode_receipt,isolated_store,VALID_RECEIPT};
        use crate::contract_whale_monitor::{aggregator::{aggregate_1s_buckets,rolling_window_stats},
            detector::detect_contract_whale_signal,normalizer::{normalize_binance_agg_trade,normalize_bitfinex_trade},
            behavior_process::{build_behavior_processes,decorate_behavior_transition,BehaviorProcessState,BehaviorProcessTransition},
            behavior_evaluation};
        use crate::toxicity::tof_alert_outcome::{self as prices,PriceObservation};
        let now=now_ms();
        let trades=[normalize_binance_agg_trade(now-1000,70_000.0,3200.0,false).unwrap(),
            normalize_bitfinex_trade(now-1000,70_000.0,430.0).unwrap(),
            normalize_binance_agg_trade(now-1000,70_000.0,500.0,true).unwrap()];
        let buckets=aggregate_1s_buckets(&trades);
        let stats=rolling_window_stats(&buckets,"BTC",15,now-1,Some(0.31),Some(10.4),94).unwrap();
        let mut signal=detect_contract_whale_signal(&stats).unwrap();
        let mut process=build_behavior_processes(std::slice::from_ref(&signal),now).remove(0);
        // This fixture isolates receipt plumbing; it does not test or manufacture
        // real market confirmation. No transport call leaves this process.
        process.state=BehaviorProcessState::Confirmed;
        let transition=BehaviorProcessTransition{process,transition_key:"receipt-unit-fixture".into(),fresh_independent_windows:2};
        assert!(decorate_behavior_transition(&mut signal,&transition,now));
        let store=isolated_store();store.upsert_contract_whale_signal(&signal).unwrap();
        store.with_write_connection(|conn|{
            prices::initialize(conn)?;
            prices::observe_price(conn,&PriceObservation{reference_source:prices::COMPOSITE_REFERENCE_SOURCE.into(),
                source_ts_ms:now-100,received_at_ms:now-100,price:80_000.0},now)?;Ok(())
        }).unwrap();
        let mut settings=ContractWhaleDiscordSettings::dry_run_for_tests();
        let cooldown=ContractWhaleDiscordCooldownStore::new();
        let dry=notify_contract_whale_discord_with_gate(&settings,&signal,Some(store.clone()),&cooldown,gate(true,"dry_run")).await;
        assert!(!dry.sent && dry.dry_run);
        settings.dry_run=false;settings.max_attempts=1;
        settings.webhook_url=Some("https://discord.com/api/webhooks/323456789012345678/synthetic-secret".into());
        let context=super::super::trader_context::TraderContextRuntime::default();
        context.bind_delivery_observer(&store,Arc::new(move|_|Some(super::super::trader_context::types::ClockedPrice{source:"monitor_btc_composite_mid".into(),source_at_ms:now-100,received_at_ms:now-100,price:80000.0})));
        let failed=deliver_confirmed_payload(&settings,&signal,Some(store.clone()),&cooldown,serde_json::json!({}),|_payload|decode_receipt("{}")).await;
        assert!(!failed.sent);
        assert_eq!(store.with_connection(|c|Ok(behavior_evaluation::summary(c)?.anchors)).unwrap(),0);
        let sent=deliver_confirmed_payload(&settings,&signal,Some(store.clone()),&cooldown,serde_json::json!({}),|_payload|decode_receipt(VALID_RECEIPT)).await;
        assert!(sent.sent);
        assert_eq!(context.metrics()["ledgerEnqueued"],1,"only actual successful send enters new research ledger");
        // Delivery already schedules its worker. Busy or deferred does not mean
        // persistence completed; drive the existing retry cadence, never enqueue
        // another receipt or replace its immutable ACK/reference clock.
        let began=std::time::Instant::now();
        let new_anchor=loop {
            assert!(began.elapsed()<Duration::from_secs(3),"receipt persistence did not complete: {}",context.metrics());
            if context.metrics()["ledgerBusy"]==false {
                let anchor=store.with_connection(|c|Ok(if crate::storage::trader_context_repo::exists(c,"contract_trader_context_anchors")? {
                    crate::storage::trader_context_repo::load_anchor(c,"discord","123456789012345678")?
                }else{None})).unwrap();
                if let Some(anchor)=anchor {break anchor;}
                context.schedule_ledger(store.clone(),now_ms());
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        };
        assert_eq!(context.metrics()["ledgerEnqueued"],1);
        assert_eq!(context.metrics()["ledgerPersisted"],1);
        assert_eq!(Some(new_anchor.delivery_ack_at_ms),sent.sent_at_ms);assert_eq!(new_anchor.reference_price.value,Some(80000.0));
        let rows=store.with_connection(|c|Ok(behavior_evaluation::recent(c,10)?)).unwrap();
        assert_eq!(rows.len(),3);
        assert!(rows.iter().all(|r|r.phase=="delivered" && r.behavior_version=="cwm_behavior_process_v1"
            && Some(r.anchor_at_ms)==sent.sent_at_ms && r.reference_price==Some(80_000.0)));
        assert!(!rows.iter().any(|r|r.behavior_version=="cwm_execution_process_v2"));
    }

    #[tokio::test]
    async fn uncertain_discord_cwm_receipt_defers_without_sent_or_success_cooldown() {
        use crate::alerts::discord_delivery::test_support::{
            decode_receipt, isolated_store, VALID_RECEIPT,
        };
        use crate::contract_whale_monitor::{
            aggregator::{aggregate_1s_buckets, rolling_window_stats},
            detector::detect_contract_whale_signal,
            normalizer::{normalize_binance_agg_trade, normalize_bitfinex_trade},
        };
        use crate::storage::contract_whale_repo::ContractWhaleDiscordOutboxStatus;
        use std::cell::Cell;

        for bad_receipt in ["{}", r#"{"id":"123456789012345678","channel_id":"#] {
            let now = 1_700_000_015_000;
            let trades = [
                normalize_binance_agg_trade(now - 1_000, 70_000.0, 3_200.0, false).unwrap(),
                normalize_bitfinex_trade(now - 1_000, 70_000.0, 430.0).unwrap(),
                normalize_binance_agg_trade(now - 1_000, 70_000.0, 500.0, true).unwrap(),
            ];
            let buckets = aggregate_1s_buckets(&trades);
            let stats =
                rolling_window_stats(&buckets, "BTC", 15, now, Some(0.31), Some(10.4), 94).unwrap();
            let signal = detect_contract_whale_signal(&stats).unwrap();
            let store = isolated_store();
            store.upsert_contract_whale_signal(&signal).unwrap();
            store
                .enqueue_contract_whale_discord_outbox(std::slice::from_ref(&signal), now)
                .unwrap();
            assert_eq!(
                store.claim_contract_whale_discord_outbox(1, now).unwrap()[0].attempts,
                1
            );
            let mut settings = ContractWhaleDiscordSettings::dry_run_for_tests();
            settings.dry_run = false;
            settings.max_attempts = 3;
            let cooldown = ContractWhaleDiscordCooldownStore::new();
            let calls = Cell::new(0);
            let failed = deliver_confirmed_payload(
                &settings,
                &signal,
                Some(store.clone()),
                &cooldown,
                serde_json::json!({"content":"TEST"}),
                |_payload| {
                    calls.set(calls.get() + 1);
                    decode_receipt(bad_receipt)
                },
            )
            .await;
            assert_eq!(
                calls.get(),
                1,
                "uncertain response must not be retried immediately"
            );
            assert!(!failed.sent);
            assert_eq!(failed.sent_at_ms, None);
            assert_eq!(
                cooldown.skip_reason(&signal, settings.cooldown_sec, now_ms()),
                None
            );
            assert!(!store.list_contract_whale_signals("BTC", None, 1).unwrap()[0].discord_sent);
            assert_eq!(
                failed.reason, "send_failed",
                "existing app outbox contract must schedule a deferred retry"
            );
            store
                .finish_contract_whale_discord_outbox(
                    &signal.id,
                    ContractWhaleDiscordOutboxStatus::Retry,
                    Some(now + 30_000),
                    None,
                    Some(&failed.reason),
                )
                .unwrap();
            assert!(store
                .claim_contract_whale_discord_outbox(1, now + 29_999)
                .unwrap()
                .is_empty());
            assert_eq!(
                store
                    .claim_contract_whale_discord_outbox(1, now + 30_000)
                    .unwrap()[0]
                    .attempts,
                2
            );
            let sent = deliver_confirmed_payload(
                &settings,
                &signal,
                Some(store.clone()),
                &cooldown,
                serde_json::json!({"content":"TEST"}),
                |_payload| decode_receipt(VALID_RECEIPT),
            )
            .await;
            assert!(sent.sent);
            assert!(sent.sent_at_ms.is_some());
            assert_eq!(
                cooldown.skip_reason(&signal, settings.cooldown_sec, now_ms()),
                Some("duplicate")
            );
            assert!(store.list_contract_whale_signals("BTC", None, 1).unwrap()[0].discord_sent);
            store
                .finish_contract_whale_discord_outbox(
                    &signal.id,
                    ContractWhaleDiscordOutboxStatus::Sent,
                    None,
                    sent.sent_at_ms,
                    None,
                )
                .unwrap();
            assert!(store
                .claim_contract_whale_discord_outbox(1, now + 60_000)
                .unwrap()
                .is_empty());
        }
    }
}
