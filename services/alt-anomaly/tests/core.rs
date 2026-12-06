use bacm_anomaly::{
    collector::{MarketMessage, SymbolMeta, Trade},
    core::Core,
    types::{Bar, Grade},
};

// Fixed past time keeps tests offline while exercising the wall-clock future guard.
const NOW: i64 = 1_700_000_100_000;
fn bar(at: i64, volume: f64, change: f64, net: f64, historical: bool) -> Bar {
    let close = 100.0 * (1.0 + change / 100.0);
    Bar {
        symbol: "XYZUSDT".into(),
        open_time_ms: at,
        period_sec: 60,
        open: 100.0,
        high: close.max(100.0) + 0.01,
        low: close.min(100.0) - 0.01,
        close,
        quote_volume: volume,
        taker_buy_quote: volume * (1.0 + net) / 2.0,
        trades: 100,
        complete: true,
        historical,
        gap: false,
    }
}
fn setup(boot: i64) -> Core {
    let mut core = Core::new(boot, 10);
    core.ingest(MarketMessage::Universe(vec![SymbolMeta {
        symbol: "XYZUSDT".into(),
        onboard_ms: boot - 60_000,
    }]));
    core.ingest(MarketMessage::Ticker {
        symbol: "XYZUSDT".into(),
        volume: 10_000_000.0,
    });
    core
}
fn seed(core: &mut Core, count: usize, end: i64) {
    for i in 0..count {
        assert!(core
            .ingest(MarketMessage::Bar(bar(
                end - (count - i) as i64 * 60_000,
                10_000.0,
                0.05,
                0.0,
                true
            )))
            .events
            .is_empty());
    }
    core.ingest(MarketMessage::BootstrapDone("XYZUSDT".into()));
}
fn trade(ts: i64, id: u64, price: f64, quote: f64) -> MarketMessage {
    MarketMessage::Trade(Trade {
        symbol: "XYZUSDT".into(),
        ts,
        id,
        price,
        quote,
        buy: true,
    })
}

#[test]
fn historical_backfill_builds_baselines_without_emitting_events() {
    let mut core = setup(NOW);
    seed(&mut core, 240, NOW);
    assert_eq!(core.baseline_ready_symbols(), 1);
    assert_eq!(core.last_data_at_ms(), None);
    assert!(core.hot_symbols(30).is_empty());
}

#[test]
fn live_anomaly_emits_once_and_updates_the_same_peak_event() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    let a = core.ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)));
    assert_eq!(a.events.len(), 1);
    assert_eq!(a.events[0].peak_grade, Grade::A);
    let id = a.events[0].id.clone();
    assert!(core
        .ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)))
        .events
        .is_empty());
    let s = core.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        310_000.0,
        1.3,
        0.4,
        false,
    )));
    assert_eq!(s.events[0].id, id);
    assert_eq!(s.events[0].peak_grade, Grade::S);
    assert_eq!(core.hot_symbols(1), vec!["XYZUSDT"]);
    assert_eq!(core.last_data_at_ms(), Some(NOW + 120_000));
}

#[test]
fn historical_and_live_same_bucket_do_not_backpush() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    assert!(core
        .ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, true)))
        .events
        .is_empty());
    assert!(core
        .ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)))
        .events
        .is_empty());
}

#[test]
fn five_minutes_require_five_exact_complete_nonoverlapping_minutes() {
    assert_eq!(NOW % 300_000, 0);
    let mut core = setup(NOW);
    for i in [0, 1, 3, 4] {
        let effect = core.ingest(MarketMessage::Bar(bar(
            NOW + i * 60_000,
            10_000.0,
            0.05,
            0.0,
            true,
        )));
        assert!(effect.bars.iter().all(|bar| bar.period_sec != 300));
    }
    let effect = core.ingest(MarketMessage::Bar(bar(
        NOW + 2 * 60_000,
        10_000.0,
        0.05,
        0.0,
        true,
    )));
    let five = effect
        .bars
        .iter()
        .find(|bar| bar.period_sec == 300)
        .expect("completed 5m aggregate");
    assert_eq!(five.quote_volume, 50_000.0);
    assert!(five.historical);
    assert!(effect.events.is_empty());
}

