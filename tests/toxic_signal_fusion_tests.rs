use btc_toxic_flow_monitor_rs::{
    toxicity::toxic_signal_fusion::analyze_toxic_signal_fusion,
    types::{
        liquidation::{
            LiquidationToxicDirection, LiquidationToxicSignal, LiquidationToxicSignalType,
            LiquidationToxicityRecentResponse,
        },
        orderbook_wall::{
            OrderbookWallEventType, OrderbookWallInterpretationReport,
            OrderbookWallInterpretationSignal, OrderbookWallInterpretationType,
            OrderbookWallLifecycleEvent, OrderbookWallLifecycleReport, OrderbookWallSide,
        },
        structural_toxicity::{
            StructuralLevelType, StructuralToxicDirection, StructuralToxicSignal,
            StructuralToxicSignalType, StructuralToxicityRecentResponse,
        },
        toxic_flow::{
            ActiveTradeToxicSignal, ActiveTradeToxicSignalType, ActiveTradeToxicityRecentResponse,
            ToxicConfidence, ToxicSide,
        },
        toxic_signal::ToxicSignalType,
    },
};

#[test]
fn buy_delta_absorption_failed_breakout_produces_short_bias() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_buy_signal()]),
        &liquidation_recent(vec![upside_liquidation_signal()]),
        &wall_lifecycle_report(vec![ask_wall_event()]),
        &wall_interpretation_report(vec![ask_absorption_signal()]),
        &structural_recent(vec![failed_breakout_signal()]),
    );

    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::ShortBiasToxicFlow));
}

#[test]
fn sell_delta_absorption_failed_breakdown_produces_long_bias() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_sell_signal()]),
        &liquidation_recent(vec![downside_liquidation_signal()]),
        &wall_lifecycle_report(vec![bid_wall_event()]),
        &wall_interpretation_report(vec![bid_absorption_signal()]),
        &structural_recent(vec![failed_breakdown_signal()]),
    );

    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::LongBiasToxicFlow));
}

#[test]
fn upside_liquidation_and_pull_above_without_failure_produces_upside_squeeze() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_buy_signal()]),
        &liquidation_recent(vec![upside_liquidation_signal()]),
        &wall_lifecycle_report(vec![ask_wall_event()]),
        &wall_interpretation_report(vec![liquidity_pull_above_signal()]),
        &structural_recent(Vec::new()),
    );

    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::SqueezeRiskUpside));
}

#[test]
fn downside_liquidation_and_pull_below_without_failure_produces_downside_squeeze() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_sell_signal()]),
        &liquidation_recent(vec![downside_liquidation_signal()]),
        &wall_lifecycle_report(vec![bid_wall_event()]),
        &wall_interpretation_report(vec![liquidity_pull_below_signal()]),
        &structural_recent(Vec::new()),
    );

    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::SqueezeRiskDownside));
}

#[test]
fn bull_and_bear_trap_structural_signals_are_promoted() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_buy_signal(), one_hour_sell_signal()]),
        &empty_liquidation_recent(),
        &wall_lifecycle_report(Vec::new()),
        &empty_wall_interpretation_report(),
        &structural_recent(vec![bull_trap_signal(), bear_trap_signal()]),
    );

    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::BullTrapRisk));
    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::BearTrapRisk));
}

#[test]
fn conflicting_directional_evidence_produces_trap_and_no_trade() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_buy_signal(), one_hour_sell_signal()]),
        &liquidation_recent(vec![
            upside_liquidation_signal(),
            downside_liquidation_signal(),
        ]),
        &wall_lifecycle_report(vec![ask_wall_event(), bid_wall_event()]),
        &wall_interpretation_report(vec![spoof_ask_signal(), bid_absorption_signal()]),
        &structural_recent(vec![failed_breakout_signal(), failed_breakdown_signal()]),
    );

    assert!(report
        .signals
        .iter()
        .any(|signal| signal.signal_type == ToxicSignalType::TrapRisk));
    let no_trade = report
        .signals
        .iter()
        .find(|signal| signal.signal_type == ToxicSignalType::NoTradeChopRisk)
        .expect("no-trade signal");
    assert!(!no_trade.no_trade_reasons.is_empty());
}

#[test]
fn bias_signals_include_invalidation_price() {
    let short_report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_buy_signal()]),
        &liquidation_recent(vec![upside_liquidation_signal()]),
        &wall_lifecycle_report(vec![ask_wall_event()]),
        &wall_interpretation_report(vec![ask_absorption_signal()]),
        &structural_recent(vec![failed_breakout_signal()]),
    );
    assert!(short_report
        .signals
        .iter()
        .find(|signal| signal.signal_type == ToxicSignalType::ShortBiasToxicFlow)
        .and_then(|signal| signal.invalidation_price)
        .is_some());

    let long_report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_sell_signal()]),
        &liquidation_recent(vec![downside_liquidation_signal()]),
        &wall_lifecycle_report(vec![bid_wall_event()]),
        &wall_interpretation_report(vec![bid_absorption_signal()]),
        &structural_recent(vec![failed_breakdown_signal()]),
    );
    assert!(long_report
        .signals
        .iter()
        .find(|signal| signal.signal_type == ToxicSignalType::LongBiasToxicFlow)
        .and_then(|signal| signal.invalidation_price)
        .is_some());
}

