//! Dedicated, one-attempt delivery. An uncertain outcome must never be replayed automatically.

use crate::{
    storage::OutboxState,
    types::{Event, Grade},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;
use url::Url;

#[path = "../../../src/alerts/discord_mentions.rs"]
mod discord_mentions;

const MAX_EVENTS: usize = 10;
const MAX_RECEIPT_BYTES: usize = 65_536;

// Neither this type nor its endpoint can be formatted with Debug: both may own a credential.
pub struct DeliveryConfig {
    mode: &'static str,
    endpoint: Option<Endpoint>,
}

struct Endpoint {
    url: Url,
    webhook_id: String,
    thread_id: Option<String>,
}

#[derive(Debug)]
pub struct DeliveryResult {
    pub state: OutboxState,
    pub message_id: Option<String>,
    pub reason: String,
}

impl DeliveryConfig {
    pub fn from_env(enabled: bool) -> Self {
        Self::from_lookup(enabled, |key| std::env::var(key).ok())
    }

    fn from_lookup(enabled: bool, mut get: impl FnMut(&str) -> Option<String>) -> Self {
        if !enabled {
            return Self {
                mode: "dry_run",
                endpoint: None,
            };
        }
        let raw = get("BACM_DISCORD_WEBHOOK_URL").unwrap_or_default();
        if raw.trim().is_empty() {
            return Self {
                mode: "missing_webhook",
                endpoint: None,
            };
        }
        match endpoint(raw.trim()) {
            Some(endpoint) => Self {
                mode: "live",
                endpoint: Some(endpoint),
            },
            None => Self {
                mode: "invalid_webhook",
                endpoint: None,
            },
        }
    }

    pub fn mode(&self) -> &'static str {
        self.mode
    }

    pub async fn send(&self, events: &[Event]) -> DeliveryResult {
        let payload = match payload(events) {
            Ok(payload) => payload,
            Err(reason) => return outcome(OutboxState::Failed, reason),
        };
        if self.mode == "dry_run" {
            return outcome(OutboxState::Simulated, "dry_run");
        }
        let Some(endpoint) = self.endpoint.as_ref().filter(|_| self.mode == "live") else {
            return outcome(OutboxState::Failed, self.mode);
        };
        let client = match reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
        {
            Ok(client) => client,
            Err(_) => return outcome(OutboxState::Failed, "client_build_failed"),
        };
        let payload = discord_mentions::prepare_discord_delivery(payload, true);
        execute(&client, endpoint, &payload).await
    }
}

fn outcome(state: OutboxState, reason: &str) -> DeliveryResult {
    DeliveryResult {
        state,
        message_id: None,
        reason: reason.into(),
    }
}

fn snowflake(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 20
        && !value.starts_with('0')
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && value.parse::<u64>().is_ok()
}

fn endpoint(raw: &str) -> Option<Endpoint> {
    if raw.len() > 2048 {
        return None;
    }
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() != "https"
        || !matches!(url.host_str(), Some("discord.com" | "discordapp.com"))
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let parts = url.path_segments()?.collect::<Vec<_>>();
    let (id, token) = match parts.as_slice() {
        ["api", "webhooks", id, token] | ["api", "v9" | "v10", "webhooks", id, token] => {
            (*id, *token)
        }
        _ => return None,
    };
    if !snowflake(id)
        || token.is_empty()
        || token.len() > 256
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return None;
    }
    let webhook_id = id.to_owned();
    let mut thread_id = None;
    for (key, value) in url.query_pairs() {
        if key.eq_ignore_ascii_case("wait") {
            continue;
        }
        if key != "thread_id" || thread_id.is_some() || !snowflake(&value) {
            return None;
        }
        thread_id = Some(value.into_owned());
    }
    url.set_query(None);
    {
        let mut query = url.query_pairs_mut();
        if let Some(thread) = &thread_id {
            query.append_pair("thread_id", thread);
        }
        query.append_pair("wait", "true");
    }
    Some(Endpoint {
        url,
        webhook_id,
        thread_id,
    })
}

fn limited(value: &str, max_units: usize) -> String {
    let mut remaining = max_units;
    value
        .chars()
        .take_while(|ch| {
            if ch.len_utf16() > remaining {
                return false;
            }
            remaining -= ch.len_utf16();
            true
        })
        .collect()
}

fn measurement(value: Option<f64>, suffix: &str) -> String {
    value
        .filter(|value| value.is_finite())
        .map(|value| {
            if value.abs() >= 1e12 {
                format!("{value:.3e}{suffix}")
            } else {
                format!("{value:.3}{suffix}")
            }
        })
        .unwrap_or_else(|| "未取得".into())
}