#[test]
fn fifteen_seconds_are_real_observed_trade_windows_and_duplicate_safe() {
    let mut core = setup(NOW);
    assert!(core
        .ingest(trade(NOW + 1_000, 1, 100.0, 100.0))
        .bars
        .is_empty());
    assert!(core
        .ingest(trade(NOW + 15_000, 2, 100.0, 100.0))
        .bars
        .is_empty());
    assert!(core
        .ingest(trade(NOW + 15_000, 2, 100.0, 100.0))
        .bars
        .is_empty());
    core.ingest(trade(NOW + 20_000, 3, 101.0, 200.0));
    let closed = core.ingest(trade(NOW + 30_000, 4, 102.0, 100.0));
    assert_eq!(closed.bars.len(), 1);
    let bar = &closed.bars[0];
    assert_eq!(bar.period_sec, 15);
    assert_eq!(bar.open_time_ms, NOW + 15_000);
    assert_eq!(bar.quote_volume, 300.0);
    assert_eq!(bar.trades, 2);
}

#[test]
fn trade_sequence_gap_and_reconnect_discard_incomplete_buckets() {
    let mut core = setup(NOW);
    core.ingest(trade(NOW, 1, 100.0, 100.0));
    assert!(core
        .ingest(trade(NOW + 15_000, 3, 100.0, 100.0))
        .bars
        .is_empty());
    core.ingest(MarketMessage::Gap(vec!["XYZUSDT".into()]));
    assert!(core
        .ingest(trade(NOW + 30_000, 4, 100.0, 100.0))
        .bars
        .is_empty());
    assert!(core
        .ingest(trade(NOW + 45_000, 5, 100.0, 100.0))
        .bars
        .is_empty());
    let effect = core.ingest(trade(NOW + 60_000, 6, 100.0, 100.0));
    assert_eq!(effect.bars[0].open_time_ms, NOW + 45_000);
}

#[test]
fn startup_requires_bootstrap_and_observation_and_gap_cannot_reenable_it() {
    let mut core = setup(NOW);
    core.ingest(trade(NOW, 1, 100.0, 100.0));
    assert!(core
        .ingest(MarketMessage::Bar(bar(NOW, 70_000.0, 1.1, 0.4, false)))
        .events
        .is_empty());
    core.ingest(MarketMessage::BootstrapDone("XYZUSDT".into()));
    let event = core.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        70_000.0,
        1.1,
        0.4,
        false,
    )));
    assert_eq!(event.events[0].detection.baseline_state, "startup");
    assert_eq!(event.events[0].detection.grade, Grade::B);
    core.ingest(MarketMessage::Gap(vec!["XYZUSDT".into()]));
    core.ingest(trade(NOW + 120_000, 2, 100.0, 100.0));
    let after_gap = core.ingest(MarketMessage::Bar(bar(
        NOW + 180_000,
        100_000.0,
        1.2,
        0.4,
        false,
    )));
    assert!(after_gap.events.iter().all(|event| event.closed));
}

#[test]
fn universe_filters_caps_and_prunes_delisted_symbols() {
    let mut core = Core::new(NOW, 2);
    core.ingest(MarketMessage::Universe(vec![
        SymbolMeta {
            symbol: "BTCUSDT".into(),
            onboard_ms: 0,
        },
        SymbolMeta {
            symbol: "ONEUSDT".into(),
            onboard_ms: 0,
        },
        SymbolMeta {
            symbol: "TWOUSDT".into(),
            onboard_ms: 0,
        },
        SymbolMeta {
            symbol: "THREEUSDT".into(),
            onboard_ms: 0,
        },
    ]));
    assert_eq!(core.universe_count(), 2);
    core.ingest(MarketMessage::Universe(vec![SymbolMeta {
        symbol: "NEWUSDT".into(),
        onboard_ms: 0,
    }]));
    assert_eq!(core.universe_count(), 1);
    assert!(core.ingest(trade(NOW, 1, 100.0, 100.0)).bars.is_empty());
    assert_eq!(core.last_data_at_ms(), None);
}

#[test]
fn active_event_freezes_liquidity_reference_and_closes_after_quiet() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    let a = core.ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)));
    core.ingest(MarketMessage::Ticker {
        symbol: "XYZUSDT".into(),
        volume: 200_000_000.0,
    });
    let follow = core.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        120_000.0,
        0.5,
        0.4,
        false,
    )));
    assert_eq!(follow.events[0].id, a.events[0].id);
    assert_eq!(
        follow.events[0].detection.reference_volume_24h,
        10_000_000.0
    );
    for i in 2..=3 {
        core.ingest(MarketMessage::Bar(bar(
            NOW + i * 60_000,
            10_000.0,
            0.05,
            0.0,
            false,
        )));
    }
    let quiet = core.ingest(MarketMessage::Bar(bar(
        NOW + 4 * 60_000,
        10_000.0,
        0.05,
        0.0,
        false,
    )));
    assert!(quiet
        .events
        .iter()
        .any(|e| e.id == a.events[0].id && e.closed));
    assert!(core.hot_symbols(30).is_empty());
}

