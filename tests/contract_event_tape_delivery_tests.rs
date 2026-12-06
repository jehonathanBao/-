mod support;

use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::types::ContractWhaleSignal,
    storage::{
        contract_whale_repo::{ContractWhaleDiscordOutboxStatus, ContractWhaleRepo},
        SqliteStore,
    },
};
use support::temp_store;

fn signal(id: &str, ts: i64) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id, "ts":ts, "symbol":"BTC", "windowSec":60,
        "signalType":"aggressive_buy", "direction":"buy", "severity":"medium", "score":20,
        "totalVolumeBtc":800,"netVolumeBtc":200,"totalNotionalUsd":60000000,
        "dominance":0.25,"mainExchange":"binance","exchanges":[],"dataQuality":100,
        "discordEligible":false,"discordWouldSend":false,"discordSent":false,
        "discordReason":"event_tape_projection_pending", "finalResult":"test",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false
    }))
    .unwrap()
}

fn stored(store: &SqliteStore, id: &str) -> ContractWhaleSignal {
    store
        .list_contract_whale_signals("BTC", None, 100)
        .unwrap()
        .into_iter()
        .find(|row| row.id == id)
        .unwrap()
}

fn behavior_phase_signal(
    id: &str,
    ts: i64,
    first: Option<&ContractWhaleSignal>,
    strengthened: bool,
) -> ContractWhaleSignal {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::{
        build_behavior_processes, decorate_behavior_transition, BehaviorProcessState,
        BehaviorProcessTransition,
    };
    let mut row = signal(id, ts);
    row.classification_v2.flow_direction = btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleActiveFlowDirection::BuyDominant;
    row.impact_level = Some("B".into());
    row.impact_grade_version = Some("cwm_test".into());
    let mut process =
        build_behavior_processes(&[first.cloned().unwrap_or_else(|| row.clone())], ts + 1)
            .remove(0);
    process.state = if strengthened {
        BehaviorProcessState::Strengthened
    } else {
        BehaviorProcessState::Confirmed
    };
    process.last_observed_at_ms = ts + 1;
    process.expires_at_ms = ts + 180_001;
    process.source_event_ids.push(id.into());
    process.latest_source_event_id = id.into();
    let transition = BehaviorProcessTransition {
        process,
        transition_key: "test_phase".into(),
        fresh_independent_windows: 2,
    };
    assert!(decorate_behavior_transition(&mut row, &transition, ts + 1));
    row.discord_reason = "event_tape_visible".into();
    row
}

#[test]
fn behavior_phases_have_durable_separate_keys_and_keep_old_receipt_aliases() {
    let store = temp_store("behavior-phase-durable");
    let confirmed = behavior_phase_signal("behavior-confirmed", 1_000, None, false);
    store.upsert_contract_whale_signal(&confirmed).unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[confirmed.clone()], 1_001)
            .unwrap(),
        1
    );
    // The production notifier records the real receipt before the worker marks
    // the outbox complete; finishing queue work alone is not delivery evidence.
    store
        .update_contract_whale_discord_status(&confirmed.id, true, Some(1_002))
        .unwrap();
    store
        .finish_contract_whale_discord_outbox(
            &confirmed.id,
            ContractWhaleDiscordOutboxStatus::Sent,
            None,
            Some(1_002),
            None,
        )
        .unwrap();
    assert!(
        stored(&store, &confirmed.id).discord_sent,
        "receipt must exist before the next phase"
    );
    assert_eq!(stored(&store, &confirmed.id).discord_sent_at, Some(1_002));
    let mut stronger =
        behavior_phase_signal("behavior-strengthened", 61_000, Some(&confirmed), true);
    stronger.merged_from.push(confirmed.id.clone());
    store.upsert_contract_whale_signal(&stronger).unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[stronger.clone()], 61_001)
            .unwrap(),
        1
    );
    assert!(
        stored(&store, &confirmed.id).discord_sent,
        "new phase cannot erase the original receipt"
    );
    assert_eq!(stored(&store, &confirmed.id).discord_sent_at, Some(1_002));
    let reopened = SqliteStore::open(store.path().to_str().unwrap()).unwrap();
    assert_eq!(
        reopened
            .enqueue_contract_whale_event_tape(&[stronger], 61_002)
            .unwrap(),
        0
    );
    assert_eq!(
        reopened
            .claim_contract_whale_discord_outbox(10, 61_002)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn phase_cannot_reuse_another_phase_source_id_or_forge_a_marker() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::behavior_process::behavior_phase_metadata;
    let store = temp_store("behavior-phase-conflict");
    let first = behavior_phase_signal("same-real-source", 1_000, None, false);
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[first.clone()], 1_001)
            .unwrap(),
        1
    );
    let changed = behavior_phase_signal("same-real-source", 1_000, Some(&first), true);
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[changed.clone()], 1_002)
            .unwrap(),
        0
    );
    let alias = behavior_phase_metadata(&changed).unwrap().alias;
    let count = store
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT COUNT(*) FROM contract_whale_event_tape_aliases WHERE source_signal_id=?1",
                [alias],
                |row| row.get::<_, i64>(0),
            )?)
        })
        .unwrap();
    assert_eq!(
        count, 0,
        "no durable alias means the pending phase cannot be acknowledged"
    );
    let mut forged = behavior_phase_signal("forged-source", 61_000, Some(&first), true);
    forged.final_result = forged
        .final_result
        .replace("|strengthened|", "|unbounded|expire|");
    assert!(behavior_phase_metadata(&forged).is_none());
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[forged], 61_001)
            .unwrap(),
        0
    );
}