fn payload(events: &[Event]) -> Result<Value, &'static str> {
    if events.is_empty() || events.len() > MAX_EVENTS {
        return Err("invalid_batch");
    }
    let mut embeds = Vec::with_capacity(events.len());
    for event in events {
        let detection = &event.detection;
        // Also covers legacy queued A events and mixed-grade summary batches.
        if detection.grade != Grade::S || !detection.notification_eligible || event.closed {
            return Err("notification_ineligible");
        }
        if detection.symbol.is_empty()
            || detection.symbol.len() > 32
            || !detection
                .symbol
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            || event.id.is_empty()
            || event.id.len() > 160
            || !event
                .id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b':' | b'_' | b'-'))
            || !detection.notional_usd.is_finite()
            || detection.notional_usd <= 0.0
            || !detection.price_change_pct.is_finite()
            || !detection.net_taker_ratio.is_finite()
            || detection.net_taker_ratio.abs() > 1.0
            || !matches!(detection.window_sec, 15 | 60 | 300)
            || !matches!(detection.direction.as_str(), "up" | "down")
        {
            return Err("invalid_event");
        }
        let up = detection.direction == "up";
        let kind = match (detection.kind.as_str(), up) {
            ("volume", true) => "放量上冲",
            ("volume", false) => "放量下挫",
            ("oi_build", true) => "增仓上行",
            ("oi_build", false) => "增仓下行",
            ("oi_unwind", true) => "减仓急拉，挤空候选",
            ("oi_unwind", false) => "减仓急跌，多头去杠杆候选",
            ("absorption", true) => "买盘受压候选",
            ("absorption", false) => "卖盘获撑候选",
            _ => return Err("invalid_event"),
        };
        let oi = match (detection.oi_change_pct, detection.oi_span_sec) {
            (Some(change), Some(seconds)) if change.is_finite() && seconds > 0 => {
                format!("{}（实际 {seconds} 秒）", measurement(Some(change), "%"))
            }
            _ => "未取得，不能推断增减仓".into(),
        };
        let description = format!(
            "{kind}\n{} 秒成交额 {} USDT · 放量 {}\n价格 {} · 净主动比例 {}\n持仓数量变化 {oi}\n基线 {}/{} 个同周期样本 · 数据缺项 {} 项{}",
            detection.window_sec, measurement(Some(detection.notional_usd), ""),
            measurement(detection.volume_multiple, " 倍"), measurement(Some(detection.price_change_pct), "%"),
            measurement(Some(detection.net_taker_ratio * 100.0), "%"), detection.baseline_samples,
            detection.baseline_required, detection.missing.len(), if detection.market_wide { " · 市场共振" } else { "" },
        );
        embeds.push(json!({
            "title": format!("{} · {} 级强异常", detection.symbol, detection.grade.as_str()),
            "description": limited(&description, 390),
            "color": if detection.grade == Grade::S { 0xa12e43 } else { 0x875019 },
            "footer": { "text": format!("事件 {}", event.id) },
        }));
    }
    // At most 10 * (43 title + 390 description + 163 footer) = 5960 UTF-16 units.
    Ok(
        json!({ "content": if events.len() == 1 { "山寨合约强异常 · 只读观察，不下单".into() } else { format!("山寨合约强异常汇总 · {} 个事件 · 只读观察，不下单", events.len()) },
        "embeds": embeds, "allowed_mentions": { "parse": [], "users": [], "roles": [], "replied_user": false } }),
    )
}

#[derive(Deserialize)]
struct Receipt {
    id: String,
    channel_id: String,
    webhook_id: String,
}

