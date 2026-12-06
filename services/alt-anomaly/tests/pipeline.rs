//! Offline cross-module verification: real decisions, SQLite state and the real
//! dry-run delivery adapter. No external service or credential is accessed.
use bacm_anomaly::{
    collector::{MarketMessage, SymbolMeta},
    core::{Core, Effects},
    delivery::DeliveryConfig,
    storage::{OutboxState, StorageLimits, Store},
    types::{Bar, Event, Grade},
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const NOW: i64 = 1_700_000_100_000;
static NEXT: AtomicU64 = AtomicU64::new(1);

struct TemporaryRoot(PathBuf);
impl TemporaryRoot {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "bacm-pipeline-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TemporaryRoot {
    fn drop(&mut self) {
        // The uniquely created test directory is the only cleanup target.
        if self.0.parent() == Some(std::env::temp_dir().as_path())
            && self
                .0
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("bacm-pipeline-"))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn limits() -> StorageLimits {
    StorageLimits {
        external_reserve_bytes: 0,
        host_free_floor_bytes: 0,
        ..StorageLimits::default()
    }
}

fn bar(symbol: &str, at: i64, amount: f64, price: f64, net: f64, historical: bool) -> Bar {
    let close = 100.0 * (1.0 + price / 100.0);
    Bar {
        symbol: symbol.into(),
        open_time_ms: at,
        period_sec: 60,
        open: 100.0,
        high: close.max(100.0) + 0.01,
        low: close.min(100.0) - 0.01,
        close,
        quote_volume: amount,
        taker_buy_quote: amount * (1.0 + net) / 2.0,
        trades: 100,
        complete: true,
        historical,
        gap: false,
    }
}

fn seeded(store: &mut Store, symbols: &[&str]) -> Core {
    let mut core = Core::new(NOW, 10);
    core.ingest(MarketMessage::Universe(
        symbols
            .iter()
            .map(|symbol| SymbolMeta {
                symbol: (*symbol).into(),
                onboard_ms: 0,
            })
            .collect(),
    ));
    for symbol in symbols {
        core.ingest(MarketMessage::Ticker {
            symbol: (*symbol).into(),
            volume: 10_000_000.0,
        });
        let mut batch = Vec::new();
        for i in 0..120 {
            let effects = core.ingest(MarketMessage::Bar(bar(
                symbol,
                NOW - (120 - i) * 60_000,
                10_000.0,
                0.05,
                0.0,
                true,
            )));
            assert!(
                effects.events.is_empty(),
                "historical replay must not create event/outbox effects"
            );
            batch.extend(effects.bars);
        }
        store.put_bars(&batch).unwrap();
        core.ingest(MarketMessage::BootstrapDone((*symbol).into()));
    }
    assert_eq!(store.pending_count().unwrap(), 0);
    core
}

fn persist(store: &mut Store, effects: Effects) -> Vec<Event> {
    let persisted = effects
        .bars
        .into_iter()
        .filter(|bar| bar.period_sec != 15)
        .collect::<Vec<_>>();
    if !persisted.is_empty() {
        store.put_bars(&persisted).unwrap();
    }
    for event in &effects.events {
        store.put_event(event).unwrap();
        if !event.closed {
            store.enqueue(event, event.updated_at_ms).unwrap();
        }
    }
    effects.events
}

async fn finish_simulated(store: &mut Store, now: i64) -> usize {
    let delivery = DeliveryConfig::from_env(false);
    assert_eq!(delivery.mode(), "dry_run");
    let mut count = 0;
    while let Some(item) = store.claim(now).unwrap() {
        let result = delivery.send(&[item.event]).await;
        assert_eq!(result.state, OutboxState::Simulated);
        assert!(result.message_id.is_none());
        store
            .finish(
                item.id,
                result.state,
                result.message_id.as_deref(),
                &result.reason,
                now,
            )
            .unwrap();
        count += 1;
    }
    count
}

#[tokio::test]
async fn all_grades_reach_storage_but_only_s_enters_simulated_delivery() {
    let root = TemporaryRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let mut core = seeded(
        &mut store,
        &["CDEMOUSDT", "BDEMOUSDT", "ADEMOUSDT", "SDEMOUSDT"],
    );
    let samples = [
        ("CDEMOUSDT", 30_000.0, 0.05, 0.21, Grade::C),
        ("BDEMOUSDT", 40_000.0, 0.25, 0.30, Grade::B),
        ("ADEMOUSDT", 110_000.0, 0.5, 0.4, Grade::A),
        ("SDEMOUSDT", 310_000.0, 1.3, 0.4, Grade::S),
    ];
    for (symbol, amount, price, net, grade) in samples {
        let events = persist(
            &mut store,
            core.ingest(MarketMessage::Bar(bar(
                symbol, NOW, amount, price, net, false,
            ))),
        );
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].detection.grade, grade);
    }
    assert_eq!(store.recent_events(10, None).unwrap().len(), 4);
    assert_eq!(store.pending_count().unwrap(), 1);
    assert_eq!(finish_simulated(&mut store, NOW + 60_000).await, 1);
    for event in store.recent_events(10, None).unwrap() {
        assert!(event.message_id.is_none());
        assert_eq!(
            event.notification_state,
            if event.peak_grade == Grade::S {
                "simulated"
            } else {
                "suppressed"
            }
        );
    }
    drop(store);
    let mut restored = Store::open(&root.0, limits()).unwrap();
    for event in restored.recent_events(10, None).unwrap() {
        assert!(
            !restored.enqueue(&event, NOW + 120_000).unwrap(),
            "same event/grade cannot queue after restart"
        );
    }
    assert!(restored.claim(NOW + 120_000).unwrap().is_none());
}

