pub mod collector;
pub mod model;
pub mod store;

use model::{aggregate, interval_ms, revalidate, FundingPoint, VenueSnapshot, FRESHNESS_MS};
use parking_lot::RwLock;
use serde::Serialize;
use std::{collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};
use store::FundingStore;

pub const RETENTION_MS: i64 = 180 * 86_400_000;

#[derive(Clone)]
pub struct FundingService {
    inner: Arc<Inner>,
}
struct Inner {
    enabled: bool,
    path: PathBuf,
    store: RwLock<Option<Arc<FundingStore>>>,
    context_cache: RwLock<BTreeMap<i64,FundingPoint>>,
}

#[derive(Clone, Debug)]
pub struct FundingWindow {
    pub symbol: String,
    pub interval: String,
    pub interval_ms: i64,
    pub from: i64,
    pub to: i64,
    pub now: i64,
}

impl FundingWindow {
    pub fn new(
        symbol: &str,
        interval: &str,
        limit: u32,
        start: Option<i64>,
        end: Option<i64>,
        now: i64,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            matches!(symbol, "BTCUSDT" | "ETHUSDT"),
            "unsupported symbol"
        );
        let duration =
            interval_ms(interval).ok_or_else(|| anyhow::anyhow!("unsupported interval"))?;
        anyhow::ensure!((1..=1000).contains(&limit), "limit must be 1..1000");
        anyhow::ensure!(
            now > 0 && start.is_none_or(|t| t >= 0) && end.is_none_or(|t| t >= 0),
            "invalid time"
        );
        let to = end.unwrap_or(now).min(now);
        let default_from =
            (to / duration * duration).saturating_sub((i64::from(limit) - 1) * duration);
        let from = start.unwrap_or(default_from).max(0);
        anyhow::ensure!(
            from <= to && to - from <= RETENTION_MS,
            "invalid time range (maximum 180 days)"
        );
        anyhow::ensure!(to / duration - from / duration < 1000, "too many candles");
        Ok(Self {
            symbol: symbol.into(),
            interval: interval.into(),
            interval_ms: duration,
            from,
            to,
            now,
        })
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FundingResponse {
    pub symbol: String,
    pub interval: String,
    pub unit: &'static str,
    pub read_only: bool,
    pub enabled: bool,
    pub as_of_ms: i64,
    pub source_as_of_ms: Option<i64>,
    pub collection_started_at_ms: Option<i64>,
    pub expected_sources: usize,
    pub status: &'static str,
    pub latest: Option<FundingPoint>,
    pub change1h: Option<f64>,
    pub change1h_rate_only: Option<f64>,
    pub change1h_reason: Option<&'static str>,
    pub points: Vec<FundingPoint>,
}

impl FundingService {
    pub fn new(enabled: bool, path: PathBuf) -> Self {
        Self {
            inner: Arc::new(Inner {
                enabled,
                path,
                store: RwLock::new(None),
                context_cache: RwLock::new(BTreeMap::new()),
            }),
        }
    }
    #[doc(hidden)]
    pub fn with_store(enabled: bool, store: Arc<FundingStore>) -> Self {
        Self {
            inner: Arc::new(Inner {
                enabled,
                path: PathBuf::new(),
                store: RwLock::new(Some(store)),
                context_cache: RwLock::new(BTreeMap::new()),
            }),
        }
    }
    pub fn start(&self) -> Option<tokio::task::JoinHandle<()>> {
        if !self.inner.enabled {
            return None;
        }
        let service = self.clone();
        Some(tokio::spawn(async move {
            let mut timer = tokio::time::interval(Duration::from_secs(15));
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut collector = match collector::Collector::new() {
                Ok(c) => c,
                Err(_) => {
                    tracing::warn!("funding HTTP client unavailable");
                    return;
                }
            };
            let mut latest: BTreeMap<(String, String), VenueSnapshot> = BTreeMap::new();
            let mut masks: BTreeMap<String, String> = BTreeMap::new();
            let mut tick: u64 = 0;
            loop {
                timer.tick().await;
                if service.inner.store.read().is_none() {
                    let path = service.inner.path.clone();
                    match tokio::task::spawn_blocking(move || FundingStore::open(&path)).await {
                        Ok(Ok(store)) => *service.inner.store.write() = Some(Arc::new(store)),
                        _ => {
                            tracing::warn!("funding storage unavailable; retrying");
                            continue;
                        }
                    }
                }
                for (symbol, snapshot) in collector.poll(tick.is_multiple_of(2)).await {
                    let key = (symbol, snapshot.exchange.clone());
                    if latest.get(&key).is_none_or(|old| {
                        snapshot.source_time_ms >= old.source_time_ms
                            && snapshot.oi_time_ms >= old.oi_time_ms
                    }) {
                        latest.insert(key, snapshot);
                    }
                }
                let now = chrono::Utc::now().timestamp_millis();
                let samples = ["BTCUSDT", "ETHUSDT"].map(|symbol| {
                    let snapshots = latest
                        .iter()
                        .filter(|((s, _), _)| s == symbol)
                        .map(|(_, v)| v.clone())
                        .collect::<Vec<_>>();
                    let mut point = aggregate(&snapshots, now);
                    point.coverage_changed = masks
                        .get(symbol)
                        .is_some_and(|mask| *mask != point.coverage_key);
                    masks.insert(symbol.into(), point.coverage_key.clone());
                    (symbol, point)
                });
                let store = service
                    .inner
                    .store
                    .read()
                    .clone()
                    .expect("initialized above");
                let context_point=samples.iter().find(|(symbol,_)|*symbol=="BTCUSDT").map(|(_,p)|p.clone());
                let result = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                    for (symbol, point) in samples {
                        store.write(symbol, &point)?;
                    }
                    if tick.is_multiple_of(240) {
                        store.prune(now - RETENTION_MS)?;
                    }
                    Ok(())
                })
                .await;
                if !matches!(result, Ok(Ok(()))) {
                    tracing::warn!("funding snapshot persistence failed");
                } else if let Some(point)=context_point {
                    let mut cache=service.inner.context_cache.write();
                    cache.insert(point.time,point);
                    cache.retain(|time,_|*time>=now-14400000);
                    while cache.len()>260 {cache.pop_first();}
                }
                tick = tick.wrapping_add(1);
            }
        }))
    }
    /// Never initializes storage or starts collection. Filled only by the
    /// already enabled collector after its natural durable observation.
    pub(crate) fn context_observations(&self,cutoff:i64)->Vec<FundingPoint>{
        if !self.inner.enabled {return vec![];}
        self.inner.context_cache.read().values().filter(|p|p.observed_at_ms<=cutoff&&p.observed_at_ms>0).cloned().collect()
    }
    pub async fn read(&self, window: FundingWindow) -> anyhow::Result<FundingResponse> {
        let store = self.inner.store.read().clone();
        let enabled = self.inner.enabled;
        tokio::task::spawn_blocking(move || build_response(enabled, store.as_deref(), window))
            .await?
    }
}