// URL injection is private and used only by this module's loopback tests.
async fn execute(client: &reqwest::Client, endpoint: &Endpoint, payload: &Value) -> DeliveryResult {
    let mut response = match client.post(endpoint.url.clone()).json(payload).send().await {
        Ok(response) => response,
        Err(error) => {
            return outcome(
                OutboxState::Unknown,
                if error.is_timeout() {
                    "delivery_timeout"
                } else {
                    "delivery_transport_unknown"
                },
            )
        }
    };
    let status = response.status();
    if status.is_client_error() {
        return outcome(
            OutboxState::Failed,
            &format!("discord_http_{}", status.as_u16()),
        );
    }
    if status.is_server_error() {
        return outcome(OutboxState::Unknown, "discord_server_unknown");
    }
    if status != reqwest::StatusCode::OK {
        return outcome(OutboxState::Unknown, "delivery_unconfirmed");
    }
    if response
        .content_length()
        .is_some_and(|size| size > MAX_RECEIPT_BYTES as u64)
    {
        return outcome(OutboxState::Unknown, "delivery_unconfirmed");
    }
    let mut body = Vec::new();
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) if body.len().saturating_add(chunk.len()) <= MAX_RECEIPT_BYTES => {
                body.extend_from_slice(&chunk)
            }
            Ok(None) => break,
            _ => return outcome(OutboxState::Unknown, "delivery_unconfirmed"),
        }
    }
    let receipt: Receipt = match serde_json::from_slice(&body) {
        Ok(receipt) => receipt,
        Err(_) => return outcome(OutboxState::Unknown, "delivery_unconfirmed"),
    };
    if !snowflake(&receipt.id)
        || !snowflake(&receipt.channel_id)
        || !snowflake(&receipt.webhook_id)
        || receipt.webhook_id != endpoint.webhook_id
        || endpoint
            .thread_id
            .as_ref()
            .is_some_and(|thread| thread != &receipt.channel_id)
    {
        return outcome(OutboxState::Unknown, "delivery_unconfirmed");
    }
    DeliveryResult {
        state: OutboxState::Delivered,
        message_id: Some(receipt.id),
        reason: "delivery_confirmed".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    const WEBHOOK: &str = "https://discord.com/api/webhooks/323456789012345678/synthetic-token";
    const RECEIPT: &str = r#"{"id":"123456789012345678","channel_id":"223456789012345678","webhook_id":"323456789012345678"}"#;

    #[test]
    fn config_only_reads_dedicated_webhook_and_requires_explicit_enable() {
        let disabled = DeliveryConfig::from_lookup(false, |_| {
            panic!("disabled config must not read credentials")
        });
        assert_eq!(disabled.mode(), "dry_run");
        let missing = DeliveryConfig::from_lookup(true, |key| {
            assert_eq!(key, "BACM_DISCORD_WEBHOOK_URL");
            None
        });
        assert_eq!(missing.mode(), "missing_webhook");
        assert_eq!(
            DeliveryConfig::from_lookup(true, |_| Some("http://localhost/token".into())).mode(),
            "invalid_webhook"
        );
        assert_eq!(
            DeliveryConfig::from_lookup(true, |_| Some(WEBHOOK.into())).mode(),
            "live"
        );
    }

    #[test]
    fn only_canonical_https_discord_webhooks_with_bounded_query_are_allowed() {
        for invalid in [
            "http://discord.com/api/webhooks/123/token",
            "https://localhost/api/webhooks/123/token",
            "https://discord.com.evil.test/api/webhooks/123/token",
            "https://127.0.0.1/api/webhooks/123/token",
            "https://discord.com:444/api/webhooks/123/token",
            "https://user:pass@discord.com/api/webhooks/123/token",
            "https://discord.com/api/webhooks/123/token#fragment",
            "https://discord.com/api/webhooks/0/token",
            "https://discord.com/api/webhooks/123/%2fsecret",
            "https://discord.com/api/webhooks/123/token/slack",
            "https://discord.com/api/webhooks/123/token?thread_id=123&thread_id=456",
            "https://discord.com/api/webhooks/123/token?thread_id=abc",
            "https://discord.com/api/webhooks/123/token?redirect_url=https://example.com",
        ] {
            assert!(endpoint(invalid).is_none());
        }
        for host in ["discord.com", "discordapp.com"] {
            let endpoint = endpoint(&format!(
                "https://{host}:443/api/v10/webhooks/123/token?wait=false&thread_id=456"
            ))
            .unwrap();
            assert_eq!(endpoint.webhook_id, "123");
            assert_eq!(endpoint.thread_id.as_deref(), Some("456"));
            assert_eq!(endpoint.url.query(), Some("thread_id=456&wait=true"));
        }
    }

    type Requests = Arc<Mutex<Vec<(String, Value)>>>;
    async fn server(
        status: u16,
        body: String,
        delay: Duration,
        redirect: Option<String>,
    ) -> (Endpoint, Requests, tokio::task::JoinHandle<()>) {
        let requests: Requests = Arc::new(Mutex::new(vec![]));
        let captured = requests.clone();
        let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
            let (captured, body, redirect) = (captured.clone(), body.clone(), redirect.clone());
            async move {
                let uri = request.uri().to_string();
                let bytes = axum::body::to_bytes(request.into_body(), 65_536)
                    .await
                    .unwrap();
                captured
                    .lock()
                    .unwrap()
                    .push((uri, serde_json::from_slice(&bytes).unwrap()));
                tokio::time::sleep(delay).await;
                let mut response = axum::http::Response::builder().status(status);
                if let Some(redirect) = redirect {
                    response = response.header("location", redirect);
                }
                response.body(axum::body::Body::from(body)).unwrap()
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut endpoint = endpoint(WEBHOOK).unwrap();
        endpoint.url.set_scheme("http").unwrap();
        endpoint.url.set_host(Some("127.0.0.1")).unwrap();
        endpoint.url.set_port(Some(address.port())).unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (endpoint, requests, task)
    }

    fn test_client(timeout: Duration) -> reqwest::Client {
        reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .build()
            .unwrap()
    }

    fn event() -> Event {
        serde_json::from_value(json!({
            "id": "x".repeat(160), "symbol": "X".repeat(32), "openedAtMs": 1_800_000_000_000_i64,
            "updatedAtMs": 1_800_000_060_000_i64, "timestampMs": 1_800_000_060_000_i64,
            "windowSec": 60, "grade": "S", "peakGrade": "S", "kind": "volume", "direction": "up",
            "notionalUsd": 1e300, "referenceVolume24h": 1e300, "volumeMultiple": 1e300,
            "priceChangePct": 1e300, "netTakerRatio": 0.4, "oiChangePct": null,
            "oiSpanSec": null, "fundingRate8h": null, "baselineSamples": 120, "baselineRequired": 60,
            "baselineState": "ready", "evidence": ["UNTRUSTED_MARKET_TEXT".repeat(1000)], "missing": [],
            "marketWide": false, "notificationEligible": true, "qualificationReason": "strong_anomaly_confirmed",
            "notificationState": "pending", "notificationReason": "strong_anomaly_confirmed",
            "closed": false, "policyVersion": "bacm-anomaly-v1", "messageId": null,
        })).unwrap()
    }

    #[test]
    fn summaries_are_bounded_and_only_an_explicit_user_can_be_mentioned() {
        let events = vec![event(); MAX_EVENTS];
        let body = payload(&events).unwrap();
        let embeds = body["embeds"].as_array().unwrap();
        assert_eq!(embeds.len(), 10);
        let units: usize = embeds
            .iter()
            .map(|embed| {
                embed["title"].as_str().unwrap().encode_utf16().count()
                    + embed["description"]
                        .as_str()
                        .unwrap()
                        .encode_utf16()
                        .count()
                    + embed["footer"]["text"]
                        .as_str()
                        .unwrap()
                        .encode_utf16()
                        .count()
            })
            .sum();
        assert!(units <= 6000);
        assert!(body["content"].as_str().unwrap().encode_utf16().count() <= 2000);
        assert!(!body.to_string().contains("UNTRUSTED_MARKET_TEXT"));
        assert!(payload(&vec![event(); 11]).is_err());
        let mentioned =
            discord_mentions::with_personal_mention(body, Some("523456789012345678"), true);
        assert_eq!(
            mentioned["allowed_mentions"],
            json!({"parse": [], "users": ["523456789012345678"], "roles": [], "replied_user": false})
        );
        assert!(mentioned["content"]
            .as_str()
            .unwrap()
            .starts_with("<@523456789012345678>\n"));
        let invalid = discord_mentions::with_personal_mention(
            json!({"content":"@everyone <@&123>"}),
            Some("@everyone"),
            true,
        );
        assert_eq!(invalid["allowed_mentions"]["parse"], json!([]));
        assert_eq!(invalid["allowed_mentions"]["users"], json!([]));
    }

    #[tokio::test]
    async fn live_mode_blocks_all_lower_grades_before_any_network_request() {
        let (endpoint, requests, task) = server(200, RECEIPT.into(), Duration::ZERO, None).await;
        let config = DeliveryConfig {
            mode: "live",
            endpoint: Some(endpoint),
        };
        for grade in [Grade::C, Grade::B, Grade::A] {
            let mut lower = event();
            lower.detection.grade = grade;
            // A previously S-rated process must not bypass the current-grade gate.
            for events in [vec![lower.clone()], vec![event(), lower]] {
                let result = config.send(&events).await;
                assert_eq!(result.state, OutboxState::Failed);
                assert_eq!(result.reason, "notification_ineligible");
                assert!(result.message_id.is_none());
            }
        }
        assert!(requests.lock().unwrap().is_empty());
        task.abort();
    }

    #[tokio::test]
    async fn simulated_or_invalid_mode_never_calls_even_an_injected_endpoint() {
        let (endpoint, requests, task) = server(200, RECEIPT.into(), Duration::ZERO, None).await;
        let config = DeliveryConfig {
            mode: "dry_run",
            endpoint: Some(endpoint),
        };
        let result = config.send(&[event()]).await;
        assert_eq!(result.state, OutboxState::Simulated);
        assert!(result.message_id.is_none());
        assert!(requests.lock().unwrap().is_empty());
        task.abort();
    }

    #[tokio::test]
    async fn valid_receipt_confirms_actual_webhook_and_optional_thread() {
        let (mut endpoint, requests, task) =
            server(200, RECEIPT.into(), Duration::ZERO, None).await;
        endpoint.thread_id = Some("223456789012345678".into());
        let result = execute(
            &test_client(Duration::from_secs(2)),
            &endpoint,
            &json!({"content":"LOCAL TEST"}),
        )
        .await;
        assert_eq!(result.state, OutboxState::Delivered);
        assert_eq!(result.message_id.as_deref(), Some("123456789012345678"));
        assert_eq!(requests.lock().unwrap().len(), 1);
        assert!(requests.lock().unwrap()[0].0.ends_with("wait=true"));
        task.abort();
    }

    #[tokio::test]
    async fn uncertain_receipts_never_confirm_or_retry() {
        let client = test_client(Duration::from_secs(2));
        for (status, body) in [
            (204, String::new()),
            (200, "{}".into()),
            (200, "not json".into()),
            (
                200,
                RECEIPT.replace("323456789012345678", "423456789012345678"),
            ),
            (200, RECEIPT.replace("123456789012345678", "0")),
            (200, "x".repeat(MAX_RECEIPT_BYTES + 1)),
            (500, "server failed after receiving request".into()),
        ] {
            let (endpoint, requests, task) = server(status, body, Duration::ZERO, None).await;
            let result = execute(&client, &endpoint, &json!({})).await;
            assert_eq!(result.state, OutboxState::Unknown);
            assert!(result.message_id.is_none());
            assert_eq!(requests.lock().unwrap().len(), 1);
            assert!(!result.reason.contains("synthetic-token"));
            task.abort();
        }
        let (mut endpoint, requests, task) =
            server(200, RECEIPT.into(), Duration::ZERO, None).await;
        endpoint.thread_id = Some("923456789012345678".into());
        assert_eq!(
            execute(&client, &endpoint, &json!({})).await.state,
            OutboxState::Unknown
        );
        assert_eq!(requests.lock().unwrap().len(), 1);
        task.abort();
    }

    #[tokio::test]
    async fn four_xx_are_known_failures_and_timeout_is_unknown_without_retry() {
        for status in [400, 401, 403, 404, 429] {
            let (endpoint, requests, task) =
                server(status, "private error detail".into(), Duration::ZERO, None).await;
            let result = execute(&test_client(Duration::from_secs(2)), &endpoint, &json!({})).await;
            assert_eq!(result.state, OutboxState::Failed);
            assert_eq!(result.reason, format!("discord_http_{status}"));
            assert_eq!(requests.lock().unwrap().len(), 1);
            task.abort();
        }
        let (endpoint, requests, task) =
            server(200, RECEIPT.into(), Duration::from_secs(1), None).await;
        let result = execute(
            &test_client(Duration::from_millis(100)),
            &endpoint,
            &json!({}),
        )
        .await;
        assert_eq!(result.state, OutboxState::Unknown);
        assert_eq!(result.reason, "delivery_timeout");
        assert_eq!(requests.lock().unwrap().len(), 1);
        task.abort();
    }

    #[tokio::test]
    async fn redirects_never_reach_another_endpoint() {
        let (target, requests, target_task) =
            server(200, RECEIPT.into(), Duration::ZERO, None).await;
        let (endpoint, source_requests, task) = server(
            302,
            String::new(),
            Duration::ZERO,
            Some(target.url.to_string()),
        )
        .await;
        let result = execute(&test_client(Duration::from_secs(2)), &endpoint, &json!({})).await;
        assert_eq!(result.state, OutboxState::Unknown);
        assert!(requests.lock().unwrap().is_empty());
        assert_eq!(source_requests.lock().unwrap().len(), 1);
        task.abort();
        target_task.abort();
    }
}
