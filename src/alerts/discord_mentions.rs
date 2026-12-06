use serde_json::{json, Value};

const CONTENT_LIMIT_UTF16: usize = 2000;

/// Prepare only the outbound copy, after the caller's alert/dry-run/dedupe gates.
/// Never include this recipient-bearing copy in logs or public API responses.
pub fn prepare_discord_delivery(payload: Value, formal_alert: bool) -> Value {
    let recipient = if formal_alert {
        std::env::var("DISCORD_MENTION_USER_ID").ok()
    } else {
        None
    };
    with_personal_mention(payload, recipient.as_deref(), formal_alert)
}

pub fn with_personal_mention(
    mut payload: Value,
    recipient_id: Option<&str>,
    formal_alert: bool,
) -> Value {
    let Some(object) = payload.as_object_mut() else {
        return payload;
    };
    let recipient = recipient_id.map(str::trim).filter(|id| {
        formal_alert
            && (17..=20).contains(&id.len())
            && !id.starts_with('0')
            && id.bytes().all(|byte| byte.is_ascii_digit())
            && id.parse::<u64>().is_ok()
    });
    // Explicit allowlists also prevent mentions injected into market-data text.
    object.insert(
        "allowed_mentions".into(),
        json!({"parse": [], "users": recipient.into_iter().collect::<Vec<_>>(),
            "roles": [], "replied_user": false}),
    );
    if let Some(recipient) = recipient {
        let mention = format!("<@{recipient}>");
        let content = object.get("content").and_then(Value::as_str).unwrap_or("");
        let content = if content.is_empty() {
            mention
        } else if content == mention || content.starts_with(&format!("{mention}\n")) {
            content.to_string()
        } else {
            format!("{mention}\n{content}")
        };
        object.insert("content".into(), Value::String(limit_content(&content)));
    }
    payload
}

fn limit_content(content: &str) -> String {
    // UTF-16 counting is conservative for Discord and never splits an emoji.
    if content.encode_utf16().count() <= CONTENT_LIMIT_UTF16 {
        return content.to_string();
    }
    let mut remaining = CONTENT_LIMIT_UTF16 - 1;
    content
        .chars()
        .take_while(|ch| {
            if ch.len_utf16() > remaining {
                return false;
            }
            remaining -= ch.len_utf16();
            true
        })
        .chain(std::iter::once('…'))
        .collect()
}
