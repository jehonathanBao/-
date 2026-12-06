//! Independent public BTC orderbook observations. Never executes exchange orders.
pub mod collector;
pub mod delivery;
pub mod engine;
pub mod model;
pub mod store;

use crate::alerts::discord_delivery::{DiscordDeliveryError, DiscordDeliveryReceipt};
use engine::Engine;
use parking_lot::RwLock;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use store::WallStore;

const STALE_MS: i64 = 3_000;

#[derive(Clone)]
pub struct Settings {
    pub enabled: bool,
    pub dry_run: bool,
    pub discord_enabled: bool,
    webhook: Option<String>,
}

impl Settings {
    pub fn from_env(sqlite_enabled: bool) -> Self {
        Self::from_lookup(sqlite_enabled, |name| std::env::var(name).ok())
    }

    pub fn from_lookup(sqlite_enabled: bool, lookup: impl Fn(&str) -> Option<String>) -> Self {
        let flag = |key: &str, default: bool| match lookup(key).as_deref() {
            Some("true" | "1") => true,
            Some("false" | "0") => false,
            _ => default,
        };
        Self {
            enabled: sqlite_enabled && flag("BTC_ORDERBOOK_WALL_ENABLED", false),
            dry_run: flag("BTC_ORDERBOOK_WALL_DRY_RUN", true) || flag("DRY_RUN", true),
            discord_enabled: flag("BTC_ORDERBOOK_WALL_DISCORD_ENABLED", false),
            webhook: lookup("BTC_ORDERBOOK_WALL_DISCORD_WEBHOOK_URL")
                .filter(|s| !s.trim().is_empty()),
        }
    }

    pub fn notification_status(&self) -> &'static str {
        if !self.enabled || !self.discord_enabled {
            "disabled"
        } else if self.dry_run {
            "dry_run"
        } else if self.webhook.is_none() {
            "unconfigured"
        } else {
            "enabled"
        }
    }

    fn can_send(&self) -> bool {
        self.notification_status() == "enabled"
    }
}

#[derive(Clone)]
pub struct WallService {
    inner: Arc<Inner>,
}

struct Inner {
    settings: Settings,
    path: PathBuf,
    started: AtomicBool,
    delivery_failed: AtomicBool,
    projection_pending: AtomicBool,
    store: RwLock<Option<Arc<WallStore>>>,
    published: RwLock<Published>,
    #[cfg(test)]
    transport_build_hook: parking_lot::Mutex<Option<Box<dyn FnMut() -> anyhow::Result<()> + Send>>>,
    #[cfg(test)]
    session_hook: parking_lot::Mutex<
        Option<
            Box<
                dyn FnMut(
                        &collector::Transport,
                    )
                        -> futures_util::future::BoxFuture<'static, anyhow::Result<()>>
                    + Send,
            >,
        >,
    >,
    #[cfg(test)]
    transport_drop_probe: RwLock<Option<Arc<std::sync::atomic::AtomicUsize>>>,
}

struct Published {
    view: Value,
    engine: Engine,
    ready: bool,
}

impl WallService {
    pub fn new(settings: Settings, path: PathBuf) -> Self {
        let view = initial_view(&settings);
        Self {
            inner: Arc::new(Inner {
                settings,
                path,
                started: AtomicBool::new(false),
                delivery_failed: AtomicBool::new(false),
                projection_pending: AtomicBool::new(false),
                store: RwLock::new(None),
                published: RwLock::new(Published {
                    view,
                    engine: Engine::default(),
                    ready: false,
                }),
                #[cfg(test)]
                transport_build_hook: parking_lot::Mutex::new(None),
                #[cfg(test)]
                session_hook: parking_lot::Mutex::new(None),
                #[cfg(test)]
                transport_drop_probe: RwLock::new(None),
            }),
        }
    }

    pub fn start(&self) -> Option<tokio::task::JoinHandle<()>> {
        if !self.inner.settings.enabled || self.inner.started.swap(true, Ordering::SeqCst) {
            return None;
        }
        let service = self.clone();
        Some(tokio::spawn(async move {
            // Both children are futures owned by this task; aborting it cannot orphan a sender.
            tokio::join!(service.collect_forever(), service.deliver_forever());
        }))
    }

    pub async fn read(&self, limit: usize) -> anyhow::Result<Value> {
        anyhow::ensure!((1..=100).contains(&limit), "invalid_limit");
        let store = self.inner.store.read().clone();
        let events = if let Some(store) = store {
            tokio::task::spawn_blocking(move || store.recent(limit)).await??
        } else {
            Vec::new()
        };
        // The blocking queue / SQLite read can cross a freshness or sync boundary.
        let mut view = self.current_view(now_ms());
        view["recentEvents"] = json!(events);
        Ok(view)
    }

    fn current_view(&self, now: i64) -> Value {
        let mut view = self.inner.published.read().view.clone();
        view["asOfMs"] = json!(now);
        revalidate_view(&mut view, now);
        if self.inner.delivery_failed.load(Ordering::SeqCst) {
            mark_storage_failure(&mut view);
        }
        view
    }

    fn publish(&self, engine: &Engine, error: Option<&str>) {
        self.publish_state(engine, error, None);
    }