#[test]
fn fusion_signals_are_read_only_scored_and_supported() {
    let report = analyze_toxic_signal_fusion(
        "BTC-PERP",
        &active_trade_recent(vec![one_hour_buy_signal(), one_hour_sell_signal()]),
        &liquidation_recent(vec![
            upside_liquidation_signal(),
            downside_liquidation_signal(),
        ]),
        &wall_lifecycle_report(vec![ask_wall_event(), bid_wall_event()]),
        &wall_interpretation_report(vec![
            ask_absorption_signal(),
            bid_absorption_signal(),
            spoof_ask_signal(),
        ]),
        &structural_recent(vec![
            failed_breakout_signal(),
            failed_breakdown_signal(),
            liquidity_sweep_high_signal(),
        ]),
    );

    assert!(!report.signals.is_empty());
    for signal in &report.signals {
        assert!(signal.read_only);
        assert!(signal.toxicity_score <= 100);
        assert!(!signal.supporting_evidence.is_empty());
        assert!(!signal.reason.is_empty());
    }
}

fn active_trade_recent(signals: Vec<ActiveTradeToxicSignal>) -> ActiveTradeToxicityRecentResponse {
    ActiveTradeToxicityRecentResponse {
        read_only: true,
        runtime_modified: false,
        mode: "analysis_only".to_string(),
        selected_symbol: "BTC-PERP".to_string(),
        status: "high_toxicity_watch".to_string(),
        score: 78.0,
        side_bias: "buy".to_string(),
        warnings: Vec::new(),
        no_trade_reasons: vec!["analysis only".to_string()],
        signals,
    }
}

fn one_hour_buy_signal() -> ActiveTradeToxicSignal {
    ActiveTradeToxicSignal {
        signal_id: "active-1h-buy".to_string(),
        symbol: "BTC-PERP".to_string(),
        ts_ms: 10_000,
        signal_type: ActiveTradeToxicSignalType::OneHourDeltaBuyDominant,
        side: ToxicSide::Buy,
        timeframe: Some("1h".to_string()),
        candle_open_ms: Some(0),
        candle_close_ms: Some(3_600_000),
        window_ms: 3_600_000,
        delta: Some(2_400.0),
        abs_delta: Some(2_400.0),
        threshold: Some(2_000.0),
        aggressive_volume: 18.0,
        notional_usd: 1_800_000.0,
        trade_count: 24,
        cvd_delta: 900_000.0,
        buy_volume: 19.0,
        sell_volume: 4.0,
        imbalance_ratio: 0.81,
        open: Some(100_000.0),
        high: Some(100_220.0),
        low: Some(99_940.0),
        close: Some(100_060.0),
        price_impact_bps: Some(1.5),
        price_change_bps: Some(6.0),
        upper_wick_ratio: Some(0.42),
        lower_wick_ratio: Some(0.08),
        markout_5s: Some(-1.2),
        markout_15s: Some(-0.8),
        markout_60s: None,
        toxicity_score: 82,
        confidence: ToxicConfidence::High,
        reason: vec!["test one hour buy".to_string()],
        read_only: true,
    }
}

fn one_hour_sell_signal() -> ActiveTradeToxicSignal {
    ActiveTradeToxicSignal {
        signal_id: "active-1h-sell".to_string(),
        symbol: "BTC-PERP".to_string(),
        ts_ms: 11_000,
        signal_type: ActiveTradeToxicSignalType::OneHourDeltaSellDominant,
        side: ToxicSide::Sell,
        timeframe: Some("1h".to_string()),
        candle_open_ms: Some(0),
        candle_close_ms: Some(3_600_000),
        window_ms: 3_600_000,
        delta: Some(-2_500.0),
        abs_delta: Some(2_500.0),
        threshold: Some(2_000.0),
        aggressive_volume: 17.0,
        notional_usd: 1_700_000.0,
        trade_count: 22,
        cvd_delta: -920_000.0,
        buy_volume: 3.0,
        sell_volume: 18.0,
        imbalance_ratio: 0.79,
        open: Some(100_000.0),
        high: Some(100_040.0),
        low: Some(99_760.0),
        close: Some(99_940.0),
        price_impact_bps: Some(-1.6),
        price_change_bps: Some(-6.0),
        upper_wick_ratio: Some(0.08),
        lower_wick_ratio: Some(0.40),
        markout_5s: Some(1.1),
        markout_15s: Some(0.7),
        markout_60s: None,
        toxicity_score: 81,
        confidence: ToxicConfidence::High,
        reason: vec!["test one hour sell".to_string()],
        read_only: true,
    }
}

fn empty_liquidation_recent() -> LiquidationToxicityRecentResponse {
    liquidation_recent(Vec::new())
}

fn liquidation_recent(signals: Vec<LiquidationToxicSignal>) -> LiquidationToxicityRecentResponse {
    LiquidationToxicityRecentResponse {
        read_only: true,
        runtime_modified: false,
        mode: "analysis_only".to_string(),
        selected_symbol: "BTC-PERP".to_string(),
        warnings: Vec::new(),
        no_trade_reasons: vec!["analysis only".to_string()],
        signals,
    }
}

fn upside_liquidation_signal() -> LiquidationToxicSignal {
    LiquidationToxicSignal {
        signal_id: "liq-up".to_string(),
        symbol: "BTC-PERP".to_string(),
        ts_ms: 10_500,
        signal_type: LiquidationToxicSignalType::UpsideLiquidationMagnet,
        direction: LiquidationToxicDirection::Upside,
        current_price: 100_060.0,
        cluster_price: 100_210.0,
        distance_usd: 150.0,
        distance_bps: 15.0,
        estimated_liquidation_notional: 2_400_000.0,
        cluster_density_score: 80,
        magnet_score: 76,
        cascade_score: 38,
        linked_active_trade_signal_ids: vec!["active-1h-buy".to_string()],
        toxicity_score: 75,
        confidence: ToxicConfidence::Medium,
        reason: vec!["upside cluster".to_string()],
        read_only: true,
    }
}