#[tokio::test]
async fn a_to_s_upgrade_has_one_new_key_and_same_event_after_restart() {
    let root = TemporaryRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let mut core = seeded(&mut store, &["XYZUSDT"]);
    let first = persist(
        &mut store,
        core.ingest(MarketMessage::Bar(bar(
            "XYZUSDT", NOW, 110_000.0, 0.5, 0.4, false,
        ))),
    )
    .remove(0);
    assert_eq!(finish_simulated(&mut store, NOW + 60_000).await, 0);
    let upgraded = persist(
        &mut store,
        core.ingest(MarketMessage::Bar(bar(
            "XYZUSDT",
            NOW + 60_000,
            310_000.0,
            1.3,
            0.4,
            false,
        ))),
    )
    .remove(0);
    assert_eq!(upgraded.id, first.id);
    assert_eq!(upgraded.peak_grade, Grade::S);
    assert_eq!(finish_simulated(&mut store, NOW + 120_000).await, 1);
    assert_eq!(store.last_deliveries(10).unwrap().len(), 1);
    drop(store);
    let mut store = Store::open(&root.0, limits()).unwrap();
    let restored = store.recent_events(10, None).unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].peak_grade, Grade::S);
    assert!(!store.enqueue(&restored[0], NOW + 120_000).unwrap());
    assert_eq!(store.pending_count().unwrap(), 0);
    assert_eq!(store.last_deliveries(10).unwrap().len(), 1);
}

#[test]
fn restart_during_real_decision_delivery_is_unknown_and_never_reclaimed() {
    let root = TemporaryRoot::new();
    let mut store = Store::open(&root.0, limits()).unwrap();
    let mut core = seeded(&mut store, &["XYZUSDT"]);
    let event = persist(
        &mut store,
        core.ingest(MarketMessage::Bar(bar(
            "XYZUSDT", NOW, 310_000.0, 1.3, 0.4, false,
        ))),
    )
    .remove(0);
    assert!(store.claim(NOW + 60_000).unwrap().is_some());
    drop(store);
    let mut store = Store::open(&root.0, limits()).unwrap();
    assert!(store.claim(NOW + 120_000).unwrap().is_none());
    let restored = store.recent_events(1, None).unwrap().remove(0);
    assert_eq!(restored.notification_state, "unknown");
    assert_eq!(restored.id, event.id);
    assert!(!store.enqueue(&restored, NOW + 120_000).unwrap());
    let still_active = persist(
        &mut store,
        core.ingest(MarketMessage::Bar(bar(
            "XYZUSDT",
            NOW + 60_000,
            120_000.0,
            0.5,
            0.4,
            false,
        ))),
    );
    assert_eq!(still_active[0].id, event.id);
    assert!(store.claim(NOW + 120_000).unwrap().is_none());
    assert_eq!(
        store.recent_events(1, None).unwrap()[0].notification_state,
        "unknown"
    );
}