fn build_response(
    enabled: bool,
    store: Option<&FundingStore>,
    window: FundingWindow,
) -> anyhow::Result<FundingResponse> {
    let mut response = FundingResponse {
        symbol: window.symbol.clone(),
        interval: window.interval.clone(),
        unit: "ratio_per_8h",
        read_only: true,
        enabled,
        as_of_ms: window.now,
        source_as_of_ms: None,
        collection_started_at_ms: None,
        expected_sources: 3,
        status: if enabled { "unavailable" } else { "disabled" },
        latest: None,
        change1h: None,
        change1h_rate_only: None,
        change1h_reason: Some("history_insufficient"),
        points: Vec::new(),
    };
    if !enabled {
        return Ok(response);
    }
    let Some(store) = store else {
        return Ok(response);
    };
    response.points = store.points(&window.symbol, window.from, window.to, window.interval_ms)?;
    response.collection_started_at_ms = store.oldest_time(&window.symbol)?;
    // Latest is bounded by the same requested endpoint, never today's value for a historical query.
    let recent = store.points(&window.symbol, window.to - FRESHNESS_MS, window.to, 60_000)?;
    let stored_latest = recent
        .last()
        .cloned()
        .or_else(|| response.points.last().cloned());
    let mut latest = stored_latest.as_ref().map(|p| revalidate(p, window.to));
    response.source_as_of_ms = latest
        .as_ref()
        .and_then(source_as_of_eligible)
        .or_else(|| stored_latest.as_ref().and_then(source_as_of_last_known));
    if let Some(p) = &mut latest {
        p.time = window.to / window.interval_ms * window.interval_ms;
        if let Some(last) = response
            .points
            .last_mut()
            .filter(|last| last.time == p.time)
        {
            p.high = last.high;
            p.low = last.low;
            last.close = p.close;
            last.source_count = p.source_count;
            last.coverage_key = p.coverage_key.clone();
            last.coverage_changed |= p.coverage_changed;
            last.venues = p.venues.clone();
        }
    } else if let Some(last) = response
        .points
        .last_mut()
        .filter(|last| last.time + window.interval_ms > window.to)
    {
        last.close = None;
        last.coverage_changed = true;
    }
    if let Some(current) = &latest {
        response.status = match (current.source_count, current.close) {
            (3, Some(_)) => "healthy",
            (2, Some(_)) => "partial",
            _ => "unavailable",
        };
        if current.close.is_some() {
            let target = window.to - 3_600_000;
            let previous = store
                .points(&window.symbol, target - FRESHNESS_MS, target, 60_000)?
                .pop()
                .map(|point| revalidate(&point, target));
            if let Some(previous) = previous.filter(|point| point.close.is_some()) {
                let continuity =
                    store.points(&window.symbol, previous.observed_at_ms, window.to, 60_000)?;
                let changed = current.coverage_changed
                    || previous.coverage_changed
                    || previous.coverage_key != current.coverage_key
                    || continuity.iter().any(|p| {
                        p.coverage_changed
                            || p.close.is_none()
                            || p.coverage_key != current.coverage_key
                    })
                    || continuity
                        .windows(2)
                        .any(|p| p[1].observed_at_ms - p[0].observed_at_ms > FRESHNESS_MS);
                if changed {
                    response.change1h_reason = Some("coverage_changed");
                } else if let (Some(now), Some(before)) = (current.close, previous.close) {
                    response.change1h = Some(now - before);
                    response.change1h_rate_only = Some(
                        previous
                            .venues
                            .iter()
                            .filter(|v| v.status == "healthy")
                            .map(|old| {
                                let new = current
                                    .venues
                                    .iter()
                                    .find(|v| v.exchange == old.exchange)
                                    .expect("same coverage");
                                old.weight.unwrap_or_default()
                                    * (new.rate8h.unwrap_or_default()
                                        - old.rate8h.unwrap_or_default())
                            })
                            .sum(),
                    );
                    response.change1h_reason = None;
                }
            }
        }
    }
    response.latest = latest;
    Ok(response)
}

fn source_as_of_eligible(point: &FundingPoint) -> Option<i64> {
    // A usable aggregate is only as fresh as its oldest supporting rate or OI input.
    point
        .close
        .and_then(|_| source_as_of(point, |status| status == "healthy"))
}

fn source_as_of_last_known(point: &FundingPoint) -> Option<i64> {
    // Preserve actual upstream time while unavailable instead of advancing on collector ticks.
    source_as_of(point, |_| true)
}

fn source_as_of(point: &FundingPoint, include: impl Fn(&str) -> bool) -> Option<i64> {
    point
        .venues
        .iter()
        .filter(|venue| include(&venue.status))
        .flat_map(|venue| [venue.source_time_ms, venue.oi_time_ms])
        .flatten()
        .filter(|timestamp| *timestamp > 0 && *timestamp <= point.observed_at_ms)
        .min()
}
