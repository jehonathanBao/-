#![recursion_limit = "512"]

use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
    behavior_process::{build_behavior_processes, BehaviorProcessState},
    config::ContractWhaleRuntimeConfig,
    execution_process::{
        build_execution_processes, sampled_forced_candidates, ExecutionPricePoint,
    },
    types::{
        ContractFlowBucket, ContractLiquidationBucket, ContractWhaleMarketContext,
        ContractWhaleSignal,
    },
};

const END: i64 = 1_791_234_000_000;

fn moderate(id: &str, end: i64, buy: bool) -> ContractWhaleSignal {
    serde_json::from_value(serde_json::json!({
        "id":id,"ts":end-1,"symbol":"BTC","windowSec":60,
        "signalType":if buy {"aggressive_buy"} else {"aggressive_sell"},
        "direction":if buy {"buy"} else {"sell"},"severity":"medium","score":50,
        "totalVolumeBtc":100.0,"netVolumeBtc":if buy {20.0} else {-20.0},
        "totalNotionalUsd":10_000.0,"dominance":0.2,"orderPriceUsd":100.0,
        "priceMovePct":if buy {0.15} else {-0.15},
        "priceResponseType":"no_clear_response","flowDirection":"balanced",
        "dynamicThresholds":{"followPct":0.05,"noFollowPct":0.02},
        "mainExchange":"binance","activeContractSources":["binance"],"exchanges":[],
        "dataQuality":95,"discordEligible":false,"discordSent":false,
        "discordReason":"candidate","finalResult":"candidate",
        "readOnly":true,"analysisOnly":true,"executionEnabled":false,
        "spotConfirmation":{"status":"confirmed","confirmationType":"confirms_contract_direction",
          "direction":if buy {"buy"} else {"sell"},"score":80,"latestSignalAt":end-1},
        "sustainedFlow":{"version":"sustained_public_flow_v2","windowSec":60,
          "observedBins":6,"expectedBins":6,"baselineBins":120,"coverage":1.0,
          "alignedBinFraction":1.0,"netParticipation":0.2,"anomalyPercentile":99.0,
          "admissionReason":"concentrated_directional_flow","status":"candidate",
          "attribution":if buy {"persistent_buy_pressure_unattributed"} else {"persistent_sell_pressure_unattributed"}}
    })).unwrap()
}

fn rows(buy: bool) -> Vec<ContractWhaleSignal> {
    vec![moderate("a", END - 60_000, buy), moderate("b", END, buy)]
}

fn path(now: i64, buy: bool) -> Vec<ExecutionPricePoint> {
    (END - 180_000..=now)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < END - 120_000 {
                100.0
            } else {
                100.0
                    + if buy { 1.0 } else { -1.0 }
                        * ((ts - (END - 120_000)) as f64 / 120_000.0).min(1.0)
                        * 0.4
            },
        })
        .collect()
}

