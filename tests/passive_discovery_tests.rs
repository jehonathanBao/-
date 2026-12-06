use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::{
        config::ContractWhaleRuntimeConfig,
        passive_discovery::sampled_passive_candidates,
        passive_execution::{PassiveExecutionEvidence, VisiblePassiveExecutionTracker},
        sustained_flow::sampled_sustained_candidates,
        types::{
            ContractFlowBucket, ContractWhaleActiveFlowDirection, ContractWhaleMarketContext,
            ContractWhaleMarketType, ContractWhaleSignal, ContractWhaleSourceRole,
        },
    },
    market_data::execution_stream::{
        ExecutionMarket, ExecutionProvenance, ExecutionStreamEvent, VisibleExecutionBook,
        VisibleExecutionTrade,
    },
    types::market::{AggressorSide, NormalizedBook, NormalizedTrade, Venue},
};

const END: i64 = 10_800_000;

fn provenance(ts: i64) -> ExecutionProvenance {
    ExecutionProvenance {
        market: ExecutionMarket::BinanceUsdsPerpetual,
        provider_symbol: "BTCUSDT".into(),
        epoch: 1,
        received_at_ms: ts + 30,
        event_time_ms: ts + 20,
        transaction_time_ms: ts,
    }
}

fn push(tracker: &mut VisiblePassiveExecutionTracker, event: ExecutionStreamEvent) {
    let at = match &event {
        ExecutionStreamEvent::Book(b) => b.provenance.received_at_ms,
        ExecutionStreamEvent::Trade(t) => t.provenance.received_at_ms,
        ExecutionStreamEvent::Reset { received_at_ms, .. } => *received_at_ms,
    };
    tracker.on_event(event, at);
}

fn book(ts: i64, bid_qty: f64, ask_qty: f64, id: u64) -> ExecutionStreamEvent {
    ExecutionStreamEvent::Book(VisibleExecutionBook {
        book: NormalizedBook {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts,
            best_bid: 60_000.0,
            best_ask: 60_001.0,
            mid: 60_000.5,
            spread_bps: 0.17,
            bids: vec![(60_000.0, bid_qty)],
            asks: vec![(60_001.0, ask_qty)],
            bid_depth_btc_10bps: bid_qty,
            ask_depth_btc_10bps: ask_qty,
            bid_depth_usd_10bps: bid_qty * 60_000.0,
            ask_depth_usd_10bps: ask_qty * 60_001.0,
            imbalance_10bps: 0.0,
        },
        provenance: provenance(ts),
        first_update_id: id,
        final_update_id: id,
        previous_final_update_id: id.saturating_sub(1).max(1),
    })
}

fn trade(ts: i64, side: AggressorSide, normal: f64, id: u64) -> ExecutionStreamEvent {
    let price = if side == AggressorSide::Buy {
        60_001.0
    } else {
        60_000.0
    };
    ExecutionStreamEvent::Trade(VisibleExecutionTrade {
        trade: NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts,
            price,
            size_btc: normal,
            size_usd: normal * price,
            aggressor_side: side,
            trade_id: Some(id.to_string()),
        },
        provenance: provenance(ts),
        total_quantity: 0.1,
        normal_quantity: normal,
    })
}

fn feed(
    seconds: u64,
    bid_refill: bool,
    ask_refill: bool,
    normal: f64,
) -> VisiblePassiveExecutionTracker {
    feed_ending(END, seconds, bid_refill, ask_refill, normal)
}

fn feed_ending(
    end: i64,
    seconds: u64,
    bid_refill: bool,
    ask_refill: bool,
    normal: f64,
) -> VisiblePassiveExecutionTracker {
    feed_ticks_ending(end, seconds * 10, bid_refill, ask_refill, normal)
}

fn feed_ticks_ending(
    end: i64,
    ticks: u64,
    bid_refill: bool,
    ask_refill: bool,
    normal: f64,
) -> VisiblePassiveExecutionTracker {
    let mut tracker = VisiblePassiveExecutionTracker::default();
    let start = end - 1 - ticks as i64 * 100;
    push(&mut tracker, book(start, 10_000.0, 10_000.0, 1));
    for tick in 1..=ticks {
        let ts = start + tick as i64 * 100;
        push(
            &mut tracker,
            trade(ts - 10, AggressorSide::Sell, normal, tick * 2),
        );
        push(
            &mut tracker,
            trade(ts - 10, AggressorSide::Buy, normal, tick * 2 + 1),
        );
        let bid = 10_000.0
            - if bid_refill {
                0.0
            } else {
                tick as f64 * normal
            };
        let ask = 10_000.0
            - if ask_refill {
                0.0
            } else {
                tick as f64 * normal
            };
        push(&mut tracker, book(ts, bid, ask, tick + 1));
    }
    tracker.flush_idle(end + 160);
    tracker
}