#[test]
fn shedding_optional_state_preserves_minutes_but_restarts_trade_observation() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    core.ingest(trade(NOW, 1, 100.0, 100.0));
    core.shed_optional();
    assert_eq!(core.baseline_ready_symbols(), 1);
    assert!(core
        .ingest(trade(NOW + 15_000, 2, 100.0, 100.0))
        .bars
        .is_empty());
    let effect = core.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        110_000.0,
        0.5,
        0.4,
        false,
    )));
    assert!(!effect.bars.is_empty());
}

#[test]
fn quiet_tick_closes_event_without_fabricating_market_data() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    let event = core
        .ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)))
        .events
        .remove(0);
    assert!(core.tick(NOW + 239_999).events.is_empty());
    let closed = core.tick(NOW + 240_000);
    assert_eq!(closed.events.len(), 1);
    assert_eq!(closed.events[0].id, event.id);
    assert!(closed.events[0].closed);
    assert_eq!(core.last_data_at_ms(), Some(NOW + 60_000));
    assert!(closed.bars.is_empty());
    assert!(core.tick(NOW + 300_000).events.is_empty());
}

#[test]
fn clock_seals_only_an_observed_trade_bucket_and_never_invents_empty_buckets() {
    let mut core = setup(NOW);
    core.ingest(trade(NOW, 1, 100.0, 100.0));
    assert!(core.tick(NOW + 15_000).bars.is_empty());
    core.ingest(trade(NOW + 15_000, 2, 101.0, 100.0));
    assert!(core.tick(NOW + 30_000).bars.is_empty());
    let closed = core.tick(NOW + 32_000);
    assert_eq!(closed.bars.len(), 1);
    assert_eq!(closed.bars[0].open_time_ms, NOW + 15_000);
    assert!(core.tick(NOW + 45_000).bars.is_empty());
}

fn seed_oi(core: &mut Core, end: i64) {
    let values = (0..=60)
        .map(|i| (end - (60 - i) * 300_000, 100.0))
        .collect();
    core.ingest(MarketMessage::OiHistory {
        symbol: "XYZUSDT".into(),
        values,
    });
}

#[test]
fn actual_oi_span_is_preserved_and_quantity_context_can_confirm_five_minutes() {
    let mut core = setup(NOW);
    seed(&mut core, 300, NOW);
    seed_oi(&mut core, NOW);
    core.ingest(MarketMessage::Oi {
        symbol: "XYZUSDT".into(),
        amount: 100.0,
        ts: NOW,
    });
    core.ingest(MarketMessage::Oi {
        symbol: "XYZUSDT".into(),
        amount: 101.0,
        ts: NOW + 297_000,
    });
    let mut last = Default::default();
    for i in 0..5 {
        last = core.ingest(MarketMessage::Bar(bar(
            NOW + i * 60_000,
            45_000.0,
            0.1,
            0.3,
            false,
        )));
    }
    let event = last
        .events
        .iter()
        .find(|event| event.detection.window_sec == 300)
        .unwrap();
    assert_eq!(event.detection.kind, "oi_build");
    assert_eq!(event.peak_grade, Grade::A);
    assert_eq!(event.detection.oi_span_sec, Some(297));
}

#[test]
fn misaligned_future_or_unbaselined_oi_cannot_create_a_false_confirmation() {
    for mode in 0..3 {
        let mut core = setup(NOW);
        seed(&mut core, 300, NOW);
        if mode != 2 {
            seed_oi(&mut core, NOW);
        }
        core.ingest(MarketMessage::Oi {
            symbol: "XYZUSDT".into(),
            amount: 100.0,
            ts: NOW,
        });
        let endpoint = if mode == 0 {
            NOW + 270_000
        } else if mode == 1 {
            NOW + 301_000
        } else {
            NOW + 300_000
        };
        core.ingest(MarketMessage::Oi {
            symbol: "XYZUSDT".into(),
            amount: 101.0,
            ts: endpoint,
        });
        let mut effects = Default::default();
        for i in 0..5 {
            effects = core.ingest(MarketMessage::Bar(bar(
                NOW + i * 60_000,
                45_000.0,
                0.1,
                0.3,
                false,
            )));
        }
        assert!(effects
            .events
            .iter()
            .all(|event| event.detection.grade < Grade::A));
    }
}

