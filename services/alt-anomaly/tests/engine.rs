use bacm_anomaly::engine::{evaluate, merge_event};
use bacm_anomaly::types::{Bar, Context, Detection, Grade};

const NOW: i64 = 1_800_000_000_000;

fn bar(period: u32, at: i64, volume: f64, change_pct: f64, net: f64) -> Bar {
    let close = 100.0 * (1.0 + change_pct / 100.0);
    Bar {
        symbol: "XYZUSDT".into(),
        open_time_ms: at,
        period_sec: period,
        open: 100.0,
        high: close.max(100.0) + 0.01,
        low: close.min(100.0) - 0.01,
        close,
        quote_volume: volume,
        taker_buy_quote: volume * (1.0 + net) / 2.0,
        trades: 100,
        complete: true,
        historical: false,
        gap: false,
    }
}

fn history(period: u32, count: usize, volume: f64) -> Vec<Bar> {
    (0..count)
        .map(|i| {
            let mut value = bar(
                period,
                NOW - (count - i) as i64 * i64::from(period) * 1000,
                volume,
                0.05,
                0.0,
            );
            value.historical = true;
            value
        })
        .collect()
}

fn context() -> Context {
    Context {
        quote_volume_24h: 10_000_000.0,
        ..Context::default()
    }
}
fn detect(grade: Grade, at: i64) -> Detection {
    let (volume, price, net) = match grade {
        Grade::C => (30_000.0, 0.05, 0.21),
        Grade::B => (40_000.0, 0.25, 0.30),
        Grade::A => (110_000.0, 0.5, 0.4),
        Grade::S => (310_000.0, 1.3, 0.4),
    };
    let mut result = evaluate(
        &bar(60, NOW, volume, price, net),
        &history(60, 120, 10_000.0),
        &context(),
    )
    .expect("reachable grade");
    assert_eq!(result.grade, grade);
    result.timestamp_ms = at;
    result
}

#[test]
fn all_grades_are_reachable_in_old_five_to_twenty_million_tier() {
    for grade in [Grade::C, Grade::B, Grade::A, Grade::S] {
        detect(grade, NOW);
    }
}

#[test]
fn all_liquidity_groups_and_periods_have_reachable_observation_rules() {
    for (daily, display) in [
        (200_000_000.0, 300_000.0),
        (30_000_000.0, 100_000.0),
        (10_000_000.0, 30_000.0),
        (2_000_000.0, 10_000.0),
        (500_000.0, 5_000.0),
    ] {
        for (period, count, scale) in [(15, 120, 0.5), (60, 60, 1.0), (300, 48, 2.0)] {
            let ctx = Context {
                quote_volume_24h: daily,
                ..context()
            };
            let amount = display * scale;
            let result = evaluate(
                &bar(period, NOW, amount, 0.3, 0.3),
                &history(period, count, amount / 3.2),
                &ctx,
            )
            .unwrap();
            assert_eq!(result.grade, Grade::B, "daily={daily}, period={period}");
            assert!(!result.notification_eligible);
        }
    }
}

#[test]
fn strong_grades_are_reachable_in_all_eligible_tiers_and_windows() {
    for (daily, notify) in [
        (200_000_000.0, 1_000_000.0),
        (30_000_000.0, 300_000.0),
        (10_000_000.0, 100_000.0),
        (2_000_000.0, 50_000.0),
    ] {
        for (period, count, scale) in [(60, 60, 1.0), (300, 48, 2.0)] {
            let ctx = Context {
                quote_volume_24h: daily,
                ..context()
            };
            for (grade, multiple, price) in [(Grade::A, 1.0, 0.5), (Grade::S, 3.0, 1.3)] {
                let amount = notify * scale * multiple;
                let result = evaluate(
                    &bar(period, NOW, amount, price, 0.4),
                    &history(period, count, notify * scale / 4.2),
                    &ctx,
                )
                .unwrap();
                assert_eq!(result.grade, grade);
                assert_eq!(result.notification_eligible, grade == Grade::S);
            }
        }
    }
}