fn buckets() -> Vec<ContractFlowBucket> {
    (0..10_800)
        .map(|second| ContractFlowBucket {
            ts_bucket: second * 1_000,
            exchange: "binance".into(),
            symbol: "BTC".into(),
            market_type: ContractWhaleMarketType::Perp,
            source_role: ContractWhaleSourceRole::Primary,
            buy_volume_btc: 1.0,
            sell_volume_btc: 1.0,
            buy_notional_usd: 60_001.0,
            sell_notional_usd: 60_000.0,
            trade_count: 20,
            max_single_trade_btc: 0.1,
            vwap: Some(60_000.5),
            ..Default::default()
        })
        .collect()
}

fn sample(
    rows: &[ContractFlowBucket],
    evidence: &[PassiveExecutionEvidence],
    booted: i64,
) -> Vec<ContractWhaleSignal> {
    sampled_passive_candidates(
        rows,
        "BTC",
        END + 100,
        booted,
        &ContractWhaleMarketContext::default(),
        &ContractWhaleRuntimeConfig::default(),
        evidence,
    )
}

#[test]
fn balanced_executions_discover_both_sides_without_changing_legacy_support() {
    let tracker = feed(60, true, true, 0.1);
    assert_ne!(tracker.evidence("BTC", END - 1, 60).status, "supported");
    let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    assert_eq!(evidence.len(), 2);
    assert!(evidence.iter().all(|e| e.status == "supported"));
    let sources = sample(&buckets(), &evidence, END - 60_000);
    assert_eq!(sources.len(), 2);
    for source in &sources {
        assert_eq!(source.net_volume_btc, 0.0);
        assert_eq!(source.total_volume_btc, 120.0);
        assert!(source.sustained_flow.is_none());
        assert_eq!(
            source.classification_v2.flow_direction,
            ContractWhaleActiveFlowDirection::Balanced
        );
        assert!(!source.classification_v2.is_strong_main_force_intent);
        assert!(
            !source.execution_enabled && !source.discord_eligible && !source.discord_would_send
        );
        assert!(source
            .passive_execution
            .as_ref()
            .unwrap()
            .supports_discovery(source));
        assert!(!source
            .passive_execution
            .as_ref()
            .unwrap()
            .supports_visible(source));
        assert!(source.id.starts_with("cwm-raw-passive:BTC:60:"));
    }
    assert_ne!(sources[0].id, sources[1].id);
    assert!(sampled_sustained_candidates(
        &buckets(),
        "BTC",
        END + 100,
        0,
        &Default::default(),
        &ContractWhaleRuntimeConfig::default()
    )
    .is_empty());
}

#[test]
fn balanced_source_only_promotes_the_side_with_measured_replenishment() {
    let tracker = feed(60, true, false, 0.1);
    let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    let sources = sample(&buckets(), &evidence, 0);
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].passive_execution.as_ref().unwrap().side, "buy");
}

#[test]
fn discovery_is_not_minted_from_total_q_without_visible_normal_fills() {
    let tracker = feed(60, true, true, 0.0);
    let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    assert!(evidence.iter().all(|e| e.status != "supported"));
    assert!(sample(&buckets(), &evidence, 0).is_empty());
}

