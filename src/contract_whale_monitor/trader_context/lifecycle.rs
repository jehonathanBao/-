//! Optional explanation of already-qualified messages; never owns eligibility.
use super::types::*;
use crate::contract_whale_monitor::types::ContractWhaleSignal;
use serde_json::Value;
pub const CONTEXT_FIELD: &str = "交易上下文 · 只读";
pub struct DeliveryEnvelope {
    pub payload: Value,
    pub used_context: Option<TraderCaseContext>,
    pub as_of_ms: Option<i64>,
}
fn text_len(v: Option<&Value>) -> usize {
    v.and_then(Value::as_str)
        .map_or(0, |s| s.encode_utf16().count())
}
fn platform_fits(payload: &Value) -> bool {
    let Some(embeds) = payload
        .get("embeds")
        .and_then(Value::as_array)
        .filter(|v| !v.is_empty() && v.len() <= 10)
    else {
        return false;
    };
    let mut total = 0usize;
    for e in embeds {
        if !e.is_object() {
            return false;
        }
        let title = text_len(e.get("title"));
        let description = text_len(e.get("description"));
        let author = text_len(e.get("author").and_then(|a| a.get("name")));
        let footer = text_len(e.get("footer").and_then(|a| a.get("text")));
        if title > 256 || description > 4096 || author > 256 || footer > 2048 {
            return false;
        }
        total += title + description + author + footer;
        if let Some(fields) = e.get("fields") {
            let Some(fields) = fields.as_array().filter(|v| v.len() <= 25) else {
                return false;
            };
            for f in fields {
                let Some(name) = f.get("name").and_then(Value::as_str) else {
                    return false;
                };
                let Some(value) = f.get("value").and_then(Value::as_str) else {
                    return false;
                };
                let (a, b) = (name.encode_utf16().count(), value.encode_utf16().count());
                if a == 0 || b == 0 || a > 256 || b > 1024 {
                    return false;
                }
                total += a + b;
            }
        }
    }
    total <= 6000
}
fn number(m: Option<&Metric>) -> String {
    m.filter(|m| m.status == EvidenceStatus::Available)
        .and_then(|m| m.value)
        .filter(|v| v.is_finite())
        .map(|v| format!("{v:.1}"))
        .unwrap_or("未知".into())
}
fn fresh_case(c: &TraderCaseContext, at: i64, now: i64) -> bool {
    at > 0
        && at <= now
        && now - at < SNAPSHOT_MAX_AGE_MS
        && c.expires_at_ms > now
        && c.case_id == c.execution_process_id
        && c.source_known_at_ms <= at
        && c.event_at_ms <= c.source_known_at_ms
        && c.structure.as_ref().is_some_and(|s| {
            s.current_price.status == EvidenceStatus::Available
                && s.current_price
                    .value
                    .is_some_and(|v| v.is_finite() && v > 0.0)
                && s.current_price.source == "monitor_btc_composite_mid"
                && s.current_price
                    .source_at_ms
                    .is_some_and(|t| t > 0 && t <= at && now - t <= CURRENT_PRICE_MAX_AGE_MS)
                && s.current_price.received_at_ms.is_some_and(|t| {
                    t >= s.current_price.source_at_ms.unwrap_or(i64::MAX) && t <= at
                })
        })
}
fn block(c: &TraderCaseContext, at: i64, now: i64, invalidated: bool) -> String {
    let direction = if invalidated {
        "原价格方向已撤销"
    } else {
        match c.direction {
            Direction::Bullish => "偏多",
            Direction::Bearish => "偏空",
            Direction::Unknown => "方向未确认",
        }
    };
    let price = if invalidated {
        "价格已否定原观察"
    } else {
        match c.current_price_validation.as_str() {
            "accepted" => "当前价格支持",
            _ => "等待价格确认",
        }
    };
    let location = match c.opportunity.as_ref().map(|o| o.state) {
        Some(OpportunityState::ContextAvailable) => "观察条件齐备",
        Some(OpportunityState::AlreadyExtended) => "价格已明显延伸",
        Some(OpportunityState::SpaceLimited) => "结构空间有限",
        Some(OpportunityState::Invalidated) => "原观察已失效",
        Some(OpportunityState::AwaitingConfirmation) => "等待共同确认",
        _ => "证据不足",
    };
    let boundary = number(c.invalidation.as_ref().map(|i| &i.boundary));
    let contradiction = if c
        .confluence
        .as_ref()
        .is_some_and(|f| !f.contradicting_evidence.is_empty())
    {
        "跨市场存在相反压力"
    } else if c
        .pressure
        .as_ref()
        .and_then(|p| p.aligned_response_bps.value)
        .is_some_and(|v| v <= 0.0)
    {
        "主动成交未推进同向价格"
    } else {
        "未记录额外反证，不等于确认"
    };
    format!("当前压力：{direction}\n价格支持：{price}\n位置/时机：{location}\n失效参考：{boundary} USD（既有两根闭合15秒中位价及缓冲）\n反证：{contradiction}\n数据年龄：{:.1}秒；仅观察，不代表未来涨跌\n案例 {}\n规则 {VERSION} · 截点 {at}",(now-at)as f64/1000.0,c.case_id)
}
fn with_block(payload: &Value, text: String) -> Option<Value> {
    if text.encode_utf16().count() > 1024 {
        return None;
    }
    let mut next = payload.clone();
    let embed = next
        .get_mut("embeds")?
        .as_array_mut()?
        .first_mut()?
        .as_object_mut()?;
    let fields = embed
        .entry("fields")
        .or_insert_with(|| Value::Array(vec![]))
        .as_array_mut()?;
    fields.retain(|f| f.get("name").and_then(Value::as_str) != Some(CONTEXT_FIELD));
    fields.push(serde_json::json!({"name":CONTEXT_FIELD,"value":text,"inline":false}));
    platform_fits(&next).then_some(next)
}
pub fn enrich(
    s: &TraderContextSnapshot,
    signal: &ContractWhaleSignal,
    payload: Value,
    now: i64,
) -> DeliveryEnvelope {
    let fallback = |payload| DeliveryEnvelope {
        payload,
        used_context: None,
        as_of_ms: None,
    };
    if signal.symbol != "BTC"
        || signal.market_type != crate::contract_whale_monitor::types::ContractWhaleMarketType::Perp
        || signal.impact_grade_version.as_deref()
            != Some(super::super::behavior_grade::BTC_BEHAVIOR_GRADE_POLICY)
        || signal.impact_grade_state.as_deref() != Some("confirmed")
        || !signal.read_only
        || !signal.analysis_only
        || signal.execution_enabled
        || s.version != VERSION
        || s.rule_version != VERSION
        || s.symbol != "BTC"
        || !s.read_only
        || !s.analysis_only
        || s.execution_enabled
        || s.forecast_status != "unvalidated"
        || s.data_state != DataState::Fresh
        || s.expires_at_ms.is_none_or(|t| t <= now)
    {
        return fallback(payload);
    }
    let Some(at) = s
        .as_of_ms
        .filter(|at| Some(*at) == s.evidence_cutoff_ms && *at <= now)
    else {
        return fallback(payload);
    };
    let Some(phase) = super::super::behavior_process::behavior_phase_metadata(signal) else {
        return fallback(payload);
    };
    let Some(c) = s.cases.iter().find(|c| {
        c.source_event_id == signal.id
            && c.event_at_ms == signal.ts
            && c.grade_process_id.as_deref() == Some(phase.process_id.as_str())
            && c.canonical_grade.as_deref() == signal.impact_level.as_deref()
            && c.canonical_grade
                .as_deref()
                .is_some_and(|g| matches!(g, "B" | "A" | "S"))
            && fresh_case(c, at, now)
    }) else {
        return fallback(payload);
    };
    let invalidated = c.current_price_validation == "invalidated"
        || matches!(c.behavior_stage.as_str(), "invalidated" | "reversed");
    let Some(next) = with_block(&payload, block(c, at, now, invalidated)) else {
        return fallback(payload);
    };
    DeliveryEnvelope {
        payload: next,
        used_context: Some(c.clone()),
        as_of_ms: Some(at),
    }
}
pub fn invalidation_update(
    a: &ContextAnchor,
    c: &TraderCaseContext,
    at: i64,
    now: i64,
) -> Option<Value> {
    if a.rule_version != VERSION
        || a.association_status != "context_attached_at_send"
        || a.context_at_delivery.is_none()
        || a.execution_process_id.as_deref() != Some(c.case_id.as_str())
        || a.case_id != c.case_id
        || at <= a.delivery_ack_at_ms
        || !fresh_case(c, at, now)
        || !(c.current_price_validation == "invalidated"
            || matches!(c.behavior_stage.as_str(), "invalidated" | "reversed"))
    {
        return None;
    }
    let base = serde_json::json!({"embeds":a.message_embeds,"allowed_mentions":{"parse":[],"users":[],"roles":[],"replied_user":false}});
    with_block(&base, block(c, at, now, true))
}
