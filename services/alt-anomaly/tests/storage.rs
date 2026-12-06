use bacm_anomaly::{
    storage::{OutboxState, StorageLimits, Store},
    types::*,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(1);
const DAY: i64 = 86_400_000;

struct TestRoot(PathBuf);
impl TestRoot {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "bacm-storage-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TestRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn limits() -> StorageLimits {
    StorageLimits {
        external_reserve_bytes: 0,
        host_free_floor_bytes: 0,
        ..Default::default()
    }
}
fn bar(day: i64, minute: i64) -> Bar {
    Bar {
        symbol: "SOLUSDT".into(),
        open_time_ms: day * DAY + minute * 60_000,
        period_sec: 60,
        open: 100.,
        high: 102.,
        low: 99.,
        close: 101.,
        quote_volume: 100_000.,
        taker_buy_quote: 65_000.,
        trades: 500,
        complete: true,
        historical: false,
        gap: false,
    }
}
fn event(id: &str, at: i64) -> Event {
    serde_json::from_value(serde_json::json!({"id":id,"openedAtMs":at,"updatedAtMs":at,"peakGrade":"A","closed":false,"notificationState":"pending","notificationReason":"eligible","messageId":null,"policyVersion":"v1","symbol":"SOLUSDT","timestampMs":at,"windowSec":60,"grade":"A","kind":"volume_up","direction":"up","referenceVolume24h":100000000.,"qualificationReason":"eligible","notionalUsd":1000000.,"volumeMultiple":5.,"priceChangePct":1.,"netTakerRatio":0.5,"oiChangePct":null,"oiSpanSec":null,"fundingRate8h":null,"baselineSamples":60,"baselineRequired":60,"baselineState":"ready","evidence":[],"missing":[],"marketWide":false,"notificationEligible":true,"notificationReason":"eligible"})).unwrap()
}

#[test]
fn retention_releases_actual_partition_allocation_and_keeps_recent_bars() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let bars: Vec<_> = (0..1000)
        .map(|m| bar(1, m))
        .chain((0..10).map(|m| bar(30, m)))
        .collect();
    store.put_bars(&bars).unwrap();
    let before = store.resource_snapshot().unwrap().disk_used_bytes;
    let result = store.maintain(31 * DAY).unwrap();
    assert!(
        result.disk_used_bytes < before,
        "deleting old rows must return real allocation"
    );
    assert!(result.reclaimed_bytes > 0);
    assert_eq!(store.load_bars("SOLUSDT", 60, 100).unwrap().len(), 10);
}

#[test]
fn restore_is_bounded_chronological_and_upserts_bars() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let bars: Vec<_> = (0..400).map(|m| bar(20, m)).collect();
    store.put_bars(&bars).unwrap();
    store.put_bars(&bars).unwrap();
    let loaded = store.load_bars("SOLUSDT", 60, 17).unwrap();
    assert_eq!(loaded.len(), 17);
    assert_eq!(loaded[0].open_time_ms, bars[383].open_time_ms);
    assert!(store.load_bars("../escape", 60, 17).is_err());
    assert!(store.load_bars("SOLUSDT", 60, usize::MAX).unwrap().len() <= 2048);
}

#[test]
fn restarted_sending_becomes_unknown_and_is_never_automatically_retried_or_deleted() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let e = event("delivery-1", DAY);
    store.put_event(&e).unwrap();
    assert!(store.enqueue(&e, DAY).unwrap());
    assert!(!store.enqueue(&e, DAY).unwrap());
    let item = store.claim(DAY).unwrap().unwrap();
    assert_eq!(item.event.id, e.id);
    drop(store);
    let mut store = Store::open(&root.0, limits()).unwrap();
    assert!(store.claim(200 * DAY).unwrap().is_none());
    store.maintain(200 * DAY).unwrap();
    let restored = store.recent_events(20, None).unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].notification_state, "unknown");
    assert!(store
        .finish(
            item.id,
            OutboxState::Delivered,
            Some("123"),
            "late",
            200 * DAY
        )
        .is_err());
}