#[test]
fn discovery_requires_actual_primary_source_volume_coverage_and_postboot_window() {
    let evidence = feed(60, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    assert!(sample(&buckets(), &evidence, END - 59_000).is_empty());
    let mut low = buckets();
    for row in &mut low {
        row.buy_volume_btc *= 0.5;
        row.sell_volume_btc *= 0.5;
        row.buy_notional_usd *= 0.5;
        row.sell_notional_usd *= 0.5;
    }
    assert!(sample(&low, &evidence, 0).is_empty());
    let partial: Vec<_> = buckets()
        .into_iter()
        .filter(|r| r.ts_bucket < END - 60_000 || r.ts_bucket % 10_000 > 1_000)
        .collect();
    assert!(sample(&partial, &evidence, 0).is_empty());
    let mut conflict = buckets();
    let mut duplicate = conflict.last().unwrap().clone();
    duplicate.trade_count += 1;
    conflict.push(duplicate);
    assert!(sample(&conflict, &evidence, 0).is_empty());
}

#[test]
fn discovery_prefers_one_longest_qualified_window_per_side() {
    let tracker = feed(300, true, true, 0.1);
    let mut evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    evidence.extend(tracker.discovery_evidence("BTC", END - 1, 300));
    let sources = sample(&buckets(), &evidence, 0);
    assert_eq!(sources.len(), 2);
    assert!(sources
        .iter()
        .all(|s| s.window_sec == 300 && s.total_volume_btc == 600.0));
}

#[test]
fn discovery_unknown_source_and_reset_do_not_claim_known_matching() {
    let mut tracker = VisiblePassiveExecutionTracker::default();
    let empty = tracker.discovery_evidence("BTC", END - 1, 60);
    assert_eq!(empty.len(), 2);
    assert!(empty
        .iter()
        .all(|e| e.status != "supported" && e.discovery.is_none()));
    tracker = feed(60, true, true, 0.1);
    tracker.reset("test_disconnect");
    assert!(tracker
        .discovery_evidence("BTC", END - 1, 60)
        .iter()
        .all(|e| e.status != "supported"));
}

#[test]
fn passive_carriers_preserve_source_quantities_before_legacy_display_rounding() {
    let evidence = feed(60, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    let mut rows = buckets();
    for row in &mut rows {
        row.buy_volume_btc *= 1.000_000_1;
        row.sell_volume_btc *= 1.000_000_1;
        row.buy_notional_usd *= 1.000_000_1;
        row.sell_notional_usd *= 1.000_000_1;
    }
    let exact_volume: f64 = rows
        .iter()
        .filter(|r| r.ts_bucket >= END - 60_000)
        .map(|r| r.buy_volume_btc + r.sell_volume_btc)
        .sum();
    let sources = sample(&rows, &evidence, 0);
    assert_eq!(sources.len(), 2);
    assert!((sources[0].total_volume_btc - exact_volume).abs() < 1e-9);
}

#[test]
fn discovery_contract_rejects_forged_basis_side_window_and_measurement_bounds() {
    let evidence = feed(60, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    let source = sample(&buckets(), &evidence, 0).remove(0);
    let good = source.passive_execution.as_ref().unwrap();
    for case in [
        "basis",
        "side",
        "time",
        "window",
        "coverage",
        "paired_bound",
        "share",
        "duration",
        "missing",
    ] {
        let mut bad = good.clone();
        match case {
            "basis" => bad.reasons.clear(),
            "side" => bad.side = if good.side == "buy" { "sell" } else { "buy" }.into(),
            "time" => bad.assessed_at_ms += 1,
            "window" => bad.window_sec = 300,
            "coverage" => bad.coverage = f64::NAN,
            "paired_bound" => {
                bad.discovery
                    .as_mut()
                    .unwrap()
                    .paired_side_normal_notional_usd = bad.matched_notional_usd * 0.5
            }
            "share" => bad.discovery.as_mut().unwrap().taker_side_share = 0.9,
            "duration" => bad.discovery.as_mut().unwrap().covered_duration_ms = 1,
            _ => bad.discovery = None,
        }
        assert!(!bad.supports_discovery(&source), "{case}");
    }
}

#[test]
fn normal_quantity_above_source_q_revokes_discovery_instead_of_inventing_size() {
    let tracker = feed(60, true, true, 0.11);
    let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    assert!(evidence.iter().all(|e| e.status != "supported"));
    assert!(sample(&buckets(), &evidence, 0).is_empty());
}

fn actual_two_minute_carriers() -> Vec<ContractWhaleSignal> {
    actual_two_minute_carriers_with_phase(0)
}

fn actual_two_minute_carriers_with_phase(offset_ms: i64) -> Vec<ContractWhaleSignal> {
    let mut sources = Vec::new();
    for end in [END - 60_000, END] {
        let mut rows = buckets();
        for row in &mut rows {
            row.ts_bucket += end - END;
        }
        let tracker = feed_ending(end - offset_ms, 60, true, true, 0.1);
        let evidence = tracker.discovery_evidence("BTC", end - 1, 60);
        let mut minute = sampled_passive_candidates(
            &rows,
            "BTC",
            end + 100,
            end - 600_000,
            &ContractWhaleMarketContext::default(),
            &ContractWhaleRuntimeConfig::default(),
            &evidence,
        );
        assert_eq!(
            minute.len(),
            2,
            "both actual measured sides must reach the independent source chain"
        );
        sources.append(&mut minute);
    }
    sources
}

fn continuous_mid_path(
    breakout: bool,
) -> Vec<btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::ExecutionPricePoint>
{
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::ExecutionPricePoint;
    (END - 180_000..=END + 30_000)
        .step_by(1_000)
        .map(|ts| ExecutionPricePoint {
            ts_ms: ts,
            price: 60_000.5 * if breakout && ts >= END { 1.01 } else { 1.0 },
        })
        .collect()
}

#[test]
fn actual_v3_carriers_confirm_only_in_v2_after_continuous_directional_price_acceptance() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        behavior_process::{build_behavior_processes, BehaviorProcessState},
        execution_process::{build_execution_processes, evaluate_source_admission},
    };
    let sources = actual_two_minute_carriers();
    for source in &sources {
        let diagnostic = evaluate_source_admission(source);
        assert!(
            diagnostic.source_admitted && diagnostic.source_qualified && diagnostic.price_accepted,
            "actual producer evidence must be admitted: {:?}",
            diagnostic.reasons
        );
        assert_eq!(source.price_move_pct, Some(0.0));
        assert_eq!(source.net_volume_btc, 0.0);
    }
    assert!(
        build_behavior_processes(&sources, END + 30_000)
            .iter()
            .all(|p| !p.state.is_actionable()),
        "the V1 contract must not promote new side-specific V3 evidence"
    );
    let output = build_execution_processes(&sources, &continuous_mid_path(true), END + 30_000);
    assert_eq!(
        output.len(),
        2,
        "separate bid and ask hypotheses share these two market windows"
    );
    let bid = output
        .iter()
        .find(|p| p.process.behavior == "downside_absorption")
        .unwrap();
    assert_eq!(bid.process.state, BehaviorProcessState::Confirmed);
    assert_eq!(bid.process.direction_bias, "bullish");
    assert_eq!(bid.market_validation.status, "accepted");
    let ask = output
        .iter()
        .find(|p| p.process.behavior == "upside_suppression")
        .unwrap();
    assert_eq!(ask.process.state, BehaviorProcessState::Invalidated);
    assert_eq!(ask.process.direction_bias, "unknown");
    for process in &output {
        assert_eq!(process.process.windows.len(), 2);
        assert_eq!(process.process.total_volume_btc, 240.0);
        assert_eq!(process.process.net_volume_btc, 0.0);
        assert!(!process.process.execution_enabled && process.process.forecast_shadow_only);
    }
    let mut duplicate = sources.clone();
    duplicate.extend(sources);
    let again = build_execution_processes(&duplicate, &continuous_mid_path(true), END + 30_000);
    assert!(
        again
            .iter()
            .all(|p| p.process.windows.len() == 2 && p.process.total_volume_btc == 240.0),
        "duplicate publishers cannot add execution windows or turnover"
    );
}

#[test]
fn both_sides_of_flat_balanced_execution_remain_unknown_until_market_acceptance() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        behavior_process::BehaviorProcessState, execution_process::build_execution_processes,
    };
    let sources = actual_two_minute_carriers();
    let output = build_execution_processes(&sources, &continuous_mid_path(false), END + 30_000);
    assert_eq!(output.len(), 2);
    for process in output {
        assert_eq!(process.process.state, BehaviorProcessState::Waiting);
        assert_eq!(process.process.direction_bias, "unknown");
        assert_eq!(process.market_validation.current_direction, "unknown");
        assert_eq!(process.market_validation.status, "observe");
        assert_eq!(process.process.windows.len(), 2);
    }
}