#[test]
fn low_liquidity_and_fifteen_seconds_never_reach_notification_grades() {
    for (period, count, daily) in [(60, 60, 500_000.0), (15, 120, 10_000_000.0)] {
        let result = evaluate(
            &bar(period, NOW, 10_000_000.0, 5.0, 0.8),
            &history(period, count, 10_000.0),
            &Context {
                quote_volume_24h: daily,
                ..context()
            },
        )
        .unwrap();
        assert!(result.grade <= Grade::B);
        assert!(!result.notification_eligible);
    }
}

#[test]
fn minimum_samples_and_contiguous_coverage_are_required() {
    for (period, count) in [(15, 120), (60, 60), (300, 48)] {
        let current = bar(period, NOW, 1_000_000.0, 1.5, 0.5);
        assert!(evaluate(&current, &history(period, count - 1, 10_000.0), &context()).is_none());
        let mut sparse = history(period, count + 10, 10_000.0);
        sparse.remove(sparse.len() - 3);
        assert!(evaluate(&current, &sparse, &context()).is_none());
        assert!(evaluate(&current, &history(period, count, 10_000.0), &context()).is_some());
    }
}

#[test]
fn future_current_incomplete_other_symbol_and_duplicates_do_not_inflate_samples() {
    let current = bar(60, NOW, 200_000.0, 0.5, 0.4);
    let mut input = history(60, 59, 10_000.0);
    input.push(input[0].clone());
    input.push(current.clone());
    input.push(bar(60, NOW + 60_000, 10_000.0, 0.0, 0.0));
    let mut incomplete = bar(60, NOW - 60 * 60_000, 10_000.0, 0.0, 0.0);
    incomplete.complete = false;
    input.push(incomplete);
    let mut other = bar(60, NOW - 60 * 60_000, 10_000.0, 0.0, 0.0);
    other.symbol = "OTHERUSDT".into();
    input.push(other);
    assert!(evaluate(&current, &input, &context()).is_none());
}

#[test]
fn nonfinite_and_gap_inputs_fail_closed() {
    let current = bar(60, NOW, 200_000.0, 0.5, 0.4);
    let base = history(60, 60, 10_000.0);
    for mode in 0..5 {
        let mut b = current.clone();
        match mode {
            0 => b.gap = true,
            1 => b.close = f64::NAN,
            2 => b.quote_volume = f64::INFINITY,
            3 => b.complete = false,
            _ => b.open_time_ms = i64::MAX,
        }
        assert!(evaluate(&b, &base, &context()).is_none());
    }
    let mut bad = base.clone();
    bad[59].gap = true;
    assert!(evaluate(&current, &bad, &context()).is_none());
    bad[59].gap = false;
    bad[59].open = f64::NAN;
    assert!(evaluate(&current, &bad, &context()).is_none());
}

#[test]
fn zero_or_tiny_baseline_does_not_manufacture_volume_multiple() {
    for amount in [0.0, 0.00001] {
        assert!(evaluate(
            &bar(60, NOW, 400_000.0, 2.0, 0.5),
            &history(60, 60, amount),
            &context()
        )
        .is_none());
    }
}

#[test]
fn startup_rules_are_absolute_observation_only_and_cannot_bypass_gaps() {
    let ctx = Context {
        startup_baseline: true,
        observed_since_ms: Some(NOW),
        ..context()
    };
    for (amount, price, net, grade) in [
        (35_000.0, 0.6, 0.3, Grade::C),
        (70_000.0, 1.1, 0.4, Grade::B),
    ] {
        let current = bar(60, NOW, amount, price, net);
        let result = evaluate(&current, &[], &ctx).unwrap();
        assert_eq!(result.grade, grade);
        assert_eq!(result.baseline_state, "startup");
        assert_eq!(result.volume_multiple, None);
        assert!(!result.notification_eligible);
        assert!(evaluate(&current, &[], &context()).is_none());
        assert!(evaluate(
            &current,
            &[],
            &Context {
                observed_since_ms: Some(NOW + 1),
                ..ctx.clone()
            }
        )
        .is_none());
        let mut interrupted = current.clone();
        interrupted.gap = true;
        assert!(evaluate(&interrupted, &[], &ctx).is_none());
        let mut partial = history(60, 4, 10_000.0);
        partial.remove(2);
        assert!(evaluate(&current, &partial, &ctx).is_none());
    }
}

