use axum::{
    extract::{Query, State},
    Json,
};
use serde::Deserialize;

use crate::{
    app::AppState,
    contract_whale_monitor::aggregator::market_context_from_snapshots,
    liquidation_cascade_predictor::{
        analyze_liquidation_cascade, input_from_runtime_state, leverage_map_from_liquidation_state,
        liquidity_gap_from_input, LcpCascadeResponse, LcpInput, LcpLeverageMapResponse,
        LcpLiquidityGapResponse,
    },
    market_regime_engine::normalize_market_symbol,
    normalizers::symbol::{canonical_base_asset, canonical_perp_symbol},
    normalizers::trade::now_ms,
    storage::contract_whale_repo::ContractWhaleRepo,
    types::{
        liquidation::{empty_liquidation_state, LiquidationState},
        sweep::SweepState,
    },
};

#[derive(Debug, Deserialize, Default)]
pub struct LiquidationCascadeQuery {
    pub symbol: Option<String>,
}

pub async fn liquidation_cascade_route(
    State(state): State<AppState>,
    Query(query): Query<LiquidationCascadeQuery>,
) -> Json<LcpCascadeResponse> {
    let input = build_latest_lcp_input(&state, query.symbol.as_deref());
    Json(analyze_liquidation_cascade(&input))
}

pub async fn liquidation_leverage_map_route(
    State(state): State<AppState>,
    Query(query): Query<LiquidationCascadeQuery>,
) -> Json<LcpLeverageMapResponse> {
    let symbol = requested_symbol(&state, query.symbol.as_deref());
    let liquidation_state =
        liquidation_state_for_symbol(&symbol, &state.liquidation_state(), now_ms());
    Json(leverage_map_from_liquidation_state(
        &symbol,
        &liquidation_state,
    ))
}

pub async fn liquidation_liquidity_gap_route(
    State(state): State<AppState>,
    Query(query): Query<LiquidationCascadeQuery>,
) -> Json<LcpLiquidityGapResponse> {
    let input = build_latest_lcp_input(&state, query.symbol.as_deref());
    Json(liquidity_gap_from_input(&input))
}

fn build_latest_lcp_input(state: &AppState, requested: Option<&str>) -> LcpInput {
    let symbol = requested_symbol(state, requested);
    let now = now_ms();
    let (oi_change_pct, funding_rate) = state
        .contract_whale_store()
        .map(|store| {
            let from = now.saturating_sub(10 * 60_000);
            let oi_snapshots = store
                .list_contract_oi_snapshots_between(&symbol, from, now)
                .unwrap_or_default();
            let funding_snapshots = store
                .list_contract_funding_snapshots_between(&symbol, from, now)
                .unwrap_or_default();
            let context =
                market_context_from_snapshots(&oi_snapshots, &funding_snapshots, &symbol, now);
            (context.oi_change_pct, context.funding_rate)
        })
        .unwrap_or((None, None));

    let flow_state = state.flow_state_for_symbol(&symbol);
    let liquidation_state = liquidation_state_for_symbol(&symbol, &state.liquidation_state(), now);
    let mut input = input_from_runtime_state(
        &symbol,
        &flow_state,
        &liquidation_state,
        oi_change_pct,
        funding_rate,
    );
    // A fresh book withdrawal is an observed proxy, never a measured price-depth gap.
    let (bid, ask) = observed_depth_withdrawal(&state.sweep_state(), &symbol, now);
    input.bid_depth_withdrawal = bid;
    input.ask_depth_withdrawal = ask;
    input
}

fn observed_depth_withdrawal(
    sweep: &SweepState,
    symbol: &str,
    now: i64,
) -> (Option<f64>, Option<f64>) {
    if same_market_base(&sweep.symbol, symbol)
        && sweep.quality.has_books
        && sweep.updated_at > 0
        && now.saturating_sub(sweep.updated_at) <= 120_000
        && sweep.updated_at <= now.saturating_add(5_000)
    {
        if let Some(liquidity) = sweep
            .results
            .values()
            .filter(|result| same_market_base(&result.symbol, symbol))
            .filter_map(|result| result.liquidity.as_ref())
            .filter(|value| same_market_base(&value.symbol, symbol))
            .min_by_key(|value| value.window_ms)
        {
            return (
                valid_depth_withdrawal(
                    liquidity.bid_depth_start_btc,
                    liquidity.bid_depth_end_btc,
                    liquidity.bid_depth_drop_ratio,
                ),
                valid_depth_withdrawal(
                    liquidity.ask_depth_start_btc,
                    liquidity.ask_depth_end_btc,
                    liquidity.ask_depth_drop_ratio,
                ),
            );
        }
    }
    (None, None)
}

fn valid_depth_withdrawal(start: Option<f64>, end: Option<f64>, ratio: Option<f64>) -> Option<f64> {
    match (start, end, ratio) {
        (Some(start), Some(end), Some(ratio))
            if start.is_finite()
                && start > 0.0
                && end.is_finite()
                && end >= 0.0
                && ratio.is_finite()
                && (0.0..=1.0).contains(&ratio)
                && ((start - end).max(0.0) / start - ratio).abs() <= 0.001 =>
        {
            Some(ratio)
        }
        _ => None,
    }
}

fn same_market_base(observed: &str, requested: &str) -> bool {
    canonical_base_asset(observed).is_some_and(|base| Some(base) == canonical_base_asset(requested))
}

#[cfg(test)]
mod depth_tests {
    use super::*;
    use crate::types::sweep::{
        LiquidityThinnessResult, SweepDirection, SweepQuality, SweepResult, SweepState,
    };
    use std::collections::BTreeMap;