fn downside_liquidation_signal() -> LiquidationToxicSignal {
    LiquidationToxicSignal {
        signal_id: "liq-down".to_string(),
        symbol: "BTC-PERP".to_string(),
        ts_ms: 11_500,
        signal_type: LiquidationToxicSignalType::DownsideLiquidationMagnet,
        direction: LiquidationToxicDirection::Downside,
        current_price: 99_940.0,
        cluster_price: 99_790.0,
        distance_usd: 150.0,
        distance_bps: 15.0,
        estimated_liquidation_notional: 2_300_000.0,
        cluster_density_score: 79,
        magnet_score: 74,
        cascade_score: 36,
        linked_active_trade_signal_ids: vec!["active-1h-sell".to_string()],
        toxicity_score: 74,
        confidence: ToxicConfidence::Medium,
        reason: vec!["downside cluster".to_string()],
        read_only: true,
    }
}

fn wall_lifecycle_report(
    recent_events: Vec<OrderbookWallLifecycleEvent>,
) -> OrderbookWallLifecycleReport {
    OrderbookWallLifecycleReport {
        read_only: true,
        runtime_modified: false,
        analysis_mode: "analysis_only".to_string(),
        symbol: "BTC-PERP".to_string(),
        generated_at_ms: recent_events
            .iter()
            .map(|event| event.observed_at_ms)
            .max()
            .unwrap_or(0),
        status: if recent_events.is_empty() {
            "insufficient_data".to_string()
        } else {
            "tracking".to_string()
        },
        tracked_walls: Vec::new(),
        recent_events,
        toxicity_candidates: Vec::new(),
        warnings: Vec::new(),
        no_trade_reasons: vec!["analysis only".to_string()],
    }
}

fn ask_wall_event() -> OrderbookWallLifecycleEvent {
    OrderbookWallLifecycleEvent {
        event_id: "wall-event-ask".to_string(),
        wall_id: "wall-ask-1".to_string(),
        symbol: "BTC-PERP".to_string(),
        event_type: OrderbookWallEventType::WallRemoved,
        side: OrderbookWallSide::Ask,
        price: 100_210.0,
        notional: 1_200_000.0,
        distance_bps: 15.0,
        observed_at_ms: 10_400,
        reason: "ask wall event".to_string(),
    }
}

fn bid_wall_event() -> OrderbookWallLifecycleEvent {
    OrderbookWallLifecycleEvent {
        event_id: "wall-event-bid".to_string(),
        wall_id: "wall-bid-1".to_string(),
        symbol: "BTC-PERP".to_string(),
        event_type: OrderbookWallEventType::WallRemoved,
        side: OrderbookWallSide::Bid,
        price: 99_790.0,
        notional: 1_180_000.0,
        distance_bps: 15.0,
        observed_at_ms: 11_400,
        reason: "bid wall event".to_string(),
    }
}

fn empty_wall_interpretation_report() -> OrderbookWallInterpretationReport {
    wall_interpretation_report(Vec::new())
}

fn wall_interpretation_report(
    signals: Vec<OrderbookWallInterpretationSignal>,
) -> OrderbookWallInterpretationReport {
    OrderbookWallInterpretationReport {
        read_only: true,
        runtime_modified: false,
        analysis_mode: "analysis_only".to_string(),
        selected_symbol: "BTC-PERP".to_string(),
        generated_at_ms: signals.iter().map(|signal| signal.ts_ms).max().unwrap_or(0),
        status: if signals.is_empty() {
            "neutral".to_string()
        } else {
            "interpretation_active".to_string()
        },
        signals,
        warnings: Vec::new(),
        no_trade_reasons: vec!["analysis only".to_string()],
    }
}

fn ask_absorption_signal() -> OrderbookWallInterpretationSignal {
    wall_signal(
        "wall-int-ask-absorb",
        OrderbookWallInterpretationType::AskAbsorption,
        OrderbookWallSide::Ask,
        100_210.0,
        10_400,
    )
}

fn bid_absorption_signal() -> OrderbookWallInterpretationSignal {
    wall_signal(
        "wall-int-bid-absorb",
        OrderbookWallInterpretationType::BidAbsorption,
        OrderbookWallSide::Bid,
        99_790.0,
        11_400,
    )
}

fn spoof_ask_signal() -> OrderbookWallInterpretationSignal {
    wall_signal(
        "wall-int-spoof-ask",
        OrderbookWallInterpretationType::SpoofAskWall,
        OrderbookWallSide::Ask,
        100_210.0,
        10_300,
    )
}

fn liquidity_pull_above_signal() -> OrderbookWallInterpretationSignal {
    wall_signal(
        "wall-int-pull-above",
        OrderbookWallInterpretationType::LiquidityPullAbove,
        OrderbookWallSide::Ask,
        100_210.0,
        10_350,
    )
}

fn liquidity_pull_below_signal() -> OrderbookWallInterpretationSignal {
    wall_signal(
        "wall-int-pull-below",
        OrderbookWallInterpretationType::LiquidityPullBelow,
        OrderbookWallSide::Bid,
        99_790.0,
        11_350,
    )
}

