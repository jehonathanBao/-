//! Shared Discord delivery confirmation boundary.

use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use url::Url;

/// Deliberately contains no reqwest error, URL, response body, or credentials.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DiscordDeliveryError {
    #[error("webhook_invalid")]
    InvalidWebhook,
    #[error("client_build_failed")]
    ClientBuildFailed,
    #[error("http_status_{0}")]
    HttpStatus(u16),
    #[error("timeout")]
    Timeout,
    #[error("connect_failed")]
    ConnectFailed,
    #[error("transport_failed")]
    TransportFailed,
    #[error("delivery_unconfirmed")]
    Unconfirmed,
}

impl DiscordDeliveryError {
    pub fn is_timeout(self) -> bool {
        matches!(self, Self::Timeout)
    }

    /// Eligibility for the immediate send loop. An uncertain receipt is not replayed here.
    pub fn retryable(self) -> bool {
        matches!(
            self,
            Self::HttpStatus(408 | 429 | 500..=599)
                | Self::Timeout
                | Self::ConnectFailed
                | Self::TransportFailed
        )
    }

    /// Retry eligibility for the bounded persistent outbox, not the immediate loop.
    /// An unconfirmed response may follow a message Discord already saved. Deferred
    /// retries therefore provide at-least-once delivery and can duplicate a message;
    /// they never establish Sent or a success cooldown without a valid receipt.
    /// The existing queue worker still owns the retry delay and attempt limit.
    pub fn queue_retryable(self) -> bool {
        self.retryable() || matches!(self, Self::Unconfirmed)
    }
}

fn classify_transport_error(error: reqwest::Error) -> DiscordDeliveryError {
    if error.is_timeout() {
        DiscordDeliveryError::Timeout
    } else if error.is_connect() {
        DiscordDeliveryError::ConnectFailed
    } else {
        DiscordDeliveryError::TransportFailed
    }
}

#[derive(Debug, Deserialize)]
pub struct DiscordDeliveryReceipt {
    #[serde(rename = "id")]
    pub message_id: String,
    pub channel_id: String,
    pub webhook_id: String,
}

/// Owns the client so callers cannot accidentally enable credential-bearing redirects.
pub struct DiscordDeliveryClient {
    client: reqwest::Client,
}

impl DiscordDeliveryClient {
    /// Edits a single stored successful receipt. Never falls back to a send.
    pub async fn edit_verified(&self,webhook:&str,message:&str,channel:&str,route:&str,payload:&Value)->Result<(),DiscordDeliveryError>{
        let mut url=execution_url(webhook)?;
        let segments:Vec<_>=url.path_segments().into_iter().flatten().collect();let id=segments[segments.len()-2].to_owned();
        let expected=DiscordDeliveryReceipt{message_id:message.into(),channel_id:channel.into(),webhook_id:id};
        if confirmed_route_fingerprint(webhook,&expected)?!=route{return Err(DiscordDeliveryError::Unconfirmed)}
        let thread=url.query_pairs().find(|(k,_)|k=="thread_id").map(|(_,v)|v.into_owned());
        let path=format!("{}/messages/{message}",url.path());url.set_path(&path);url.set_query(None);if let Some(t)=thread{url.query_pairs_mut().append_pair("thread_id",&t);}
        self.execute_verified_edit(url,&expected,payload).await
    }
    async fn execute_verified_edit(&self,url:Url,expected:&DiscordDeliveryReceipt,payload:&Value)->Result<(),DiscordDeliveryError>{
        if payload.get("content").is_some()||payload.get("embeds").and_then(Value::as_array).is_none_or(|v|v.is_empty()||v.len()>10){return Err(DiscordDeliveryError::Unconfirmed)}
        let existing=confirm_response(self.client.get(url.clone()).send().await.map_err(classify_transport_error)?).await?;
        let matches=|r:&DiscordDeliveryReceipt|r.message_id==expected.message_id&&r.channel_id==expected.channel_id&&r.webhook_id==expected.webhook_id;
        if !matches(&existing){return Err(DiscordDeliveryError::Unconfirmed)}
        let body=serde_json::json!({"embeds":payload["embeds"],"allowed_mentions":{"parse":[],"users":[],"roles":[],"replied_user":false}});
        let edited=confirm_response(self.client.patch(url).json(&body).send().await.map_err(classify_transport_error)?).await?;
        if !matches(&edited){return Err(DiscordDeliveryError::Unconfirmed)}Ok(())
    }
    pub fn new(timeout: Duration) -> Result<Self, DiscordDeliveryError> {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| DiscordDeliveryError::ClientBuildFailed)?;
        Ok(Self { client })
    }

    pub async fn send(
        &self,
        webhook: &str,
        payload: &Value,
    ) -> Result<DiscordDeliveryReceipt, DiscordDeliveryError> {
        let url = execution_url(webhook)?;
        let segments: Vec<_> = url.path_segments().into_iter().flatten().collect();
        let webhook_id = segments[segments.len() - 2].to_owned();
        let thread_id = url
            .query_pairs()
            .find(|(key, _)| key == "thread_id")
            .map(|(_, value)| value.into_owned());
        self.execute(url, &webhook_id, thread_id.as_deref(), payload)
            .await
    }

    // Only tests in this module can inject a local endpoint. All production
    // callers enter through send(), which enforces the Discord-only URL policy.
    async fn execute(
        &self,
        url: Url,
        webhook_id: &str,
        thread_id: Option<&str>,
        payload: &Value,
    ) -> Result<DiscordDeliveryReceipt, DiscordDeliveryError> {
        let response = self
            .client
            .post(url)
            .json(payload)
            .send()
            .await
            .map_err(classify_transport_error)?;
        let receipt = confirm_response(response).await?;
        if receipt.webhook_id != webhook_id
            || thread_id.is_some_and(|expected| receipt.channel_id != expected)
        {
            return Err(DiscordDeliveryError::Unconfirmed);
        }
        Ok(receipt)
    }
}