#[test]
fn actual_passive_scan_freezes_first_payload_and_knowledge_while_diagnostics_can_reset() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::hunter_observer::{
        self, HunterDiscoveryBatch,
    };
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    hunter_observer::initialize(&conn).unwrap();
    let evidence = feed(60, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    let sources = sample(&buckets(), &evidence, END - 600_000);
    assert_eq!(sources.len(), 2);
    let id = sources[0].id.clone();
    let original_payload = serde_json::to_string(&sources[0]).unwrap();
    let mut batch = HunterDiscoveryBatch {
        sources,
        measurements: evidence,
    };
    assert!(hunter_observer::record_scan(&conn, END, END + 1_000, END - 600_000, &batch).unwrap());
    for source in &mut batch.sources {
        source.score += 1;
    }
    assert!(hunter_observer::record_scan(&conn, END, END + 2_000, END - 600_000, &batch).unwrap());
    let persisted: (String, i64) = conn
        .query_row(
            "SELECT s.payload_json,m.first_observed_at_ms FROM contract_execution_shadow_sources s
         JOIN contract_execution_passive_source_observations m USING(source_event_id)
         WHERE s.source_event_id=?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        persisted,
        (original_payload.clone(), END + 1_000),
        "retry is allowed to refresh diagnostics but cannot revise the first positive carrier"
    );
    let reset = HunterDiscoveryBatch {
        sources: vec![],
        measurements: VisiblePassiveExecutionTracker::default().discovery_evidence(
            "BTC",
            END - 1,
            60,
        ),
    };
    assert!(hunter_observer::record_scan(&conn, END, END + 3_000, END - 600_000, &reset).unwrap());
    let recent = hunter_observer::recent(&conn, END + 4_000).unwrap();
    assert_eq!(recent.observed_at_ms, Some(END + 3_000));
    assert!(recent
        .items
        .iter()
        .all(|e| e.discovery.is_none() && e.status != "supported"));
    let after: (String, i64) = conn
        .query_row(
            "SELECT s.payload_json,m.first_observed_at_ms FROM contract_execution_shadow_sources s
         JOIN contract_execution_passive_source_observations m USING(source_event_id)
         WHERE s.source_event_id=?1",
            [&id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        after,
        (original_payload, END + 1_000),
        "later empty/reset source diagnostics must not upgrade or rewrite historical evidence"
    );
}

#[test]
fn actual_passive_carrier_requires_its_exact_evidence_in_the_same_scan_measurements() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::hunter_observer::{
        self, HunterDiscoveryBatch,
    };
    let evidence = feed(60, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    let sources = sample(&buckets(), &evidence, END - 600_000);
    assert_eq!(sources.len(), 2);
    for case in [
        "missing",
        "other_side_only",
        "changed_amount",
        "reset_basis",
    ] {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        hunter_observer::initialize(&conn).unwrap();
        let measurements = match case {
            "missing" => vec![],
            "other_side_only" => vec![evidence.iter().find(|e| e.side == "sell").unwrap().clone()],
            "changed_amount" => {
                let mut changed = evidence.clone();
                changed[0].matched_notional_usd -= 1_000.0;
                changed[0].replenished_notional_usd -= 1_000.0;
                changed
            }
            _ => VisiblePassiveExecutionTracker::default().discovery_evidence("BTC", END - 1, 60),
        };
        let batch = HunterDiscoveryBatch {
            sources: sources.clone(),
            measurements,
        };
        assert!(
            !hunter_observer::record_scan(&conn, END, END + 1_000, END - 600_000, &batch).unwrap(),
            "a carrier cannot borrow evidence absent from its actual sampled batch: {case}"
        );
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM contract_execution_shadow_sources",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 0,
            "rejected {case} batch must not partially persist carriers"
        );
    }
}