#[test]
fn visible_passive_execution_qualifies_only_in_shadow_with_exact_source_contract() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        execution_process::evaluate_source_admission,
        passive_execution::PassiveExecutionEvidence,
        types::ContractWhaleStructureInterpretation,
    };
    let mut signals = rows(false);
    for signal in &mut signals {
        signal.sustained_flow = None;
        signal.classification_v2.structure_interpretation =
            ContractWhaleStructureInterpretation::DownsideAbsorption;
        signal.price_move_pct = Some(0.0);
        signal.spot_confirmation.direction = "buy".into();
        signal.passive_execution = Some(PassiveExecutionEvidence {
            discovery: None,
            version: "binance_passive_visible_v2".into(),
            status: "supported".into(), side: "buy".into(),
            window_sec: 60, assessed_at_ms: signal.ts, coverage: 1.0,
            coverage_semantics: "activity_slot_coverage_not_feed_completeness".into(),
            independent_bins: 6, matched_notional_usd: 2_000_000.0,
            replenished_notional_usd: 1_000_000.0,
            reasons: vec!["visible_normal_quantity_transaction_clock".into()],
        });
        let evidence = signal.passive_execution.as_ref().unwrap();
        assert!(!evidence.supports(signal));
        assert!(evidence.supports_visible(signal));
        for case in ["time", "side", "window", "basis"] {
            let mut bad = evidence.clone();
            match case {
                "time" => bad.assessed_at_ms += 1,
                "side" => bad.side = "sell".into(),
                "window" => bad.window_sec = 300,
                _ => bad.reasons.clear(),
            }
            assert!(!bad.supports_visible(signal), "{case}");
        }
        assert!(evaluate_source_admission(signal).source_qualified);
    }
    let now = END + 30_000;
    let output = build_execution_processes(&signals, &path(now, true), now);
    assert_eq!(output[0].process.behavior, "downside_absorption");
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
    assert!(output[0].process.supporting_evidence.contains(
        &"matched_passive_execution_and_replenishment".into()));
    assert!(!output[0].process.missing_evidence.contains(
        &"closed_persistent_flow_or_matched_passive_execution".into()));
    assert!(build_behavior_processes(&signals, now).iter()
        .all(|p| !p.state.is_actionable()), "V1 must not silently promote V2 evidence");
}

#[test]
fn moderate_persistent_flow_uses_signed_price_and_closed_persistence_without_extreme_tape() {
    let signals = rows(true);
    assert!(!build_behavior_processes(&signals, END + 30_000)[0]
        .state
        .is_actionable());
    let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
    assert_eq!(output[0].process.behavior, "persistent_buy_pressure");
    assert!(output[0]
        .process
        .process_id
        .starts_with("cwm-execution-v2:"));
    assert_eq!(
        output[0].market_validation.coverage_semantics,
        "activity_slot_coverage_not_feed_completeness"
    );
    assert_eq!(
        output[0].market_validation.price_source,
        "monitor_btc_composite_mid"
    );
    assert!(output[0].process.forecast_shadow_only);
    assert_eq!(signals[0].net_volume_btc, 20.0);
}

#[test]
fn moderate_sell_pressure_uses_the_same_signed_acceptance_rules() {
    let output = build_execution_processes(&rows(false), &path(END + 30_000, false), END + 30_000);
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
    assert_eq!(output[0].process.direction_bias, "bearish");
}

#[test]
fn flat_adverse_missing_or_contradictory_event_evidence_cannot_confirm() {
    for case in [
        "flat",
        "adverse",
        "missing",
        "spot_divergence",
        "source_degraded",
    ] {
        let mut signals = rows(true);
        for row in &mut signals {
            match case {
                "flat" => row.price_move_pct = Some(0.0),
                "adverse" => row.price_move_pct = Some(-0.15),
                "missing" => row.price_move_pct = None,
                "spot_divergence" => row.spot_confirmation.status = "divergent".into(),
                _ => {
                    row.classification_v2.evidence.evidence_degraded = true;
                    row.classification_v2.evidence.degradation_reasons =
                        vec!["feed_sequence_gap".into()];
                }
            }
        }
        let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
        assert!(
            output.iter().all(|p| !matches!(
                p.process.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            )),
            "{case}"
        );
    }
}

#[test]
fn continuous_market_crossing_revokes_direction_without_new_signal() {
    let now = END + 60_000;
    let mut prices = path(now, true);
    for p in &mut prices {
        if p.ts_ms >= END {
            p.price = 99.0;
        }
    }
    let output = build_execution_processes(&rows(true), &prices, now);
    assert_eq!(output[0].process.state, BehaviorProcessState::Invalidated);
    assert_eq!(output[0].process.direction_bias, "unknown");
    assert!(output[0].market_validation.breakout_failure_observed);
    assert_eq!(
        output[0].process.invalidation_reference_semantics,
        "frozen_prior_60s_public_mid_extrema"
    );
}

