#[path = "../src/btc_orderbook_wall/store.rs"]
mod store;

use serde_json::{json, Value};
use std::{path::Path, sync::Arc};
use store::WallStore;

const MESSAGE_ID: &str = "123456789012345678";

fn event(id: &str, observed_at: i64) -> Value {
    json!({"eventId":id,"wallId":"wall-1","observedAtMs":observed_at,
        "eventType":"threshold_crossed","side":"ask","price":101000.0,
        "quantityBtc":1010.0,"previousQuantityBtc":990.0,"addedQuantityBtc":20.0,
        "distancePct":1.0,"notionalUsd":102010000.0,"firstSeenMs":observed_at,
        "quality":"known_previous"})
}

fn memory() -> WallStore {
    WallStore::open(Path::new(":memory:")).unwrap()
}

#[test]
fn checkpoint_and_unique_events_survive_reopen_without_receipt_overwrite() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    {
        let store = WallStore::open(&path).unwrap();
        store
            .commit("{\"generation\":1}", &[event("event-1", 1000)], true, 1000)
            .unwrap();
        assert_eq!(store.pending(1001, 10).unwrap()[0]["attempts"], 1);
        store
            .finish("event-1", "sent", Some(MESSAGE_ID), None, 1002)
            .unwrap();
    }
    {
        let store = WallStore::open(&path).unwrap();
        let mut duplicate = event("event-1", 2000);
        duplicate["quantityBtc"] = json!(5000.0);
        store
            .commit("{\"generation\":2}", &[duplicate], true, 2000)
            .unwrap();
        let rows = store.recent(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["quantityBtc"], 1010.0);
        assert_eq!(rows[0]["observedAtMs"], 1000);
        assert_eq!(rows[0]["deliveryStatus"], "sent");
        assert_eq!(rows[0]["messageId"], MESSAGE_ID);
        assert_eq!(rows[0]["attempts"], 1);
        assert_eq!(
            store.checkpoint().unwrap().as_deref(),
            Some("{\"generation\":2}")
        );
        assert!(store.pending(2001, 10).unwrap().is_empty());
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn invalid_event_rolls_back_entire_batch_and_checkpoint() {
    let store = memory();
    store
        .commit("{\"generation\":1}", &[], false, 1000)
        .unwrap();
    let error = store
        .commit(
            "{\"generation\":2}",
            &[event("valid", 1000), json!({"raw":"synthetic-secret"})],
            true,
            1000,
        )
        .unwrap_err();
    assert!(!format!("{error:#} {error:?}").contains("synthetic-secret"));
    assert!(store.recent(10).unwrap().is_empty());
    assert_eq!(
        store.checkpoint().unwrap().as_deref(),
        Some("{\"generation\":1}")
    );
    assert!(store.commit("{invalid-secret", &[], false, 1000).is_err());
    assert!(store.commit("[]", &[], false, 1000).is_err());
}

#[test]
fn database_failure_rolls_back_insert_and_checkpoint_and_is_sanitized() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    let store = WallStore::open(&path).unwrap();
    store.commit("{}", &[], false, 1000).unwrap();
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_checkpoint BEFORE UPDATE ON wall_checkpoint BEGIN SELECT RAISE(ABORT, 'synthetic-secret-sql'); END;").unwrap();
    let error = store
        .commit("{\"generation\":2}", &[event("event-1", 1000)], true, 1000)
        .unwrap_err();
    assert_eq!(error.to_string(), "wall_store_commit_failed");
    assert!(!format!("{error:?}").contains("synthetic-secret"));
    assert!(store.recent(10).unwrap().is_empty());
    assert_eq!(store.checkpoint().unwrap().as_deref(), Some("{}"));
    drop(connection);
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn outbox_attempt_claims_survive_restart_and_retry_budget_is_three() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    {
        let store = WallStore::open(&path).unwrap();
        store
            .commit("{}", &[event("event-1", 1000)], true, 1000)
            .unwrap();
        assert_eq!(store.pending(1000, 10).unwrap()[0]["attempts"], 1);
        assert!(store.pending(1001, 10).unwrap().is_empty());
        store
            .finish("event-1", "retry", None, Some("http_status_429"), 1010)
            .unwrap();
    }
    {
        let store = WallStore::open(&path).unwrap();
        assert!(store.pending(6009, 10).unwrap().is_empty());
        assert_eq!(store.pending(6010, 10).unwrap()[0]["attempts"], 2);
        store
            .finish("event-1", "retry", None, Some("timeout"), 6020)
            .unwrap();
        assert_eq!(store.pending(11020, 10).unwrap()[0]["attempts"], 3);
        store
            .finish(
                "event-1",
                "retry",
                None,
                Some("delivery_unconfirmed"),
                11030,
            )
            .unwrap();
        assert!(store.pending(30000, 10).unwrap().is_empty());
        assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "failed");
        assert_eq!(store.recent(1).unwrap()[0]["attempts"], 3);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn abandoned_claims_recover_but_never_exceed_three_attempts() {
    let store = memory();
    store
        .commit("{}", &[event("event-1", 1000)], true, 1000)
        .unwrap();
    assert_eq!(store.pending(1000, 1).unwrap()[0]["attempts"], 1);
    assert!(store.pending(15999, 1).unwrap().is_empty());
    assert_eq!(store.pending(16000, 1).unwrap()[0]["attempts"], 2);
    assert_eq!(store.pending(31000, 1).unwrap()[0]["attempts"], 3);
    assert!(store.pending(46000, 1).unwrap().is_empty());
    assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "failed");
}