#[test]
fn nonmonotonic_or_future_trade_invalidates_the_in_progress_window() {
    for mode in 0..2 {
        let mut core = setup(NOW);
        core.ingest(trade(NOW, 1, 100.0, 100.0));
        core.ingest(trade(NOW + 15_000, 2, 100.0, 100.0));
        let ts = if mode == 0 {
            NOW + 14_000
        } else {
            chrono::Utc::now().timestamp_millis() + 60_000
        };
        assert!(core.ingest(trade(ts, 3, 100.0, 100.0)).bars.is_empty());
        assert!(core.tick(NOW + 30_000).bars.is_empty());
    }
}

#[test]
fn restored_event_keeps_its_identity_and_receipt_after_restart() {
    let mut before = setup(NOW);
    seed(&mut before, 120, NOW);
    let mut event = before
        .ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)))
        .events
        .remove(0);
    event.notification_state = "delivered".into();
    event.message_id = Some("receipt".into());
    let mut after = Core::new(NOW + 60_000, 10);
    after.restore_events(vec![event.clone()]);
    after.ingest(MarketMessage::Universe(vec![SymbolMeta {
        symbol: "XYZUSDT".into(),
        onboard_ms: 0,
    }]));
    after.ingest(MarketMessage::Ticker {
        symbol: "XYZUSDT".into(),
        volume: 200_000_000.0,
    });
    seed(&mut after, 120, NOW + 60_000);
    let updated = after.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        310_000.0,
        1.3,
        0.4,
        false,
    )));
    assert_eq!(updated.events[0].id, event.id);
    assert_eq!(updated.events[0].peak_grade, Grade::S);
    assert_eq!(updated.events[0].message_id.as_deref(), Some("receipt"));
}

#[test]
fn market_background_needs_twenty_same_period_peers_without_future_bars() {
    for count in [19, 20] {
        let mut core = Core::new(NOW, 30);
        let mut metas = vec![SymbolMeta {
            symbol: "XYZUSDT".into(),
            onboard_ms: 0,
        }];
        metas.extend((0..20).map(|i| SymbolMeta {
            symbol: format!("PEER{i}USDT"),
            onboard_ms: 0,
        }));
        core.ingest(MarketMessage::Universe(metas));
        core.ingest(MarketMessage::Ticker {
            symbol: "XYZUSDT".into(),
            volume: 10_000_000.0,
        });
        seed(&mut core, 120, NOW);
        for i in 0..20 {
            let symbol = format!("PEER{i}USDT");
            core.ingest(MarketMessage::Ticker {
                symbol: symbol.clone(),
                volume: 10_000_000.0,
            });
            let mut peer = bar(
                if i < count { NOW } else { NOW + 60_000 },
                10_000.0,
                0.5,
                0.1,
                false,
            );
            peer.symbol = symbol;
            core.ingest(MarketMessage::Bar(peer));
        }
        let effect = core.ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)));
        assert_eq!(effect.events[0].detection.market_wide, count == 20);
        if count == 19 {
            assert!(effect.events[0]
                .detection
                .missing
                .iter()
                .any(|reason| reason.contains("同周期")));
        }
    }
}

#[test]
fn a_late_trade_cannot_reopen_an_already_sealed_fifteen_second_bucket() {
    let mut core = setup(NOW);
    core.ingest(trade(NOW, 1, 100.0, 100.0));
    core.tick(NOW + 17_000);
    core.ingest(trade(NOW + 18_000, 2, 100.0, 100.0));
    assert_eq!(core.tick(NOW + 32_000).bars.len(), 1);
    assert!(core
        .ingest(trade(NOW + 29_000, 3, 100.0, 100.0))
        .bars
        .is_empty());
    assert!(core.tick(NOW + 47_000).bars.is_empty());
}