#[test]
fn behavior_discord_payload_hides_internal_marker_and_has_at_most_25_fields() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::discord_notifier::{
        build_contract_whale_discord_payload, evaluate_contract_whale_event_tape_gate,
        ContractWhaleDiscordCooldownStore, ContractWhaleDiscordSettings,
    };
    let row = behavior_phase_signal("phase-payload", 1_000, None, false);
    let value = build_contract_whale_discord_payload(&row);
    assert!(value["content"].as_str().unwrap().contains("合约行为过程"));
    assert!(!value.to_string().contains("[behavior-phase|"));
    assert!(value["embeds"][0]["fields"].as_array().unwrap().len() <= 25);
    let rejected = evaluate_contract_whale_event_tape_gate(
        &ContractWhaleDiscordSettings::dry_run_for_tests(),
        &row,
        &ContractWhaleDiscordCooldownStore::new(),
        0,
        181_002,
    );
    assert!(!rejected.allowed);
    assert_eq!(rejected.reason, "behavior_phase_expired");
}

#[test]
fn event_tape_representative_changes_and_sliding_aliases_queue_only_once() {
    let store = temp_store("event-tape-alias-dedupe");
    let first = signal("first", 1_000);
    let mut next = signal("next", 16_000);
    let mut latest = signal("latest", 31_000);
    store
        .upsert_contract_whale_signals(&[first.clone(), next.clone(), latest.clone()])
        .unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[first.clone()], 1_000)
            .unwrap(),
        1
    );
    next.merged_from = vec![first.id.clone(), first.id.clone()];
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[next.clone()], 16_000)
            .unwrap(),
        0
    );
    // The original representative has fallen out of the projection lookback.
    latest.merged_from = vec![next.id.clone()];
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[latest], 31_000)
            .unwrap(),
        0
    );
    // Persisted aliases must also work after the store is reopened.
    let reopened = SqliteStore::open(store.path().to_str().unwrap()).unwrap();
    assert_eq!(
        reopened
            .enqueue_contract_whale_event_tape(&[next], 32_000)
            .unwrap(),
        0
    );
    let queued = reopened
        .claim_contract_whale_discord_outbox(20, 32_000)
        .unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].signal_id, first.id);
    assert!(queued[0].signal.discord_eligible);
    assert_eq!(queued[0].signal.discord_reason, "event_tape_visible");
    let rows = reopened
        .list_contract_whale_signals("BTC", None, 100)
        .unwrap();
    assert_eq!(
        rows.len(),
        3,
        "projection must not create synthetic raw rows"
    );
    for row in rows {
        assert!(row.discord_eligible && row.discord_would_send && !row.discord_sent);
        assert_eq!(row.discord_reason, "event_tape_visible");
        assert!(
            row.merged_from.is_empty(),
            "raw detector payloads keep their original identity"
        );
    }
}

#[test]
fn event_tape_distinct_rows_queue_independently() {
    let store = temp_store("event-tape-distinct");
    let rows = [signal("buy-event", 1_000), signal("second-event", 91_000)];
    store.upsert_contract_whale_signals(&rows).unwrap();
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&rows, 100_000)
            .unwrap(),
        2
    );
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&rows, 100_001)
            .unwrap(),
        0
    );
    assert_eq!(
        store
            .claim_contract_whale_discord_outbox(20, 100_001)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn event_tape_receipt_covers_existing_and_later_aliases_without_failure_regression() {
    let store = temp_store("event-tape-receipts");
    let first = signal("receipt-first", 1_000);
    let second = signal("receipt-second", 16_000);
    let later = signal("receipt-later", 31_000);
    store
        .upsert_contract_whale_signals(&[first.clone(), second.clone(), later.clone()])
        .unwrap();
    let mut projected = second.clone();
    projected.merged_from = vec![first.id.clone()];
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[projected], 16_000)
            .unwrap(),
        1
    );
    for id in [&first.id, &second.id, &later.id] {
        assert!(!stored(&store, id).discord_sent);
    }
    store
        .update_contract_whale_discord_status(&second.id, true, Some(20_000))
        .unwrap();
    store
        .finish_contract_whale_discord_outbox(
            &second.id,
            ContractWhaleDiscordOutboxStatus::Sent,
            None,
            Some(20_000),
            None,
        )
        .unwrap();
    for id in [&first.id, &second.id] {
        let row = stored(&store, id);
        assert!(row.discord_sent);
        assert_eq!(row.discord_sent_at, Some(20_000));
    }
    assert!(!stored(&store, &later.id).discord_sent);
    let mut projected_later = later.clone();
    projected_later.merged_from = vec![first.id.clone()];
    assert_eq!(
        store
            .enqueue_contract_whale_event_tape(&[projected_later], 31_000)
            .unwrap(),
        0
    );
    store
        .update_contract_whale_discord_status(&second.id, false, None)
        .unwrap();
    for id in [&first.id, &second.id, &later.id] {
        let row = stored(&store, id);
        assert!(
            row.discord_sent,
            "a failed later attempt must not erase a confirmed receipt"
        );
        assert_eq!(row.discord_sent_at, Some(20_000));
        assert_eq!(row.discord_reason, "sent");
    }
    assert!(store
        .claim_contract_whale_discord_outbox(20, 32_000)
        .unwrap()
        .is_empty());
}
