pub use btc_toxic_flow_monitor_rs::alerts;

#[path = "../src/btc_orderbook_wall/delivery.rs"]
mod delivery;

use serde_json::{json, Value};

fn event(kind: &str) -> Value {
    json!({"eventId":"synthetic-event-1","wallId":"wall-1","eventType":kind,
        "side":"ask","price":101000.0,"quantityBtc":1010.0,
        "previousQuantityBtc":990.0,"addedQuantityBtc":20.0,"distancePct":1.0,
        "notionalUsd":102010000.0,"observedAtMs":0,"firstSeenMs":0,
        "quality":"known_previous"})
}

fn field<'a>(payload: &'a Value, name: &str) -> &'a str {
    payload["embeds"][0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|field| field["name"] == name)
        .unwrap()["value"]
        .as_str()
        .unwrap()
}

#[test]
fn distinct_chinese_event_titles_and_first_observation_never_claim_addition() {
    let mut titles = std::collections::HashSet::new();
    for (kind, phrase) in [
        ("first_observed", "首次观察"),
        ("threshold_crossed", "达到门槛"),
        ("increased", "明显加量"),
        ("reduced", "大幅减少"),
        ("disappeared", "已消失"),
    ] {
        let payload = delivery::build_payload(&event(kind), false, false);
        let title = payload["embeds"][0]["title"].as_str().unwrap();
        assert!(title.contains(phrase), "{title}");
        assert!(titles.insert(title.to_owned()));
        assert_eq!(payload["embeds"].as_array().unwrap().len(), 1);
        if kind == "first_observed" {
            assert_eq!(field(&payload, "前值"), "未知");
            assert_eq!(field(&payload, "可验证新增量"), "未知");
            assert!(payload.to_string().contains("新增量未知"));
        }
    }
}

#[test]
fn verified_delta_venue_distance_and_utc8_are_explicit() {
    let payload = delivery::build_payload(&event("threshold_crossed"), false, false);
    assert_eq!(field(&payload, "事件观察时数量"), "1010 BTC");
    assert_eq!(field(&payload, "前值"), "990 BTC");
    assert_eq!(field(&payload, "可验证新增量"), "20 BTC");
    assert_eq!(field(&payload, "距盘口中间价"), "1.0000%（上方）");
    assert!(field(&payload, "市场").contains("Binance"));
    assert!(field(&payload, "市场").contains("BTCUSDT USDT 本位永续"));
    assert_eq!(field(&payload, "观察时间"), "1970-01-01 08:00:00.000 UTC+8");
    let mut bid = event("threshold_crossed");
    bid["side"] = json!("bid");
    let payload = delivery::build_payload(&bid, false, false);
    assert!(payload["embeds"][0]["title"]
        .as_str()
        .unwrap()
        .contains("下方托盘"));
    assert!(field(&payload, "距盘口中间价").contains("下方"));
}

#[test]
fn missing_or_invalid_numbers_remain_unknown_including_missing_zero_on_disappearance() {
    for kind in ["threshold_crossed", "disappeared"] {
        let payload = delivery::build_payload(&json!({"eventType":kind}), false, false);
        for name in [
            "事件观察时数量",
            "前值",
            if kind == "disappeared" {
                "可验证净变化"
            } else {
                "可验证新增量"
            },
            "价位",
            "名义金额",
            "距盘口中间价",
            "观察时间",
        ] {
            assert_eq!(field(&payload, name), "未知", "{name}");
        }
    }
    let mut input = event("threshold_crossed");
    input["quantityBtc"] = json!(-1);
    input["price"] = json!("https://example.invalid/synthetic-secret");
    input["observedAtMs"] = json!(i64::MAX);
    let payload = delivery::build_payload(&input, false, false);
    assert_eq!(field(&payload, "事件观察时数量"), "未知");
    assert_eq!(field(&payload, "价位"), "未知");
    assert_eq!(field(&payload, "观察时间"), "未知");
    assert!(!payload.to_string().contains("synthetic-secret"));
    input["quantityBtc"] = json!(0);
    assert_eq!(
        field(
            &delivery::build_payload(&input, false, false),
            "事件观察时数量"
        ),
        "0 BTC"
    );
}

#[test]
fn transient_copy_states_ended_and_does_not_present_an_active_wall() {
    let payload = delivery::build_payload(&event("first_observed"), true, false);
    assert!(payload["embeds"][0]["title"]
        .as_str()
        .unwrap()
        .contains("短暂大挂单"));
    let description = payload["embeds"][0]["description"].as_str().unwrap();
    assert!(description.contains("短暂观察后已消失"));
    assert!(description.contains("当前有效"));
    assert_eq!(field(&payload, "观察时数量"), "1010 BTC");
    assert_eq!(field(&payload, "消失时间"), "未知");
    assert_eq!(field(&payload, "观察时间"), "1970-01-01 08:00:00.000 UTC+8");
    let mut ended = event("first_observed");
    ended["disappearedAtMs"] = json!(2000);
    let payload = delivery::build_payload(&ended, true, false);
    assert_eq!(field(&payload, "消失时间"), "1970-01-01 08:00:02.000 UTC+8");
}

