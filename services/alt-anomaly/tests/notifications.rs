use bacm_anomaly::{
    notifications::{cooldown, hourly_messages},
    storage::DeliveryRecord,
    types::{Event, Grade},
};

fn event(grade: Grade) -> Event {
    serde_json::from_value(serde_json::json!({
        "id":"test-sol", "symbol":"SOLUSDT", "openedAtMs": 1000, "updatedAtMs": 2000,
        "timestampMs":2000, "peakGrade":grade,"grade":grade,"closed":false,
        "notificationState":"pending","notificationReason":"queued","messageId":null,"policyVersion":"v1",
        "windowSec":60,"kind":"volume","direction":"up","notionalUsd":1000000.0,"referenceVolume24h":100000000.0,
        "volumeMultiple":5.0,"priceChangePct":1.0,"netTakerRatio":0.5,"oiChangePct":null,"oiSpanSec":null,
        "fundingRate8h":null,"baselineSamples":60,"baselineRequired":60,"baselineState":"ready",
        "evidence":[],"missing":[],"marketWide":false,"notificationEligible":true,"qualificationReason":"eligible"
    })).unwrap()
}
fn record(state: &str, grade: Grade, at: i64, message: Option<&str>) -> DeliveryRecord {
    DeliveryRecord {
        event_id: "previous-sol".into(),
        symbol: "SOLUSDT".into(),
        grade,
        state: state.into(),
        updated_at_ms: at,
        message_id: message.map(Into::into),
    }
}

#[test]
fn simulation_does_not_consume_live_cooldown_or_hourly_budget() {
    let records = vec![record("simulated", Grade::S, 2000, None)];
    assert!(!cooldown(&event(Grade::A), &records, 3000));
    assert!(!cooldown(&event(Grade::S), &records, 3000));
    assert_eq!(hourly_messages(&records, 3000), 0);
}

#[test]
fn upgrade_is_allowed_while_same_grade_and_unknown_receipts_remain_suppressed() {
    let records = vec![record("delivered", Grade::A, 2000, Some("123"))];
    assert!(cooldown(&event(Grade::A), &records, 3000));
    assert!(!cooldown(&event(Grade::S), &records, 3000));
    assert!(!cooldown(&event(Grade::A), &records, 602_000));
    let unknown = vec![record("unknown", Grade::S, 2000, None)];
    assert!(cooldown(&event(Grade::S), &unknown, 3000));
    assert_eq!(hourly_messages(&unknown, 3000), 1);
}

#[test]
fn one_group_receipt_counts_once_and_old_receipts_do_not_consume_current_budget() {
    let mut records = vec![record("delivered", Grade::A, 2000, Some("123")); 10];
    assert_eq!(hourly_messages(&records, 3000), 1);
    records.push(record("unknown", Grade::S, 2000, None));
    assert_eq!(hourly_messages(&records, 3000), 2);
    assert_eq!(hourly_messages(&records, 3_602_000), 0);
}

#[test]
fn a_and_s_have_independent_formal_message_budgets() {
    use bacm_anomaly::notifications::{hourly_messages_for_grade, message_budget};
    let mut records = Vec::new();
    for (grade, count) in [(Grade::A, 12), (Grade::S, 6)] {
        for index in 0..count {
            records.push(record(
                "delivered",
                grade,
                2000,
                Some(&format!("{}-{index}", grade.as_str())),
            ));
        }
    }
    assert_eq!(message_budget(Grade::A), 12);
    assert_eq!(message_budget(Grade::S), 6);
    assert_eq!(hourly_messages_for_grade(&records, 3000, Grade::A), 12);
    assert_eq!(hourly_messages_for_grade(&records, 3000, Grade::S), 6);
    assert_eq!(hourly_messages_for_grade(&records, 3_602_000, Grade::S), 0);
}

