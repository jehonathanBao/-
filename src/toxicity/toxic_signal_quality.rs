//! Live fusion qualification. Offline/replayed detector output remains unqualified.
//! Quality describes observable input completeness, never trading confidence.
use crate::types::{
    flow::{FlowState, FlowWindow},
    liquidation::LiquidationToxicityRecentResponse,
    orderbook_wall::{OrderbookWallInterpretationReport, OrderbookWallLifecycleReport},
    structural_toxicity::StructuralToxicityRecentResponse,
    toxic_flow::ActiveTradeToxicityRecentResponse,
    toxic_signal::{ToxicSignal, ToxicSignalRecentResponse},
};

const SOURCE_MAX_AGE_MS: i64 = 120_000;
const FLOW_MAX_AGE_MS: i64 = 5_000;
const TRADE_MAX_AGE_MS: i64 = 30_000;

pub fn fresh_fusion_source(ts: u64, now: i64) -> bool {
    i64::try_from(ts)
        .ok()
        .is_some_and(|ts| fresh(ts, now, SOURCE_MAX_AGE_MS))
}

fn fresh(ts: i64, now: i64, max_age: i64) -> bool {
    ts > 0 && now > 0 && ts <= now.saturating_add(5_000) && now.saturating_sub(ts) <= max_age
}
fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}
fn nonnegative(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}
fn optional_finite(v: Option<f64>) -> bool {
    v.is_none_or(f64::is_finite)
}

pub struct FusionQualityContext<'a> {
    pub flow: &'a FlowState,
    pub active: &'a ActiveTradeToxicityRecentResponse,
    pub liquidation: &'a LiquidationToxicityRecentResponse,
    pub lifecycle: &'a OrderbookWallLifecycleReport,
    pub walls: &'a OrderbookWallInterpretationReport,
    pub structural: &'a StructuralToxicityRecentResponse,
    pub expected_venues: &'a [String],
    pub now_ms: i64,
    pub closed_hour: Option<&'a super::closed_hour_evidence::ClosedHourEvidence>,
}