/// Public identity only. Credentials never enter the fingerprint or return value.
pub(crate) fn confirmed_route_fingerprint(raw:&str,receipt:&DiscordDeliveryReceipt)->Result<String,DiscordDeliveryError>{
 use sha2::{Digest,Sha256};let url=execution_url(raw)?;let segments:Vec<_>=url.path_segments().into_iter().flatten().collect();let webhook=segments[segments.len()-2];let thread=url.query_pairs().find(|(k,_)|k=="thread_id").map(|(_,v)|v.into_owned());
 if receipt.webhook_id!=webhook||!valid_snowflake(&receipt.message_id)||!valid_snowflake(&receipt.channel_id)||thread.as_deref().is_some_and(|t|t!=receipt.channel_id){return Err(DiscordDeliveryError::Unconfirmed)}
 Ok(format!("{:x}",Sha256::digest(format!("discord|{webhook}|{}",thread.as_deref().unwrap_or("")).as_bytes())))
}
pub fn validate_webhook_url(raw: &str) -> Result<(), DiscordDeliveryError> {
    execution_url(raw).map(|_| ())
}

fn valid_snowflake(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 20
        && value.bytes().all(|byte| byte.is_ascii_digit())
        && !value.starts_with('0')
        && value.parse::<u64>().is_ok()
}

fn execution_url(raw: &str) -> Result<Url, DiscordDeliveryError> {
    let mut url = Url::parse(raw).map_err(|_| DiscordDeliveryError::InvalidWebhook)?;
    if url.scheme() != "https"
        || !matches!(url.host_str(), Some("discord.com" | "discordapp.com"))
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(DiscordDeliveryError::InvalidWebhook);
    }
    let segments: Vec<_> = url.path_segments().into_iter().flatten().collect();
    let (id, token) = match segments.as_slice() {
        ["api", "webhooks", id, token] => (*id, *token),
        ["api", "v9" | "v10", "webhooks", id, token] => (*id, *token),
        _ => return Err(DiscordDeliveryError::InvalidWebhook),
    };
    if !valid_snowflake(id)
        || token.is_empty()
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
    {
        return Err(DiscordDeliveryError::InvalidWebhook);
    }
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| !key.eq_ignore_ascii_case("wait"))
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let threads: Vec<_> = pairs.iter().filter(|(key, _)| key == "thread_id").collect();
    if threads.len() > 1 || threads.iter().any(|(_, value)| !valid_snowflake(value)) {
        return Err(DiscordDeliveryError::InvalidWebhook);
    }
    url.set_query(None);
    url.query_pairs_mut()
        .extend_pairs(pairs)
        .append_pair("wait", "true");
    Ok(url)
}