#[test]
fn v3_static_walls_cancellations_unmatched_prices_and_disappearing_levels_are_not_refill() {
    for case in [
        "static_wall",
        "cancellation",
        "unmatched_price",
        "disappearing_level",
    ] {
        let mut tracker = VisiblePassiveExecutionTracker::default();
        let start = END - 60_001;
        let mut initial = book(start, 10_000.0, 10_000.0, 1);
        if case == "disappearing_level" {
            if let ExecutionStreamEvent::Book(row) = &mut initial {
                row.book.bids.push((59_999.0, 10_000.0));
                row.book.asks.push((60_002.0, 10_000.0));
                row.book.bid_depth_btc_10bps = 20_000.0;
                row.book.ask_depth_btc_10bps = 20_000.0;
                row.book.bid_depth_usd_10bps = 60_000.0 * 10_000.0 + 59_999.0 * 10_000.0;
                row.book.ask_depth_usd_10bps = 60_001.0 * 10_000.0 + 60_002.0 * 10_000.0;
            }
        }
        push(&mut tracker, initial);
        for tick in 1..=600 {
            let ts = start + tick * 100;
            // A static wall has known q>0/nq=0 publication progress, so both
            // streams are observed while no visible normal fill is invented.
            // A genuinely absent trade source is tested separately as waiting.
            {
                for (side, id) in [
                    (AggressorSide::Sell, tick * 2),
                    (AggressorSide::Buy, tick * 2 + 1),
                ] {
                    let normal = if case == "static_wall" { 0.0 } else { 0.1 };
                    let mut fill = trade(ts - 10, side, normal, id as u64);
                    if matches!(case, "unmatched_price" | "disappearing_level") {
                        if let ExecutionStreamEvent::Trade(row) = &mut fill {
                            row.trade.price = if side == AggressorSide::Sell {
                                59_999.0
                            } else {
                                60_002.0
                            };
                            row.trade.size_usd = row.trade.price * row.normal_quantity;
                        }
                    }
                    push(&mut tracker, fill);
                }
            }
            // A 0.2 quantity decrease with only 0.1 observed execution is net
            // cancellation, never a replenishment. Missing top-20 levels are
            // unknown even though both snapshots remain individually valid.
            let quantity = 10_000.0
                - if case == "cancellation" {
                    tick as f64 * 0.2
                } else {
                    0.0
                };
            push(&mut tracker, book(ts, quantity, quantity, tick as u64 + 1));
        }
        tracker.flush_idle(END + 160);
        let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
        assert_eq!(evidence.len(), 2);
        for measured in &evidence {
            assert!(
                measured.coverage >= 0.99,
                "{case} must fail on semantics, not missing book coverage"
            );
            assert_ne!(measured.status, "supported", "{case}");
            let metadata = measured
                .discovery
                .as_ref()
                .expect("real paired book intervals were observed");
            if case != "static_wall" {
                assert!(
                    metadata.paired_total_normal_notional_usd > 1_000_000.0,
                    "{case}"
                );
            }
            if case == "cancellation" {
                assert!(measured.matched_notional_usd > 1_000_000.0);
                assert_eq!(measured.replenished_notional_usd, 0.0);
            } else {
                assert_eq!(measured.matched_notional_usd, 0.0, "{case}");
            }
        }
        assert!(sample(&buckets(), &evidence, 0).is_empty(), "{case}");
    }
}

fn asynchronous_public_feed(latency: i64) -> VisiblePassiveExecutionTracker {
    let start = END - 60_001;
    let mut events = Vec::<(i64, u8, u64, ExecutionStreamEvent)>::new();
    for tick in 0..=600 {
        let ts = start + tick * 100;
        let mut snapshot = book(ts, 10_000.0, 10_000.0, tick as u64 + 1);
        if let ExecutionStreamEvent::Book(row) = &mut snapshot {
            row.provenance.event_time_ms = ts + 5;
            row.provenance.received_at_ms = ts + 16 + latency;
            events.push((row.provenance.received_at_ms, 0, tick as u64, snapshot));
        }
        if tick > 0 {
            for (side, id) in [
                (AggressorSide::Sell, tick * 2),
                (AggressorSide::Buy, tick * 2 + 1),
            ] {
                let mut fill = trade(ts - 66, side, 0.1, id as u64);
                if let ExecutionStreamEvent::Trade(row) = &mut fill {
                    // Faithful public-probe envelope: publication E-T=151ms;
                    // depth can lead this trade's T by166ms on arrival. Uniform
                    // additional191ms latency gives trade receive-T=373ms.
                    row.provenance.event_time_ms = row.trade.ts + 151;
                    row.provenance.received_at_ms = row.trade.ts + 182 + latency;
                    events.push((row.provenance.received_at_ms, 1, id as u64, fill));
                }
            }
        }
    }
    events.sort_by_key(|(received, kind, id, _)| (*received, *kind, *id));
    let mut tracker = VisiblePassiveExecutionTracker::default();
    for (_, _, _, event) in events {
        push(&mut tracker, event);
    }
    tracker.flush_idle(END + latency + 600);
    tracker
}