impl FusionQualityContext<'_> {
    pub fn hydrate(&self, report: &mut ToxicSignalRecentResponse) {
        let safe = report.read_only
            && !report.runtime_modified
            && report.analysis_only
            && !report.execution_enabled
            && self.report_boundaries(&report.selected_symbol);
        for signal in &mut report.signals {
            // Do not retain a previous evaluation after its source has expired.
            signal.data_quality = if safe { self.quality(signal) } else { None };
        }
    }

    fn report_boundaries(&self, symbol: &str) -> bool {
        let same = |s: &str| s.eq_ignore_ascii_case(symbol);
        same(&self.flow.symbol)
            && fresh(self.flow.updated_at, self.now_ms, FLOW_MAX_AGE_MS)
            && self.active.read_only
            && !self.active.runtime_modified
            && same(&self.active.selected_symbol)
            && self.liquidation.read_only
            && !self.liquidation.runtime_modified
            && same(&self.liquidation.selected_symbol)
            && self.lifecycle.read_only
            && !self.lifecycle.runtime_modified
            && same(&self.lifecycle.symbol)
            && self.walls.read_only
            && !self.walls.runtime_modified
            && same(&self.walls.selected_symbol)
            && self.structural.read_only
            && !self.structural.runtime_modified
            && same(&self.structural.selected_symbol)
            && self.active.mode == "analysis_only"
            && self.liquidation.mode == "analysis_only"
            && self.lifecycle.analysis_mode == "analysis_only"
            && self.walls.analysis_mode == "analysis_only"
            && self.structural.mode == "analysis_only"
    }

    fn source(&self, symbol: &str, ts: u64, read_only: bool) -> bool {
        read_only
            && symbol.eq_ignore_ascii_case(&self.flow.symbol)
            && fresh_fusion_source(ts, self.now_ms)
    }

    fn window_valid(&self, w: &FlowWindow) -> bool {
        w.symbol.eq_ignore_ascii_case(&self.flow.symbol)
            && w.window_ms > 0
            && fresh(w.now_ts, self.now_ms, FLOW_MAX_AGE_MS)
            && w.data_quality.has_trades
            && w.trade_count > 0
            && nonnegative(w.aggressive_buy_btc)
            && nonnegative(w.aggressive_sell_btc)
            && positive(w.aggressive_buy_btc + w.aggressive_sell_btc)
            && nonnegative(w.aggressive_buy_usd)
            && nonnegative(w.aggressive_sell_usd)
            && optional_finite(w.mid_start)
            && optional_finite(w.mid_end)
            && optional_finite(w.price_move_bps)
            && optional_finite(w.spread_bps_median)
    }

    fn active_valid(&self, id: &str) -> bool {
        self.active
            .signals
            .iter()
            .find(|s| s.signal_id == id)
            .is_some_and(|s| {
                self.source(&s.symbol, s.ts_ms, s.read_only)
                    && s.trade_count > 0
                    && positive(s.aggressive_volume)
                    && positive(s.notional_usd)
                    && nonnegative(s.buy_volume)
                    && nonnegative(s.sell_volume)
                    && s.imbalance_ratio.is_finite()
                    && (0.0..=1.0).contains(&s.imbalance_ratio)
                    && s.cvd_delta.is_finite()
                    && optional_finite(s.price_impact_bps)
                    && optional_finite(s.markout_5s)
                    && optional_finite(s.markout_15s)
                    && optional_finite(s.markout_60s)
                    && (self.closed_hour.is_some_and(|c| {
                        self.expected_venues.iter().any(|v| v == "binance")
                            && c.matches(s, self.now_ms)
                    }) || self.flow.windows.values().any(|w| {
                        self.window_valid(w)
                            && w.window_ms == s.window_ms
                            && u64::try_from(w.now_ts).ok() == Some(s.ts_ms)
                            && w.trade_count == s.trade_count
                    }))
            })
    }

    fn liquidation_valid(&self, id: &str) -> bool {
        self.liquidation
            .signals
            .iter()
            .find(|s| s.signal_id == id)
            .is_some_and(|s| {
                self.source(&s.symbol, s.ts_ms, s.read_only)
                    && positive(s.current_price)
                    && positive(s.cluster_price)
                    && positive(s.estimated_liquidation_notional)
                    && nonnegative(s.distance_bps)
                    && nonnegative(s.distance_usd)
                    && s.linked_active_trade_signal_ids
                        .iter()
                        .all(|id| self.active_valid(id))
            })
    }

    fn event_valid(&self, id: &str) -> bool {
        self.lifecycle
            .recent_events
            .iter()
            .find(|e| e.event_id == id)
            .is_some_and(|e| {
                self.source(&e.symbol, e.observed_at_ms, true)
                    && positive(e.price)
                    && nonnegative(e.notional)
                    && e.distance_bps.is_finite()
            })
    }

    fn wall_valid(&self, id: &str) -> bool {
        self.walls.signals.iter().find(|s|s.signal_id==id).is_some_and(|s| {
            self.source(&s.symbol,s.ts_ms,s.read_only) && positive(s.wall_price)
                && nonnegative(s.wall_notional_usd) && s.distance_to_mid_bps.is_finite()
                && s.consumed_ratio.is_finite() && (0.0..=1.0).contains(&s.consumed_ratio)
                && s.cancel_ratio.is_finite() && (0.0..=1.0).contains(&s.cancel_ratio)
                && optional_finite(s.aggressive_volume_against_wall) && optional_finite(s.post_touch_markout_bps)
                // Canonical caller filters old events BEFORE interpreting wall flags.
                && (self.lifecycle.recent_events.iter().any(|e|e.wall_id==s.wall_id && self.event_valid(&e.event_id))
                    || self.lifecycle.tracked_walls.iter().any(|w|w.wall_id==s.wall_id
                        && self.source(&w.symbol,w.last_seen_ms,true) && positive(w.price) && nonnegative(w.notional)))
        })
    }

    fn structural_valid(&self, id: &str) -> bool {
        self.structural
            .signals
            .iter()
            .find(|s| s.signal_id == id)
            .is_some_and(|s| {
                self.source(&s.symbol, s.ts_ms, s.read_only)
                    && positive(s.level_price)
                    && positive(s.current_price)
                    && optional_finite(s.sweep_distance_usd)
                    && optional_finite(s.sweep_distance_bps)
                    && s.linked_active_trade_signal_ids
                        .iter()
                        .all(|id| self.active_valid(id))
                    && s.linked_liquidation_signal_ids
                        .iter()
                        .all(|id| self.liquidation_valid(id))
                    && s.linked_wall_signal_ids
                        .iter()
                        .all(|id| self.event_valid(id))
                    && s.linked_wall_interpretation_signal_ids
                        .iter()
                        .all(|id| self.wall_valid(id))
            })
    }

    fn quality(&self, s: &ToxicSignal) -> Option<f64> {
        if !self.source(&s.symbol, s.ts_ms, s.read_only)
            || s.supporting_evidence.is_empty()
            || !s
                .supporting_evidence
                .iter()
                .all(|e| match e.source.as_str() {
                    "active_trade" => self.active_valid(&e.signal_id),
                    "liquidation" => self.liquidation_valid(&e.signal_id),
                    "wall_interpretation" => self.wall_valid(&e.signal_id),
                    "structural" => self.structural_valid(&e.signal_id),
                    _ => false,
                })
            || !s
                .linked_active_trade_signal_ids
                .iter()
                .all(|id| self.active_valid(id))
            || !s
                .linked_liquidation_signal_ids
                .iter()
                .all(|id| self.liquidation_valid(id))
            || !s
                .linked_wall_lifecycle_signal_ids
                .iter()
                .all(|id| self.event_valid(id))
            || !s
                .linked_wall_interpretation_signal_ids
                .iter()
                .all(|id| self.wall_valid(id))
            || !s
                .linked_structural_signal_ids
                .iter()
                .all(|id| self.structural_valid(id))
        {
            return None;
        }
        let mut quality: Option<f64> = None;
        // Use the windows that actually produced linked active evidence. For a
        // wall-only candidate use the shortest observed live trade window.
        let mut active_ids: std::collections::BTreeSet<&str> = s
            .linked_active_trade_signal_ids
            .iter()
            .map(String::as_str)
            .collect();
        let mut liquidation_ids: std::collections::BTreeSet<&str> = s
            .linked_liquidation_signal_ids
            .iter()
            .map(String::as_str)
            .collect();
        let mut structural_ids: std::collections::BTreeSet<&str> = s
            .linked_structural_signal_ids
            .iter()
            .map(String::as_str)
            .collect();
        for evidence in &s.supporting_evidence {
            match evidence.source.as_str() {
                "active_trade" => {
                    active_ids.insert(&evidence.signal_id);
                }
                "liquidation" => {
                    liquidation_ids.insert(&evidence.signal_id);
                }
                "structural" => {
                    structural_ids.insert(&evidence.signal_id);
                }
                _ => {}
            }
        }
        for structure in self
            .structural
            .signals
            .iter()
            .filter(|x| structural_ids.contains(x.signal_id.as_str()))
        {
            active_ids.extend(
                structure
                    .linked_active_trade_signal_ids
                    .iter()
                    .map(String::as_str),
            );
            liquidation_ids.extend(
                structure
                    .linked_liquidation_signal_ids
                    .iter()
                    .map(String::as_str),
            );
        }
        for liquidation in self
            .liquidation
            .signals
            .iter()
            .filter(|x| liquidation_ids.contains(x.signal_id.as_str()))
        {
            active_ids.extend(
                liquidation
                    .linked_active_trade_signal_ids
                    .iter()
                    .map(String::as_str),
            );
        }
        let uses_hour = self.active.signals.iter().any(|a| {
            active_ids.contains(a.signal_id.as_str())
                && self.closed_hour.is_some_and(|c| c.matches(a, self.now_ms))
        });
        let mut windows: Vec<_> = self
            .active
            .signals
            .iter()
            .filter(|a| active_ids.contains(a.signal_id.as_str()))
            .filter_map(|a| {
                self.flow.windows.values().find(|w| {
                    w.window_ms == a.window_ms && u64::try_from(w.now_ts).ok() == Some(a.ts_ms)
                })
            })
            .collect();
        if windows.is_empty() {
            windows.push(
                self.flow
                    .windows
                    .values()
                    .filter(|w| self.window_valid(w))
                    .min_by_key(|w| w.window_ms)?,
            );
        }
        for w in windows {
            let q = self.window_quality(w, uses_hour)?;
            quality = Some(quality.map_or(q, |previous| previous.min(q)));
        }
        quality
    }

    fn window_quality(&self, w: &FlowWindow, uses_hour: bool) -> Option<f64> {
        if !self.window_valid(w) || !w.data_quality.has_books {
            return None;
        }
        let expected: std::collections::BTreeSet<_> =
            self.expected_venues.iter().map(|v| v.as_str()).collect();
        if expected.is_empty() {
            return None;
        }
        let mut trades = expected
            .iter()
            .filter(|v| {
                w.venue_breakdown.get(**v).is_some_and(|row| {
                    nonnegative(row.aggressive_buy_btc)
                        && nonnegative(row.aggressive_sell_btc)
                        && positive(row.aggressive_buy_btc + row.aggressive_sell_btc)
                        && row.trade_count > 0
                        && row.last_trade_ts.is_some_and(|ts| {
                            fresh(ts, self.now_ms, TRADE_MAX_AGE_MS)
                                && ts <= w.now_ts
                                && w.now_ts.saturating_sub(ts) <= TRADE_MAX_AGE_MS
                        })
                })
            })
            .count();
        if uses_hour {
            if !expected.contains("binance") {
                return None;
            }
            trades = trades.min(1);
        }
        let books = expected
            .iter()
            .filter(|v| {
                w.data_quality.active_venues.iter().any(|x| x == **v)
                    && !w.data_quality.stale_venues.iter().any(|x| x == **v)
            })
            .count();
        if trades == 0 || books == 0 {
            return None;
        }
        // Four equally weighted observed components. Missing configured venues
        // remain in the denominator; toxicity/confidence never contributes.
        let price = f64::from(w.mid_end.is_some_and(positive));
        let spread = f64::from(w.spread_bps_median.is_some_and(nonnegative));
        let q = 25.0
            * (trades as f64 / expected.len() as f64
                + books as f64 / expected.len() as f64
                + price
                + spread);
        Some((q * 100.0).round() / 100.0)
    }
}