    fn publish_state(&self, engine: &Engine, error: Option<&str>, readiness: Option<bool>) {
        let owned_engine = engine.clone();
        let mut published = self.inner.published.write();
        if let Some(ready) = readiness {
            published.ready = ready;
        }
        let now = now_ms();
        let status = engine.status(now);
        let source = if published.ready {
            status.status.as_str()
        } else {
            "syncing"
        };
        let mut value = initial_view(&self.inner.settings);
        value["sourceStatus"] = json!(source);
        value["status"] = json!(if !self.inner.settings.enabled {
            "disabled"
        } else if error == Some("storage_unavailable") {
            "storage_unavailable"
        } else if source == "live" && !status.full_band_covered {
            "live_partial"
        } else {
            source
        });
        value["sourceAsOfMs"] = json!(status.as_of_ms);
        value["midPrice"] = json!(if published.ready { status.mid } else { None });
        value["coverage"] = json!({"bidPct":if published.ready { status.bid_coverage_pct } else { None },
            "askPct":if published.ready { status.ask_coverage_pct } else { None },
            "fullBandCovered":published.ready && status.full_band_covered});
        value["updateCount"] = json!(status.update_count);
        let mut walls = engine.views(now);
        if !published.ready {
            for wall in &mut walls {
                wall.status = "unknown".into();
            }
        }
        value["walls"] = json!(walls);
        value["errorCode"] = json!(error);
        if self.inner.delivery_failed.load(Ordering::SeqCst) {
            mark_storage_failure(&mut value);
        }
        published.engine = owned_engine;
        published.view = value;
    }