#[test]
fn ttl_expires_at_sixty_seconds_and_old_history_never_replays() {
    let store = memory();
    store
        .commit("{}", &[event("fresh", 1000)], true, 1000)
        .unwrap();
    assert_eq!(store.pending(60999, 10).unwrap().len(), 1);
    assert!(store.pending(61000, 10).unwrap().is_empty());
    assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "expired");
    store
        .finish("fresh", "retry", None, Some("timeout"), 61001)
        .unwrap();
    assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "expired");
    store
        .commit("{}", &[event("old", 1000)], true, 100000)
        .unwrap();
    assert!(store.pending(100000, 10).unwrap().is_empty());
}

#[test]
fn sql_metacharacters_are_bound_and_unknown_payload_fields_are_not_retained() {
    let store = memory();
    let id = "event'); DROP TABLE wall_events; --";
    let mut input = event(id, 1000);
    input["webhook"] = json!("https://discord.com/api/webhooks/123/synthetic-secret");
    input["deliveryStatus"] = json!("sent");
    input["attempts"] = json!(999);
    store.commit("{}", &[input], true, 1000).unwrap();
    let rows = store.pending(1001, 1).unwrap();
    assert_eq!(rows[0]["eventId"], id);
    assert_eq!(rows[0]["deliveryStatus"], "queued");
    assert_eq!(rows[0]["attempts"], 1);
    assert!(!rows[0].to_string().contains("synthetic-secret"));
    store
        .finish(id, "sent", Some(MESSAGE_ID), None, 1002)
        .unwrap();
    assert_eq!(store.recent(1).unwrap()[0]["messageId"], MESSAGE_ID);
}

#[test]
fn status_error_and_receipt_validation_cannot_leak_credentials() {
    let store = memory();
    store
        .commit("{}", &[event("event-1", 1000)], true, 1000)
        .unwrap();
    store.pending(1000, 1).unwrap();
    let secret = "https://discord.com/api/webhooks/123/synthetic-secret";
    for (status, receipt, code) in [
        (secret, None, None),
        ("failed", None, Some(secret)),
        ("retry", None, Some("http_status_999")),
        ("sent", Some(secret), None),
        ("sent", None, None),
        ("failed", Some(MESSAGE_ID), None),
        ("sent", Some(MESSAGE_ID), Some("timeout")),
    ] {
        let error = store
            .finish("event-1", status, receipt, code, 1001)
            .unwrap_err();
        assert!(!format!("{error:#} {error:?}").contains("synthetic-secret"));
    }
    let long = "x".repeat(10000);
    assert!(store
        .finish("event-1", "failed", None, Some(&long), 1001)
        .is_err());
    assert!(!store.recent(1).unwrap()[0]
        .to_string()
        .contains("synthetic-secret"));
    store
        .finish("event-1", "failed", None, Some("webhook_invalid"), 1002)
        .unwrap();
    assert!(store.pending(30000, 1).unwrap().is_empty());
}