#[test]
fn joint_frontier_keeps_batched_trade_t_166ms_behind_depth_without_changing_legacy() {
    for latency in [0, 191] {
        let tracker = asynchronous_public_feed(latency);
        assert_ne!(
            tracker.evidence("BTC", END - 1, 60).status,
            "supported",
            "the historical visible engine retains its existing100ms admission policy"
        );
        let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
        assert!(
            evidence.iter().all(|e| e.status == "supported"),
            "{evidence:?}"
        );
        assert!(evidence.iter().all(|e| e.coverage > 0.99));
        assert!(evidence.iter().all(|e| e
            .reasons
            .iter()
            .any(|r| r == "joint_trade_book_frontier_v1")));
        assert_eq!(sample(&buckets(), &evidence, 0).len(), 2);
    }
}

#[test]
fn joint_frontier_idle_clock_does_not_seal_a_trade_batch_that_has_not_advanced() {
    let start = END - 1_000;
    let mut tracker = VisiblePassiveExecutionTracker::default();
    push(&mut tracker, book(start, 10_000.0, 10_000.0, 1));
    push(&mut tracker, trade(start + 50, AggressorSide::Sell, 0.1, 1));
    push(&mut tracker, book(start + 100, 10_000.0, 10_000.0, 2));
    tracker.flush_idle(start + 250);
    let mut delayed = trade(start + 90, AggressorSide::Sell, 0.1, 2);
    if let ExecutionStreamEvent::Trade(row) = &mut delayed {
        row.provenance.event_time_ms = start + 241;
        row.provenance.received_at_ms = start + 270;
    }
    push(&mut tracker, delayed);
    for (kind, ts, id, received) in [
        (0, start + 200, 3, start + 300),
        (1, start + 190, 3, start + 370),
        (0, start + 300, 4, start + 400),
        (1, start + 290, 4, start + 470),
    ] {
        let mut event = if kind == 0 {
            book(ts, 10_000.0, 10_000.0, id)
        } else {
            trade(ts, AggressorSide::Sell, 0.1, id)
        };
        match &mut event {
            ExecutionStreamEvent::Book(row) => row.provenance.received_at_ms = received,
            ExecutionStreamEvent::Trade(row) => {
                row.provenance.event_time_ms = ts + 151;
                row.provenance.received_at_ms = received;
            }
            _ => unreachable!(),
        }
        push(&mut tracker, event);
    }
    tracker.flush_idle(start + 800);
    let bid = tracker.discovery_evidence("BTC", start + 100, 60).remove(0);
    assert_eq!(bid.matched_notional_usd,12_000.0,
        "both actual distinct fills before the same source-time book must survive arrival-idle time");
    assert!(
        !bid.reasons.iter().any(|r| r.contains("late_")),
        "{:?}",
        bid.reasons
    );
}

#[test]
fn joint_frontier_stalled_trade_stream_waits_instead_of_minting_fresh_book_support() {
    let mut tracker = feed(60, true, true, 0.1);
    assert!(tracker
        .discovery_evidence("BTC", END - 1, 60)
        .iter()
        .all(|e| e.status == "supported"));
    for tick in 1..=20 {
        let ts = END - 1 + tick * 100;
        let mut snapshot = book(ts, 10_000.0, 10_000.0, tick as u64 + 601);
        if let ExecutionStreamEvent::Book(row) = &mut snapshot {
            row.provenance.received_at_ms = ts + 250;
        }
        push(&mut tracker, snapshot);
    }
    tracker.flush_idle(END + 5_000);
    let evidence = tracker.discovery_evidence("BTC", END + 1_999, 60);
    assert!(evidence.iter().all(|e| e.status != "supported"));
    assert!(evidence.iter().all(|e| e
        .reasons
        .iter()
        .any(|r| r == "joint_frontier_waiting_for_trade")));
}

#[test]
fn joint_frontier_missing_source_has_a_hard_queue_bound_and_explicit_reset() {
    let mut tracker = VisiblePassiveExecutionTracker::default();
    let start = END - 900_000;
    for tick in 0..8_200 {
        push(
            &mut tracker,
            book(start + tick * 100, 10_000.0, 10_000.0, tick as u64 + 1),
        );
    }
    let evidence = tracker.discovery_evidence("BTC", start + 819_900, 60);
    assert!(evidence
        .iter()
        .all(|e| e.status != "supported" && e.discovery.is_none()));
    assert!(evidence.iter().all(|e| e
        .reasons
        .iter()
        .any(|r| r == "continuity_reset:joint_reorder_buffer_overflow")));
}