#[test]
fn successful_delivery_requires_message_id_and_dedupes_across_restart() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let e = event("delivery-ok", 10 * DAY);
    store.put_event(&e).unwrap();
    store.enqueue(&e, 10 * DAY).unwrap();
    let item = store.claim(10 * DAY).unwrap().unwrap();
    assert!(store
        .finish(item.id, OutboxState::Delivered, None, "ok", 10 * DAY)
        .is_err());
    store
        .finish(
            item.id,
            OutboxState::Delivered,
            Some("987654321"),
            "confirmed",
            10 * DAY,
        )
        .unwrap();
    drop(store);
    let mut store = Store::open(&root.0, limits()).unwrap();
    assert!(!store.enqueue(&e, 10 * DAY).unwrap());
    assert!(store.claim(10 * DAY).unwrap().is_none());
    assert_eq!(
        store.recent_events(1, None).unwrap()[0]
            .message_id
            .as_deref(),
        Some("987654321")
    );
}

#[test]
fn quota_counts_foreign_files_and_refuses_nonessential_write_without_deleting_them() {
    let root = TestRoot::new();
    let lim = StorageLimits {
        disk_limit_bytes: 4_000_000,
        external_reserve_bytes: 0,
        warning_bytes: 1_000_000,
        cleanup_bytes: 1_500_000,
        emergency_bytes: 2_000_000,
        pause_bytes: 2_500_000,
        host_free_floor_bytes: 0,
        ..Default::default()
    };
    let mut store = Store::open(&root.0, lim).unwrap();
    fs::write(root.0.join("foreign.bin"), vec![7; 2_600_000]).unwrap();
    assert!(store.put_bars(&[bar(20, 0)]).is_err());
    let snap = store.maintain(30 * DAY).unwrap();
    assert!(snap.writes_paused);
    assert!(root.0.join("foreign.bin").exists());
}

#[test]
fn host_free_floor_and_unsafe_paths_fail_closed() {
    let root = TestRoot::new();
    let lim = StorageLimits {
        host_free_floor_bytes: u64::MAX,
        ..limits()
    };
    assert!(Store::open(&root.0, lim).is_err());
    assert!(Store::open(&root.0.join("../outside"), limits()).is_err());
    let occupied = TestRoot::new();
    fs::write(occupied.0.join("existing.sqlite"), b"do not own").unwrap();
    assert!(Store::open(&occupied.0, limits()).is_err());
    assert_eq!(
        fs::read(occupied.0.join("existing.sqlite")).unwrap(),
        b"do not own"
    );
}

#[test]
fn pending_events_survive_retention_while_completed_events_expire() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let pending = event("pending", DAY);
    store.put_event(&pending).unwrap();
    store.enqueue(&pending, DAY).unwrap();
    let old = event("old", DAY);
    store.put_event(&old).unwrap();
    store.maintain(200 * DAY).unwrap();
    let rows = store.recent_events(10, None).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, "pending");
}

#[test]
fn disk_accounting_includes_wal_temporary_and_reserved_external_budget() {
    let root = TestRoot::new();
    let mut lim = limits();
    lim.external_reserve_bytes = 1_000_000;
    let store = Store::open(&root.0, lim).unwrap();
    let before = store.resource_snapshot().unwrap().disk_used_bytes;
    fs::write(root.0.join("bars-00000025.sqlite-wal"), vec![1; 256_000]).unwrap();
    fs::write(root.0.join("recovery.tmp"), vec![2; 128_000]).unwrap();
    let after = store.resource_snapshot().unwrap().disk_used_bytes;
    assert!(before < 1_000_000);
    assert_eq!(
        store.resource_snapshot().unwrap().disk_reserved_bytes,
        1_000_000
    );
    assert!(after >= before + 384_000);
}