async fn confirm_response(
    mut response: reqwest::Response,
) -> Result<DiscordDeliveryReceipt, DiscordDeliveryError> {
    let status = response.status();
    if !status.is_success() {
        return Err(DiscordDeliveryError::HttpStatus(status.as_u16()));
    }
    if status != reqwest::StatusCode::OK {
        return Err(DiscordDeliveryError::Unconfirmed);
    }
    // A failed/oversized receipt is an unknown delivery outcome, never a send
    // confirmation. Do not immediately retry it and risk a duplicate message.
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| DiscordDeliveryError::Unconfirmed)?
    {
        if body.len().saturating_add(chunk.len()) > 65_536 {
            return Err(DiscordDeliveryError::Unconfirmed);
        }
        body.extend_from_slice(&chunk);
    }
    let receipt: DiscordDeliveryReceipt =
        serde_json::from_slice(&body).map_err(|_| DiscordDeliveryError::Unconfirmed)?;
    if !valid_snowflake(&receipt.message_id)
        || !valid_snowflake(&receipt.channel_id)
        || !valid_snowflake(&receipt.webhook_id)
    {
        return Err(DiscordDeliveryError::Unconfirmed);
    }
    Ok(receipt)
}

#[cfg(test)]
pub(crate) mod test_support {
    pub const VALID_RECEIPT: &str = r#"{"id":"123456789012345678","channel_id":"223456789012345678","webhook_id":"323456789012345678"}"#;

    pub async fn decode_receipt(
        body: &str,
    ) -> Result<super::DiscordDeliveryReceipt, super::DiscordDeliveryError> {
        let response = axum::http::Response::builder()
            .status(200)
            .body(body.to_owned())
            .unwrap();
        super::confirm_response(response.into()).await
    }