#[test]
fn unqueued_suppressed_and_terminal_rows_never_reenter_outbox() {
    let store = memory();
    store
        .commit("{}", &[event("dry", 1000)], false, 1000)
        .unwrap();
    store
        .commit("{}", &[event("dry", 1000)], true, 1000)
        .unwrap();
    assert!(store.pending(1001, 10).unwrap().is_empty());
    assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "not_queued");
    store
        .commit("{}", &[event("suppressed", 1002)], true, 1002)
        .unwrap();
    store.pending(1003, 1).unwrap();
    store
        .finish(
            "suppressed",
            "suppressed",
            None,
            Some("transient_merged"),
            1004,
        )
        .unwrap();
    store
        .finish("suppressed", "retry", None, Some("timeout"), 1005)
        .unwrap();
    assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "suppressed");
    assert!(store.pending(30000, 10).unwrap().is_empty());
}

#[test]
fn reads_are_bounded_flat_and_newest_first_with_seven_day_pruning() {
    let store = memory();
    let events = (0..120)
        .map(|i| event(&format!("event-{i}"), 1000 + i))
        .collect::<Vec<_>>();
    store.commit("{}", &events, true, 1200).unwrap();
    assert!(store.recent(0).unwrap().is_empty());
    assert!(store.pending(1200, 0).unwrap().is_empty());
    let rows = store.recent(usize::MAX).unwrap();
    assert_eq!(rows.len(), 100);
    assert_eq!(rows[0]["eventId"], "event-119");
    assert!(rows[0].get("payload").is_none());
    assert!(rows[0]["messageId"].is_null());
    assert_eq!(store.pending(1200, usize::MAX).unwrap().len(), 100);
    let now = 7 * 24 * 60 * 60 * 1000 + 1050;
    store.prune(now - 7 * 24 * 60 * 60 * 1000).unwrap();
    assert_eq!(store.recent(100).unwrap().len(), 70);
    assert_eq!(store.checkpoint().unwrap().as_deref(), Some("{}"));
}