#[test]
fn historical_detection_is_visible_but_never_notification_eligible() {
    let mut current = bar(60, NOW, 310_000.0, 1.5, 0.5);
    current.historical = true;
    let result = evaluate(&current, &history(60, 60, 10_000.0), &context()).unwrap();
    assert_eq!(result.grade, Grade::S);
    assert!(!result.notification_eligible);
    assert_eq!(result.notification_reason, "historical_replay");
}

fn oi_context(change: f64, baseline: Option<f64>) -> Context {
    Context {
        oi_change_pct_5m: Some(change),
        oi_abs_median_pct_5m: baseline,
        oi_span_sec: Some(300),
        oi_updated_at_ms: Some(NOW + 300_000),
        ..context()
    }
}

#[test]
fn increase_and_decrease_oi_use_true_five_minute_quantity_change() {
    for (change, price, net, kind) in [(0.8, 0.2, 0.3, "oi_build"), (-0.8, -0.5, -0.3, "oi_unwind")]
    {
        let result = evaluate(
            &bar(300, NOW, 220_000.0, price, net),
            &history(300, 60, 60_000.0),
            &oi_context(change, Some(0.1)),
        )
        .unwrap();
        assert_eq!(result.grade, Grade::A);
        assert_eq!(result.kind, kind);
        assert_eq!(result.oi_span_sec, Some(300));
        assert!(
            !result.notification_eligible,
            "A stays visible without Discord"
        );
    }
}

#[test]
fn missing_misaligned_stale_future_or_unbaselined_oi_cannot_confirm_a() {
    let current = bar(300, NOW, 220_000.0, 0.2, 0.3);
    let base = history(300, 60, 60_000.0);
    for mode in 0..5 {
        let mut ctx = oi_context(0.8, Some(0.1));
        match mode {
            0 => ctx.oi_span_sec = Some(60),
            1 => ctx.oi_updated_at_ms = Some(NOW),
            2 => ctx.oi_updated_at_ms = Some(NOW + 301_000),
            3 => ctx.oi_abs_median_pct_5m = None,
            _ => ctx.oi_change_pct_5m = Some(f64::NAN),
        }
        let result = evaluate(&current, &base, &ctx).unwrap();
        assert!(result.grade < Grade::A);
    }
    let result = evaluate(
        &bar(60, NOW, 200_000.0, 0.1, 0.3),
        &history(60, 60, 10_000.0),
        &Context {
            oi_updated_at_ms: Some(NOW + 60_000),
            ..oi_context(0.8, Some(0.1))
        },
    )
    .unwrap();
    assert_ne!(result.kind, "oi_build");
    assert_eq!(result.oi_span_sec, Some(300));
}

#[test]
fn oi_confirmation_does_not_require_price_breakout_but_requires_taker_agreement() {
    let base = history(300, 60, 60_000.0);
    let current = bar(300, NOW, 220_000.0, 0.1, 0.3);
    assert_eq!(
        evaluate(&current, &base, &oi_context(0.8, Some(0.1)))
            .unwrap()
            .grade,
        Grade::A
    );
    let contrary = bar(300, NOW, 220_000.0, -0.1, 0.3);
    assert!(
        evaluate(&contrary, &base, &oi_context(0.8, Some(0.1)))
            .unwrap()
            .grade
            < Grade::A
    );
}