fn wall_signal(
    signal_id: &str,
    signal_type: OrderbookWallInterpretationType,
    side: OrderbookWallSide,
    wall_price: f64,
    ts_ms: u64,
) -> OrderbookWallInterpretationSignal {
    OrderbookWallInterpretationSignal {
        signal_id: signal_id.to_string(),
        symbol: "BTC-PERP".to_string(),
        ts_ms,
        wall_id: format!("{signal_id}-wall"),
        signal_type,
        side,
        wall_price,
        wall_notional_usd: 1_200_000.0,
        distance_to_mid_bps: 15.0,
        persistence_ms: 8_000,
        touch_count: 1,
        consumed_ratio: 0.12,
        cancel_ratio: 0.88,
        moved_count: 1,
        aggressive_volume_against_wall: Some(12.0),
        post_touch_markout_bps: Some(-0.9),
        spoof_score: 82,
        absorption_score: 78,
        inducement_score: 74,
        toxicity_score: 80,
        confidence: ToxicConfidence::High,
        reason: vec!["test wall interpretation".to_string()],
        read_only: true,
    }
}

fn structural_recent(signals: Vec<StructuralToxicSignal>) -> StructuralToxicityRecentResponse {
    StructuralToxicityRecentResponse {
        read_only: true,
        runtime_modified: false,
        mode: "analysis_only".to_string(),
        selected_symbol: "BTC-PERP".to_string(),
        status: if signals.is_empty() {
            "neutral".to_string()
        } else {
            "structure_active".to_string()
        },
        warnings: Vec::new(),
        no_trade_reasons: vec!["analysis only".to_string()],
        signals,
    }
}

fn failed_breakout_signal() -> StructuralToxicSignal {
    structural_signal(
        "struct-failed-breakout",
        StructuralToxicSignalType::FailedBreakout,
        StructuralToxicDirection::UpsideTrap,
        StructuralLevelType::RecentSwingHigh,
        100_210.0,
        100_060.0,
        10_400,
    )
}

fn failed_breakdown_signal() -> StructuralToxicSignal {
    structural_signal(
        "struct-failed-breakdown",
        StructuralToxicSignalType::FailedBreakdown,
        StructuralToxicDirection::DownsideTrap,
        StructuralLevelType::RecentSwingLow,
        99_790.0,
        99_940.0,
        11_400,
    )
}

fn liquidity_sweep_high_signal() -> StructuralToxicSignal {
    structural_signal(
        "struct-sweep-high",
        StructuralToxicSignalType::LiquiditySweepHigh,
        StructuralToxicDirection::UpsideTrap,
        StructuralLevelType::RecentSwingHigh,
        100_220.0,
        100_060.0,
        10_450,
    )
}

fn bull_trap_signal() -> StructuralToxicSignal {
    structural_signal(
        "struct-bull-trap",
        StructuralToxicSignalType::BullTrapCandidate,
        StructuralToxicDirection::DownsideTrap,
        StructuralLevelType::RecentSwingLow,
        99_790.0,
        99_940.0,
        11_450,
    )
}

fn bear_trap_signal() -> StructuralToxicSignal {
    structural_signal(
        "struct-bear-trap",
        StructuralToxicSignalType::BearTrapCandidate,
        StructuralToxicDirection::UpsideTrap,
        StructuralLevelType::RecentSwingHigh,
        100_210.0,
        100_060.0,
        10_460,
    )
}

fn structural_signal(
    signal_id: &str,
    signal_type: StructuralToxicSignalType,
    direction: StructuralToxicDirection,
    level_type: StructuralLevelType,
    level_price: f64,
    current_price: f64,
    ts_ms: u64,
) -> StructuralToxicSignal {
    StructuralToxicSignal {
        signal_id: signal_id.to_string(),
        symbol: "BTC-PERP".to_string(),
        ts_ms,
        signal_type,
        direction,
        level_type,
        level_price,
        current_price,
        sweep_distance_usd: Some((level_price - current_price).abs()),
        sweep_distance_bps: Some(15.0),
        reclaim_or_reject: true,
        time_outside_level_ms: Some(60_000),
        linked_active_trade_signal_ids: vec!["active-1h-buy".to_string()],
        linked_liquidation_signal_ids: vec!["liq-up".to_string()],
        linked_wall_signal_ids: vec!["wall-event-ask".to_string()],
        linked_wall_interpretation_signal_ids: vec!["wall-int-ask-absorb".to_string()],
        toxicity_score: 82,
        confidence: ToxicConfidence::High,
        reason: vec!["structural test signal".to_string()],
        read_only: true,
    }
}

fn quality_flow() -> btc_toxic_flow_monitor_rs::types::flow::FlowState {
    serde_json::from_value(serde_json::json!({
        "symbol":"BTC-PERP", "updatedAt":10_000,
        "windows":{"3600000":{
            "symbol":"BTC-PERP","windowMs":3_600_000,"nowTs":10_000,
            "aggressiveBuyBtc":18.0,"aggressiveSellBtc":4.0,
            "aggressiveBuyUsd":1_800_000.0,"aggressiveSellUsd":400_000.0,
            "netAggressiveBtc":14.0,"absAggressiveBtc":22.0,
            "tradeCount":24,"buyTradeCount":20,"sellTradeCount":4,
            "avgTradeSizeBtc":0.9,"maxTradeSizeBtc":2.0,
            "venueBreakdown":{"binance":{
                "aggressiveBuyBtc":18.0,"aggressiveSellBtc":4.0,
                "aggressiveBuyUsd":1_800_000.0,"aggressiveSellUsd":400_000.0,
                "netAggressiveBtc":14.0,"absAggressiveBtc":22.0,
                "tradeCount":24,"buyTradeCount":20,"sellTradeCount":4,"lastTradeTs":10_000
            }},
            "midStart":100_000.0,"midEnd":100_060.0,"priceMoveBps":6.0,
            "spreadBpsMedian":1.0,"imbalance10bpsMedian":0.1,
            "dataQuality":{"hasTrades":true,"hasBooks":true,"activeVenues":["binance"],"staleVenues":[]}
        }}
    })).unwrap()
}