mod scheduler {
    use super::*;
    use bacm_anomaly::{
        collector::now_ms,
        config::Config,
        db::Db,
        delivery::DeliveryConfig,
        notifications, runtime,
        storage::{OutboxState, StorageLimits},
    };
    use parking_lot::RwLock;
    use std::{
        path::PathBuf,
        sync::{
            atomic::{AtomicU64, Ordering},
            Arc,
        },
        time::Duration,
    };
    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct Root(PathBuf);
    impl Root {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "bacm-notification-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            if self.0.starts_with(std::env::temp_dir())
                && self.0.file_name().is_some_and(|name| {
                    name.to_string_lossy()
                        .starts_with("bacm-notification-test-")
                })
            {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
    fn current(id: &str, symbol: &str, grade: Grade, now: i64) -> Event {
        let mut value = event(grade);
        value.id = id.into();
        value.detection.symbol = symbol.into();
        value.opened_at_ms = now - 45_000;
        value.updated_at_ms = now;
        value.detection.timestamp_ms = now;
        value
    }
    async fn start(
        db: Db,
        now: i64,
    ) -> (
        tokio::sync::watch::Sender<bool>,
        tokio::task::JoinHandle<()>,
    ) {
        let resources = db.call(|s| s.resource_snapshot()).await.unwrap();
        let config = Config::from_lookup(|_| None).unwrap();
        let summary = Arc::new(RwLock::new(runtime::initial_summary(
            &config, resources, "dry_run",
        )));
        let (stop, rx) = tokio::sync::watch::channel(false);
        let task = tokio::spawn(notifications::run(
            db,
            DeliveryConfig::from_env(false),
            summary,
            now - 120_000,
            rx,
        ));
        (stop, task)
    }
    async fn state(db: &Db, id: &str) -> String {
        let id = id.to_owned();
        db.call(move |s| {
            Ok(s.recent_events(100, None)?
                .into_iter()
                .find(|event| event.id == id)
                .unwrap()
                .notification_state)
        })
        .await
        .unwrap()
    }
    async fn wait_for(db: &Db, id: &str, expected: &str) {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(1200);
        while tokio::time::Instant::now() < deadline {
            if state(db, id).await == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    #[tokio::test]
    async fn exhausted_a_budget_cannot_block_a_fresh_s_alert() {
        let root = Root::new();
        let db = Db::open(
            root.0.clone(),
            StorageLimits {
                external_reserve_bytes: 0,
                host_free_floor_bytes: 0,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let now = now_ms();
        db.call(move |s| {
            for index in 0..12 {
                let old = current(
                    &format!("old-{index}"),
                    &format!("OLD{index}USDT"),
                    Grade::A,
                    now,
                );
                s.put_event(&old)?;
                s.enqueue(&old, now)?;
                let claim = s.claim(now)?.unwrap();
                s.finish(
                    claim.id,
                    OutboxState::Delivered,
                    Some(&format!("{}", 1000 + index)),
                    "delivery_confirmed",
                    now,
                )?;
            }
            for value in [
                current("waiting-a", "AUSDT", Grade::A, now),
                current("fresh-s", "SUSDT", Grade::S, now),
            ] {
                s.put_event(&value)?;
                s.enqueue(&value, now - 31_000)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let (stop, task) = start(db.clone(), now).await;
        wait_for(&db, "fresh-s", "simulated").await;
        stop.send(true).unwrap();
        task.await.unwrap();
        assert_eq!(state(&db, "fresh-s").await, "simulated");
        assert_eq!(state(&db, "waiting-a").await, "pending");
    }

    #[tokio::test]
    async fn legacy_a_queue_is_rejected_without_sending_or_grouping() {
        let root = Root::new();
        let db = Db::open(
            root.0.clone(),
            StorageLimits {
                external_reserve_bytes: 0,
                host_free_floor_bytes: 0,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let now = now_ms();
        db.call(move |s| {
            for (id, symbol, age, direction) in [
                ("first", "FIRSTUSDT", 31_000, "up"),
                ("same-group", "SECONDUSDT", 5_000, "up"),
                ("other-group", "OTHERUSDT", 5_000, "down"),
            ] {
                let mut value = current(id, symbol, Grade::A, now);
                value.detection.direction = direction.into();
                s.put_event(&value)?;
                s.enqueue(&value, now - age)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let (stop, task) = start(db.clone(), now).await;
        wait_for(&db, "first", "failed").await;
        stop.send(true).unwrap();
        task.await.unwrap();
        assert_eq!(state(&db, "first").await, "failed");
        assert_eq!(state(&db, "same-group").await, "pending");
        assert_eq!(state(&db, "other-group").await, "pending");
    }

    #[tokio::test]
    async fn a_is_rejected_while_s_summary_waits_five_minutes() {
        let root = Root::new();
        let db = Db::open(
            root.0.clone(),
            StorageLimits {
                external_reserve_bytes: 0,
                host_free_floor_bytes: 0,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let now = now_ms();
        db.call(move |store| {
            for index in 0..6 {
                let value = current(
                    &format!("old-s-{index}"),
                    &format!("OLDS{index}USDT"),
                    Grade::S,
                    now,
                );
                store.put_event(&value)?;
                store.enqueue(&value, now)?;
                let item = store.claim(now)?.unwrap();
                store.finish(
                    item.id,
                    OutboxState::Delivered,
                    Some(&format!("{}", 2000 + index)),
                    "delivery_confirmed",
                    now,
                )?;
            }
            for value in [
                current("limited-s", "LIMITEDSUSDT", Grade::S, now),
                current("independent-a", "AFREEUSDT", Grade::A, now),
            ] {
                store.put_event(&value)?;
                store.enqueue(&value, now - 31_000)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let (stop, task) = start(db.clone(), now).await;
        wait_for(&db, "independent-a", "failed").await;
        stop.send(true).unwrap();
        task.await.unwrap();
        assert_eq!(state(&db, "independent-a").await, "failed");
        assert_eq!(state(&db, "limited-s").await, "pending");
    }

    #[tokio::test]
    async fn due_s_summary_claims_at_most_ten_after_five_minutes() {
        let root = Root::new();
        let db = Db::open(
            root.0.clone(),
            StorageLimits {
                external_reserve_bytes: 0,
                host_free_floor_bytes: 0,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let now = now_ms();
        db.call(move |store| {
            for index in 0..6 {
                let value = current(
                    &format!("previous-s-{index}"),
                    &format!("PREVS{index}USDT"),
                    Grade::S,
                    now - 301_000,
                );
                store.put_event(&value)?;
                store.enqueue(&value, now - 301_000)?;
                let item = store.claim(now - 301_000)?.unwrap();
                store.finish(
                    item.id,
                    OutboxState::Delivered,
                    Some(&format!("{}", 3000 + index)),
                    "delivery_confirmed",
                    now - 301_000,
                )?;
            }
            for index in 0..11 {
                let value = current(
                    &format!("summary-{index}"),
                    &format!("SUM{index}USDT"),
                    Grade::S,
                    now,
                );
                store.put_event(&value)?;
                store.enqueue(&value, now)?;
            }
            Ok(())
        })
        .await
        .unwrap();
        let (stop, task) = start(db.clone(), now).await;
        wait_for(&db, "summary-9", "simulated").await;
        stop.send(true).unwrap();
        task.await.unwrap();
        let simulated = db
            .call(|store| {
                Ok(store
                    .last_deliveries(100)?
                    .iter()
                    .filter(|record| record.state == "simulated")
                    .count())
            })
            .await
            .unwrap();
        assert_eq!(simulated, 10);
        assert_eq!(state(&db, "summary-10").await, "pending");
    }
}