#[test]
fn base_copy_and_test_copy_have_no_personal_or_broad_mentions() {
    for test in [false, true] {
        let payload = delivery::build_payload(&event("threshold_crossed"), false, test);
        assert_eq!(payload["allowed_mentions"]["parse"], json!([]));
        assert_eq!(payload["allowed_mentions"]["users"], json!([]));
        assert_eq!(payload["allowed_mentions"]["roles"], json!([]));
        assert!(!payload.to_string().contains("<@"));
        assert_eq!(payload.to_string().contains("TEST"), test);
    }
    let original = delivery::build_payload(&event("threshold_crossed"), false, false);
    let outbound = alerts::discord_mentions::with_personal_mention(
        original.clone(),
        Some("123456789012345678"),
        true,
    );
    assert_eq!(
        outbound["allowed_mentions"]["users"],
        json!(["123456789012345678"])
    );
    assert_eq!(outbound["allowed_mentions"]["parse"], json!([]));
    assert_eq!(outbound["content"], "<@123456789012345678>");
    assert!(!original.to_string().contains("123456789012345678"));
}

#[test]
fn untrusted_strings_are_not_copied_into_payload_and_embeds_remain_bounded() {
    let malicious = "https://discord.com/api/webhooks/123/synthetic-secret @everyone <@&123>";
    let mut input = event("threshold_crossed");
    for name in [
        "eventId",
        "side",
        "quality",
        "eventType",
        "wallId",
        "webhook",
    ] {
        input[name] = json!(malicious.repeat(100));
    }
    let payload = delivery::build_payload(&input, false, false);
    let text = payload.to_string();
    for forbidden in [
        "synthetic-secret",
        "@everyone",
        "<@",
        "主力",
        "吸筹",
        "诱多",
        "做多",
        "做空",
    ] {
        assert!(!text.contains(forbidden), "{forbidden}");
    }
    assert!(text.chars().count() < 6000);
    assert_eq!(payload["embeds"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn send_rejects_non_discord_url_before_network_and_returns_safe_error() {
    let error = delivery::send(
        "https://example.invalid/synthetic-secret",
        &event("threshold_crossed"),
        false,
        true,
    )
    .await
    .unwrap_err();
    assert_eq!(
        error,
        alerts::discord_delivery::DiscordDeliveryError::InvalidWebhook
    );
    assert!(!format!("{error} {error:?}").contains("synthetic-secret"));
}

#[test]
fn reduction_preserves_negative_verified_change_instead_of_unknown_or_zero() {
    let mut input = event("reduced");
    input["previousQuantityBtc"] = json!(1010.0);
    input["quantityBtc"] = json!(200.0);
    input["addedQuantityBtc"] = json!(-810.0);
    let payload = delivery::build_payload(&input, false, false);
    assert_eq!(field(&payload, "可验证净变化"), "-810 BTC");
    assert_eq!(field(&payload, "事件观察时数量"), "200 BTC");
    assert_eq!(field(&payload, "前值"), "1010 BTC");
}

#[test]
fn coalesced_store_event_marks_transient_and_preserves_appearance_and_end_times() {
    let mut input = event("threshold_crossed");
    input["transient"] = json!(true);
    input["endedAtMs"] = json!(2500);
    let payload = delivery::build_payload(&input, false, false);
    assert!(payload["embeds"][0]["title"]
        .as_str()
        .unwrap()
        .contains("短暂大挂单"));
    assert_eq!(field(&payload, "观察时间"), "1970-01-01 08:00:00.000 UTC+8");
    assert_eq!(field(&payload, "消失时间"), "1970-01-01 08:00:02.500 UTC+8");
    assert_eq!(field(&payload, "观察时数量"), "1010 BTC");
}

#[test]
fn immutable_event_quantity_is_separate_from_verified_pre_send_observation() {
    let mut input = event("threshold_crossed");
    input["currentQuantityBtc"] = json!(200.0);
    input["currentObservedAtMs"] = json!(2500);
    let payload = delivery::build_payload(&input, false, false);
    assert_eq!(field(&payload, "事件观察时数量"), "1010 BTC");
    assert_eq!(field(&payload, "发送前最后观察数量"), "200 BTC");
    assert_eq!(
        field(&payload, "发送前最后观察时间"),
        "1970-01-01 08:00:02.500 UTC+8"
    );
    assert!(!payload.to_string().contains("当前数量"));
    assert!(payload["embeds"][0]["description"]
        .as_str()
        .unwrap()
        .contains("事件观察时"));
    input["currentQuantityBtc"] = json!(0.0);
    assert_eq!(
        field(
            &delivery::build_payload(&input, false, false),
            "发送前最后观察数量"
        ),
        "0 BTC"
    );
}

#[test]
fn incomplete_invalid_or_older_pre_send_annotations_are_omitted_without_leaking() {
    for (quantity, time) in [
        (json!(null), json!(2000)),
        (json!(200.0), json!(null)),
        (json!(-1.0), json!(2000)),
        (
            json!("https://example.invalid/synthetic-secret"),
            json!(2000),
        ),
        (json!(200.0), json!(-1)),
        (json!(200.0), json!(i64::MAX)),
        (json!(200.0), json!(999)),
    ] {
        let mut input = event("threshold_crossed");
        input["observedAtMs"] = json!(1000);
        input["currentQuantityBtc"] = quantity;
        input["currentObservedAtMs"] = time;
        let payload = delivery::build_payload(&input, false, false);
        assert!(!payload.to_string().contains("发送前最后观察"));
        assert!(!payload.to_string().contains("synthetic-secret"));
        assert_eq!(field(&payload, "事件观察时数量"), "1010 BTC");
    }
}
