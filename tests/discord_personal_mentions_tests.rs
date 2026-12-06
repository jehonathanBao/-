use btc_toxic_flow_monitor_rs::alerts::discord_mentions::{
    prepare_discord_delivery, with_personal_mention,
};
use btc_toxic_flow_monitor_rs::api::discord_notification_routes::{
    discord_payload_for_tests, DiscordNotificationRequest,
};
use serde_json::{json, Value};

const RECIPIENT: &str = "123456789012345678";
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn runtime_recipient_applies_to_three_api_families_but_not_test_or_preview_copies() {
    let _guard = ENV_LOCK.lock().unwrap();
    struct RestoreEnv(Option<std::ffi::OsString>);
    impl Drop for RestoreEnv {
        fn drop(&mut self) {
            if let Some(value) = self.0.take() {
                std::env::set_var("DISCORD_MENTION_USER_ID", value);
            } else {
                std::env::remove_var("DISCORD_MENTION_USER_ID");
            }
        }
    }
    let _restore = RestoreEnv(std::env::var_os("DISCORD_MENTION_USER_ID"));
    std::env::set_var("DISCORD_MENTION_USER_ID", RECIPIENT);
    for family in ["short_toxic_order", "tof_anomaly", "market_structure"] {
        for test in [false, true] {
            let request: DiscordNotificationRequest = serde_json::from_value(json!({
                "alertFamily":family,"symbol":"BTC","test":test
            }))
            .unwrap();
            let preview = discord_payload_for_tests(&request);
            let original = serde_json::to_value(&preview).unwrap();
            let delivered = prepare_discord_delivery(original.clone(), !test);
            if test {
                assert_no_mentions(&delivered);
                assert_eq!(delivered["content"], original["content"]);
            } else {
                assert_eq!(delivered["allowed_mentions"]["users"], json!([RECIPIENT]));
                assert!(delivered["content"]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("<@{RECIPIENT}>")));
            }
            assert!(!serde_json::to_string(&preview).unwrap().contains(RECIPIENT));
            assert_eq!(serde_json::to_value(preview).unwrap(), original);
            assert_eq!(delivered["embeds"], original["embeds"]);
        }
    }
    std::env::set_var("DISCORD_MENTION_USER_ID", "invalid");
    assert_no_mentions(&prepare_discord_delivery(original_payload(), true));
    std::env::remove_var("DISCORD_MENTION_USER_ID");
    assert_no_mentions(&prepare_discord_delivery(original_payload(), true));
}

fn original_payload() -> Value {
    json!({"content":"BTC 正式告警", "embeds":[{"title":"现有业务数据"}], "username":"Monitor"})
}

fn assert_no_mentions(payload: &Value) {
    assert_eq!(
        payload["allowed_mentions"],
        json!({
            "parse":[], "users":[], "roles":[], "replied_user":false
        })
    );
}

#[test]
fn formal_alert_mentions_exactly_one_configured_user() {
    let original = original_payload();
    let payload = with_personal_mention(original.clone(), Some(RECIPIENT), true);
    assert_eq!(payload["content"], format!("<@{RECIPIENT}>\nBTC 正式告警"));
    assert_eq!(
        payload["allowed_mentions"],
        json!({
            "parse":[], "users":[RECIPIENT], "roles":[], "replied_user":false
        })
    );
    assert_eq!(payload["embeds"], original["embeds"]);
    assert_eq!(payload["username"], original["username"]);
}

#[test]
fn embeds_only_alert_gets_a_top_level_mention() {
    for content in [json!({"embeds":[]}), json!({"content":null,"embeds":[]})] {
        let payload = with_personal_mention(content, Some(RECIPIENT), true);
        assert_eq!(payload["content"], format!("<@{RECIPIENT}>"));
    }
}

#[test]
fn missing_or_invalid_recipient_preserves_alert_and_disables_mentions() {
    for recipient in [
        None,
        Some(""),
        Some("byuds"),
        Some("@everyone"),
        Some("<@123456789012345678>"),
        Some("123456789012345678,234567890123456789"),
        Some("000000000000000000"),
        Some("012345678901234567"),
        Some("18446744073709551616"),
        Some("１２３４５６７８９０１２３４５６７８"),
        Some("123"),
    ] {
        let payload = with_personal_mention(original_payload(), recipient, true);
        assert_eq!(payload["content"], "BTC 正式告警");
        assert_no_mentions(&payload);
    }
}

#[test]
fn preview_and_test_messages_cannot_ping_even_with_a_valid_recipient() {
    let original = json!({"content":"TEST @everyone <@123456789012345678>",
        "allowed_mentions":{"parse":["everyone","users","roles"]}});
    let payload = with_personal_mention(original.clone(), Some(RECIPIENT), false);
    assert_eq!(payload["content"], original["content"]);
    assert_no_mentions(&payload);
}

#[test]
fn existing_broad_mentions_are_replaced_by_the_single_user_allowlist() {
    let mut original = original_payload();
    original["content"] = json!("@everyone @here <@234567890123456789> <@&345678901234567890>");
    original["allowed_mentions"] =
        json!({"parse":["everyone","users","roles"],"replied_user":true});
    let payload = with_personal_mention(original, Some(RECIPIENT), true);
    assert_eq!(payload["allowed_mentions"]["parse"], json!([]));
    assert_eq!(payload["allowed_mentions"]["users"], json!([RECIPIENT]));
    assert_eq!(payload["allowed_mentions"]["roles"], json!([]));
    assert_eq!(payload["allowed_mentions"]["replied_user"], false);
}

#[test]
fn repeated_preparation_does_not_duplicate_the_mention() {
    let once = with_personal_mention(original_payload(), Some(RECIPIENT), true);
    assert_eq!(
        with_personal_mention(once.clone(), Some(RECIPIENT), true),
        once
    );
}

#[test]
fn surrounding_recipient_whitespace_is_trimmed() {
    let payload = with_personal_mention(original_payload(), Some(" 123456789012345678\n"), true);
    assert_eq!(payload["allowed_mentions"]["users"], json!([RECIPIENT]));
}

#[test]
fn long_unicode_content_reserves_space_for_the_complete_mention() {
    let original = json!({"content":"买🟢".repeat(1500),"embeds":[{"title":"不可截断"}]});
    let payload = with_personal_mention(original.clone(), Some(RECIPIENT), true);
    let content = payload["content"].as_str().unwrap();
    assert!(content.starts_with(&format!("<@{RECIPIENT}>\n")));
    assert!(content.encode_utf16().count() <= 2000);
    assert!(content.ends_with('…'));
    assert_eq!(payload["embeds"], original["embeds"]);
}
