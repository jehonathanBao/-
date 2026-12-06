use btc_toxic_flow_monitor_rs::{
    contract_whale_monitor::passive_execution::{
        PassiveExecutionService, VisiblePassiveExecutionTracker,
    },
    market_data::{
        event_bus::MarketDataBus,
        execution_stream::{
            ExecutionMarket, ExecutionProvenance, ExecutionStreamEvent, VisibleExecutionBook,
            VisibleExecutionTrade,
        },
    },
    types::market::{AggressorSide, NormalizedBook, NormalizedTrade, Venue},
};

#[test]
fn execution_service_labels_missing_visible_source_as_v2_without_support() {
    let service = PassiveExecutionService::new(MarketDataBus::new(128));

    let evidence = service.evidence("BTC", 1_060_000, 60);

    assert_eq!(
        evidence.version, "binance_passive_visible_v2",
        "a new execution service must identify its visible-normal-quantity source contract"
    );
    assert_eq!(evidence.status, "insufficient_evidence");
    assert_eq!(evidence.side, "unknown");
    assert_eq!(evidence.matched_notional_usd, 0.0);
    assert_eq!(evidence.replenished_notional_usd, 0.0);
    assert!(evidence
        .reasons
        .iter()
        .any(|reason| reason == "visible_normal_quantity_transaction_clock"));
}

fn book_event(ts: i64, quantity: f64, update: u64) -> ExecutionStreamEvent {
    ExecutionStreamEvent::Book(VisibleExecutionBook {
        book: NormalizedBook {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts,
            best_bid: 60_000.0,
            best_ask: 60_001.0,
            bids: vec![(60_000.0, quantity)],
            asks: vec![(60_001.0, quantity)],
            mid: 60_000.5,
            spread_bps: 0.17,
            bid_depth_btc_10bps: quantity,
            ask_depth_btc_10bps: quantity,
            bid_depth_usd_10bps: quantity * 60_000.0,
            ask_depth_usd_10bps: quantity * 60_001.0,
            imbalance_10bps: 0.0,
        },
        provenance: provenance(ts),
        first_update_id: update,
        final_update_id: update,
        previous_final_update_id: update.saturating_sub(1).max(1),
    })
}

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

fn trade_event(ts: i64, total: f64, normal: f64, id: u64) -> ExecutionStreamEvent {
    ExecutionStreamEvent::Trade(VisibleExecutionTrade {
        trade: NormalizedTrade {
            venue: Venue::Binance,
            symbol: "BTC-PERP".into(),
            ts,
            price: 60_000.0,
            size_btc: normal,
            size_usd: normal * 60_000.0,
            aggressor_side: AggressorSide::Sell,
            trade_id: Some(id.to_string()),
        },
        provenance: provenance(ts),
        total_quantity: total,
        normal_quantity: normal,
    })
}

fn push(engine: &mut VisiblePassiveExecutionTracker, event: ExecutionStreamEvent) {
    let received = match &event {
        ExecutionStreamEvent::Trade(row) => row.provenance.received_at_ms,
        ExecutionStreamEvent::Book(row) => row.provenance.received_at_ms,
        ExecutionStreamEvent::Reset { received_at_ms, .. } => *received_at_ms,
    };
    engine.on_event(event, received);
}

fn supported_feed() -> VisiblePassiveExecutionTracker {
    let mut engine = VisiblePassiveExecutionTracker::default();
    push(&mut engine, book_event(1_000_000, 10.0, 1));
    for tick in 1..=600 {
        let ts = 1_000_000 + tick * 100;
        push(&mut engine, trade_event(ts - 10, 100.0, 1.0, tick as u64));
        push(&mut engine, book_event(ts, 10.0, tick as u64 + 1));
    }
    engine.flush_idle(1_060_160);
    assert_eq!(engine.evidence("BTC", 1_060_000, 60).status, "supported");
    engine
}

#[test]
fn rpi_volume_is_not_visible_execution_or_replenishment() {
    let mut engine = VisiblePassiveExecutionTracker::default();
    push(&mut engine, book_event(1_000_000, 10.0, 1));
    push(&mut engine, trade_event(1_000_090, 100.0, 10.0, 1));
    push(&mut engine, book_event(1_000_100, 1.0, 2));
    engine.flush_idle(1_000_260);

    let evidence = engine.evidence("BTC", 1_000_100, 1);
    assert_eq!(evidence.matched_notional_usd, 10.0 * 60_000.0);
    assert_eq!(evidence.replenished_notional_usd, 60_000.0);
    assert_eq!(evidence.status, "insufficient_evidence");
}

#[test]
fn rpi_only_trade_is_valid_but_cannot_mint_visible_replenishment() {
    let mut engine = VisiblePassiveExecutionTracker::default();
    push(&mut engine, book_event(1_000_000, 10.0, 1));
    push(&mut engine, trade_event(1_000_090, 100.0, 0.0, 1));
    push(&mut engine, book_event(1_000_100, 10.0, 2));
    engine.flush_idle(1_000_260);

    let evidence = engine.evidence("BTC", 1_000_100, 1);
    assert_eq!(evidence.matched_notional_usd, 0.0);
    assert_eq!(evidence.replenished_notional_usd, 0.0);
    assert!(!evidence
        .reasons
        .iter()
        .any(|reason| reason.contains("invalid")));
}