#[test]
fn absorption_requires_two_independently_abnormal_contiguous_windows() {
    let current = bar(60, NOW, 120_000.0, 0.10, 0.4);
    let mut base = history(60, 120, 10_000.0);
    let mut previous = bar(60, NOW - 60_000, 120_000.0, 0.10, 0.4);
    previous.open = 99.9;
    previous.low = 99.89;
    // Keep each bar weak and the two-bar path within the combined weak-response limit.
    previous.close = 100.0;
    previous.high = 100.01;
    *base.last_mut().unwrap() = previous;
    let result = evaluate(&current, &base, &context()).unwrap();
    assert_eq!(result.kind, "absorption");
    assert_eq!(result.grade, Grade::A);
    let mut one_only = base.clone();
    one_only.last_mut().unwrap().quote_volume = 10_000.0;
    one_only.last_mut().unwrap().taker_buy_quote = 7_000.0;
    assert_eq!(
        evaluate(&current, &one_only, &context()).unwrap().grade,
        Grade::B
    );
    let mut opposite = base.clone();
    opposite.last_mut().unwrap().taker_buy_quote = 30_000.0;
    assert_eq!(
        evaluate(&current, &opposite, &context()).unwrap().grade,
        Grade::B
    );
    let mut future = history(60, 120, 10_000.0);
    future.push(bar(60, NOW + 60_000, 120_000.0, 0.1, 0.4));
    assert_eq!(
        evaluate(&current, &future, &context()).unwrap().grade,
        Grade::B
    );
    let mut stale_price = base.clone();
    let p = stale_price.last_mut().unwrap();
    p.high = 100.0;
    p.low = 100.0;
    p.open = 100.0;
    p.close = 100.0;
    assert_eq!(
        evaluate(&current, &stale_price, &context()).unwrap().grade,
        Grade::B
    );
}

#[test]
fn absorption_never_inherits_s_from_unrelated_oi_extreme() {
    let mut base = history(60, 120, 10_000.0);
    *base.last_mut().unwrap() = bar(60, NOW - 60_000, 400_000.0, 0.05, 0.5);
    let current = bar(60, NOW, 400_000.0, 0.05, 0.5);
    let ctx = Context {
        oi_updated_at_ms: Some(NOW + 60_000),
        ..oi_context(3.0, Some(0.1))
    };
    assert_eq!(evaluate(&current, &base, &ctx).unwrap().grade, Grade::A);
}

#[test]
fn funding_is_normalized_only_with_valid_interval_and_fresh_timestamp() {
    let current = bar(60, NOW, 120_000.0, 0.5, 0.4);
    let base = history(60, 60, 10_000.0);
    let ctx = Context {
        funding_rate: Some(0.0001),
        funding_interval_hours: Some(4.0),
        funding_updated_at_ms: Some(NOW),
        ..context()
    };
    assert_eq!(
        evaluate(&current, &base, &ctx).unwrap().funding_rate_8h,
        Some(0.0002)
    );
    for value in [None, Some(0.0), Some(-1.0), Some(f64::NAN), Some(25.0)] {
        assert_eq!(
            evaluate(
                &current,
                &base,
                &Context {
                    funding_interval_hours: value,
                    ..ctx.clone()
                }
            )
            .unwrap()
            .funding_rate_8h,
            None
        );
    }
    assert_eq!(
        evaluate(
            &current,
            &base,
            &Context {
                funding_updated_at_ms: Some(NOW - 10 * 3_600_000),
                ..ctx
            }
        )
        .unwrap()
        .funding_rate_8h,
        None
    );
}

#[test]
fn merge_preserves_id_peak_and_receipt_while_updating_current_intensity() {
    let mut initial = merge_event(None, detect(Grade::A, NOW));
    initial.notification_state = "delivered".into();
    initial.message_id = Some("receipt".into());
    let stronger = merge_event(Some(&initial), detect(Grade::S, NOW + 60_000));
    let weaker = merge_event(Some(&stronger), detect(Grade::C, NOW + 120_000));
    assert_eq!(weaker.id, initial.id);
    assert_eq!(weaker.peak_grade, Grade::S);
    assert_eq!(weaker.detection.grade, Grade::C);
    assert_eq!(weaker.message_id.as_deref(), Some("receipt"));
    assert_eq!(weaker.notification_state, "delivered");
}