#[test]
fn joint_frontier_distinct_trade_after_sealed_prefix_revokes_existing_support() {
    let mut tracker = feed(60, true, true, 0.1);
    assert!(tracker
        .discovery_evidence("BTC", END - 1, 60)
        .iter()
        .all(|e| e.status == "supported"));
    let mut late = trade(END - 301, AggressorSide::Sell, 0.1, 9_999_999);
    if let ExecutionStreamEvent::Trade(row) = &mut late {
        row.provenance.event_time_ms = END - 150;
        row.provenance.received_at_ms = END + 200;
    }
    push(&mut tracker, late);
    let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    assert!(evidence
        .iter()
        .all(|e| e.status != "supported" && e.discovery.is_none()));
    assert!(evidence.iter().all(|e| e
        .reasons
        .iter()
        .any(|r| r == "continuity_reset:joint_late_after_sealed_prefix")));
}

#[test]
fn joint_frontier_does_not_relax_250ms_source_book_pair_gap() {
    let mut tracker = VisiblePassiveExecutionTracker::default();
    let start = END - 1 - 240 * 251;
    push(&mut tracker, book(start, 10_000.0, 10_000.0, 1));
    for tick in 1..=240 {
        let ts = start + tick * 251;
        push(
            &mut tracker,
            trade(ts - 10, AggressorSide::Sell, 1.0, tick as u64),
        );
        push(&mut tracker, book(ts, 10_000.0, 10_000.0, tick as u64 + 1));
    }
    tracker.flush_idle(END + 1_000);
    let evidence = tracker.discovery_evidence("BTC", END - 1, 60);
    assert!(evidence
        .iter()
        .all(|e| e.status != "supported" && e.coverage == 0.0));
    assert!(sample(&buckets(), &evidence, 0).is_empty());
}

#[test]
fn joint_frontier_quality_representation_keeps_offset_book_phase_in_the_actual_v2_chain() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        behavior_process::BehaviorProcessState,
        execution_process::{build_execution_processes, evaluate_source_admission},
    };
    let sources = actual_two_minute_carriers_with_phase(37);
    for source in &sources {
        let p = source.passive_execution.as_ref().unwrap();
        assert!(
            (p.coverage - 0.995).abs() < 1e-9,
            "real offset book edges retain their measured99.5% activity coverage"
        );
        assert_eq!(
            source.data_quality, 80,
            "nearest-integer heuristic representation must not turn94.525-minus15 into79"
        );
        let decision = evaluate_source_admission(source);
        assert!(
            decision.source_admitted && decision.source_qualified,
            "{:?}",
            decision.reasons
        );
    }
    let output = build_execution_processes(&sources, &continuous_mid_path(true), END + 30_000);
    assert_eq!(
        output
            .iter()
            .find(|p| p.process.behavior == "downside_absorption")
            .unwrap()
            .process
            .state,
        BehaviorProcessState::Confirmed
    );
}

#[test]
fn joint_frontier_quality_long_partial_horizon_cannot_hide_the_eligible_short_horizon() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::execution_process::evaluate_source_admission;
    let tracker = feed_ending(END, 294, true, true, 0.1);
    let mut measurements = tracker.discovery_evidence("BTC", END - 1, 60);
    measurements.extend(tracker.discovery_evidence("BTC", END - 1, 300));
    assert_eq!(measurements.len(), 4);
    assert!(
        measurements.iter().all(|p| p.status == "supported"),
        "both horizons really meet physical pairing/refill thresholds"
    );
    let before = serde_json::to_value(&measurements).unwrap();
    let sources = sample(&buckets(), &measurements, 0);
    assert_eq!(sources.len(), 2);
    for source in &sources {
        assert_eq!(
            source.window_sec, 60,
            "300s coverage97.933% has final quality78 and cannot displace60s quality80"
        );
        assert_eq!(source.data_quality, 80);
        assert!(evaluate_source_admission(source).source_qualified);
    }
    assert_eq!(
        serde_json::to_value(&measurements).unwrap(),
        before,
        "source admission cannot rewrite or hide any of the four diagnostic measurements"
    );
}