#[test]
fn visible_replenishment_uses_transaction_clock_instead_of_later_event_clock() {
    let mut engine = VisiblePassiveExecutionTracker::default();
    push(&mut engine, book_event(1_000_000, 10.0, 1));
    // The trade occurs after this book's transaction time, despite being earlier
    // than the book's event/publication time. It belongs to the next interval.
    let mut first = book_event(1_000_100, 10.0, 2);
    if let ExecutionStreamEvent::Book(row) = &mut first {
        row.provenance.event_time_ms = 1_000_140;
        row.provenance.received_at_ms = 1_000_160;
    }
    push(&mut engine, trade_event(1_000_110, 100.0, 10.0, 1));
    push(&mut engine, first);
    push(&mut engine, book_event(1_000_200, 1.0, 3));
    engine.flush_idle(1_000_360);

    assert_eq!(
        engine.evidence("BTC", 1_000_100, 1).matched_notional_usd,
        0.0
    );
    assert_eq!(
        engine
            .evidence("BTC", 1_000_200, 1)
            .replenished_notional_usd,
        60_000.0
    );
}

#[test]
fn partial_depth_pu_chain_does_not_require_first_update_to_equal_previous_plus_one() {
    let mut engine = VisiblePassiveExecutionTracker::default();
    push(&mut engine, book_event(1_000_000, 10.0, 100));
    push(&mut engine, trade_event(1_000_090, 10.0, 1.0, 1));
    let mut next = book_event(1_000_100, 10.0, 105);
    if let ExecutionStreamEvent::Book(row) = &mut next {
        row.first_update_id = 102;
        row.previous_final_update_id = 100;
    }
    push(&mut engine, next);
    engine.flush_idle(1_000_260);
    assert_eq!(
        engine.evidence("BTC", 1_000_100, 1).matched_notional_usd,
        60_000.0
    );
}

#[test]
fn sequence_break_invalidates_previous_supported_window() {
    let mut engine = supported_feed();
    let mut next = book_event(1_060_100, 10.0, 603);
    if let ExecutionStreamEvent::Book(row) = &mut next {
        row.previous_final_update_id = 599;
    }
    push(&mut engine, next);
    let evidence = engine.evidence("BTC", 1_060_100, 60);
    assert_ne!(evidence.status, "supported");
    assert!(evidence
        .reasons
        .iter()
        .any(|reason| reason.contains("book_sequence_gap")));
}

#[test]
fn invalid_normal_quantity_or_provenance_revokes_previous_support() {
    for case in 0..8 {
        let mut engine = supported_feed();
        let mut event = trade_event(1_060_090, 100.0, 1.0, 601);
        if let ExecutionStreamEvent::Trade(row) = &mut event {
            match case {
                0 => row.normal_quantity = f64::NAN,
                1 => row.normal_quantity = -1.0,
                2 => row.normal_quantity = 101.0,
                3 => row.provenance.market = ExecutionMarket::Spot,
                4 => row.provenance.epoch = 0,
                5 => row.provenance.transaction_time_ms -= 1,
                6 => row.provenance.provider_symbol = "ETHUSDT".into(),
                _ => row.provenance.received_at_ms += 10_000,
            }
        }
        engine.on_event(event, 1_060_130);
        assert_ne!(
            engine.evidence("BTC", 1_060_100, 60).status,
            "supported",
            "case {case}"
        );
    }
}

#[test]
fn reset_epoch_discards_old_queued_events_and_old_support() {
    let mut engine = supported_feed();
    engine.on_event(
        ExecutionStreamEvent::Reset {
            epoch: 2,
            received_at_ms: 1_060_050,
            reason: "rest_fallback",
        },
        1_060_050,
    );
    push(&mut engine, book_event(1_060_100, 10.0, 602));
    engine.flush_idle(1_060_260);
    let evidence = engine.evidence("BTC", 1_060_100, 60);
    assert_ne!(evidence.status, "supported");
    assert_eq!(evidence.matched_notional_usd, 0.0);
    assert!(evidence
        .reasons
        .iter()
        .any(|reason| reason.contains("rest_fallback")));
}

#[test]
fn delayed_duplicate_does_not_double_count_or_conflict_on_receive_time() {
    let mut engine = VisiblePassiveExecutionTracker::default();
    push(&mut engine, book_event(1_000_000, 10.0, 1));
    let event = trade_event(1_000_090, 10.0, 1.0, 1);
    push(&mut engine, event.clone());
    let mut duplicate = event;
    if let ExecutionStreamEvent::Trade(row) = &mut duplicate {
        row.provenance.received_at_ms += 5;
    }
    push(&mut engine, duplicate);
    push(&mut engine, book_event(1_000_100, 10.0, 2));
    engine.flush_idle(1_000_260);
    assert_eq!(
        engine.evidence("BTC", 1_000_100, 1).matched_notional_usd,
        60_000.0
    );
}