#[test]
fn concurrent_duplicate_commits_and_pending_claims_are_serialized() {
    let store = Arc::new(memory());
    let workers = (0..8)
        .map(|_| {
            let store = store.clone();
            std::thread::spawn(move || {
                store
                    .commit("{}", &[event("event-1", 1000)], true, 1000)
                    .unwrap();
                store.pending(1001, 10).unwrap().len()
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        workers
            .into_iter()
            .map(|worker| worker.join().unwrap())
            .sum::<usize>(),
        1
    );
    assert_eq!(store.recent(10).unwrap().len(), 1);
}

#[test]
fn finishing_a_missing_event_reports_failure_instead_of_false_success() {
    let store = memory();
    assert_eq!(
        store
            .finish("missing", "sent", Some(MESSAGE_ID), None, 1000)
            .unwrap_err()
            .to_string(),
        "wall_store_finish_failed"
    );
}

#[test]
fn failed_receipt_persistence_cannot_reset_attempts_or_send_forever() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    let store = WallStore::open(&path).unwrap();
    store
        .commit("{}", &[event("event-1", 1000)], true, 1000)
        .unwrap();
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_receipt BEFORE UPDATE OF delivery_status ON wall_events WHEN NEW.delivery_status='sent' BEGIN SELECT RAISE(ABORT, 'https://example.invalid/synthetic-secret'); END;").unwrap();
    for (index, at) in [1000, 16000, 31000].into_iter().enumerate() {
        let claimed = store.pending(at, 1).unwrap();
        assert_eq!(claimed[0]["attempts"], index + 1);
        let error = store
            .finish("event-1", "sent", Some(MESSAGE_ID), None, at + 1)
            .unwrap_err();
        assert_eq!(error.to_string(), "wall_store_finish_failed");
        assert!(!format!("{error:?}").contains("synthetic-secret"));
        assert_eq!(store.recent(1).unwrap()[0]["attempts"], index + 1);
        assert!(store.recent(1).unwrap()[0]["messageId"].is_null());
    }
    assert!(store.pending(46000, 1).unwrap().is_empty());
    assert_eq!(store.recent(1).unwrap()[0]["deliveryStatus"], "failed");
    drop(connection);
    drop(store);
    let reopened = WallStore::open(&path).unwrap();
    assert!(reopened.pending(50000, 1).unwrap().is_empty());
    assert_eq!(reopened.recent(1).unwrap()[0]["attempts"], 3);
    drop(reopened);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn unfinished_claim_and_lease_survive_reopening() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    {
        let store = WallStore::open(&path).unwrap();
        store
            .commit("{}", &[event("event-1", 1000)], true, 1000)
            .unwrap();
        assert_eq!(store.pending(1000, 1).unwrap()[0]["attempts"], 1);
    }
    {
        let store = WallStore::open(&path).unwrap();
        assert!(store.pending(15999, 1).unwrap().is_empty());
        assert_eq!(store.pending(16000, 1).unwrap()[0]["attempts"], 2);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn credential_urls_in_event_identifiers_are_rejected_without_echoing_them() {
    let store = memory();
    let error = store
        .commit(
            "{}",
            &[event("https://example.invalid/synthetic-secret", 1000)],
            true,
            1000,
        )
        .unwrap_err();
    assert_eq!(error.to_string(), "wall_store_invalid_event");
    assert!(!format!("{error:?}").contains("synthetic-secret"));
    assert!(store.recent(1).unwrap().is_empty());
}

#[test]
fn reduction_and_disappearance_keep_signed_net_change_from_core() {
    let store = memory();
    for (id, kind, quantity, change) in [
        ("reduced", "reduced", 200.0, -810.0),
        ("ended", "disappeared", 0.0, -1010.0),
    ] {
        let mut input = event(id, 1000);
        input["eventType"] = json!(kind);
        input["quantityBtc"] = json!(quantity);
        input["previousQuantityBtc"] = json!(1010.0);
        input["addedQuantityBtc"] = json!(change);
        store.commit("{}", &[input], true, 1000).unwrap();
    }
    let rows = store.recent(10).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|row| row["addedQuantityBtc"].as_f64().unwrap() < 0.0));
    let mut invalid = event("invalid", 1000);
    invalid["quantityBtc"] = json!(-1.0);
    assert!(store.commit("{}", &[invalid], true, 1000).is_err());
}

fn lifecycle_event(id: &str, kind: &str, at: i64) -> Value {
    let mut value = event(id, at);
    value["eventType"] = json!(kind);
    value["firstSeenMs"] = json!(900);
    if kind == "disappeared" {
        value["quantityBtc"] = json!(0.0);
        value["addedQuantityBtc"] = json!(-1010.0);
    }
    value
}

#[test]
fn unclaimed_initial_and_disappearance_coalesce_with_original_observation_and_end_times() {
    for kind in ["first_observed", "threshold_crossed"] {
        let store = memory();
        store
            .commit("{}", &[lifecycle_event("initial", kind, 1000)], true, 1000)
            .unwrap();
        store
            .commit(
                "{}",
                &[
                    lifecycle_event("growth", "increased", 1100),
                    lifecycle_event("reduction", "reduced", 1200),
                ],
                true,
                1200,
            )
            .unwrap();
        store
            .commit(
                "{}",
                &[lifecycle_event("ended", "disappeared", 1300)],
                true,
                1300,
            )
            .unwrap();
        let pending = store.pending(1301, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0]["eventId"], "initial");
        assert_eq!(pending[0]["transient"], true);
        assert_eq!(pending[0]["observedAtMs"], 1000);
        assert_eq!(pending[0]["firstSeenMs"], 900);
        assert_eq!(pending[0]["endedAtMs"], 1300);
        assert_eq!(pending[0]["quantityBtc"], 1010.0);
        assert_eq!(pending[0]["attempts"], 1);
        let rows = store.recent(10).unwrap();
        assert_eq!(rows.len(), 4);
        for row in rows.iter().filter(|row| row["eventId"] != "initial") {
            assert_eq!(row["deliveryStatus"], "suppressed");
            assert_eq!(row["errorCode"], "transient_merged");
            assert_eq!(row["attempts"], 0);
        }
    }
}

#[test]
fn coalescing_is_atomic_for_a_batch_and_survives_restart_and_duplicates() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    let ended = lifecycle_event("ended", "disappeared", 1300);
    {
        let store = WallStore::open(&path).unwrap();
        // Even a caller-supplied reversed array does not lose the same-batch merge.
        store
            .commit(
                "{}",
                &[
                    ended.clone(),
                    lifecycle_event("initial", "first_observed", 1000),
                ],
                true,
                1300,
            )
            .unwrap();
    }
    {
        let store = WallStore::open(&path).unwrap();
        let pending = store.pending(1301, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0]["endedAtMs"], 1300);
        assert_eq!(pending[0]["observedAtMs"], 1000);
        store
            .finish("initial", "sent", Some(MESSAGE_ID), None, 1302)
            .unwrap();
        store.commit("{}", &[ended], true, 1400).unwrap();
        assert!(store.pending(1401, 10).unwrap().is_empty());
        let initial = store
            .recent(10)
            .unwrap()
            .into_iter()
            .find(|row| row["eventId"] == "initial")
            .unwrap();
        assert_eq!(initial["messageId"], MESSAGE_ID);
        assert_eq!(initial["transient"], true);
        assert_eq!(initial["deliveryStatus"], "sent");
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn claimed_or_uncertain_initial_keeps_disappearance_as_a_distinct_event() {
    for retry in [false, true] {
        let store = memory();
        store
            .commit(
                "{}",
                &[lifecycle_event("initial", "threshold_crossed", 1000)],
                true,
                1000,
            )
            .unwrap();
        store.pending(1001, 1).unwrap();
        if retry {
            store
                .finish("initial", "retry", None, Some("delivery_unconfirmed"), 1002)
                .unwrap();
        }
        store
            .commit(
                "{}",
                &[lifecycle_event("ended", "disappeared", 1300)],
                true,
                1300,
            )
            .unwrap();
        let pending = store.pending(1301, 10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0]["eventId"], "ended");
        assert!(pending[0]["transient"].is_null());
        let initial = store
            .recent(10)
            .unwrap()
            .into_iter()
            .find(|row| row["eventId"] == "initial")
            .unwrap();
        assert!(initial["transient"].is_null());
        assert!(initial["endedAtMs"].is_null());
        assert_eq!(initial["attempts"], 1);
    }
}