#[test]
fn joint_frontier_quality_ninety_percent_physical_coverage_is_necessary_but_not_sufficient() {
    let physical =
        feed_ticks_ending(END, 542, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    assert!(physical
        .iter()
        .all(|p| p.status == "supported" && (p.coverage - 0.9).abs() < 1e-9));
    assert!(
        sample(&buckets(), &physical, 0).is_empty(),
        "90% physical coverage with the existing15point multi-config penalty is below final80 gate"
    );
    let below = feed_ticks_ending(END, 540, true, true, 0.1).discovery_evidence("BTC", END - 1, 60);
    assert!(below
        .iter()
        .all(|p| p.status != "supported" && p.coverage < 0.9));
    assert!(
        sample(&buckets(), &below, 0).is_empty(),
        "sub90% physical evidence remains rejected before any quality representation"
    );
}

#[test]
fn hunter_reliability_closed_300s_window_survives_real_scan_and_retry_delay() {
    for delay in [30, 90] {
        let tracker = feed_ending(END + delay * 1_000, 300 + delay as u64, true, true, 0.1);
        let evidence = tracker.discovery_evidence("BTC", END - 1, 300);
        assert!(evidence.iter().all(|e| e.coverage >= 0.995),
            "source progress after the closed cutoff must not erase its beginning: delay={delay}, coverage={:?}",
            evidence.iter().map(|e|e.coverage).collect::<Vec<_>>());
        for e in &evidence {
            assert_eq!(e.status, "supported");
            assert!(e.discovery.as_ref().unwrap().last_interval_end_ms <= END - 1);
        }
        let carriers = sample(&buckets(), &evidence, 0);
        assert_eq!(carriers.len(), 2);
        assert!(carriers
            .iter()
            .all(|c| c.window_sec == 300 && c.data_quality >= 80));
        let legacy = tracker.evidence("BTC", END - 1, 300);
        assert!(
            legacy.coverage < 0.95,
            "extending discovery history must not silently change legacy retention"
        );
    }
}

#[test]
fn hunter_reliability_discovery_history_still_expires_outside_its_bounded_budget() {
    let tracker = feed_ending(END + 180_000, 480, true, true, 0.1);
    let evidence = tracker.discovery_evidence("BTC", END - 1, 300);
    assert!(evidence
        .iter()
        .all(|e| e.coverage < 0.9 && e.status != "supported"));
}

#[test]
fn p11_real_tracker_carrier_process_snapshot_preserves_passive_side_and_conflicts() {
    use btc_toxic_flow_monitor_rs::contract_whale_monitor::{
        execution_process::build_execution_processes,
        trader_context::{snapshot::build_snapshot_with_source,types::*,explanation::*},
    };
    for bid in [true,false] {
        let tracker=feed(60,bid,!bid,0.1);
        let measured=tracker.discovery_evidence("BTC",END-1,60);
        let mut rows=buckets();
        // Real ask refill can coexist with positive aggressive net quantity;
        // neither a second source nor a qualified sustained H1 is invented.
        if !bid {for row in &mut rows {row.buy_volume_btc*=2.0;row.buy_notional_usd*=2.0;
            row.vwap=Some((row.buy_notional_usd+row.sell_notional_usd)/(row.buy_volume_btc+row.sell_volume_btc));}}
        let sources=sample(&rows,&measured,0);assert_eq!(sources.len(),1);
        let source=&sources[0];
        let processes=build_execution_processes(&sources,&[],END+100);
        let p=processes.into_iter().find(|p|p.process.latest_source_event_id==source.id).unwrap();
        let mut i=ContextInputs::observation(END+100,&source.id,source.ts).unwrap();i.execution=Some(p);
        let old=btc_toxic_flow_monitor_rs::contract_whale_monitor::trader_context::snapshot::build_snapshot(&i).unwrap();
        let s=build_snapshot_with_source(&i,Some(source)).unwrap();
        let e=s.cases[0].behavior_explanation.as_ref().unwrap();let h2=&e.hypotheses[1];
        assert_eq!(h2.source_state,SourceState::Established);
        assert_eq!(h2.side,if bid{Side::PassiveBid}else{Side::PassiveAsk});
        assert_eq!(h2.passive.as_ref().unwrap().quantity_basis,"nq");
        assert!(h2.passive.as_ref().unwrap().matched_normal_notional_usd>=1_000_000.0);
        let original=source.passive_execution.as_ref().unwrap().discovery.as_ref().unwrap();
        assert_eq!(h2.passive.as_ref().unwrap().paired_side_normal_notional_usd,Some(original.paired_side_normal_notional_usd));
        assert_eq!(h2.passive.as_ref().unwrap().paired_total_normal_notional_usd,Some(original.paired_total_normal_notional_usd));
        assert_eq!(h2.passive.as_ref().unwrap().covered_duration_ms,Some(original.covered_duration_ms));
        assert_eq!(h2.price_state,PriceState::Unknown);assert_eq!(s.cases[0].direction,Direction::Unknown);
        assert_eq!(e.hypotheses[0].source_state,SourceState::Missing);
        if !bid {assert!(e.hypotheses[0].conflicts.contains(&"opposing_visible_replenishment_observed".into()));}
        assert!(h2.missing.contains(&"opposite_passive_side_not_observed_in_latest_source".into()));
        let mut value=serde_json::to_value(&s).unwrap();value["cases"][0].as_object_mut().unwrap().remove("behaviorExplanation");
        assert_eq!(value,serde_json::to_value(&old).unwrap());
        assert!(!source.discord_eligible&&!source.discord_would_send&&!source.execution_enabled);
    }
}
