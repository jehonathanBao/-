use super::model::{BookStatus, Side, WallEvent, WallView};
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[path = "decimal.rs"]
mod decimal;
use decimal::{display, SCALE};

const THRESHOLD: i64 = 1000 * SCALE;
const REARM: i64 = 800 * SCALE;
const MAX_AGE_MS: i64 = 3000;
const MAX_SNAPSHOT_LEVELS: usize = 1000;
// A diff can change more prices than the REST snapshot contains. Keep a
// separate bounded allowance; transport bytes and retained-book caps still apply.
const MAX_FRAME_LEVELS: usize = 16384;
const MAX_BOOK_LEVELS: usize = 4096;
const MAX_WALLS: usize = 2048;
const MAX_CHECKPOINT_BYTES: usize = 2_000_000;
type Key = (Side, i64);
type Levels = BTreeMap<i64, i64>;

#[derive(Clone, Default)]
struct BookSide {
    levels: Levels,
    // Only this continuous snapshot interval proves an unlisted price is zero.
    interval: Option<(i64, i64)>,
}

impl BookSide {
    fn snapshot(levels: Levels) -> Self {
        let interval = levels
            .first_key_value()
            .zip(levels.last_key_value())
            .map(|((&lo, _), (&hi, _))| (lo, hi));
        Self { levels, interval }
    }
    fn quantity(&self, price: i64) -> Option<i64> {
        self.levels.get(&price).copied().or_else(|| {
            self.interval
                .filter(|&(lo, hi)| lo <= price && price <= hi)
                .map(|_| 0)
        })
    }
    fn best(&self, side: Side) -> Option<i64> {
        match side {
            Side::Bid => self.levels.iter().rev().find(|(_, q)| **q > 0),
            Side::Ask => self.levels.iter().find(|(_, q)| **q > 0),
        }
        .map(|(&price, _)| price)
    }
    fn prune(&mut self, side: Side, protected: &BTreeSet<i64>) {
        // Protected lifecycle prices have their own MAX_WALLS budget. Retain
        // explicit zero too: losing it would erase continuous rearm evidence.
        for &price in protected {
            if let Some(quantity) = self.quantity(price) {
                self.levels.insert(price, quantity);
            }
        }
        let mut ordinary: Vec<_> = self
            .levels
            .keys()
            .filter(|p| !protected.contains(p))
            .copied()
            .collect();
        if side == Side::Bid {
            ordinary.reverse();
        }
        if let Some(index) = self
            .best(side)
            .and_then(|best| ordinary.iter().position(|&p| p == best))
        {
            // Reserve the best quote within (not in addition to) the ordinary
            // budget, even when many nearer entries are zero tombstones.
            ordinary[..=index].rotate_right(1);
        }
        for price in ordinary.into_iter().skip(MAX_BOOK_LEVELS) {
            if self.levels.remove(&price) == Some(0) {
                // Inside the continuous interval this remains a proven implicit
                // zero. Outside it, dropping the tombstone loses only that point.
                continue;
            }
            if let Some((lo, hi)) = self.interval {
                if lo <= price && price <= hi {
                    // Cut at the discarded price, not the next retained one:
                    // a protected deep price cannot bridge a discarded hole.
                    self.interval = match side {
                        Side::Bid => (price < hi).then(|| (price + 1, hi)),
                        Side::Ask => (price > lo).then(|| (lo, price - 1)),
                    };
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Wall {
    id: String,
    side: Side,
    price: i64,
    quantity: i64,
    first_seen: i64,
    last_seen: i64,
    origin: String,
    notified: bool,
    peak: i64,
    growth_base: i64,
    last_growth: Option<i64>,
    reduced: bool,
    disappeared: bool,
    #[serde(skip)]
    known: bool,
    #[serde(skip)]
    low_since: Option<i64>,
    #[serde(skip)]
    armed: bool,
    #[serde(skip)]
    distance: f64,
    #[serde(skip)]
    growth_pending: bool,
}

impl Wall {
    fn new(side: Side, price: i64, quantity: i64, now: i64, origin: &str) -> Self {
        Self {
            id: format!(
                "binance:usd_m_perpetual:BTCUSDT:{}:{price}:{}",
                if side == Side::Bid { "bid" } else { "ask" },
                Uuid::new_v4()
            ),
            side,
            price,
            quantity,
            first_seen: now,
            last_seen: now,
            origin: origin.into(),
            notified: false,
            peak: quantity,
            growth_base: quantity,
            last_growth: None,
            reduced: false,
            disappeared: false,
            known: true,
            low_since: None,
            armed: false,
            distance: 0.0,
            growth_pending: false,
        }
    }
    fn baseline(&mut self, quantity: i64, now: i64) {
        self.quantity = quantity;
        self.last_seen = now;
        self.known = true;
        self.peak = quantity;
        // A new sync epoch cannot attribute quantity changes across the gap.
        if !self.notified {
            self.growth_base = quantity;
        }
        self.growth_pending = false;
        self.low_since = None;
        self.armed = false;
    }
    fn event(&self, kind: &str, previous: Option<i64>, now: i64) -> WallEvent {
        WallEvent {
            event_id: Uuid::new_v4().to_string(),
            wall_id: self.id.clone(),
            event_type: kind.into(),
            side: self.side,
            price: display(self.price),
            quantity_btc: display(self.quantity),
            previous_quantity_btc: previous.map(display),
            added_quantity_btc: previous.map(|p| display(self.quantity - p)),
            distance_pct: self.distance,
            notional_usd: display(self.price) * display(self.quantity),
            observed_at_ms: now,
            first_seen_ms: self.first_seen,
            quality: if previous.is_some() {
                "known_previous"
            } else {
                "first_observed"
            }
            .into(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    version: u8,
    walls: Vec<Wall>,
}

#[derive(Clone, Default)]
pub struct Engine {
    bids: BookSide,
    asks: BookSide,
    walls: BTreeMap<Key, Wall>,
    snapshot_id: Option<u64>,
    last_u: Option<u64>,
    snapshot_at: Option<i64>,
    received_at: Option<i64>,
    source_at: Option<i64>,
    update_count: u64,
}

impl Engine {
    pub fn restore(checkpoint: &str) -> Result<Self> {
        if checkpoint.len() > MAX_CHECKPOINT_BYTES {
            return Err(anyhow!("btc_wall_invalid_checkpoint"));
        }
        let saved: Checkpoint =
            serde_json::from_str(checkpoint).map_err(|_| anyhow!("btc_wall_invalid_checkpoint"))?;
        if saved.version != 1 || saved.walls.len() > MAX_WALLS {
            return Err(anyhow!("btc_wall_invalid_checkpoint"));
        }
        let mut engine = Self::default();
        for wall in saved.walls {
            if wall.price <= 0
                || wall.quantity < 0
                || wall.peak < 0
                || wall.growth_base < 0
                || wall.first_seen <= 0
                || wall.last_seen < wall.first_seen
                || wall.id.len() > 160
                || !wall.id.starts_with("binance:usd_m_perpetual:BTCUSDT:")
                || !matches!(
                    wall.origin.as_str(),
                    "snapshot" | "baseline" | "threshold_crossed" | "first_observed"
                )
                || wall
                    .last_growth
                    .is_some_and(|t| t < wall.first_seen || t > wall.last_seen)
                || engine.walls.contains_key(&(wall.side, wall.price))
            {
                return Err(anyhow!("btc_wall_invalid_checkpoint"));
            }
            engine.walls.insert((wall.side, wall.price), wall);
        }
        Ok(engine)
    }

    pub fn checkpoint(&self) -> Result<String> {
        serde_json::to_string(&Checkpoint {
            version: 1,
            walls: self.walls.values().cloned().collect(),
        })
        .map_err(|_| anyhow!("btc_wall_checkpoint_failed"))
    }

    pub fn reset_sync(&mut self) {
        self.bids = BookSide::default();
        self.asks = BookSide::default();
        self.snapshot_id = None;
        self.last_u = None;
        self.snapshot_at = None;
        for wall in self.walls.values_mut() {
            wall.known = false;
            wall.low_since = None;
            wall.armed = false;
            wall.growth_pending = false;
        }
    }

    pub fn install_snapshot(&mut self, value: &Value, now_ms: i64) -> Result<()> {
        let clock_reversed = self.received_at.is_some_and(|t| now_ms < t)
            || self.walls.values().any(|w| now_ms < w.last_seen);
        self.reset_sync();
        if clock_reversed {
            return Err(anyhow!("btc_wall_stale_or_clock"));
        }
        let parsed: Result<_> = (|| {
            validate_market(value)?;
            validate_clock(
                now_ms,
                value
                    .get("E")
                    .map(number_i64)
                    .transpose()?
                    .unwrap_or(now_ms),
            )?;
            for key in ["s", "symbol"] {
                if value
                    .get(key)
                    .is_some_and(|v| v.as_str() != Some("BTCUSDT"))
                {
                    return Err(anyhow!("btc_wall_invalid_symbol"));
                }
            }
            let id = number_u64(&value["lastUpdateId"])?;
            let bids = BookSide::snapshot(parse_levels(&value["bids"], true)?);
            let asks = BookSide::snapshot(parse_levels(&value["asks"], true)?);
            mid_sum(&bids, &asks)?;
            Ok((id, bids, asks))
        })();
        let (id, bids, asks) = parsed?;
        self.bids = bids;
        self.asks = asks;
        self.snapshot_id = Some(id);
        self.snapshot_at = Some(now_ms);
        // Freshness is earned only by an aligned diff, never by a snapshot.
        for (&(side, price), wall) in &mut self.walls {
            let book = if side == Side::Bid {
                &self.bids
            } else {
                &self.asks
            };
            if let Some(quantity) = book.quantity(price) {
                wall.baseline(quantity, now_ms);
            }
        }
        for (side, book) in [(Side::Bid, &self.bids), (Side::Ask, &self.asks)] {
            for (&price, &quantity) in &book.levels {
                if quantity > THRESHOLD && self.walls.len() < MAX_WALLS {
                    self.walls
                        .entry((side, price))
                        .or_insert_with(|| Wall::new(side, price, quantity, now_ms, "snapshot"));
                }
            }
        }
        Ok(())
    }

    pub fn apply_update(
        &mut self,
        value: &Value,
        now_ms: i64,
        emit: bool,
    ) -> Result<Vec<WallEvent>> {
        let result = self.apply_validated(value, now_ms, emit);
        if result.is_err() {
            self.reset_sync();
        }
        result
    }

    fn apply_validated(&mut self, value: &Value, now: i64, emit: bool) -> Result<Vec<WallEvent>> {
        if value["s"].as_str() != Some("BTCUSDT") {
            return Err(anyhow!("btc_wall_invalid_symbol"));
        }
        validate_market(value)?;
        let first = number_u64(&value["U"])?;
        let last = number_u64(&value["u"])?;
        let previous = number_u64(&value["pu"])?;
        let source = number_i64(&value["E"])?;
        if first > last || previous >= last {
            return Err(anyhow!("btc_wall_invalid_sequence"));
        }
        let bids = parse_levels(&value["b"], false)?;
        let asks = parse_levels(&value["a"], false)?;
        validate_clock(now, source)?;
        let snapshot = self
            .snapshot_id
            .ok_or_else(|| anyhow!("btc_wall_snapshot_required"))?;
        let bootstrapping = self.last_u.is_none();
        let reference = if bootstrapping {
            self.snapshot_at
        } else {
            self.received_at
        };
        if reference.is_some_and(|t| now < t || now - t > MAX_AGE_MS)
            || (!bootstrapping
                && self
                    .source_at
                    .is_some_and(|t| now < t || now - t > MAX_AGE_MS))
        {
            return Err(anyhow!("btc_wall_stale_or_clock"));
        }
        if self.last_u == Some(last) {
            return Ok(vec![]);
        }
        if !bootstrapping && self.source_at.is_some_and(|t| source < t) {
            return Err(anyhow!("btc_wall_stale_or_clock"));
        }
        if let Some(prior) = self.last_u {
            if last < prior || previous != prior {
                return Err(anyhow!("btc_wall_sequence_gap"));
            }
        } else {
            if last < snapshot {
                return Ok(vec![]);
            }
            if first > snapshot {
                return Err(anyhow!("btc_wall_snapshot_alignment"));
            }
        }

        let mut changes = Vec::with_capacity(bids.len() + asks.len());
        for (side, changeset, book) in [
            (Side::Bid, &bids, &self.bids),
            (Side::Ask, &asks, &self.asks),
        ] {
            for (&price, &quantity) in changeset {
                changes.push((side, price, quantity, book.quantity(price)));
            }
        }
        // No lifecycle changes until both complete sides have passed validation.
        self.bids.levels.extend(bids);
        self.asks.levels.extend(asks);
        // Evaluate the atomic full update before pruning. Newly observed deep
        // walls must acquire lifecycle protection before the ordinary limit.
        let mid = mid_sum(&self.bids, &self.asks)?;
        let emit = emit && !bootstrapping;
        for (&(side, price), wall) in &mut self.walls {
            let book = if side == Side::Bid {
                &self.bids
            } else {
                &self.asks
            };
            if book.quantity(price).is_none() {
                wall.known = false;
                wall.low_since = None;
                wall.armed = false;
            }
            if wall.known
                && wall.quantity <= REARM
                && wall.low_since.is_some_and(|t| now - t >= 30_000)
            {
                wall.armed = true;
            }
            wall.distance = distance(price, mid);
        }
        let mut events = Vec::new();
        for (side, price, quantity, previous) in changes {
            let book = if side == Side::Bid {
                &self.bids
            } else {
                &self.asks
            };
            if book.quantity(price).is_none() {
                continue;
            }
            let key = (side, price);
            let new_lifecycle =
                !self.walls.contains_key(&key) || self.walls.get(&key).is_some_and(|w| w.armed);
            if new_lifecycle && quantity > THRESHOLD {
                if !self.walls.contains_key(&key) && self.walls.len() >= MAX_WALLS {
                    continue;
                }
                let kind = if previous.is_some() {
                    "threshold_crossed"
                } else {
                    "first_observed"
                };
                let mut wall = Wall::new(
                    side,
                    price,
                    quantity,
                    now,
                    if emit { kind } else { "baseline" },
                );
                wall.first_seen = source;
                wall.distance = distance(price, mid);
                if emit && in_band(side, price, mid) && previous.is_none_or(|q| q <= THRESHOLD) {
                    wall.notified = true;
                    wall.last_growth = Some(now);
                    events.push(wall.event(kind, previous, source));
                }
                self.walls.insert(key, wall);
                continue;
            }
            if let Some(wall) = self.walls.get_mut(&key) {
                if previous.is_none() || !wall.known || !emit {
                    wall.baseline(quantity, now);
                    wall.distance = distance(price, mid);
                    continue;
                }
                wall.quantity = quantity;
                wall.last_seen = now;
                wall.known = true;
                wall.peak = wall.peak.max(quantity);
                if quantity > REARM {
                    wall.low_since = None;
                }
                let grows = quantity > THRESHOLD
                    && quantity - wall.growth_base >= 500 * SCALE
                    && i128::from(quantity) * 2 >= i128::from(wall.growth_base) * 3;
                if !grows || !in_band(side, price, mid) {
                    wall.growth_pending = false;
                } else if previous.is_some_and(|q| quantity > q) {
                    wall.growth_pending = true;
                }
                if !wall.notified || !in_band(side, price, mid) {
                    continue;
                }
                if quantity == 0 && previous.is_some_and(|q| q > 0) && !wall.disappeared {
                    wall.disappeared = true;
                    wall.reduced = true;
                    events.push(wall.event("disappeared", previous, source));
                } else if quantity > 0
                    && i128::from(quantity) * 5 <= i128::from(wall.peak)
                    && previous.is_some_and(|q| q > quantity)
                    && !wall.reduced
                {
                    wall.reduced = true;
                    events.push(wall.event("reduced", previous, source));
                } else if grows
                    && wall.growth_pending
                    && wall.last_growth.is_some_and(|t| now - t >= 60_000)
                {
                    events.push(wall.event("increased", Some(wall.growth_base), source));
                    wall.growth_base = quantity;
                    wall.last_growth = Some(now);
                    wall.growth_pending = false;
                }
            }
        }
        for wall in self.walls.values_mut() {
            if wall.known && wall.quantity <= REARM {
                wall.low_since.get_or_insert(now);
            } else {
                wall.low_since = None;
            }
        }
        for (side, book) in [(Side::Bid, &mut self.bids), (Side::Ask, &mut self.asks)] {
            let protected = self
                .walls
                .keys()
                .filter_map(|&(wall_side, price)| (wall_side == side).then_some(price))
                .collect();
            book.prune(side, &protected);
        }
        self.last_u = Some(last);
        self.received_at = Some(now);
        self.source_at = Some(source);
        self.update_count = self.update_count.saturating_add(1);
        Ok(events)
    }

    fn healthy(&self, now: i64) -> bool {
        self.snapshot_id.is_some()
            && self.last_u.is_some()
            && self
                .received_at
                .is_some_and(|t| now >= t && now - t <= MAX_AGE_MS)
            && self
                .source_at
                .is_some_and(|t| now >= t && now - t <= MAX_AGE_MS)
    }

    /// Resolve delivery state from every retained lifecycle, independent of the
    /// public top-100 projection. A retired or unrecognized lifecycle is unknown
    /// to this engine and returns None, never the newer wall at the same price.
    pub fn view_by_id(&self, wall_id: &str, now_ms: i64) -> Option<WallView> {
        self.walls
            .values()
            .find(|wall| wall.id == wall_id)
            .map(|wall| {
                wall_view(
                    wall,
                    self.healthy(now_ms),
                    mid_sum(&self.bids, &self.asks).ok(),
                )
            })
    }

    pub fn views(&self, now_ms: i64) -> Vec<WallView> {
        let healthy = self.healthy(now_ms);
        let mid = mid_sum(&self.bids, &self.asks).ok();
        let mut views: Vec<_> = self
            .walls
            .values()
            .map(|wall| wall_view(wall, healthy, mid))
            .collect();
        views.sort_by(|a, b| {
            view_rank(&a.status)
                .cmp(&view_rank(&b.status))
                .then_with(|| b.last_seen_ms.cmp(&a.last_seen_ms))
                .then_with(|| a.side.cmp(&b.side))
                .then_with(|| a.price.total_cmp(&b.price))
        });
        views.truncate(100);
        views
    }

    pub fn status(&self, now_ms: i64) -> BookStatus {
        let live = self.healthy(now_ms);
        let mid = if live {
            mid_sum(&self.bids, &self.asks).ok()
        } else {
            None
        };
        let bid_distance = mid.and_then(|m| coverage(&self.bids, Side::Bid, m));
        let ask_distance = mid.and_then(|m| coverage(&self.asks, Side::Ask, m));
        BookStatus {
            status: if live {
                "live"
            } else if self.snapshot_id.is_some() && self.last_u.is_some() {
                "stale"
            } else {
                "syncing"
            }
            .into(),
            as_of_ms: self.source_at.zip(self.received_at).map(|(s, r)| s.min(r)),
            mid: mid.map(|m| m as f64 / (2.0 * SCALE as f64)),
            bid_coverage_pct: bid_distance.map(|(d, m)| d as f64 * 100.0 / m as f64),
            ask_coverage_pct: ask_distance.map(|(d, m)| d as f64 * 100.0 / m as f64),
            full_band_covered: bid_distance.is_some_and(|(d, m)| d * 100 >= m * 2)
                && ask_distance.is_some_and(|(d, m)| d * 100 >= m * 2),
            update_count: self.update_count,
        }
    }
}

fn wall_view(wall: &Wall, healthy: bool, mid: Option<i128>) -> WallView {
    let status = if !healthy || !wall.known {
        "unknown"
    } else if wall.quantity == 0 {
        "removed"
    } else if mid.is_some_and(|m| in_band(wall.side, wall.price, m)) {
        "active"
    } else {
        "out_of_range"
    };
    WallView {
        wall_id: wall.id.clone(),
        side: wall.side,
        price: display(wall.price),
        quantity_btc: display(wall.quantity),
        distance_pct: mid
            .map(|m| distance(wall.price, m))
            .unwrap_or(wall.distance),
        notional_usd: display(wall.price) * display(wall.quantity),
        first_seen_ms: wall.first_seen,
        last_seen_ms: wall.last_seen,
        status: status.into(),
        origin: wall.origin.clone(),
    }
}

fn view_rank(status: &str) -> u8 {
    match status {
        "active" => 0,
        "out_of_range" => 1,
        "unknown" => 2,
        _ => 3,
    }
}
fn number_u64(value: &Value) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| anyhow!("btc_wall_invalid_sequence"))
}
fn number_i64(value: &Value) -> Result<i64> {
    value
        .as_i64()
        .ok_or_else(|| anyhow!("btc_wall_invalid_timestamp"))
}
fn validate_market(value: &Value) -> Result<()> {
    // Older USD-M fixtures omit st. When supplied by the public stream, it is
    // authoritative: 1 = USD-M, 2 = COIN-M. Never coerce strings/floats/null.
    if value.get("st").is_some_and(|st| st.as_u64() != Some(1)) {
        return Err(anyhow!("btc_wall_invalid_market"));
    }
    Ok(())
}
fn validate_clock(now: i64, source: i64) -> Result<()> {
    if now <= 0 || source <= 0 || source > now || now - source > MAX_AGE_MS {
        return Err(anyhow!("btc_wall_stale_or_clock"));
    }
    Ok(())
}
fn parse_levels(value: &Value, snapshot: bool) -> Result<Levels> {
    let rows = value
        .as_array()
        .ok_or_else(|| anyhow!("btc_wall_invalid_levels"))?;
    let limit = if snapshot { MAX_SNAPSHOT_LEVELS } else { MAX_FRAME_LEVELS };
    if rows.len() > limit || (snapshot && rows.is_empty()) {
        return Err(anyhow!("btc_wall_level_limit"));
    }
    let mut result = Levels::new();
    for row in rows {
        let row = row
            .as_array()
            .filter(|r| r.len() == 2)
            .ok_or_else(|| anyhow!("btc_wall_invalid_level"))?;
        let price = decimal::parse(
            row[0]
                .as_str()
                .ok_or_else(|| anyhow!("btc_wall_invalid_decimal"))?,
        )?;
        let quantity = decimal::parse(
            row[1]
                .as_str()
                .ok_or_else(|| anyhow!("btc_wall_invalid_decimal"))?,
        )?;
        if price == 0 || (snapshot && quantity == 0) || result.insert(price, quantity).is_some() {
            return Err(anyhow!("btc_wall_invalid_level"));
        }
    }
    Ok(result)
}
fn mid_sum(bids: &BookSide, asks: &BookSide) -> Result<i128> {
    let bid = bids
        .best(Side::Bid)
        .ok_or_else(|| anyhow!("btc_wall_empty_book"))?;
    let ask = asks
        .best(Side::Ask)
        .ok_or_else(|| anyhow!("btc_wall_empty_book"))?;
    if bid >= ask {
        return Err(anyhow!("btc_wall_crossed_book"));
    }
    // Losing every top snapshot level exposes an unknown gap before any isolated
    // deep update. Such a level cannot be promoted to a trustworthy best quote.
    if !bids.interval.is_some_and(|(lo, _)| bid >= lo)
        || !asks.interval.is_some_and(|(_, hi)| ask <= hi)
    {
        return Err(anyhow!("btc_wall_unknown_best"));
    }
    Ok(i128::from(bid) + i128::from(ask))
}
fn in_band(side: Side, price: i64, mid: i128) -> bool {
    let signed = i128::from(price) * 2 - mid;
    (if side == Side::Bid {
        signed < 0
    } else {
        signed > 0
    }) && signed.abs() * 100 <= mid * 2
}
fn distance(price: i64, mid: i128) -> f64 {
    (i128::from(price) * 2 - mid).abs() as f64 * 100.0 / mid as f64
}
fn coverage(book: &BookSide, side: Side, mid: i128) -> Option<(i128, i128)> {
    let (lo, hi) = book.interval?;
    let best = book.best(side)?;
    if best < lo || best > hi {
        return Some((0, mid));
    }
    let distance = if side == Side::Bid {
        mid - 2 * i128::from(lo)
    } else {
        2 * i128::from(hi) - mid
    };
    Some((distance.max(0), mid))
}

#[cfg(test)]
mod retention_tests {
    use super::*;

    #[test]
    fn ordinary_budget_and_protected_budget_remain_bounded_on_both_sides() {
        for side in [Side::Bid, Side::Ask] {
            let mut book = BookSide::snapshot((1..=10_000).map(|p| (p, 1)).collect());
            let protected: BTreeSet<_> = match side {
                Side::Bid => (1..=MAX_WALLS as i64).collect(),
                Side::Ask => (10_001 - MAX_WALLS as i64..=10_000).collect(),
            };
            for &price in &protected {
                book.levels
                    .insert(price, if price % 2 == 0 { 0 } else { THRESHOLD + 1 });
            }
            book.prune(side, &protected);
            assert_eq!(book.levels.len(), MAX_BOOK_LEVELS + MAX_WALLS);
            assert_eq!(
                book.levels
                    .keys()
                    .filter(|p| !protected.contains(p))
                    .count(),
                MAX_BOOK_LEVELS
            );
            assert!(protected.iter().all(|p| book.quantity(*p).is_some()));
            assert_eq!(
                book.quantity(5000),
                None,
                "pruned middle is unknown, not implicit zero"
            );
            let retained = book.levels.clone();
            book.prune(side, &protected);
            assert_eq!(book.levels, retained);
        }
    }

    #[test]
    fn protected_implicit_zero_is_materialized_before_coverage_shrinks() {
        for side in [Side::Bid, Side::Ask] {
            let mut book = BookSide::snapshot((1..=10_000).map(|p| (p, 1)).collect());
            book.levels.remove(&5000);
            assert_eq!(book.quantity(5000), Some(0));
            book.prune(side, &BTreeSet::from([5000]));
            assert_eq!(book.quantity(5000), Some(0));
            assert_eq!(book.levels.get(&5000), Some(&0));
            assert_eq!(book.quantity(5001), None);
            assert_eq!(book.levels.len(), MAX_BOOK_LEVELS + 1);
        }
    }

    #[test]
    fn ordinary_zero_tombstones_cannot_evict_the_only_live_best_quote() {
        for side in [Side::Bid, Side::Ask] {
            let mut book = BookSide::snapshot((1..=5000).map(|p| (p, 0)).collect());
            let best = if side == Side::Bid { 1 } else { 5000 };
            book.levels.insert(best, 10);
            book.prune(side, &BTreeSet::new());
            assert_eq!(book.best(side), Some(best));
            assert_eq!(book.levels.len(), MAX_BOOK_LEVELS);
            assert_eq!(book.interval, Some((1, 5000)));
        }
    }
}
