//! Stateless alert formatting; runtime authorization and dry-run gates belong
//! to the controller. Building a payload never reads credentials or sends it.

use crate::alerts::{
    discord_delivery::{DiscordDeliveryClient, DiscordDeliveryError, DiscordDeliveryReceipt},
    discord_mentions::prepare_discord_delivery,
};
use chrono::{DateTime, FixedOffset, Utc};
use serde_json::{json, Value};
use std::time::Duration;

pub fn build_payload(event: &Value, transient: bool, test: bool) -> Value {
    let transient = transient || event["transient"].as_bool() == Some(true);
    let side = event["side"].as_str();
    let direction = match side {
        Some("ask") => "上方压单",
        Some("bid") => "下方托盘",
        _ => "挂单（方向未知）",
    };
    let kind = event["eventType"].as_str();
    let first_observed = kind == Some("first_observed");
    let (action, detail) = match kind {
        Some("first_observed") => (
            "首次观察",
            "首次观察到该价位大挂单，前值与新增量未知，无法确认何时新增。",
        ),
        Some("threshold_crossed") => (
            "达到门槛",
            "该价位数量从不超过 1000 BTC 增至超过 1000 BTC；可验证新增量另列。",
        ),
        Some("increased") => ("明显加量", "同一价位挂单数量明显增加；这是价位汇总量变化。"),
        Some("reduced") => (
            "大幅减少",
            "同一价位挂单数量大幅减少，不能据此区分撤单或成交。",
        ),
        Some("disappeared") => (
            "已消失",
            "连续有效更新已确认该价位挂单消失，不能据此区分撤单或成交。",
        ),
        _ => ("事件类型未知", "事件信息不足，仅列出可验证的观察值。"),
    };
    let prefix = if test { "TEST / " } else { "" };
    let title = if transient {
        format!("{prefix}BTC 短暂大挂单｜{action}（已结束）")
    } else {
        format!("{prefix}BTC {direction}｜{action}")
    };
    let description = if transient {
        format!("短暂观察后已消失，不代表当前有效挂单。{detail}")
    } else {
        format!("以下为事件观察时的盘口记录。{detail}")
    };
    let mut fields = vec![
        field("市场", "Binance · BTCUSDT USDT 本位永续", false),
        field(
            "方向",
            match side {
                Some("ask") => "卖方（上方）",
                Some("bid") => "买方（下方）",
                _ => "未知",
            },
            true,
        ),
        field("价位", number(event, "price", " USDT", 8), true),
        field(
            if transient {
                "观察时数量"
            } else {
                "事件观察时数量"
            },
            number(event, "quantityBtc", " BTC", 8),
            true,
        ),
        field(
            "前值",
            if first_observed {
                "未知".to_owned()
            } else {
                number(event, "previousQuantityBtc", " BTC", 8)
            },
            true,
        ),
        field(
            if matches!(kind, Some("reduced" | "disappeared")) {
                "可验证净变化"
            } else {
                "可验证新增量"
            },
            if first_observed {
                "未知".to_owned()
            } else {
                number(event, "addedQuantityBtc", " BTC", 8)
            },
            true,
        ),
        field("距盘口中间价", distance(event), true),
        field("名义金额", number(event, "notionalUsd", " USDT", 2), true),
        field("观察时间", timestamp(event, "observedAtMs"), false),
        field("首次观察时间", timestamp(event, "firstSeenMs"), false),
        field(
            "数据质量",
            if first_observed {
                "首次观察，前值与新增量未知"
            } else {
                match event["quality"].as_str() {
                    Some("known_previous") => "该价位前值已知；全距离存量覆盖程度以页面为准",
                    Some("first_observed") => "首次观察，前值与新增量未知",
                    _ => "未知",
                }
            },
            false,
        ),
        field("事件编号", safe_event_id(event), false),
    ];
    // The controller supplies these only from its latest verified wall view.
    // Keep historical event quantities immutable and require a complete pair.
    let current_at = event["currentObservedAtMs"].as_i64();
    let event_at = event["observedAtMs"].as_i64();
    if numeric(event, "currentQuantityBtc").is_some()
        && current_at.zip(event_at).is_some_and(|(current, observed)| {
            observed >= 0
                && current >= observed
                && DateTime::<Utc>::from_timestamp_millis(current).is_some()
        })
    {
        fields.push(field(
            "发送前最后观察数量",
            number(event, "currentQuantityBtc", " BTC", 8),
            true,
        ));
        fields.push(field(
            "发送前最后观察时间",
            timestamp(event, "currentObservedAtMs"),
            false,
        ));
    }
    if transient {
        // Prefer the durable coalesced end time. The controller may annotate
        // other transient copies, but build time is never disappearance evidence.
        let ended_at = if kind == Some("disappeared") {
            timestamp(event, "observedAtMs")
        } else if event.get("endedAtMs").is_some() {
            timestamp(event, "endedAtMs")
        } else {
            timestamp(event, "disappearedAtMs")
        };
        fields.push(field("消失时间", ended_at, false));
    }
    json!({
        "allowed_mentions": {"parse": [], "users": [], "roles": [], "replied_user": false},
        "embeds": [{
            "title": title, "description": description, "fields": fields,
            "color": if transient || kind == Some("disappeared") { 8421504 } else { 3447003 },
            "footer": {"text": "公开 L2 单价位汇总观察；不代表单一委托，挂单不等于成交，不构成交易建议。"}
        }]
    })
}