#[test]
fn coalescing_never_crosses_lifecycles_or_requeues_disabled_initials() {
    let store = memory();
    store
        .commit(
            "{}",
            &[lifecycle_event("initial", "first_observed", 1000)],
            true,
            1000,
        )
        .unwrap();
    let mut unrelated = lifecycle_event("other-end", "disappeared", 1300);
    unrelated["wallId"] = json!("wall-other");
    store.commit("{}", &[unrelated], true, 1300).unwrap();
    assert_eq!(store.pending(1301, 10).unwrap().len(), 2);
    let store = memory();
    store
        .commit(
            "{}",
            &[lifecycle_event("initial", "first_observed", 1000)],
            false,
            1000,
        )
        .unwrap();
    store
        .commit(
            "{}",
            &[lifecycle_event("ended", "disappeared", 1300)],
            true,
            1300,
        )
        .unwrap();
    let pending = store.pending(1301, 10).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["eventId"], "ended");
    assert!(pending[0]["transient"].is_null());
}

#[test]
fn later_unsent_followups_of_a_coalesced_lifecycle_remain_suppressed() {
    let store = memory();
    store
        .commit(
            "{}",
            &[
                lifecycle_event("initial", "threshold_crossed", 1000),
                lifecycle_event("ended", "disappeared", 1300),
            ],
            true,
            1300,
        )
        .unwrap();
    store
        .commit(
            "{}",
            &[lifecycle_event("later-followup", "increased", 1400)],
            true,
            1400,
        )
        .unwrap();
    let pending = store.pending(1401, 10).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["eventId"], "initial");
    let followup = store.recent(1).unwrap();
    assert_eq!(followup[0]["deliveryStatus"], "suppressed");
}