fn with_quality_case(
    check: impl FnOnce(
        &mut btc_toxic_flow_monitor_rs::types::toxic_signal::ToxicSignalRecentResponse,
        &mut btc_toxic_flow_monitor_rs::types::flow::FlowState,
        &mut ActiveTradeToxicityRecentResponse,
        &mut LiquidationToxicityRecentResponse,
        &mut OrderbookWallLifecycleReport,
        &mut OrderbookWallInterpretationReport,
        &mut StructuralToxicityRecentResponse,
    ),
) {
    let mut active = active_trade_recent(vec![one_hour_buy_signal()]);
    let mut liq = liquidation_recent(vec![upside_liquidation_signal()]);
    let mut life = wall_lifecycle_report(vec![ask_wall_event()]);
    let mut walls = wall_interpretation_report(vec![ask_absorption_signal()]);
    let mut structural = structural_recent(vec![failed_breakout_signal()]);
    // Exact IDs of the runtime inputs, including structural descendants.
    structural.signals[0].linked_active_trade_signal_ids =
        vec![active.signals[0].signal_id.clone()];
    structural.signals[0].linked_liquidation_signal_ids = vec![liq.signals[0].signal_id.clone()];
    structural.signals[0].linked_wall_signal_ids = vec![life.recent_events[0].event_id.clone()];
    structural.signals[0].linked_wall_interpretation_signal_ids =
        vec![walls.signals[0].signal_id.clone()];
    walls.signals[0].wall_id = life.recent_events[0].wall_id.clone();
    let mut report =
        analyze_toxic_signal_fusion("BTC-PERP", &active, &liq, &life, &walls, &structural);
    check(
        &mut report,
        &mut quality_flow(),
        &mut active,
        &mut liq,
        &mut life,
        &mut walls,
        &mut structural,
    );
}

#[test]
fn live_fusion_quality_restores_complete_observed_candidate() {
    with_quality_case(
        |report, flow, active, liquidation, lifecycle, walls, structural| {
            use btc_toxic_flow_monitor_rs::toxicity::toxic_signal_quality::FusionQualityContext;
            FusionQualityContext {
                closed_hour: None,
                flow,
                active,
                liquidation,
                lifecycle,
                walls,
                structural,
                expected_venues: &["binance".into()],
                now_ms: 12_000,
            }
            .hydrate(report);
            let signal = report
                .signals
                .iter()
                .find(|s| s.signal_type == ToxicSignalType::ShortBiasToxicFlow)
                .unwrap();
            assert_eq!(signal.data_quality, Some(100.0));
            assert_eq!(signal.toxicity_score, 88);
            assert_eq!(signal.confidence, ToxicConfidence::High);
            assert!(
                signal.evidence.is_none(),
                "do not invent raw order quantities"
            );
        },
    );
}

#[test]
fn live_fusion_quality_measures_configured_source_coverage() {
    with_quality_case(
        |report, flow, active, liquidation, lifecycle, walls, structural| {
            use btc_toxic_flow_monitor_rs::toxicity::toxic_signal_quality::FusionQualityContext;
            FusionQualityContext {
                closed_hour: None,
                flow,
                active,
                liquidation,
                lifecycle,
                walls,
                structural,
                expected_venues: &["binance".into(), "okx".into(), "bybit".into()],
                now_ms: 12_000,
            }
            .hydrate(report);
            let q = report.signals[0].data_quality.unwrap();
            assert!((q - 66.67).abs() < 0.01);
        },
    );
}

#[test]
fn live_fusion_quality_rejects_missing_stale_mismatched_and_nonfinite_sources() {
    for case in 0..15 {
        with_quality_case(
            |report, flow, active, liquidation, lifecycle, walls, structural| {
                use btc_toxic_flow_monitor_rs::toxicity::toxic_signal_quality::FusionQualityContext;
                let now = if case == 0 { 200_000 } else { 12_000 };
                match case {
                    1 => flow.windows.get_mut("3600000").unwrap().symbol = "ETH-PERP".into(),
                    2 => active.signals[0].ts_ms = 50_000,
                    3 => active.signals[0].notional_usd = f64::NAN,
                    4 => walls.signals[0].symbol = "ETH-PERP".into(),
                    5 => lifecycle.recent_events.clear(),
                    6 => structural.signals[0]
                        .linked_active_trade_signal_ids
                        .push("missing".into()),
                    7 => {
                        flow.windows
                            .get_mut("3600000")
                            .unwrap()
                            .data_quality
                            .has_books = false
                    }
                    8 => {
                        flow.windows
                            .get_mut("3600000")
                            .unwrap()
                            .data_quality
                            .has_trades = false
                    }
                    9 => {
                        flow.windows.get_mut("3600000").unwrap().aggressive_buy_btc = f64::INFINITY
                    }
                    10 => {
                        flow.windows
                            .get_mut("3600000")
                            .unwrap()
                            .venue_breakdown
                            .get_mut("binance")
                            .unwrap()
                            .last_trade_ts = None
                    }
                    11 => active.read_only = false,
                    12 => report.execution_enabled = true,
                    13 => liquidation.signals[0]
                        .linked_active_trade_signal_ids
                        .push("missing".into()),
                    14 => flow
                        .windows
                        .get_mut("3600000")
                        .unwrap()
                        .data_quality
                        .stale_venues
                        .push("binance".into()),
                    _ => {}
                }
                FusionQualityContext {
                    closed_hour: None,
                    flow,
                    active,
                    liquidation,
                    lifecycle,
                    walls,
                    structural,
                    expected_venues: &["binance".into()],
                    now_ms: now,
                }
                .hydrate(report);
                assert!(
                    report.signals.iter().all(|s| s.data_quality.is_none()),
                    "case {case}"
                );
            },
        );
    }
}