#[test]
fn one_aberrant_tick_does_not_revoke_closed_pressure() {
    let now = END + 45_000;
    let mut prices = path(now, true);
    prices
        .iter_mut()
        .find(|p| p.ts_ms == END + 20_000)
        .unwrap()
        .price = 80.0;
    let output = build_execution_processes(&rows(true), &prices, now);
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
    assert!(!output[0].market_validation.breakout_failure_observed);
}

#[test]
fn crossing_without_a_prior_observed_break_does_not_claim_breakout_failure() {
    let now = END + 60_000;
    let mut prices = path(now, true);
    for p in &mut prices {
        p.price = if p.ts_ms < END { 100.0 } else { 99.0 };
    }
    let output = build_execution_processes(&rows(true), &prices, now);
    assert_eq!(output[0].process.state, BehaviorProcessState::Invalidated);
    assert!(!output[0].market_validation.breakout_failure_observed);
}

#[test]
fn invalid_or_tiny_declared_thresholds_cannot_admit_flat_noise() {
    for threshold in [0.0, -0.1, f64::NAN, 0.00001] {
        let mut signals = rows(true);
        for row in &mut signals {
            row.classification_v2.dynamic_thresholds.follow_pct = threshold;
            row.price_move_pct = Some(0.001);
        }
        let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
        assert!(output.iter().all(|p| !matches!(
            p.process.state,
            BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
        )));
    }
}

#[test]
fn fifteen_closed_minutes_can_confirm_low_participation_excess_without_extreme_tape() {
    let mut signal = moderate("long", END, true);
    signal.window_sec = 900;
    signal.net_volume_btc = 4.0;
    let flow = signal.sustained_flow.as_mut().unwrap();
    flow.window_sec = 900;
    flow.observed_bins = 15;
    flow.expected_bins = 15;
    flow.net_participation = 0.04;
    flow.admission_reason = "low_participation_persistent_excess".into();
    flow.baseline_participation_p95 = 0.01;
    let prices = (END - 960_000..=END + 30_000)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < END - 900_000 {
                100.0
            } else {
                100.0 + ((ts - (END - 900_000)) as f64 / 900_000.0).min(1.0) * 0.4
            },
        })
        .collect::<Vec<_>>();
    let output = build_execution_processes(&[signal], &prices, END + 30_000);
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
    assert_eq!(output[0].process.latest_closed_minute_bins, 15);
}

#[test]
fn missing_stale_partial_future_unsorted_and_conflicting_paths_fail_closed() {
    let now = END + 60_000;
    for case in [
        "missing",
        "stale",
        "partial",
        "future",
        "unsorted",
        "conflicting",
        "duplicate",
    ] {
        let mut prices = path(now, true);
        match case {
            "missing" => prices.clear(),
            "stale" => prices.retain(|p| p.ts_ms < END),
            "partial" => prices.retain(|p| p.ts_ms < END - 60_000 || p.ts_ms > END - 15_000),
            "future" => prices.push(ExecutionPricePoint {
                ts_ms: now + 1,
                price: 100.0,
            }),
            "unsorted" => prices.swap(1, 2),
            "conflicting" => prices.push(ExecutionPricePoint {
                ts_ms: now,
                price: 1.0,
            }),
            _ => prices.push(ExecutionPricePoint {
                ts_ms: now,
                price: 100.4,
            }),
        }
        let output = build_execution_processes(&rows(true), &prices, now);
        assert!(
            !matches!(
                output[0].process.state,
                BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
            ),
            "{case}"
        );
        assert_eq!(output[0].process.direction_bias, "unknown", "{case}");
        assert!(!output[0].process.missing_evidence.is_empty());
    }
}

#[test]
fn fresh_price_cannot_refresh_expired_execution_source() {
    let now = END + 181_000;
    let output = build_execution_processes(&rows(true), &path(now, true), now);
    assert_eq!(output[0].process.state, BehaviorProcessState::Expired);
    assert_eq!(output[0].process.direction_bias, "unknown");
}