#[test]
fn coalescing_does_not_extend_initial_ttl_or_merge_already_expired_initials() {
    let store = memory();
    store
        .commit(
            "{}",
            &[lifecycle_event("initial", "first_observed", 1000)],
            true,
            1000,
        )
        .unwrap();
    store
        .commit(
            "{}",
            &[lifecycle_event("ended", "disappeared", 60999)],
            true,
            60999,
        )
        .unwrap();
    assert!(store.pending(61000, 10).unwrap().is_empty());
    let rows = store.recent(10).unwrap();
    assert_eq!(
        rows.iter().find(|row| row["eventId"] == "initial").unwrap()["deliveryStatus"],
        "expired"
    );

    let store = memory();
    store
        .commit(
            "{}",
            &[lifecycle_event("initial", "first_observed", 1000)],
            true,
            1000,
        )
        .unwrap();
    store
        .commit(
            "{}",
            &[lifecycle_event("ended", "disappeared", 61000)],
            true,
            61000,
        )
        .unwrap();
    let pending = store.pending(61001, 10).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["eventId"], "ended");
    assert!(pending[0]["transient"].is_null());
}

#[test]
fn checkpoint_failure_rolls_back_coalescing_and_followup_suppression_together() {
    let path = std::env::temp_dir().join(format!("btc-wall-{}.sqlite", uuid::Uuid::new_v4()));
    let store = WallStore::open(&path).unwrap();
    store
        .commit(
            "{}",
            &[
                lifecycle_event("initial", "first_observed", 1000),
                lifecycle_event("growth", "increased", 1100),
            ],
            true,
            1100,
        )
        .unwrap();
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_coalescing BEFORE UPDATE ON wall_checkpoint BEGIN SELECT RAISE(ABORT, 'synthetic-secret'); END;").unwrap();
    let error = store
        .commit(
            "{}",
            &[lifecycle_event("ended", "disappeared", 1300)],
            true,
            1300,
        )
        .unwrap_err();
    assert_eq!(error.to_string(), "wall_store_commit_failed");
    let rows = store.recent(10).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|row| row["transient"].is_null() && row["deliveryStatus"] == "queued"));
    drop(connection);
    drop(store);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn racing_claim_and_disappearance_have_only_two_atomic_outcomes() {
    let store = Arc::new(memory());
    store
        .commit(
            "{}",
            &[lifecycle_event("initial", "first_observed", 1000)],
            true,
            1000,
        )
        .unwrap();
    let gate = Arc::new(std::sync::Barrier::new(3));
    let sender = {
        let store = store.clone();
        let gate = gate.clone();
        std::thread::spawn(move || {
            gate.wait();
            store.pending(1301, 1).unwrap()
        })
    };
    let writer = {
        let store = store.clone();
        let gate = gate.clone();
        std::thread::spawn(move || {
            gate.wait();
            store
                .commit(
                    "{}",
                    &[lifecycle_event("ended", "disappeared", 1300)],
                    true,
                    1300,
                )
                .unwrap();
        })
    };
    gate.wait();
    let claimed = sender.join().unwrap();
    writer.join().unwrap();
    let rows = store.recent(10).unwrap();
    let ended = rows.iter().find(|row| row["eventId"] == "ended").unwrap();
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0]["eventId"], "initial");
    if claimed[0]["transient"] == true {
        assert_eq!(ended["deliveryStatus"], "suppressed");
        assert_eq!(claimed[0]["endedAtMs"], 1300);
    } else {
        assert_eq!(ended["deliveryStatus"], "queued");
        assert!(
            rows.iter().find(|row| row["eventId"] == "initial").unwrap()["transient"].is_null()
        );
    }
}