#[test]
fn live_fusion_quality_does_not_bless_old_wall_with_new_flow() {
    with_quality_case(
        |report, flow, active, liquidation, lifecycle, walls, structural| {
            use btc_toxic_flow_monitor_rs::toxicity::toxic_signal_quality::FusionQualityContext;
            flow.updated_at = 200_000;
            let window = flow.windows.get_mut("3600000").unwrap();
            window.now_ts = 200_000;
            window
                .venue_breakdown
                .get_mut("binance")
                .unwrap()
                .last_trade_ts = Some(200_000);
            active.signals[0].ts_ms = 200_000;
            liquidation.signals[0].ts_ms = 200_000;
            structural.signals[0].ts_ms = 200_000;
            report.signals.iter_mut().for_each(|s| s.ts_ms = 200_000);
            // The fusion/structural timestamps are new; referenced wall evidence is old.
            FusionQualityContext {
                closed_hour: None,
                flow,
                active,
                liquidation,
                lifecycle,
                walls,
                structural,
                expected_venues: &["binance".into()],
                now_ms: 200_000,
            }
            .hydrate(report);
            assert!(report.signals.iter().all(|s| s.data_quality.is_none()));
        },
    );
}

#[test]
fn live_fusion_quality_survives_inbox_ws_and_existing_discord_gate() {
    use btc_toxic_flow_monitor_rs::{
        api::toxic_signal_ws_routes::build_ws_snapshot_with_authoritative_state,
        toxicity::{
            toxic_governance_ledger_service::toxic_governance_ledger_summary,
            toxic_markout_service::toxic_markout_recent,
            toxic_quality_scorecard_service::toxic_quality_scorecard_summary,
            toxic_replay_service::replay_recent,
            toxic_signal_inbox::build_toxic_signal_inbox_recent,
            toxic_signal_quality::FusionQualityContext,
            toxic_weight_recommendation_service::toxic_weight_recommendation_summary,
        },
    };
    // Gate evaluation only: no HTTP client, no external message is sent.
    let _environment = quality_gate_environment();
    with_quality_case(
        |report, flow, active, liquidation, lifecycle, walls, structural| {
            FusionQualityContext {
                closed_hour: None,
                flow,
                active,
                liquidation,
                lifecycle,
                walls,
                structural,
                expected_venues: &["binance".into()],
                now_ms: 12_000,
            }
            .hydrate(report);
            for medium in [false, true] {
                if medium {
                    report
                        .signals
                        .iter_mut()
                        .for_each(|s| s.confidence = ToxicConfidence::Medium);
                }
                let inbox = build_toxic_signal_inbox_recent(
                    "BTC-PERP",
                    report,
                    &replay_recent("BTC-PERP", report),
                    &toxic_markout_recent("BTC-PERP", report, |_| None, |_| vec![]),
                    &toxic_quality_scorecard_summary("BTC-PERP", report, |_| None, |_| vec![]),
                    &toxic_weight_recommendation_summary("BTC-PERP", report, |_| None, |_| vec![]),
                    &toxic_governance_ledger_summary(Some("BTC-PERP")),
                );
                let ws = build_ws_snapshot_with_authoritative_state(&inbox, None, None, true);
                let item = ws
                    .signals
                    .iter()
                    .find(|s| s.detector == "short_bias_toxic_flow")
                    .unwrap();
                assert_eq!(item.data_quality, Some(100.0));
                assert!(item.alert_eligible);
                assert_eq!(item.discord_alert.auto_eligible, !medium);
                assert_eq!(
                    item.discord_alert.reason,
                    if medium {
                        "confidence_below_threshold"
                    } else {
                        "passed"
                    }
                );
            }
        },
    );
}