#[test]
fn event_cursor_does_not_skip_tied_timestamps_and_receipt_survives_later_updates() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    for id in ["a", "b", "c"] {
        store.put_event(&event(id, DAY)).unwrap();
    }
    let first = store.recent_events_cursor(2, None).unwrap();
    assert_eq!(
        first.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
        vec!["c", "b"]
    );
    let second = store
        .recent_events_cursor(2, Some((DAY, "b".into())))
        .unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].id, "a");
    let mut e = event("c", DAY);
    store.enqueue(&e, DAY).unwrap();
    let claimed = store.claim(DAY).unwrap().unwrap();
    store
        .finish(
            claimed.id,
            OutboxState::Delivered,
            Some("1234"),
            "confirmed",
            DAY,
        )
        .unwrap();
    e.updated_at_ms += 60_000;
    store.put_event(&e).unwrap();
    assert_eq!(
        store.recent_events(1, None).unwrap()[0].notification_state,
        "delivered"
    );
    assert_eq!(
        store.last_deliveries(1).unwrap()[0].message_id.as_deref(),
        Some("1234")
    );
}

#[test]
fn only_one_writer_may_own_the_directory() {
    let root = TestRoot::new();
    let store = Store::open(&root.0, limits()).unwrap();
    assert!(Store::open(&root.0, limits()).is_err());
    drop(store);
    assert!(Store::open(&root.0, limits()).is_ok());
}

#[test]
fn pending_outbox_is_bounded_and_duplicate_enqueue_does_not_consume_capacity() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    for i in 0..512 {
        assert!(store
            .enqueue(&event(&format!("queued-{i}"), DAY), DAY)
            .unwrap());
    }
    assert!(!store.enqueue(&event("queued-0", DAY), DAY).unwrap());
    assert!(store.enqueue(&event("overflow", DAY), DAY).is_err());
    assert_eq!(store.pending_count().unwrap(), 512);
    let item = store.claim(DAY).unwrap().unwrap();
    assert!(
        store.enqueue(&event("overflow", DAY), DAY).is_err(),
        "in-flight deliveries occupy queue capacity"
    );
    store
        .finish(item.id, OutboxState::Unknown, None, "timeout_unknown", DAY)
        .unwrap();
    assert!(store.enqueue(&event("replacement", DAY), DAY).unwrap());
}

#[test]
fn expired_event_payloads_reclaim_state_file_space_without_full_vacuum() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    for i in 0..120 {
        let mut e = event(&format!("expired-{i}"), DAY);
        e.detection.evidence = vec!["evidence".repeat(1000)];
        store.put_event(&e).unwrap();
    }
    let before = store.resource_snapshot().unwrap().disk_used_bytes;
    let after = store.maintain(200 * DAY).unwrap();
    assert!(store.recent_events(1000, None).unwrap().is_empty());
    assert!(
        after.disk_used_bytes < before / 2,
        "state database must release deleted payload pages"
    );
    assert!(after.reclaimed_bytes > 0);
}

#[test]
fn filtered_claim_can_take_s_ahead_of_a_and_match_market_group() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    store.enqueue(&event("a-early", DAY), DAY).unwrap();
    let mut s = event("s-now", DAY + 1000);
    s.peak_grade = Grade::S;
    store.enqueue(&s, DAY + 1000).unwrap();
    let mut other = event("a-other", DAY + 2000);
    other.detection.direction = "down".into();
    store.enqueue(&other, DAY + 2000).unwrap();
    let claimed = store
        .claim_filtered(DAY + 3000, Some(Grade::S), None, None, None)
        .unwrap()
        .unwrap();
    assert_eq!(claimed.event.id, "s-now");
    assert!(store
        .claim_filtered(DAY + 3000, Some(Grade::A), Some(DAY - 1), None, None)
        .unwrap()
        .is_none());
    let matched = store
        .claim_filtered(
            DAY + 3000,
            Some(Grade::A),
            None,
            Some("volume_up"),
            Some("down"),
        )
        .unwrap()
        .unwrap();
    assert_eq!(matched.event.id, "a-other");
    assert_eq!(
        store.claim(DAY + 3000).unwrap().unwrap().event.id,
        "a-early"
    );
}