    async fn initialize_store(&self) -> anyhow::Result<(Arc<WallStore>, Engine)> {
        let path = self.inner.path.clone();
        let (store, engine) = tokio::task::spawn_blocking(move || -> anyhow::Result<_> {
            if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)?;
            }
            let store = WallStore::open(&path)?;
            let mut engine = match store.checkpoint()? {
                Some(value) => Engine::restore(&value)?,
                None => Engine::default(),
            };
            engine.reset_sync();
            Ok((Arc::new(store), engine))
        })
        .await??;
        *self.inner.store.write() = Some(store.clone());
        Ok((store, engine))
    }

    async fn collect_forever(&self) {
        // Private to this worker: a replacement worker reloads trust and pools.
        // Only complete success is retained; source/engine state still resets.
        let mut transport = None;
        loop {
            self.begin_sync();
            let (store, mut engine) = match self.initialize_store().await {
                Ok(value) => value,
                Err(_) => {
                    self.publish(&Engine::default(), Some("storage_unavailable"));
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    continue;
                }
            };
            self.publish(&engine, None);
            let outcome = async {
                if transport.is_none() {
                    transport = Some(collector::Transport::build(self.clone()).await?);
                }
                let transport = transport
                    .as_ref()
                    .ok_or_else(|| anyhow::anyhow!("depth_connect_failed"))?;
                collector::run_session(self, &store, &mut engine, transport).await
            }
            .await;
            self.begin_sync();
            engine.reset_sync();
            let error_code = safe_source_error(outcome.as_ref().err());
            self.publish(&engine, Some(error_code));
            // No raw transport error: reqwest/tungstenite errors can contain URLs or frames.
            tracing::info!(error_code, "btc_wall public depth resynchronizing");
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    async fn apply(
        &self,
        store: &Arc<WallStore>,
        engine: &mut Engine,
        frame: &Value,
        emit: bool,
    ) -> anyhow::Result<()> {
        let now = now_ms();
        let mut next = engine.clone();
        let events = next.apply_update(frame, now, emit)?;
        let checkpoint = next.checkpoint()?;
        if checkpoint != engine.checkpoint()? || !events.is_empty() {
            let store = store.clone();
            let events = events
                .into_iter()
                .map(serde_json::to_value)
                .collect::<Result<Vec<_>, _>>()?;
            let enqueue = self.inner.settings.can_send()
                && !self.inner.delivery_failed.load(Ordering::SeqCst);
            // Close the commit-before-publication window for old AND new rows.
            // No publication lock is held across persistence. Failure/cancellation
            // stays fail-closed until a new session explicitly begins syncing.
            self.inner.projection_pending.store(true, Ordering::SeqCst);
            let result = tokio::task::spawn_blocking(move || {
                store.commit(&checkpoint, &events, enqueue, now)
            })
            .await;
            if !matches!(result, Ok(Ok(()))) {
                anyhow::bail!("storage_unavailable");
            }
        }
        *engine = next;
        self.publish(engine, None);
        self.inner.projection_pending.store(false, Ordering::SeqCst);
        Ok(())
    }

    async fn deliver_forever(&self) {
        let mut timer = tokio::time::interval(Duration::from_millis(500));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_prune = 0_i64;
        loop {
            timer.tick().await;
            let store = self.inner.store.read().clone();
            let Some(store) = store else {
                continue;
            };
            let now = now_ms();
            if now.saturating_sub(last_prune) >= 3_600_000 {
                let copy = store.clone();
                if matches!(
                    tokio::task::spawn_blocking(move || copy.prune(now - 7 * 86_400_000)).await,
                    Ok(Ok(()))
                ) {
                    last_prune = now;
                }
            }
            let pending = match self.claim_pending(&store).await {
                Ok(events) => events,
                _ => {
                    self.storage_failure();
                    continue;
                }
            };
            for event in pending {
                let Some((outgoing, transient)) = self.prepare_delivery(&event, now_ms()) else {
                    continue;
                };
                let event_id = event["eventId"].as_str().unwrap_or_default().to_owned();
                if event_id.is_empty() {
                    continue;
                }
                let result = delivery::send(
                    self.inner.settings.webhook.as_deref().unwrap_or_default(),
                    &outgoing,
                    transient,
                    false,
                )
                .await;
                if !self.record_delivery_result(&store, &event_id, result).await {
                    break;
                }
            }
        }
    }

    fn storage_failure(&self) {
        // An uncertain persisted send outcome requires process-level recovery;
        // fresh market frames must never clear this latch.
        self.inner.delivery_failed.store(true, Ordering::SeqCst);
        mark_storage_failure(&mut self.inner.published.write().view);
        tracing::warn!("btc_wall storage unavailable");
    }

    fn begin_sync(&self) {
        let mut published = self.inner.published.write();
        published.ready = false;
        self.inner.projection_pending.store(false, Ordering::SeqCst);
        published.engine.reset_sync();
        published.view["sourceStatus"] = json!("syncing");
        published.view["status"] = json!(if self.inner.settings.enabled {
            "syncing"
        } else {
            "disabled"
        });
        if let Some(walls) = published.view["walls"].as_array_mut() {
            for wall in walls {
                wall["status"] = json!("unknown");
            }
        }
        if self.inner.delivery_failed.load(Ordering::SeqCst) {
            mark_storage_failure(&mut published.view);
        }
    }

    fn finish_bootstrap(&self, engine: &Engine) -> anyhow::Result<()> {
        anyhow::ensure!(
            engine.status(now_ms()).status == "live",
            "depth_bootstrap_not_ready"
        );
        self.publish_state(engine, None, Some(true));
        Ok(())
    }

    fn prepare_delivery(&self, event: &Value, now: i64) -> Option<(Value, bool)> {
        if !self.delivery_ready(now) {
            return None;
        }
        let published = self.inner.published.read();
        if !published.ready
            || self.inner.delivery_failed.load(Ordering::SeqCst)
            || self.inner.projection_pending.load(Ordering::SeqCst)
        {
            return None;
        }
        let wall = event["wallId"]
            .as_str()
            .and_then(|id| published.engine.view_by_id(id, now));
        let mut view = published.view.clone();
        revalidate_view(&mut view, now);
        // Delivery uses an exact lifecycle lookup, never the public top-100 list.
        view["walls"] = json!(wall.iter().collect::<Vec<_>>());
        let transient = delivery_disposition(&view, event, now)?;
        let mut outgoing = event.clone();
        if let Some(wall) = wall.filter(|wall| wall.status != "unknown") {
            outgoing["currentQuantityBtc"] = json!(wall.quantity_btc);
            outgoing["currentObservedAtMs"] = json!(wall.last_seen_ms);
            // last_seen_ms is an observation time, not proof of the exact end.
            // The formatter uses durable endedAtMs / disappearance event time.
        }
        Some((outgoing, transient))
    }

    fn delivery_ready(&self, now: i64) -> bool {
        if !self.inner.settings.can_send()
            || self.inner.delivery_failed.load(Ordering::SeqCst)
            || self.inner.projection_pending.load(Ordering::SeqCst)
        {
            return false;
        }
        let published = self.inner.published.read();
        published.ready
            && published.engine.status(now).status == "live"
            && published.view["sourceStatus"] == "live"
            && published.view["status"] != "storage_unavailable"
    }

    async fn claim_pending(&self, store: &Arc<WallStore>) -> anyhow::Result<Vec<Value>> {
        let copy = store.clone();
        let service = self.clone();
        tokio::task::spawn_blocking(move || {
            // Recheck after waiting for a blocking worker, before charging attempts.
            let now = now_ms();
            if !service.delivery_ready(now) {
                return copy.pending(now, 0);
            }
            // Store -> brief publication read is the sole nested lock order.
            // apply/read never hold publication locks while awaiting this store.
            copy.pending_if(now, 1, |event| {
                service.prepare_delivery(event, now_ms()).is_some()
            })
        })
        .await?
    }

    async fn record_delivery_result(
        &self,
        store: &Arc<WallStore>,
        event_id: &str,
        result: Result<DiscordDeliveryReceipt, DiscordDeliveryError>,
    ) -> bool {
        let (status, message, error) = match result {
            Ok(receipt) => ("sent", Some(receipt.message_id), None),
            Err(error) => (
                if error.queue_retryable() {
                    "retry"
                } else {
                    "failed"
                },
                None,
                Some(error.to_string()),
            ),
        };
        let copy = store.clone();
        let event_id = event_id.to_owned();
        let persisted = matches!(
            tokio::task::spawn_blocking(move || copy.finish(
                &event_id,
                status,
                message.as_deref(),
                error.as_deref(),
                now_ms()
            ))
            .await,
            Ok(Ok(()))
        );
        if !persisted {
            self.storage_failure();
        }
        persisted
    }
}

fn mark_storage_failure(view: &mut Value) {
    view["status"] = json!("storage_unavailable");
    view["errorCode"] = json!("storage_unavailable");
}

fn safe_source_error(error: Option<&anyhow::Error>) -> &'static str {
    // Exact literals only: never return a prefix match or transport-owned text.
    const ALLOWED: &[&str] = &[
        "storage_unavailable",
        "depth_bootstrap_not_ready",
        "depth_buffer_full",
        "depth_closed",
        "depth_connect_failed",
        "depth_connect_timeout",
        "depth_frame_too_large",
        "depth_invalid_json",
        "depth_invalid_snapshot",
        "depth_invalid_type",
        "depth_ping_failed",
        "depth_ping_timeout",
        "depth_stale",
        "depth_transport_failed",
        "snapshot_body_failed",
        "snapshot_client_failed",
        "snapshot_http_failed",
        "snapshot_invalid_json",
        "snapshot_request_failed",
        "snapshot_too_large",
        "btc_wall_checkpoint_failed",
        "btc_wall_crossed_book",
        "btc_wall_empty_book",
        "btc_wall_invalid_checkpoint",
        "btc_wall_invalid_decimal",
        "btc_wall_decimal_overflow",
        "btc_wall_invalid_level",
        "btc_wall_invalid_levels",
        "btc_wall_invalid_market",
        "btc_wall_invalid_sequence",
        "btc_wall_invalid_symbol",
        "btc_wall_invalid_timestamp",
        "btc_wall_level_limit",
        "btc_wall_sequence_gap",
        "btc_wall_snapshot_alignment",
        "btc_wall_snapshot_required",
        "btc_wall_stale_or_clock",
        "btc_wall_unknown_best",
    ];
    let message = error.map(ToString::to_string);
    ALLOWED
        .iter()
        .copied()
        .find(|code| Some(*code) == message.as_deref())
        .unwrap_or("depth_resynchronizing")
}