#[test]
fn quiet_three_minutes_closed_state_or_clear_flip_starts_new_event() {
    let initial = merge_event(None, detect(Grade::A, NOW));
    let continuing = merge_event(Some(&initial), detect(Grade::A, NOW + 179_999));
    assert_eq!(continuing.id, initial.id);
    assert_ne!(
        merge_event(Some(&initial), detect(Grade::A, NOW + 180_000)).id,
        initial.id
    );
    let mut reversed = detect(Grade::A, NOW + 60_000);
    reversed.direction = "down".into();
    assert_ne!(merge_event(Some(&initial), reversed).id, initial.id);
    let mut closed = initial.clone();
    closed.closed = true;
    assert_ne!(
        merge_event(Some(&closed), detect(Grade::A, NOW + 60_000)).id,
        initial.id
    );
}

#[test]
fn duplicate_and_older_detection_cannot_overwrite_newer_event_or_raise_old_peak() {
    let initial = merge_event(None, detect(Grade::B, NOW));
    let latest = merge_event(Some(&initial), detect(Grade::A, NOW + 60_000));
    let old = merge_event(Some(&latest), detect(Grade::S, NOW));
    assert_eq!(old.updated_at_ms, latest.updated_at_ms);
    assert_eq!(old.peak_grade, Grade::A);
    let duplicate = merge_event(Some(&latest), latest.detection.clone());
    assert_eq!(
        serde_json::to_value(&duplicate).unwrap(),
        serde_json::to_value(&latest).unwrap()
    );
}

#[test]
fn an_identical_backfill_and_live_bucket_is_only_one_baseline_sample() {
    let current = bar(60, NOW, 110_000.0, 0.5, 0.4);
    let mut base = history(60, 60, 10_000.0);
    let mut repeated = base[20].clone();
    repeated.historical = false;
    base.push(repeated);
    let result = evaluate(&current, &base, &context()).unwrap();
    assert_eq!(result.baseline_samples, 60);
    assert_eq!(result.grade, Grade::A);
}

#[test]
fn contradictory_duplicate_cannot_be_silently_counted() {
    let current = bar(60, NOW, 110_000.0, 0.5, 0.4);
    let mut base = history(60, 60, 10_000.0);
    let mut repeated = base[20].clone();
    repeated.quote_volume = 20_000.0;
    base.push(repeated);
    assert!(evaluate(&current, &base, &context()).is_none());
}

#[test]
fn a_complete_contiguous_baseline_recovers_after_older_gaps() {
    let mut base = history(60, 90, 10_000.0);
    base[29].gap = true;
    let result = evaluate(&bar(60, NOW, 110_000.0, 0.5, 0.4), &base, &context()).unwrap();
    assert_eq!(result.baseline_samples, 60);
    assert_eq!(result.grade, Grade::A);
}

#[test]
fn oi_extreme_can_reach_s_without_a_price_breakout() {
    let result = evaluate(
        &bar(300, NOW, 610_000.0, 0.1, 0.3),
        &history(300, 48, 60_000.0),
        &oi_context(2.1, Some(0.1)),
    )
    .unwrap();
    assert_eq!(result.kind, "oi_build");
    assert_eq!(result.grade, Grade::S);
}

#[test]
fn soft_countermove_does_not_split_an_active_directional_event() {
    let initial = merge_event(None, detect(Grade::A, NOW));
    let mut counter = detect(Grade::C, NOW + 60_000);
    counter.direction = "down".into();
    counter.price_change_pct = -0.05;
    counter.net_taker_ratio = -0.21;
    let merged = merge_event(Some(&initial), counter);
    assert_eq!(merged.id, initial.id);
    assert_eq!(merged.detection.direction, "up");
}