#[test]
fn live_fusion_raw_sources_are_qualified_only_when_current_and_same_symbol() {
    use btc_toxic_flow_monitor_rs::{
        toxicity::toxic_signal_quality::build_live_fusion_report,
        types::{
            liquidation::empty_liquidation_state, markout::MarkoutState,
            orderbook_wall::OrderbookWallLifecycleState, sweep::SweepState,
        },
    };
    let hour =
        btc_toxic_flow_monitor_rs::toxicity::closed_hour_evidence::ClosedHourEvidence::parse(
            &serde_json::json!([
                0,
                "100060",
                "100060",
                "99900",
                "100000",
                "3100",
                3599999,
                "310000000",
                24,
                "2700",
                "270000000",
                "0"
            ]),
            "BTC-PERP",
            100,
            3_602_000,
        )
        .unwrap();
    let mut flow = quality_flow();
    flow.updated_at = 3_600_000;
    let mut current = flow.windows.remove("3600000").unwrap();
    current.window_ms = 5000;
    flow.windows.insert("5000".into(), current);
    let w = flow.windows.get_mut("5000").unwrap();
    w.now_ts = 3_600_000;
    w.aggressive_buy_btc = 2700.0;
    w.aggressive_sell_btc = 400.0;
    w.net_aggressive_btc = 2300.0;
    w.abs_aggressive_btc = 3100.0;
    w.avg_trade_size_btc = 3100.0 / 24.0;
    w.max_trade_size_btc = 135.0;
    w.aggressive_buy_usd = 270_000_000.0;
    w.aggressive_sell_usd = 40_000_000.0;
    let venue = w.venue_breakdown.get_mut("binance").unwrap();
    venue.aggressive_buy_btc = 2700.0;
    venue.aggressive_sell_btc = 400.0;
    venue.aggressive_buy_usd = 270_000_000.0;
    venue.aggressive_sell_usd = 40_000_000.0;
    venue.net_aggressive_btc = 2300.0;
    venue.abs_aggressive_btc = 3100.0;
    venue.last_trade_ts = Some(3_600_000);
    w.mid_start = Some(100_060.0);
    w.mid_end = Some(100_000.0);
    w.price_move_bps = Some(-6.0);
    let sweep: SweepState = serde_json::from_value(serde_json::json!({
        "symbol":"BTC-PERP","updatedAt":3_600_000,"windowsMs":[5000],"results":{},
        "quality":{"hasTrades":true,"hasBooks":true,"activeVenues":["binance"],"staleVenues":[]}
    }))
    .unwrap();
    let markout: MarkoutState = serde_json::from_value(serde_json::json!({
        "symbol":"BTC-PERP","updatedAt":3_600_000,"horizonsMs":[5000],"summaries":{},
        "quality":{"pendingSamples":0,"resolvedSamples":0,"expiredSamples":0,"hasPriceIndex":true}
    }))
    .unwrap();
    let mut event = ask_wall_event();
    event.event_type = OrderbookWallEventType::AbsorptionCandidate;
    event.price = 100_060.0;
    event.observed_at_ms = 3_600_000;
    let wall_state = OrderbookWallLifecycleState {
        read_only: true,
        runtime_modified: false,
        analysis_mode: "analysis_only".into(),
        symbol: "BTC-PERP".into(),
        generated_at_ms: 3_600_000,
        status: "tracking".into(),
        tracked_walls: vec![],
        recent_events: vec![event],
        warnings: vec![],
        no_trade_reasons: vec![],
    };
    for case in 0..7 {
        let mut wall_state = wall_state.clone();
        let mut sweep = sweep.clone();
        let mut markout = markout.clone();
        match case {
            1 => sweep.updated_at = 1,
            2 => markout.updated_at = 1,
            3 => sweep.symbol = "ETH-PERP".into(),
            4 => markout.symbol = "ETH-PERP".into(),
            5 => wall_state.read_only = false,
            6 => wall_state.runtime_modified = true,
            _ => {}
        }
        let report = build_live_fusion_report(
            "BTC-PERP",
            &flow,
            &sweep,
            &markout,
            &empty_liquidation_state(3_600_000),
            &wall_state,
            &["binance".into()],
            3_602_000,
            Some(&hour),
        );
        assert!(!report.signals.is_empty(), "non-vacuous raw case {case}");
        if case == 0 {
            assert!(
                report
                    .signals
                    .iter()
                    .any(|s| s.signal_type == ToxicSignalType::ShortBiasToxicFlow
                        && s.data_quality == Some(100.0)),
                "fresh raw inputs must reach quality: {:?}",
                report.signals
            );
            assert_raw_report_passes_gate(&report);
        } else {
            assert!(
                report.signals.iter().all(|s| s.data_quality.is_none()),
                "raw case {case}"
            );
        }
    }
    // A Binance-only hour cannot claim four-venue trade coverage even if all current windows are healthy.
    let mut multi = flow.clone();
    let w = multi.windows.get_mut("5000").unwrap();
    let row = w.venue_breakdown["binance"].clone();
    for name in ["okx", "bybit", "bitfinex"] {
        w.venue_breakdown.insert(name.into(), row.clone());
    }
    w.data_quality.active_venues = vec![
        "binance".into(),
        "okx".into(),
        "bybit".into(),
        "bitfinex".into(),
    ];
    let multi_report = build_live_fusion_report(
        "BTC-PERP",
        &multi,
        &sweep,
        &markout,
        &empty_liquidation_state(3_600_000),
        &wall_state,
        &[
            "binance".into(),
            "okx".into(),
            "bybit".into(),
            "bitfinex".into(),
        ],
        3_602_000,
        Some(&hour),
    );
    let signal = multi_report
        .signals
        .iter()
        .find(|s| s.signal_type == ToxicSignalType::ShortBiasToxicFlow)
        .unwrap();
    assert_eq!(signal.data_quality, Some(81.25));
    let missing = build_live_fusion_report(
        "BTC-PERP",
        &flow,
        &sweep,
        &markout,
        &empty_liquidation_state(3_600_000),
        &wall_state,
        &["binance".into()],
        3_602_000,
        None,
    );
    assert!(missing
        .signals
        .iter()
        .all(|s| s.signal_type != ToxicSignalType::ShortBiasToxicFlow));
    let no_binance = build_live_fusion_report(
        "BTC-PERP",
        &multi,
        &sweep,
        &markout,
        &empty_liquidation_state(3_600_000),
        &wall_state,
        &["okx".into(), "bybit".into()],
        3_602_000,
        Some(&hour),
    );
    assert!(no_binance
        .signals
        .iter()
        .filter(|s| s.signal_type == ToxicSignalType::ShortBiasToxicFlow)
        .all(|s| s.data_quality.is_none()));
    // A recent ordinary update must not revive an expired absorption flag.
    let hour =
        btc_toxic_flow_monitor_rs::toxicity::closed_hour_evidence::ClosedHourEvidence::parse(
            &serde_json::json!([
                3600000,
                "100060",
                "100060",
                "99900",
                "100000",
                "3100",
                7199999,
                "310000000",
                24,
                "2700",
                "270000000",
                "0"
            ]),
            "BTC-PERP",
            100,
            7_202_000,
        )
        .unwrap();
    let mut old = wall_state.clone();
    let mut recent = old.recent_events[0].clone();
    recent.event_id = "fresh-update".into();
    recent.event_type = OrderbookWallEventType::WallUpdated;
    recent.observed_at_ms = 7_200_000;
    old.recent_events.push(recent);
    old.generated_at_ms = 7_200_000;
    flow.updated_at = 7_200_000;
    let w = flow.windows.get_mut("5000").unwrap();
    w.now_ts = 7_200_000;
    w.venue_breakdown.get_mut("binance").unwrap().last_trade_ts = Some(7_200_000);
    let mut sweep = sweep;
    sweep.updated_at = 7_200_000;
    let mut markout = markout;
    markout.updated_at = 7_200_000;
    let report = build_live_fusion_report(
        "BTC-PERP",
        &flow,
        &sweep,
        &markout,
        &empty_liquidation_state(7_200_000),
        &old,
        &["binance".into()],
        7_202_000,
        Some(&hour),
    );
    assert!(
        report
            .signals
            .iter()
            .all(|s| s.signal_type != ToxicSignalType::ShortBiasToxicFlow),
        "expired absorption cannot be revived by WallUpdated"
    );
}