    fn observed_sweep(at: i64) -> SweepState {
        SweepState {
            symbol: "BTC-PERP".into(),
            updated_at: at,
            windows_ms: vec![60_000],
            quality: SweepQuality {
                has_trades: false,
                has_books: true,
                active_venues: vec![],
                stale_venues: vec![],
            },
            results: BTreeMap::from([(
                "60000".into(),
                SweepResult {
                    symbol: "BTC-PERP".into(),
                    window_ms: 60_000,
                    direction: SweepDirection::None,
                    sweep_detected: false,
                    swept_volume_btc: 0.0,
                    swept_volume_usd: 0.0,
                    aggressive_buy_btc: 0.0,
                    aggressive_sell_btc: 0.0,
                    net_aggressive_btc: 0.0,
                    trade_count: 0,
                    same_direction_trade_count: 0,
                    price_start: None,
                    price_end: None,
                    price_impact_bps: None,
                    leader_venue: None,
                    venue_breakdown: BTreeMap::new(),
                    liquidity: Some(LiquidityThinnessResult {
                        symbol: "BTC-PERP".into(),
                        window_ms: 60_000,
                        bid_depth_start_btc: Some(10.0),
                        bid_depth_end_btc: Some(6.0),
                        bid_depth_drop_ratio: Some(0.4),
                        ..LiquidityThinnessResult::default()
                    }),
                    reason_codes: vec![],
                },
            )]),
        }
    }

    #[test]
    fn fresh_observed_book_withdrawal_is_a_proxy_but_stale_book_is_unavailable() {
        let mut sweep = observed_sweep(1_000_000);
        assert_eq!(
            observed_depth_withdrawal(&sweep, "BTC", 1_000_001),
            (Some(0.4), None)
        );
        assert_eq!(
            observed_depth_withdrawal(&sweep, "BTC", 1_200_001),
            (None, None)
        );
        sweep.quality.has_books = false;
        assert_eq!(
            observed_depth_withdrawal(&sweep, "BTC", 1_000_001),
            (None, None)
        );
        sweep.quality.has_books = true;
        assert_eq!(
            observed_depth_withdrawal(&sweep, "ETH", 1_000_001),
            (None, None)
        );
    }

    #[test]
    fn only_causal_book_withdrawal_is_accepted_as_a_proxy() {
        assert!(same_market_base("BTC-PERP", "BTC"));
        assert!(!same_market_base("ETH-PERP", "BTC"));
        assert_eq!(
            valid_depth_withdrawal(Some(10.0), Some(6.0), Some(0.4)),
            Some(0.4)
        );
        assert_eq!(valid_depth_withdrawal(None, Some(6.0), Some(0.4)), None);
        assert_eq!(
            valid_depth_withdrawal(Some(10.0), Some(6.0), Some(0.9)),
            None
        );
    }
}

fn requested_symbol(state: &AppState, requested: Option<&str>) -> String {
    requested
        .map(normalize_market_symbol)
        .unwrap_or_else(|| normalize_market_symbol(&state.config().symbol))
}

fn liquidation_state_for_symbol(
    requested_symbol: &str,
    observed_state: &LiquidationState,
    now: i64,
) -> LiquidationState {
    let requested_base = canonical_base_asset(requested_symbol);
    let observed_base = canonical_base_asset(&observed_state.symbol);
    if requested_base.is_some() && requested_base == observed_base {
        return observed_state.clone();
    }

    let mut unavailable = empty_liquidation_state(now);
    unavailable.symbol = canonical_perp_symbol(requested_symbol)
        .unwrap_or_else(|| requested_symbol.trim().to_ascii_uppercase());
    unavailable.metrics.reason_codes = vec!["liquidation_symbol_unavailable".to_string()];
    unavailable
}

#[cfg(test)]
mod tests {
    use super::liquidation_state_for_symbol;
    use crate::types::{
        liquidation::{
            empty_liquidation_state, EstimatedLiquidationCluster, LiquidationClusterSide,
        },
        toxic::ToxicDirection,
    };

    #[test]
    fn mismatched_global_liquidation_state_becomes_symbol_scoped_unavailable_state() {
        let mut btc_state = empty_liquidation_state(100);
        btc_state.symbol = "BTC-PERP".to_string();
        btc_state.metrics.enabled = true;
        btc_state.metrics.current_mid = Some(100_000.0);
        btc_state.metrics.dominant_direction = ToxicDirection::Buy;
        btc_state.recent_clusters = vec![EstimatedLiquidationCluster {
            side: LiquidationClusterSide::ShortAbove,
            price: 100_500.0,
            distance_bps: 50.0,
            cluster_notional_usd: 25_000_000.0,
            cluster_density: 0.9,
            touched_snapshots: 4,
            first_seen_ts: 10,
            last_seen_ts: 90,
            reason_codes: vec!["price_cluster_detected".to_string()],
        }];

        let scoped = liquidation_state_for_symbol("ETH", &btc_state, 200);

        assert_eq!(scoped.symbol, "ETH-PERP");
        assert!(!scoped.metrics.enabled);
        assert_eq!(scoped.metrics.current_mid, None);
        assert!(scoped.recent_clusters.is_empty());
        assert_eq!(
            scoped.metrics.reason_codes,
            vec!["liquidation_symbol_unavailable".to_string()]
        );
    }

    #[test]
    fn canonical_matching_liquidation_state_preserves_observed_clusters() {
        let mut btc_state = empty_liquidation_state(100);
        btc_state.symbol = "BTC-PERP".to_string();
        btc_state.metrics.enabled = true;
        btc_state.metrics.current_mid = Some(100_000.0);

        let scoped = liquidation_state_for_symbol("BTCUSDT", &btc_state, 200);

        assert_eq!(scoped.symbol, "BTC-PERP");
        assert!(scoped.metrics.enabled);
        assert_eq!(scoped.metrics.current_mid, Some(100_000.0));
    }
}