#[test]
fn merged_delivery_and_qualification_reasons_have_distinct_json_fields() {
    let mut event = merge_event(None, detect(Grade::S, NOW));
    event.notification_reason = "receipt_confirmed".into();
    let serialized = serde_json::to_string(&event).unwrap();
    assert_eq!(serialized.matches("\"notificationReason\"").count(), 1);
    let value: serde_json::Value = serde_json::from_str(&serialized).unwrap();
    assert_eq!(value["notificationReason"], "receipt_confirmed");
    assert_eq!(value["qualificationReason"], "strong_anomaly_confirmed");
}

#[test]
fn startup_does_not_bypass_an_incomplete_previous_window() {
    let current = bar(60, NOW, 70_000.0, 1.1, 0.4);
    let mut previous = bar(60, NOW - 60_000, 10_000.0, 0.1, 0.0);
    previous.complete = false;
    let ctx = Context {
        startup_baseline: true,
        observed_since_ms: Some(NOW - 60_000),
        ..context()
    };
    assert!(evaluate(&current, &[previous], &ctx).is_none());
}

#[test]
fn oi_b_uses_its_own_evidence_without_requiring_the_volume_c_branch() {
    let result = evaluate(
        &bar(300, NOW, 220_000.0, 0.1, 0.1),
        &history(300, 48, 60_000.0),
        &oi_context(0.4, None),
    )
    .unwrap();
    assert_eq!(result.grade, Grade::B);
    assert_eq!(result.kind, "oi_build");
    assert!(!result.notification_eligible);
}

#[test]
fn five_minute_oi_tolerance_keeps_actual_measured_span() {
    for span in [285, 297, 300, 304, 315] {
        let ctx = Context {
            oi_span_sec: Some(span),
            ..oi_context(0.8, Some(0.1))
        };
        let result = evaluate(
            &bar(300, NOW, 220_000.0, 0.1, 0.3),
            &history(300, 48, 60_000.0),
            &ctx,
        )
        .unwrap();
        assert_eq!(result.grade, Grade::A);
        assert_eq!(result.oi_span_sec, Some(span));
    }
    for span in [284, 316] {
        let ctx = Context {
            oi_span_sec: Some(span),
            ..oi_context(0.8, Some(0.1))
        };
        let result = evaluate(
            &bar(300, NOW, 220_000.0, 0.1, 0.3),
            &history(300, 48, 60_000.0),
            &ctx,
        )
        .unwrap();
        assert!(result.grade < Grade::A);
        assert_eq!(result.oi_span_sec, None);
    }
}

#[test]
fn shared_amount_gate_matches_all_period_and_liquidity_rule_boundaries() {
    use bacm_anomaly::engine::meets_display_amount;
    for (daily, floor) in [
        (200_000_000.0, 300_000.0),
        (30_000_000.0, 100_000.0),
        (10_000_000.0, 30_000.0),
        (2_000_000.0, 10_000.0),
        (500_000.0, 5_000.0),
    ] {
        for (period, count, scale) in [(15, 120, 0.5), (60, 60, 1.0), (300, 48, 2.0)] {
            for factor in [0.0, 0.5, 0.999, 1.0, 1.001] {
                let amount = floor * scale * factor;
                assert_eq!(meets_display_amount(amount, period, daily), factor >= 1.0);
                let result = evaluate(
                    &bar(period, NOW, amount, 0.3, 0.3),
                    &history(period, count, floor * scale / 3.2),
                    &Context {
                        quote_volume_24h: daily,
                        ..context()
                    },
                );
                assert_eq!(result.is_some(), factor >= 1.0);
            }
        }
    }
    assert!(!meets_display_amount(f64::NAN, 60, 10_000_000.0));
    assert!(!meets_display_amount(1_000_000.0, 30, 10_000_000.0));
    assert!(!meets_display_amount(1_000_000.0, 60, f64::INFINITY));
}