    pub fn isolated_store() -> crate::storage::SqliteStore {
        let path = std::env::temp_dir().join(format!(
            "discord-confirmation-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let store = crate::storage::SqliteStore::open(path.to_str().unwrap()).unwrap();
        store.migrate().unwrap();
        store
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const RECEIPT: &str = r#"{"id":"123456789012345678","channel_id":"223456789012345678","webhook_id":"323456789012345678"}"#;
    const WEBHOOK: &str =
        "https://discord.com/api/webhooks/323456789012345678/synthetic-secret-token";
    type CapturedRequests = Arc<Mutex<Vec<(String, Value)>>>;

    async fn mock_endpoint(
        status: u16,
        body: &str,
        redirect: Option<String>,
        delay: Duration,
    ) -> (Url, CapturedRequests, tokio::task::JoinHandle<()>) {
        let captured = Arc::new(Mutex::new(Vec::new()));
        let requests = captured.clone();
        let body = body.to_owned();
        let router = axum::Router::new().fallback(move |request: axum::extract::Request| {
            let (requests, body, redirect) = (requests.clone(), body.clone(), redirect.clone());
            async move {
                let uri = request.uri().to_string();
                let bytes = axum::body::to_bytes(request.into_body(), 16_384)
                    .await
                    .unwrap();
                requests
                    .lock()
                    .unwrap()
                    .push((uri, serde_json::from_slice(&bytes).unwrap()));
                tokio::time::sleep(delay).await;
                let mut response = axum::http::Response::builder().status(status);
                if let Some(location) = redirect {
                    response = response.header("location", location);
                }
                response.body(axum::body::Body::from(body)).unwrap()
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut url = execution_url(WEBHOOK).unwrap();
        url.set_scheme("http").unwrap();
        url.set_host(Some("127.0.0.1")).unwrap();
        url.set_port(Some(address.port())).unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (url, captured, task)
    }

    fn response(status: u16, body: &str) -> reqwest::Response {
        axum::http::Response::builder()
            .status(status)
            .body(body.to_owned())
            .unwrap()
            .into()
    }

    #[tokio::test]
    async fn no_content_is_not_delivery_confirmation() {
        assert!(confirm_response(response(204, "")).await.is_err());
    }

    #[tokio::test]
    async fn success_without_a_message_is_not_delivery_confirmation() {
        assert!(confirm_response(response(200, "{}")).await.is_err());
    }

    #[tokio::test]
    async fn valid_message_is_delivery_confirmation() {
        assert!(confirm_response(response(200, r#"{"id":"123456789012345678","channel_id":"223456789012345678","webhook_id":"323456789012345678"}"#)).await.is_ok());
    }

    #[tokio::test]
    async fn malformed_message_receipts_fail_closed() {
        for body in [
            "not-json",
            r#"{"id":"0","channel_id":"223456789012345678","webhook_id":"323456789012345678"}"#,
            r#"{"id":"abc","channel_id":"223456789012345678","webhook_id":"323456789012345678"}"#,
            r#"{"id":"123456789012345678","channel_id":"","webhook_id":"323456789012345678"}"#,
            r#"{"id":"123456789012345678","channel_id":"223456789012345678"}"#,
        ] {
            assert!(confirm_response(response(200, body)).await.is_err());
        }
    }

    #[tokio::test]
    async fn rate_limits_and_http_failures_are_not_sent() {
        for status in [429, 400, 401, 403, 404, 408, 500, 503] {
            assert!(confirm_response(response(status, "untrusted remote body"))
                .await
                .is_err());
        }
    }

    #[test]
    fn uncertain_receipts_retry_only_in_the_bounded_queue() {
        assert!(!DiscordDeliveryError::Unconfirmed.retryable());
        assert!(DiscordDeliveryError::Unconfirmed.queue_retryable());
        for error in [
            DiscordDeliveryError::HttpStatus(429),
            DiscordDeliveryError::HttpStatus(500),
            DiscordDeliveryError::Timeout,
            DiscordDeliveryError::ConnectFailed,
            DiscordDeliveryError::TransportFailed,
        ] {
            assert!(error.retryable());
            assert!(error.queue_retryable());
        }
        for error in [
            DiscordDeliveryError::InvalidWebhook,
            DiscordDeliveryError::HttpStatus(400),
            DiscordDeliveryError::HttpStatus(401),
            DiscordDeliveryError::HttpStatus(404),
        ] {
            assert!(!error.retryable());
            assert!(!error.queue_retryable());
        }
    }

    #[test]
    fn webhook_validation_rejects_credentials_and_nonstandard_ports() {
        for raw in [
            "https://user:secret@discord.com/api/webhooks/123/token",
            "https://discord.com:8443/api/webhooks/123/token",
            "https://discord.com/api/webhooks/123/token/messages/456",
            "https://discord.com/api/webhooks/123/",
        ] {
            assert!(
                crate::contract_whale_monitor::discord_notifier::validate_discord_webhook_url(raw)
                    .is_err()
            );
        }
    }

    #[test]
    fn query_merging_forces_one_wait_true_and_preserves_other_options() {
        for query in [
            "",
            "?wait=false",
            "?wait=false&thread_id=223456789012345678&wait=true&with_components=true",
            "?%77ait=false&WAIT=false",
        ] {
            let url = execution_url(&format!("{WEBHOOK}{query}")).unwrap();
            let pairs: Vec<_> = url.query_pairs().collect();
            assert_eq!(
                pairs
                    .iter()
                    .filter(|(key, _)| key.eq_ignore_ascii_case("wait"))
                    .count(),
                1
            );
            assert!(pairs
                .iter()
                .any(|(key, value)| key == "wait" && value == "true"));
            if query.contains("thread_id") {
                assert!(pairs
                    .iter()
                    .any(|(key, value)| key == "thread_id" && value == "223456789012345678"));
                assert!(pairs
                    .iter()
                    .any(|(key, value)| key == "with_components" && value == "true"));
            }
        }
    }

    #[test]
    fn webhook_allowlist_rejects_non_execute_destinations() {
        for raw in [
            "http://discord.com/api/webhooks/123/token",
            "https://discord.com.evil.test/api/webhooks/123/token",
            "https://evil.discord.com/api/webhooks/123/token",
            "https://127.0.0.1/api/webhooks/123/token",
            "https://[::1]/api/webhooks/123/token",
            "https://discord.com/api/webhooks/abc/token",
            "https://discord.com/api/webhooks/0/token",
            "https://discord.com/api/webhooks/123/token%2fextra",
            "https://discord.com/api/webhooks/123/token#fragment",
            "https://discord.com/api/webhooks/123/token?thread_id=123&thread_id=456",
            "https://discord.com/api/webhooks/123/token?thread_id=invalid",
        ] {
            assert_eq!(
                validate_webhook_url(raw),
                Err(DiscordDeliveryError::InvalidWebhook)
            );
        }
        for raw in [
            WEBHOOK,
            "https://discordapp.com/api/webhooks/123/token",
            "https://discord.com/api/v10/webhooks/123/token",
            "https://discord.com/api/v9/webhooks/123/token",
        ] {
            assert!(validate_webhook_url(raw).is_ok());
        }
    }

    #[tokio::test]
    async fn confirmed_send_keeps_payload_and_wait_and_binds_webhook() {
        let (url, captured, task) = mock_endpoint(200, RECEIPT, None, Duration::ZERO).await;
        let client = DiscordDeliveryClient::new(Duration::from_secs(2)).unwrap();
        let payload = serde_json::json!({"content":"SIMULATED / TEST", "allowed_mentions":{"parse":[],"users":["423456789012345678"]}});
        let receipt = client
            .execute(url.clone(), "323456789012345678", None, &payload)
            .await
            .unwrap();
        assert_eq!(receipt.message_id, "123456789012345678");
        assert_eq!(receipt.channel_id, "223456789012345678");
        assert_eq!(captured.lock().unwrap()[0].1, payload);
        assert!(captured.lock().unwrap()[0].0.ends_with("?wait=true"));
        assert_eq!(
            client
                .execute(url.clone(), "523456789012345678", None, &payload)
                .await
                .unwrap_err(),
            DiscordDeliveryError::Unconfirmed
        );
        assert_eq!(
            client
                .execute(
                    url.clone(),
                    "323456789012345678",
                    Some("623456789012345678"),
                    &payload
                )
                .await
                .unwrap_err(),
            DiscordDeliveryError::Unconfirmed
        );
        assert!(client
            .execute(
                url,
                "323456789012345678",
                Some("223456789012345678"),
                &payload
            )
            .await
            .is_ok());
        task.abort();
    }

    #[tokio::test]
    async fn production_send_rejects_local_mock_before_network() {
        let (url, captured, task) = mock_endpoint(200, RECEIPT, None, Duration::ZERO).await;
        let client = DiscordDeliveryClient::new(Duration::from_secs(2)).unwrap();
        assert_eq!(
            client
                .send(url.as_str(), &serde_json::json!({}))
                .await
                .unwrap_err(),
            DiscordDeliveryError::InvalidWebhook
        );
        assert!(captured.lock().unwrap().is_empty());
        task.abort();
    }

    #[tokio::test]
    async fn redirect_is_not_followed_or_counted_as_sent() {
        let (target, captured, target_task) =
            mock_endpoint(200, RECEIPT, None, Duration::ZERO).await;
        let (source, _, source_task) =
            mock_endpoint(307, "", Some(target.to_string()), Duration::ZERO).await;
        let client = DiscordDeliveryClient::new(Duration::from_secs(2)).unwrap();
        let error = client
            .execute(source, "323456789012345678", None, &serde_json::json!({}))
            .await
            .unwrap_err();
        assert_eq!(error, DiscordDeliveryError::HttpStatus(307));
        assert!(captured.lock().unwrap().is_empty());
        source_task.abort();
        target_task.abort();
    }

    #[tokio::test]
    async fn http_failure_body_and_transport_url_never_escape() {
        let client = DiscordDeliveryClient::new(Duration::from_secs(2)).unwrap();
        for status in [204, 429, 400, 401, 403, 404, 408, 500, 503] {
            let (url, _, task) = mock_endpoint(status, WEBHOOK, None, Duration::ZERO).await;
            let error = client
                .execute(url, "323456789012345678", None, &serde_json::json!({}))
                .await
                .unwrap_err();
            let text = format!("{error} {error:?}");
            assert!(!text.contains("synthetic-secret-token"));
            assert!(!text.contains("https://"));
            if status == 204 {
                assert_eq!(error, DiscordDeliveryError::Unconfirmed);
                assert!(!error.retryable());
            } else {
                assert_eq!(error, DiscordDeliveryError::HttpStatus(status));
                assert_eq!(error.retryable(), matches!(status, 408 | 429 | 500..=599));
            }
            task.abort();
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!(
            "http://{}/synthetic-secret-token",
            listener.local_addr().unwrap()
        ))
        .unwrap();
        drop(listener);
        let error = client
            .execute(url, "323456789012345678", None, &serde_json::json!({}))
            .await
            .unwrap_err();
        // Windows may let a refused loopback connect expire instead of
        // reporting an immediate refusal. Both are classified transport errors.
        assert!(matches!(
            error,
            DiscordDeliveryError::ConnectFailed | DiscordDeliveryError::Timeout
        ));
        assert!(error.retryable());
        assert!(!format!("{error} {error:?}").contains("synthetic-secret-token"));
    }

    #[tokio::test]
    async fn timeout_is_classified_without_url() {
        let (url, _, task) = mock_endpoint(200, RECEIPT, None, Duration::from_secs(1)).await;
        let client = DiscordDeliveryClient::new(Duration::from_millis(30)).unwrap();
        let error = client
            .execute(url, "323456789012345678", None, &serde_json::json!({}))
            .await
            .unwrap_err();
        assert!(error.is_timeout());
        assert!(!format!("{error} {error:?}").contains("synthetic-secret-token"));
        task.abort();
    }

    #[tokio::test]
    async fn oversized_receipt_is_unconfirmed() {
        assert_eq!(
            confirm_response(response(200, &"x".repeat(65_537)))
                .await
                .unwrap_err(),
            DiscordDeliveryError::Unconfirmed
        );
    }
    #[tokio::test]
    async fn verified_edit_preflights_identity_and_never_posts_or_retries_uncertain_patch(){
        for (wrong_get,bad_patch) in [(false,false),(true,false),(false,true)]{
            let calls=std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));let captured=calls.clone();
            let router=axum::Router::new().fallback(move|request:axum::extract::Request|{let calls=calls.clone();async move{
                let method=request.method().to_string();let bytes=axum::body::to_bytes(request.into_body(),16384).await.unwrap();let payload=if bytes.is_empty(){Value::Null}else{serde_json::from_slice(&bytes).unwrap()};calls.lock().unwrap().push((method.clone(),payload));
                let body=if method=="GET"&&wrong_get{r#"{"id":"123456789012345678","channel_id":"999456789012345678","webhook_id":"323456789012345678"}"#}else if method=="PATCH"&&bad_patch{"{}"}else{RECEIPT};axum::http::Response::builder().status(200).body(axum::body::Body::from(body)).unwrap()
            }});
            let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let address=listener.local_addr().unwrap();let task=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
            let client=DiscordDeliveryClient::new(Duration::from_secs(1)).unwrap();let expected=DiscordDeliveryReceipt{message_id:"123456789012345678".into(),channel_id:"223456789012345678".into(),webhook_id:"323456789012345678".into()};
            let result=client.execute_verified_edit(Url::parse(&format!("http://{address}/messages/123456789012345678")).unwrap(),&expected,&serde_json::json!({"embeds":[{"title":"local test"}],"allowed_mentions":{"parse":["everyone"],"users":["123456789012345678"]}})).await;
            assert_eq!(result.is_ok(),!wrong_get&&!bad_patch);let calls=captured.lock().unwrap();assert_eq!(calls.len(),if wrong_get{1}else{2});assert_eq!(calls[0].0,"GET");if !wrong_get{assert_eq!(calls[1].0,"PATCH");assert_eq!(calls[1].1["allowed_mentions"]["parse"],serde_json::json!([]));assert_eq!(calls[1].1["allowed_mentions"]["users"],serde_json::json!([]));assert!(calls[1].1.get("content").is_none());}task.abort();
        }
    }
    #[tokio::test]
    async fn verified_edit_rejects_foreign_origin_and_unbound_route_before_network(){
        let client=DiscordDeliveryClient::new(Duration::from_millis(30)).unwrap();let payload=serde_json::json!({"embeds":[{"title":"local test"}]});
        assert_eq!(client.edit_verified("http://127.0.0.1:1/api/webhooks/323456789012345678/synthetic-secret-token","123456789012345678","223456789012345678","wrong",&payload).await.unwrap_err(),DiscordDeliveryError::InvalidWebhook);
        assert_eq!(client.edit_verified(WEBHOOK,"123456789012345678","223456789012345678","wrong",&payload).await.unwrap_err(),DiscordDeliveryError::Unconfirmed);
    }
}