fn assert_raw_report_passes_gate(
    report: &btc_toxic_flow_monitor_rs::types::toxic_signal::ToxicSignalRecentResponse,
) {
    use btc_toxic_flow_monitor_rs::{
        api::toxic_signal_ws_routes::build_ws_snapshot_with_authoritative_state,
        toxicity::{
            toxic_governance_ledger_service::toxic_governance_ledger_summary,
            toxic_markout_service::toxic_markout_recent,
            toxic_quality_scorecard_service::toxic_quality_scorecard_summary,
            toxic_replay_service::replay_recent,
            toxic_signal_inbox::build_toxic_signal_inbox_recent,
            toxic_weight_recommendation_service::toxic_weight_recommendation_summary,
        },
    };
    let _environment = quality_gate_environment();
    let inbox = build_toxic_signal_inbox_recent(
        "BTC-PERP",
        report,
        &replay_recent("BTC-PERP", report),
        &toxic_markout_recent("BTC-PERP", report, |_| None, |_| vec![]),
        &toxic_quality_scorecard_summary("BTC-PERP", report, |_| None, |_| vec![]),
        &toxic_weight_recommendation_summary("BTC-PERP", report, |_| None, |_| vec![]),
        &toxic_governance_ledger_summary(Some("BTC-PERP")),
    );
    let ws = build_ws_snapshot_with_authoritative_state(&inbox, None, None, true);
    let item = ws
        .signals
        .iter()
        .find(|s| s.detector == "short_bias_toxic_flow")
        .unwrap();
    assert!(item.discord_alert.auto_eligible, "{:?}", item.discord_alert);
    assert_eq!(item.discord_alert.reason, "passed");
}

static QUALITY_GATE_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct QualityGateEnvironment {
    previous: Vec<(&'static str, Option<String>)>,
    _lock: std::sync::MutexGuard<'static, ()>,
}
impl Drop for QualityGateEnvironment {
    fn drop(&mut self) {
        for (key, value) in &self.previous {
            if let Some(value) = value {
                std::env::set_var(key, value);
            } else {
                std::env::remove_var(key);
            }
        }
    }
}
fn quality_gate_environment() -> QualityGateEnvironment {
    let lock = QUALITY_GATE_ENV.lock().unwrap_or_else(|e| e.into_inner());
    let settings = [
        ("SHORT_TOXIC_ALERT_MIN_SCORE", "80"),
        ("SHORT_TOXIC_ALERT_MIN_CONFIDENCE", "70"),
        ("SHORT_TOXIC_ALERT_MIN_DATA_QUALITY", "70"),
        ("SHORT_TOXIC_DISCORD_AUTO_PUSH_ENABLED", "true"),
        (
            "SHORT_TOXIC_DISCORD_WEBHOOK_URL",
            "https://discord.com/api/webhooks/1/test",
        ),
        ("DRY_RUN", "false"),
    ];
    let previous: Vec<_> = settings
        .iter()
        .map(|(k, _)| (*k, std::env::var(k).ok()))
        .collect();
    for (k, v) in settings {
        std::env::set_var(k, v);
    }
    QualityGateEnvironment {
        previous,
        _lock: lock,
    }
}