fn initial_view(settings: &Settings) -> Value {
    json!({"symbol":"BTCUSDT","exchange":"binance","market":"usd_m_perpetual","enabled":settings.enabled,"readOnly":true,"executionEnabled":false,"thresholdBtc":1000,"bandPct":2,"status":if settings.enabled {"syncing"}else{"disabled"},"sourceStatus":"syncing","asOfMs":now_ms(),"sourceAsOfMs":null,"midPrice":null,"coverage":{"bidPct":null,"askPct":null,"fullBandCovered":false},"notification":{"status":settings.notification_status()},"walls":[],"recentEvents":[],"updateCount":0,"errorCode":null})
}

fn revalidate_view(view: &mut Value, now: i64) {
    let fresh = view["sourceAsOfMs"]
        .as_i64()
        .is_some_and(|at| at <= now && now.saturating_sub(at) <= STALE_MS);
    if !fresh && view["sourceStatus"] == "live" {
        view["sourceStatus"] = json!("stale");
        if view["status"] != "storage_unavailable" {
            view["status"] = json!("stale");
        }
        if let Some(walls) = view["walls"].as_array_mut() {
            for wall in walls {
                wall["status"] = json!("unknown");
            }
        }
    }
}

fn delivery_disposition(view: &Value, event: &Value, now: i64) -> Option<bool> {
    if view["sourceStatus"] != "live" || view["status"] == "storage_unavailable" {
        return None;
    }
    let at = event["observedAtMs"].as_i64()?;
    if at > now || now.saturating_sub(at) >= 60_000 {
        return None;
    }
    if event["transient"] == true {
        let ended = event["endedAtMs"].as_i64()?;
        return (ended >= at && ended <= now).then_some(true);
    }
    let wall = view["walls"]
        .as_array()?
        .iter()
        .find(|wall| wall["wallId"] == event["wallId"])?;
    let distance = wall["distancePct"].as_f64()?;
    if !distance.is_finite() || distance <= 0.0 || distance > 2.0 {
        return None;
    }
    match wall["status"].as_str()? {
        "active" => Some(false),
        "removed" if wall["quantityBtc"].as_f64() == Some(0.0) => Some(true),
        _ => None,
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_disabled_and_global_dry_run_vetoes_delivery() {
        let settings = Settings::from_lookup(true, |_| None);
        assert!(!settings.enabled);
        assert!(!settings.can_send());
        let settings = Settings::from_lookup(true, |key| {
            Some(
                match key {
                    "BTC_ORDERBOOK_WALL_ENABLED" | "BTC_ORDERBOOK_WALL_DISCORD_ENABLED" => "true",
                    "BTC_ORDERBOOK_WALL_DRY_RUN" => "false",
                    "DRY_RUN" => "true",
                    "BTC_ORDERBOOK_WALL_DISCORD_WEBHOOK_URL" => "configured-in-test",
                    _ => return None,
                }
                .into(),
            )
        });
        assert_eq!(settings.notification_status(), "dry_run");
    }

    #[test]
    fn stale_view_retains_source_timestamp_but_invalidates_current_walls() {
        let mut view = json!({"status":"live_partial","sourceStatus":"live","sourceAsOfMs":1000,"walls":[{"status":"active"}]});
        revalidate_view(&mut view, 4001);
        assert_eq!(view["status"], "stale");
        assert_eq!(view["sourceAsOfMs"], 1000);
        assert_eq!(view["walls"][0]["status"], "unknown");
    }

    #[test]
    fn delivery_requires_fresh_known_in_band_wall_and_marks_explicit_zero_transient() {
        let event = json!({"wallId":"a","observedAtMs":1000});
        let mut view = json!({"status":"live_partial","sourceStatus":"live","walls":[{"wallId":"a","distancePct":1.5,"quantityBtc":1001,"status":"active"}]});
        assert_eq!(delivery_disposition(&view, &event, 1001), Some(false));
        view["walls"][0]["status"] = json!("removed");
        view["walls"][0]["quantityBtc"] = json!(0);
        assert_eq!(delivery_disposition(&view, &event, 1001), Some(true));
        assert_eq!(delivery_disposition(&view, &event, 61000), None);
        view["sourceStatus"] = json!("stale");
        assert_eq!(delivery_disposition(&view, &event, 1001), None);
    }

    #[test]
    fn delivery_storage_failure_stays_visible_after_collector_publishes() {
        let service = WallService::new(
            Settings::from_lookup(true, |_| None),
            PathBuf::from(":memory:"),
        );
        service.storage_failure();
        service.publish(&Engine::default(), None);
        assert_eq!(
            service.current_view(now_ms())["status"],
            "storage_unavailable"
        );
    }

    #[test]
    fn coalesced_ended_event_does_not_require_a_current_wall_identity() {
        let event = json!({"wallId":"a","observedAtMs":1000,"transient":true,"endedAtMs":1200});
        let view = json!({"status":"live_partial","sourceStatus":"live","walls":[]});
        assert_eq!(delivery_disposition(&view, &event, 1300), Some(true));
    }

    fn sending_service() -> WallService {
        WallService::new(
            Settings::from_lookup(true, |key| {
                Some(
                    match key {
                        "BTC_ORDERBOOK_WALL_ENABLED" | "BTC_ORDERBOOK_WALL_DISCORD_ENABLED" => {
                            "true"
                        }
                        "BTC_ORDERBOOK_WALL_DRY_RUN" | "DRY_RUN" => "false",
                        "BTC_ORDERBOOK_WALL_DISCORD_WEBHOOK_URL" => "never-used-by-tests",
                        _ => return None,
                    }
                    .into(),
                )
            }),
            PathBuf::from(":memory:"),
        )
    }

    fn snapshot() -> Value {
        json!({"lastUpdateId":100,"bids":[["99900","10"],["98000","10"]],
            "asks":[["100100","10"],["102000","10"]]})
    }

    fn frame(id: u64, at: i64, bids: Value) -> Value {
        json!({"s":"BTCUSDT","e":"depthUpdate","U":id,"u":id,"pu":id-1,"E":at,"b":bids,"a":[]})
    }

    fn aligned_engine(at: i64) -> Engine {
        let mut engine = Engine::default();
        engine.install_snapshot(&snapshot(), at).unwrap();
        engine
            .apply_update(&frame(100, at, json!([])), at, false)
            .unwrap();
        engine
    }

    fn add_wall(engine: &mut Engine, id: u64, at: i64, price: &str, quantity: &str) -> Value {
        serde_json::to_value(
            engine
                .apply_update(&frame(id, at, json!([[price, quantity]])), at, true)
                .unwrap()
                .into_iter()
                .next()
                .unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn bootstrap_apply_keeps_api_and_delivery_non_live_until_explicit_completion() {
        let service = sending_service();
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let at = now_ms();
        let mut engine = Engine::default();
        engine.install_snapshot(&snapshot(), at).unwrap();
        service.begin_sync();
        service
            .apply(
                &store,
                &mut engine,
                &frame(100, at, json!([["99000", "1200"]])),
                false,
            )
            .await
            .unwrap();
        assert_eq!(engine.status(now_ms()).status, "live");
        assert_eq!(service.current_view(now_ms())["sourceStatus"], "syncing");
        assert_eq!(
            service.current_view(now_ms())["walls"][0]["status"],
            "unknown"
        );
        service.finish_bootstrap(&engine).unwrap();
        assert_eq!(service.current_view(now_ms())["sourceStatus"], "live");
        service.begin_sync();
        assert_eq!(service.current_view(now_ms())["sourceStatus"], "syncing");
    }

    #[test]
    fn delivery_lookup_is_not_limited_by_public_top_100_walls() {
        let service = sending_service();
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let bids: Vec<Value> = (0..101)
            .map(|i| json!([(99000 + i).to_string(), "1200"]))
            .collect();
        let events = engine
            .apply_update(&frame(101, at, json!(bids)), at, true)
            .unwrap();
        let public = engine.views(at);
        let excluded = events
            .iter()
            .find(|event| !public.iter().any(|wall| wall.wall_id == event.wall_id))
            .unwrap();
        let event = serde_json::to_value(excluded).unwrap();
        service.finish_bootstrap(&engine).unwrap();
        assert_eq!(
            service.current_view(at)["walls"].as_array().unwrap().len(),
            100
        );
        assert!(service.prepare_delivery(&event, at).is_some());
        let price = event["price"].as_f64().unwrap().to_string();
        engine
            .apply_update(&frame(102, at, json!([[price, "0"]])), at, true)
            .unwrap();
        service.publish(&engine, None);
        assert!(!service.current_view(at)["walls"]
            .as_array()
            .unwrap()
            .iter()
            .any(|wall| wall["wallId"] == event["wallId"]));
        assert!(service.prepare_delivery(&event, at).unwrap().1);
    }

    #[test]
    fn outgoing_history_keeps_event_quantity_and_adds_latest_known_quantity() {
        let service = sending_service();
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let event = add_wall(&mut engine, 101, at, "99000", "1200");
        engine
            .apply_update(&frame(102, at, json!([["99000", "200"]])), at, true)
            .unwrap();
        service.finish_bootstrap(&engine).unwrap();
        let (outgoing, transient) = service.prepare_delivery(&event, at).unwrap();
        assert!(!transient);
        assert_eq!(outgoing["quantityBtc"], 1200.0);
        assert_eq!(outgoing["currentQuantityBtc"], 200.0);
        assert_eq!(outgoing["currentObservedAtMs"], at);
        let payload = delivery::build_payload(&outgoing, transient, true);
        let fields = payload["embeds"][0]["fields"].as_array().unwrap();
        assert!(fields.iter().any(|field| field["name"] == "事件观察时数量"));
        assert!(!fields.iter().any(|field| field["name"] == "当前数量"));
        assert!(event.get("currentQuantityBtc").is_none());
    }

    #[test]
    fn reduced_and_disappeared_history_remains_history_after_positive_update() {
        let service = sending_service();
        let at = now_ms();
        let mut engine = aligned_engine(at);
        add_wall(&mut engine, 101, at, "99000", "1200");
        let reduced = add_wall(&mut engine, 102, at, "99000", "200");
        let disappeared = add_wall(&mut engine, 103, at, "99000", "0");
        engine
            .apply_update(&frame(104, at, json!([["99000", "1300"]])), at, true)
            .unwrap();
        service.finish_bootstrap(&engine).unwrap();
        for event in [reduced, disappeared] {
            let (outgoing, transient) = service.prepare_delivery(&event, at).unwrap();
            assert!(!transient);
            assert_eq!(outgoing["quantityBtc"], event["quantityBtc"]);
            assert_eq!(outgoing["currentQuantityBtc"], 1300.0);
            assert!(event.get("currentQuantityBtc").is_none());
            let payload = delivery::build_payload(&outgoing, transient, true);
            assert!(payload["embeds"][0]["description"]
                .as_str()
                .unwrap()
                .contains("事件观察时"));
        }
    }

    #[tokio::test]
    async fn claims_wait_for_ready_source_and_reserve_only_one_item() {
        let service = sending_service();
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let first = add_wall(&mut engine, 101, at, "99000", "1200");
        let second = add_wall(&mut engine, 102, at, "99001", "1300");
        store
            .commit(&engine.checkpoint().unwrap(), &[first, second], true, at)
            .unwrap();
        assert!(service.claim_pending(&store).await.unwrap().is_empty());
        assert!(store
            .recent(30)
            .unwrap()
            .iter()
            .all(|event| event["attempts"] == 0));
        service.finish_bootstrap(&engine).unwrap();
        assert_eq!(service.claim_pending(&store).await.unwrap().len(), 1);
        assert_eq!(
            store
                .recent(30)
                .unwrap()
                .iter()
                .filter(|event| event["attempts"] == 1)
                .count(),
            1
        );
        service.storage_failure();
        service.publish(&engine, None);
        assert!(service.claim_pending(&store).await.unwrap().is_empty());
    }

    #[test]
    fn history_wait_does_not_hide_a_new_sync_state() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            let service = sending_service();
            let at = now_ms();
            let engine = aligned_engine(at);
            service.finish_bootstrap(&engine).unwrap();
            *service.inner.store.write() = Some(Arc::new(
                WallStore::open(std::path::Path::new(":memory:")).unwrap(),
            ));
            let (entered_tx, entered_rx) = std::sync::mpsc::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            });
            entered_rx.recv().unwrap();
            let read = service.read(30);
            tokio::pin!(read);
            assert!(futures_util::poll!(&mut read).is_pending());
            service.begin_sync();
            service.publish(&Engine::default(), None);
            release_tx.send(()).unwrap();
            let result = read.await.unwrap();
            blocker.await.unwrap();
            assert_eq!(result["sourceStatus"], "syncing");
        });
    }

    #[test]
    fn history_wait_revalidates_source_age_at_response_completion() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            let service = sending_service();
            let source_at = now_ms() - 2500;
            let engine = aligned_engine(source_at);
            service.finish_bootstrap(&engine).unwrap();
            *service.inner.store.write() = Some(Arc::new(
                WallStore::open(std::path::Path::new(":memory:")).unwrap(),
            ));
            let (entered_tx, entered_rx) = std::sync::mpsc::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            });
            entered_rx.recv().unwrap();
            let read = service.read(30);
            tokio::pin!(read);
            assert!(futures_util::poll!(&mut read).is_pending());
            tokio::time::sleep(Duration::from_millis(600)).await;
            release_tx.send(()).unwrap();
            let result = read.await.unwrap();
            blocker.await.unwrap();
            assert_eq!(result["sourceStatus"], "stale");
            assert_eq!(result["sourceAsOfMs"], source_at);
            assert!(result["asOfMs"].as_i64().unwrap() > source_at + STALE_MS);
        });
    }

    #[tokio::test]
    async fn failed_send_completion_latches_and_prevents_later_claims() {
        let service = sending_service();
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let event = add_wall(&mut engine, 101, at, "99000", "1200");
        store
            .commit(&engine.checkpoint().unwrap(), &[event], true, at)
            .unwrap();
        service.finish_bootstrap(&engine).unwrap();
        let receipt = DiscordDeliveryReceipt {
            message_id: "123456789012345678".into(),
            channel_id: "234567890123456789".into(),
            webhook_id: "345678901234567890".into(),
        };
        // A completion for a missing row fails in the real store, without HTTP.
        assert!(
            !service
                .record_delivery_result(&store, "missing-row", Ok(receipt))
                .await
        );
        service.publish(&engine, None);
        assert_eq!(
            service.read(30).await.unwrap()["status"],
            "storage_unavailable"
        );
        assert!(service.claim_pending(&store).await.unwrap().is_empty());
        assert_eq!(store.recent(30).unwrap()[0]["attempts"], 0);
    }

    #[test]
    fn queued_claim_rechecks_readiness_inside_the_blocking_worker() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            let service = sending_service();
            let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
            let at = now_ms();
            let mut engine = aligned_engine(at);
            let event = add_wall(&mut engine, 101, at, "99000", "1200");
            store
                .commit(&engine.checkpoint().unwrap(), &[event], true, at)
                .unwrap();
            service.finish_bootstrap(&engine).unwrap();
            let (entered_tx, entered_rx) = std::sync::mpsc::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            });
            entered_rx.recv().unwrap();
            let claim = service.claim_pending(&store);
            tokio::pin!(claim);
            assert!(futures_util::poll!(&mut claim).is_pending());
            service.begin_sync();
            release_tx.send(()).unwrap();
            let result = claim.await.unwrap();
            blocker.await.unwrap();
            assert!(result.is_empty());
            assert_eq!(store.recent(30).unwrap()[0]["attempts"], 0);
        });
    }

    #[tokio::test]
    async fn malformed_history_returns_safe_503_from_the_real_route() {
        let mut config = crate::config::AppConfig::from_env().unwrap();
        config.sqlite_enabled = false;
        let state = crate::app::AppState::new(config);
        let service = state.btc_orderbook_wall_service();
        let path = std::env::temp_dir().join(format!(
            "btc-wall-controller-test-{}.sqlite",
            uuid::Uuid::new_v4()
        ));
        let store = Arc::new(WallStore::open(&path).unwrap());
        *service.inner.store.write() = Some(store.clone());
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection.execute_batch("DROP TABLE wall_events;").unwrap();
        drop(connection);
        let response = crate::api::btc_orderbook_wall_routes::btc_orderbook_wall_route(
            axum::extract::State(state),
            axum::extract::Query(crate::api::btc_orderbook_wall_routes::WallQuery::default()),
        )
        .await;
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        drop(service);
        drop(store);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        assert_eq!(status, axum::http::StatusCode::SERVICE_UNAVAILABLE);
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(
            value,
            json!({"error":"盘口大单记录暂不可用","readOnly":true,"executionEnabled":false})
        );
    }

    #[tokio::test]
    async fn disconnected_queue_expires_without_reserving_attempts() {
        let service = sending_service();
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let observed = now_ms() - 60_001;
        let mut engine = aligned_engine(observed);
        let event = add_wall(&mut engine, 101, observed, "99000", "1200");
        store
            .commit(&engine.checkpoint().unwrap(), &[event], true, observed)
            .unwrap();
        assert!(service.claim_pending(&store).await.unwrap().is_empty());
        let row = &store.recent(1).unwrap()[0];
        assert_eq!(row["deliveryStatus"], "expired");
        assert_eq!(row["attempts"], 0);
    }

    #[test]
    fn public_source_errors_are_exact_allowlisted_codes_never_raw_text() {
        for code in [
            "btc_wall_sequence_gap",
            "btc_wall_invalid_symbol",
            "depth_connect_timeout",
            "snapshot_http_failed",
            "depth_transport_failed",
            "storage_unavailable",
        ] {
            assert_eq!(safe_source_error(Some(&anyhow::anyhow!(code))), code);
        }
        for raw in [
            "https://example.invalid/secret",
            "btc_wall_sequence_gap\nprivate",
            "depth_connect_failed: secret",
            "btc_wall_unrecognized_secret",
        ] {
            assert_eq!(
                safe_source_error(Some(&anyhow::anyhow!(raw))),
                "depth_resynchronizing"
            );
        }
    }

    #[test]
    fn conditional_claim_skips_ineligible_rows_before_charging_and_bounds_candidates() {
        let store = WallStore::open(std::path::Path::new(":memory:")).unwrap();
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let template = add_wall(&mut engine, 101, at, "99000", "1200");
        let events: Vec<_> = (0..101)
            .map(|i| {
                let mut event = template.clone();
                event["eventId"] = json!(format!("candidate-{i:03}"));
                event
            })
            .collect();
        store.commit("{}", &events, true, at).unwrap();
        let examined = std::cell::Cell::new(0);
        let claimed = store
            .pending_if(at, 1, |event| {
                examined.set(examined.get() + 1);
                event["eventId"] == "candidate-001"
            })
            .unwrap();
        assert_eq!(claimed[0]["eventId"], "candidate-001");
        assert_eq!(claimed[0]["attempts"], 1);
        assert_eq!(examined.get(), 2);
        assert_eq!(store.recent(100).unwrap()[0]["attempts"], 0);
        examined.set(0);
        assert!(store
            .pending_if(at, 100, |_| {
                examined.set(examined.get() + 1);
                false
            })
            .unwrap()
            .is_empty());
        assert_eq!(examined.get(), 100);
        examined.set(0);
        assert!(store
            .pending_if(at + 60_000, 0, |_| {
                examined.set(examined.get() + 1);
                true
            })
            .unwrap()
            .is_empty());
        assert_eq!(examined.get(), 0);
        assert!(store
            .recent(100)
            .unwrap()
            .iter()
            .all(|event| event["deliveryStatus"] == "expired"));
    }

    #[tokio::test]
    async fn missing_and_out_of_range_events_do_not_consume_claim_attempts() {
        let service = sending_service();
        let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let mut far = add_wall(&mut engine, 101, at, "98010", "1200");
        far["eventId"] = json!("a-out-of-range");
        let mut good = add_wall(&mut engine, 102, at, "99000", "1200");
        good["eventId"] = json!("z-eligible");
        let mut missing = good.clone();
        missing["eventId"] = json!("b-missing");
        missing["wallId"] = json!("missing-lifecycle");
        engine
            .apply_update(&frame(103, at, json!([["100000", "10"]])), at, true)
            .unwrap();
        service.finish_bootstrap(&engine).unwrap();
        assert!(service.prepare_delivery(&far, at).is_none());
        store
            .commit(
                &engine.checkpoint().unwrap(),
                &[far, missing, good],
                true,
                at,
            )
            .unwrap();
        let claimed = service.claim_pending(&store).await.unwrap();
        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0]["eventId"], "z-eligible");
        for _ in 0..4 {
            assert!(service.claim_pending(&store).await.unwrap().is_empty());
        }
        for row in store.recent(100).unwrap() {
            assert_eq!(
                row["attempts"],
                if row["eventId"] == "z-eligible" { 1 } else { 0 }
            );
        }
    }

    #[test]
    fn checkpoint_await_blocks_delivery_until_matching_projection_is_published() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .max_blocking_threads(1)
            .build()
            .unwrap();
        runtime.block_on(async {
            let service = sending_service();
            let store = Arc::new(WallStore::open(std::path::Path::new(":memory:")).unwrap());
            let at = now_ms();
            let mut engine = aligned_engine(at);
            let event = add_wall(&mut engine, 101, at, "99000", "1200");
            service.finish_bootstrap(&engine).unwrap();
            store
                .commit(&engine.checkpoint().unwrap(), &[event.clone()], true, at)
                .unwrap();
            let (entered_tx, entered_rx) = std::sync::mpsc::channel();
            let (release_tx, release_rx) = std::sync::mpsc::channel();
            let blocker = tokio::task::spawn_blocking(move || {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
            });
            entered_rx.recv().unwrap();
            let update = frame(102, at, json!([["99000", "200"]]));
            let apply = service.apply(&store, &mut engine, &update, true);
            tokio::pin!(apply);
            let suspended = futures_util::poll!(&mut apply).is_pending();
            let during = service.prepare_delivery(&event, at);
            release_tx.send(()).unwrap();
            apply.await.unwrap();
            blocker.await.unwrap();
            assert!(suspended);
            assert!(
                during.is_none(),
                "delivery must not race persistence/projection publication"
            );
            assert_eq!(
                service.prepare_delivery(&event, now_ms()).unwrap().0["currentQuantityBtc"],
                200.0
            );
        });
    }

    #[test]
    fn conditional_claim_rotates_past_one_hundred_ineligible_rows_without_attempts() {
        let store = WallStore::open(std::path::Path::new(":memory:")).unwrap();
        let at = now_ms();
        let mut engine = aligned_engine(at);
        let template = add_wall(&mut engine, 101, at, "99000", "1200");
        let events: Vec<_> = (0..101)
            .map(|i| {
                let mut event = template.clone();
                event["eventId"] = json!(format!("candidate-{i:03}"));
                event
            })
            .collect();
        store.commit("{}", &events, true, at).unwrap();
        assert!(store
            .pending_if(at, 1, |event| event["eventId"] == "candidate-100")
            .unwrap()
            .is_empty());
        let next = store
            .pending_if(at + 1, 1, |event| event["eventId"] == "candidate-100")
            .unwrap();
        assert_eq!(
            next.len(),
            1,
            "bounded scans must not starve the next candidate"
        );
        assert_eq!(next[0]["attempts"], 1);
        assert!(store
            .recent(100)
            .unwrap()
            .iter()
            .all(|event| event["attempts"] == 0));
        // After a successful scan, earlier rejected rows may become eligible.
        assert_eq!(
            store
                .pending_if(at + 2, 1, |event| event["eventId"] == "candidate-000")
                .unwrap()[0]["eventId"],
            "candidate-000"
        );
    }
}