#[test]
fn atomic_event_and_outbox_never_publish_pending_when_queue_is_full() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let e = event("atomic", DAY);
    store.put_event_with_outbox(&e, DAY, true).unwrap();
    assert_eq!(store.pending_count().unwrap(), 1);
    assert_eq!(
        store.recent_events(1, None).unwrap()[0].notification_state,
        "pending"
    );
    for i in 1..512 {
        store
            .enqueue(&event(&format!("queue-{i}"), DAY), DAY)
            .unwrap();
    }
    let full = event("atomic-full", DAY + 1);
    store.put_event_with_outbox(&full, DAY + 1, true).unwrap();
    let latest = store.recent_events(1, None).unwrap().remove(0);
    assert_eq!(latest.notification_state, "failed");
    assert_eq!(latest.notification_reason, "outbox_full");
    assert_eq!(store.pending_count().unwrap(), 512);
    let held = event("not-enqueued", DAY + 2);
    store.put_event_with_outbox(&held, DAY + 2, false).unwrap();
    assert_ne!(
        store.recent_events(1, None).unwrap()[0].notification_state,
        "pending"
    );
}

#[test]
fn atomic_outbox_insert_rolls_back_when_event_write_fails() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let fault = rusqlite::Connection::open(root.0.join("state.sqlite")).unwrap();
    fault.execute_batch("CREATE TRIGGER reject_test_event BEFORE INSERT ON events BEGIN SELECT RAISE(ABORT,'test_write_failure'); END;").unwrap();
    drop(fault);
    assert!(store
        .put_event_with_outbox(&event("must-rollback", DAY), DAY, true)
        .is_err());
    assert_eq!(store.pending_count().unwrap(), 0);
    assert!(store.recent_events(10, None).unwrap().is_empty());
}

#[test]
fn a_receipt_never_mislabels_an_unqueued_s_upgrade_as_delivered() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let mut e = event("upgrade", DAY);
    store.put_event_with_outbox(&e, DAY, true).unwrap();
    let item = store.claim(DAY).unwrap().unwrap();
    store
        .finish(
            item.id,
            OutboxState::Delivered,
            Some("123"),
            "confirmed",
            DAY,
        )
        .unwrap();
    e.peak_grade = Grade::S;
    e.updated_at_ms += 1000;
    store.put_event_with_outbox(&e, DAY + 1000, false).unwrap();
    let loaded = store.recent_events(1, None).unwrap().remove(0);
    assert_eq!(loaded.notification_state, "not_sent");
    assert!(loaded.message_id.is_none());
}

#[test]
fn simulated_receipts_cannot_hide_formal_delivery_budget_history() {
    let root = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    store.enqueue(&event("formal", DAY), DAY).unwrap();
    let item = store.claim(DAY).unwrap().unwrap();
    store
        .finish(
            item.id,
            OutboxState::Delivered,
            Some("123"),
            "confirmed",
            DAY,
        )
        .unwrap();
    for i in 1..=3 {
        store
            .enqueue(&event(&format!("simulated-{i}"), DAY + i), DAY + i)
            .unwrap();
        let item = store.claim(DAY + i).unwrap().unwrap();
        store
            .finish(item.id, OutboxState::Simulated, None, "dry_run", DAY + i)
            .unwrap();
    }
    assert!(store
        .last_deliveries(2)
        .unwrap()
        .iter()
        .all(|r| r.state == "simulated"));
    let formal = store.last_formal_deliveries(2).unwrap();
    assert_eq!(formal.len(), 1);
    assert_eq!(formal[0].event_id, "formal");
}

#[cfg(windows)]
#[test]
fn windows_junction_is_rejected_without_touching_target() {
    let root = TestRoot::new();
    let target = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(root.0.join("linked"))
        .arg(&target.0)
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "test requires a directory junction"
    );
    assert!(store.maintain(100 * DAY).is_err());
    assert!(fs::read_dir(&target.0).unwrap().next().is_none());
}

#[cfg(unix)]
#[test]
fn symlink_paths_are_rejected_without_touching_target() {
    let root = TestRoot::new();
    let target = TestRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    std::os::unix::fs::symlink(&target.0, root.0.join("bars-00000001.sqlite")).unwrap();
    assert!(store.maintain(100 * DAY).is_err());
    assert!(fs::read_dir(&target.0).unwrap().next().is_none());
}