#[test]
fn overlapping_or_duplicated_source_windows_do_not_create_persistence() {
    let mut signals = vec![moderate("a", END, true), moderate("b", END, true)];
    signals.push(signals[0].clone());
    let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
    assert_eq!(output[0].process.independent_windows, 1);
    assert!(!matches!(
        output[0].process.state,
        BehaviorProcessState::Confirmed | BehaviorProcessState::Strengthened
    ));
}

#[test]
fn mutable_current_price_decoration_does_not_destroy_causal_source_deduplication() {
    let mut signals = rows(true);
    let mut decorated = signals[0].clone();
    decorated.current_market_price_usd = Some(777.0);
    decorated.impact_reason_codes = vec!["later_outcome_decoration".into()];
    signals.push(decorated);
    let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
    assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed);
    assert_eq!(output[0].process.independent_windows, 2);
}

#[test]
fn older_long_confirmation_cannot_be_borrowed_by_later_short_window() {
    let mut long = moderate("long", END - 120_000, true);
    long.window_sec = 900;
    let flow = long.sustained_flow.as_mut().unwrap();
    flow.window_sec = 900;
    flow.observed_bins = 15;
    flow.expected_bins = 15;
    let mut failed = moderate("failed", END - 60_000, true);
    // Preserve the same execution family while removing its latest acceptance.
    failed.classification_v2.flow_direction = btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleActiveFlowDirection::BuyDominant;
    failed.price_move_pct = None;
    let last = moderate("last", END, true);
    let prices = (END - 1_080_000..=END + 30_000)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: if ts < END - 1_020_000 { 100.0 } else { 100.4 },
        })
        .collect::<Vec<_>>();
    let output = build_execution_processes(&[long, failed, last], &prices, END + 30_000);
    assert_eq!(output[0].process.latest_closed_minute_bins, 0);
    assert_eq!(output[0].process.state, BehaviorProcessState::Waiting);
}

#[test]
fn truncated_original_anchor_cannot_reset_boundary_or_revive_direction() {
    let mut signals = rows(true);
    let identity = format!("cwm-process:BTC:{}", END - 300_001);
    for row in &mut signals {
        row.sustained_flow.as_mut().unwrap().process_id = Some(identity.clone());
        row.id = format!("{identity}:{}", row.ts + 1);
    }
    let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
    assert_eq!(output[0].process.direction_bias, "unknown");
    assert!(output[0].market_validation.prior_low_usd.is_none());
    assert!(output[0].process.invalidation_reference_price_usd.is_none());
    assert!(output[0]
        .process
        .missing_evidence
        .contains(&"original_execution_anchor_not_loaded".into()));
}

#[test]
fn degraded_source_cannot_publish_a_current_direction_from_price_alone() {
    let mut signals = rows(true);
    for row in &mut signals {
        row.classification_v2.flow_direction = btc_toxic_flow_monitor_rs::contract_whale_monitor::types::ContractWhaleActiveFlowDirection::BuyDominant;
        row.data_quality = 79;
    }
    let output = build_execution_processes(&signals, &path(END + 30_000, true), END + 30_000);
    assert_eq!(output[0].process.direction_bias, "unknown");
    assert_eq!(output[0].market_validation.current_direction, "unknown");
}