/// Builds the exact live path used by both REST and the server notification loop.
/// A current derived-signal timestamp cannot authorize stale upstream metrics.
#[allow(clippy::too_many_arguments)]
pub fn build_live_fusion_report(
    symbol: &str,
    flow: &FlowState,
    sweep: &crate::types::sweep::SweepState,
    markout: &crate::types::markout::MarkoutState,
    liquidation: &crate::types::liquidation::LiquidationState,
    wall_state: &crate::types::orderbook_wall::OrderbookWallLifecycleState,
    expected_venues: &[String],
    now_ms: i64,
    closed_hour: Option<&super::closed_hour_evidence::ClosedHourEvidence>,
) -> ToxicSignalRecentResponse {
    use super::{
        active_trade_toxicity_service::build_active_trade_toxicity_recent,
        liquidation_toxicity_service::build_liquidation_toxicity_recent,
        orderbook_wall_interpretation_service::build_orderbook_wall_interpretation_recent,
        orderbook_wall_lifecycle::build_orderbook_wall_lifecycle_report,
        structural_toxicity_service::build_structural_toxicity_recent,
        toxic_signal_fusion_service::build_toxic_signal_fusion_recent,
    };
    let mut wall_state = wall_state.clone();
    wall_state.recent_events.retain(|e| {
        e.symbol.eq_ignore_ascii_case(symbol) && fresh_fusion_source(e.observed_at_ms, now_ms)
    });
    wall_state.tracked_walls.retain(|w| {
        w.symbol.eq_ignore_ascii_case(symbol) && fresh_fusion_source(w.last_seen_ms, now_ms)
    });
    // A rolling window is not a closed exchange candle. Hourly inputs have their
    // own complete source and must not inherit reconstructed endpoint-only OHLC.
    let mut flow = flow.clone();
    flow.windows
        .retain(|_, w| w.window_ms != super::closed_hour_evidence::HOUR_MS as u64);
    let flow = &flow;
    let mut active = build_active_trade_toxicity_recent(symbol, flow, sweep, markout);
    if let Some(signal) = closed_hour.and_then(|c| c.signal(symbol, now_ms)) {
        active.signals.push(signal);
    }
    let liq = build_liquidation_toxicity_recent(symbol, liquidation, flow, sweep, markout);
    let lifecycle = build_orderbook_wall_lifecycle_report(&wall_state, &active, &liq);
    let walls = build_orderbook_wall_interpretation_recent(symbol, &lifecycle, &active, &liq);
    let structural = build_structural_toxicity_recent(symbol, &active, &liq, &lifecycle, &walls);
    let mut report =
        build_toxic_signal_fusion_recent(symbol, &active, &liq, &lifecycle, &walls, &structural);
    let raw_ready = wall_state.read_only
        && !wall_state.runtime_modified
        && wall_state.analysis_mode == "analysis_only"
        && sweep.symbol.eq_ignore_ascii_case(symbol)
        && fresh(sweep.updated_at, now_ms, FLOW_MAX_AGE_MS)
        && sweep.results.values().all(|s| {
            s.symbol.eq_ignore_ascii_case(symbol)
                && optional_finite(s.price_impact_bps)
                && optional_finite(s.price_start)
                && optional_finite(s.price_end)
                && nonnegative(s.swept_volume_btc)
                && nonnegative(s.swept_volume_usd)
        })
        && markout.symbol.eq_ignore_ascii_case(symbol)
        && fresh(markout.updated_at, now_ms, FLOW_MAX_AGE_MS)
        && markout.summaries.values().all(|m| {
            [&m.buy, &m.sell].iter().all(|v| {
                optional_finite(v.avg_markout_bps)
                    && optional_finite(v.volume_weighted_markout_bps)
                    && nonnegative(v.volume_btc)
                    && nonnegative(v.volume_usd)
            })
        })
        && (!liquidation.metrics.enabled
            || (liquidation.symbol.eq_ignore_ascii_case(symbol)
                && fresh(liquidation.updated_at, now_ms, SOURCE_MAX_AGE_MS)));
    if raw_ready {
        FusionQualityContext {
            flow,
            active: &active,
            liquidation: &liq,
            lifecycle: &lifecycle,
            walls: &walls,
            structural: &structural,
            expected_venues,
            now_ms,
            closed_hour,
        }
        .hydrate(&mut report);
    }
    report
}