#[test]
fn a_small_last_minute_cannot_hide_an_eligible_five_minute_event() {
    let mut core = setup(NOW);
    seed(&mut core, 300, NOW);
    for i in 0..4 {
        core.ingest(MarketMessage::Bar(bar(
            NOW + i * 60_000,
            100_000.0,
            0.5,
            0.4,
            false,
        )));
    }
    let effects = core.ingest(MarketMessage::Bar(bar(
        NOW + 240_000,
        1_000.0,
        1.3,
        0.4,
        false,
    )));
    assert!(effects
        .events
        .iter()
        .any(|event| event.detection.window_sec == 300 && event.detection.grade >= Grade::A));
}

#[test]
fn native_closed_minute_after_reconnect_keeps_the_completed_baseline_ready() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    assert_eq!(core.baseline_ready_symbols(), 1);
    core.ingest(MarketMessage::Gap(vec!["XYZUSDT".into()]));
    let effects = core.ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)));
    assert!(effects.bars.iter().all(|bar| !bar.gap));
    assert_eq!(core.baseline_ready_symbols(), 1);
    assert!(effects
        .events
        .iter()
        .any(|event| event.detection.grade == Grade::A));
}

#[test]
fn cross_boot_minute_is_seed_only_and_next_complete_native_minute_can_alert() {
    let mut core = setup(NOW + 30_000);
    seed(&mut core, 120, NOW);
    core.ingest(trade(NOW + 31_000, 1, 100.0, 100.0));
    let spanning = core.ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, false)));
    assert!(spanning.events.is_empty());
    assert!(spanning.bars.iter().all(|bar| bar.historical && !bar.gap));
    assert_eq!(core.baseline_ready_symbols(), 1);
    let next = core.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        120_000.0,
        0.5,
        0.4,
        false,
    )));
    assert_eq!(next.events[0].detection.grade, Grade::A);
    assert_eq!(core.baseline_ready_symbols(), 1);
}

#[test]
fn closed_native_minute_does_not_prove_coverage_of_a_trade_bucket_after_gap() {
    let mut core = setup(NOW);
    seed(&mut core, 120, NOW);
    core.ingest(MarketMessage::Gap(vec!["XYZUSDT".into()]));
    core.ingest(MarketMessage::Bar(bar(NOW, 10_000.0, 0.05, 0.0, false)));
    core.ingest(trade(NOW + 61_000, 1, 100.0, 100.0));
    assert!(core
        .ingest(trade(NOW + 75_000, 2, 100.0, 100.0))
        .bars
        .is_empty());
    let complete = core.ingest(trade(NOW + 90_000, 3, 100.0, 100.0));
    assert_eq!(complete.bars[0].period_sec, 15);
    assert_eq!(complete.bars[0].open_time_ms, NOW + 75_000);
}

#[test]
fn authoritative_historical_minute_repairs_a_cached_gap_without_replay_events() {
    let mut core = setup(NOW + 60_000);
    seed(&mut core, 120, NOW);
    let mut interrupted = bar(NOW, 110_000.0, 0.5, 0.4, true);
    interrupted.gap = true;
    core.ingest(MarketMessage::Bar(interrupted));
    assert_eq!(core.baseline_ready_symbols(), 0);
    let repaired = core.ingest(MarketMessage::Bar(bar(NOW, 110_000.0, 0.5, 0.4, true)));
    assert!(repaired.events.is_empty());
    assert_eq!(repaired.bars.len(), 1);
    assert!(!repaired.bars[0].gap);
    assert_eq!(core.baseline_ready_symbols(), 1);
    let current = core.ingest(MarketMessage::Bar(bar(
        NOW + 60_000,
        120_000.0,
        0.5,
        0.4,
        false,
    )));
    assert!(current
        .events
        .iter()
        .any(|event| event.detection.grade == Grade::A));
}

#[test]
fn bad_or_conflicting_backfill_cannot_downgrade_a_valid_closed_minute() {
    let mut core = setup(NOW + 60_000);
    seed(&mut core, 120, NOW);
    core.ingest(MarketMessage::Bar(bar(NOW, 10_000.0, 0.05, 0.0, true)));
    for mode in 0..3 {
        let mut incoming = bar(NOW, 900_000.0, 5.0, 0.9, true);
        if mode == 0 {
            incoming.gap = true;
        }
        if mode == 1 {
            incoming.complete = false;
        }
        let effects = core.ingest(MarketMessage::Bar(incoming));
        assert!(effects.bars.is_empty());
        assert!(effects.events.is_empty());
        assert_eq!(core.baseline_ready_symbols(), 1);
    }
}