fn sampled_window(
    end: i64,
    buy: bool,
) -> (Vec<ContractFlowBucket>, Vec<ContractLiquidationBucket>) {
    let flow = (end - 120_000..end)
        .step_by(1_000)
        .map(|ts| ContractFlowBucket {
            ts_bucket: ts,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            buy_volume_btc: if buy { 0.6 } else { 0.4 },
            sell_volume_btc: if buy { 0.4 } else { 0.6 },
            buy_notional_usd: if buy { 60.0 } else { 40.0 },
            sell_notional_usd: if buy { 40.0 } else { 60.0 },
            trade_count: 10,
            vwap: Some(
                100.0 + (ts - (end - 60_000)) as f64 / 60_000.0 * if buy { 0.2 } else { -0.2 },
            ),
            ..Default::default()
        })
        .collect();
    let liqs = (end - 60_000..end)
        .step_by(1_000)
        .map(|ts| ContractLiquidationBucket {
            ts_bucket: ts,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            long_liq_btc: if buy { 0.0 } else { 0.3 },
            short_liq_btc: if buy { 0.3 } else { 0.0 },
            liq_notional_usd: 30.0,
            order_count: 1,
            ..Default::default()
        })
        .collect();
    (flow, liqs)
}

#[test]
fn real_sampled_buckets_produce_forced_carriers_and_confirm_v2_without_promoting_v1() {
    let config = ContractWhaleRuntimeConfig::default();
    for buy in [true, false] {
        let mut signals = vec![];
        for end in [END - 60_000, END] {
            let (flow, liqs) = sampled_window(end, buy);
            let mut candidates = sampled_forced_candidates(
                &flow,
                &liqs,
                "BTC",
                end,
                end - 3_600_000,
                &ContractWhaleMarketContext::default(),
                &config,
            );
            assert_eq!(candidates.len(), 1);
            assert!(candidates[0].liquidation_ratio.unwrap() >= 0.25);
            assert_eq!(
                candidates[0]
                    .sustained_flow
                    .as_ref()
                    .unwrap()
                    .admission_reason,
                "direct_sampled_forced_flow"
            );
            // Real detector context has no synchronized spot stream in this fixture.
            // Forced V2 uses direct sampled flow + price, never fabricates spot or OI.
            signals.append(&mut candidates);
        }
        assert!(build_behavior_processes(&signals, END + 30_000)
            .iter()
            .all(|p| !p.state.is_actionable()));
        let output = build_execution_processes(&signals, &path(END + 30_000, buy), END + 30_000);
        assert_eq!(output[0].process.state, BehaviorProcessState::Confirmed,
            "producer evidence: {:?}; dq={}; net={}; total={}; follow={:?}; move={:?}; sustained={:?}",
            signals[0].classification_v2.evidence, signals[0].data_quality,
            signals[0].net_volume_btc, signals[0].total_volume_btc,
            signals[0].classification_v2.dynamic_thresholds, signals[0].price_move_pct, signals[0].sustained_flow);
        assert_eq!(
            output[0].process.behavior,
            if buy {
                "short_squeeze"
            } else {
                "long_liquidation_cascade"
            }
        );
    }
}

#[test]
fn absent_wrong_symbol_or_opposing_liquidations_cannot_create_forced_candidates() {
    let config = ContractWhaleRuntimeConfig::default();
    let (flow, liqs) = sampled_window(END, true);
    assert!(sampled_forced_candidates(
        &flow,
        &[],
        "BTC",
        END,
        END - 3_600_000,
        &Default::default(),
        &config
    )
    .is_empty());
    for case in ["wrong_symbol", "opposite", "duplicate"] {
        let mut changed = liqs.clone();
        match case {
            "wrong_symbol" => changed.iter_mut().for_each(|p| p.symbol = "ETH".into()),
            "opposite" => changed.iter_mut().for_each(|p| {
                p.long_liq_btc = p.short_liq_btc;
                p.short_liq_btc = 0.0;
            }),
            _ => changed.extend(liqs.iter().cloned()),
        }
        let candidates = sampled_forced_candidates(
            &flow,
            &changed,
            "BTC",
            END,
            END - 3_600_000,
            &Default::default(),
            &config,
        );
        if case == "duplicate" {
            assert_eq!(candidates[0].liquidation_short_btc, 18.0);
        } else {
            assert!(candidates.is_empty());
        }
    }
}