pub async fn send(
    webhook: &str,
    event: &Value,
    transient: bool,
    test: bool,
) -> Result<DiscordDeliveryReceipt, DiscordDeliveryError> {
    let payload = prepare_discord_delivery(build_payload(event, transient, test), !test);
    // The shared transport validates the Discord host, disables redirects and
    // requires a matching receipt. No lock or retry loop is held across HTTP.
    DiscordDeliveryClient::new(Duration::from_secs(10))?
        .send(webhook, &payload)
        .await
}

fn field(name: &str, value: impl Into<String>, inline: bool) -> Value {
    json!({"name": name, "value": value.into(), "inline": inline})
}

fn numeric(event: &Value, key: &str) -> Option<f64> {
    event[key]
        .as_f64()
        .filter(|value| value.is_finite() && (key == "addedQuantityBtc" || *value >= 0.0))
}

fn number(event: &Value, key: &str, suffix: &str, decimals: usize) -> String {
    let Some(value) = numeric(event, key) else {
        return "未知".to_owned();
    };
    let formatted = if value.abs() >= 1e18 {
        format!("{value:.8e}")
    } else {
        let fixed = format!("{value:.decimals$}");
        fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    format!("{formatted}{suffix}")
}

fn distance(event: &Value) -> String {
    let direction = match event["side"].as_str() {
        Some("ask") => "上方",
        Some("bid") => "下方",
        _ => return "未知".to_owned(),
    };
    numeric(event, "distancePct")
        .filter(|distance| *distance <= 100.0)
        .map(|distance| format!("{distance:.4}%（{direction}）"))
        .unwrap_or_else(|| "未知".to_owned())
}

fn timestamp(event: &Value, key: &str) -> String {
    event[key]
        .as_i64()
        .filter(|time| *time >= 0)
        .and_then(DateTime::<Utc>::from_timestamp_millis)
        .map(|time| {
            time.with_timezone(&FixedOffset::east_opt(8 * 3600).expect("valid UTC+8"))
                .format("%Y-%m-%d %H:%M:%S%.3f UTC+8")
                .to_string()
        })
        .unwrap_or_else(|| "未知".to_owned())
}

fn safe_event_id(event: &Value) -> String {
    event["eventId"]
        .as_str()
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 256
                && id.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b':' | b'.')
                })
        })
        .unwrap_or("未知")
        .to_owned()
}
