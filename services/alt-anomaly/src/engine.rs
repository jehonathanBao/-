//! Pure, versioned anomaly rules. Values named `pct` are percentage points;
//! funding rates and taker imbalance are fractions, not percentage points.
use std::collections::BTreeMap;

use crate::types::{Bar, Context, Detection, Event, Grade, POLICY_VERSION};

const OI_MAX_ENDPOINT_AGE_MS: i64 = 60_000;
const QUIET_MS: i64 = 180_000;

struct Baseline<'a> {
    bars: Vec<&'a Bar>,
    required: usize,
    volume_median: Option<f64>,
    return_median: Option<f64>,
}

fn meets(value: f64, threshold: f64) -> bool {
    value >= threshold || (value - threshold).abs() <= threshold.abs().max(1.0) * 1e-12
}

fn price_change(bar: &Bar) -> Option<f64> {
    let change = (bar.close / bar.open - 1.0) * 100.0;
    change.is_finite().then_some(change)
}

fn valid_bar(bar: &Bar) -> bool {
    bar.valid()
        && bar.complete
        && !bar.gap
        && bar
            .open_time_ms
            .checked_add(i64::from(bar.period_sec) * 1000)
            .is_some()
        && price_change(bar).is_some()
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    values.sort_unstable_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        values[middle - 1] / 2.0 + values[middle] / 2.0
    } else {
        values[middle]
    })
}

fn baseline<'a>(current: &Bar, history: &'a [Bar]) -> Option<Baseline<'a>> {
    let (required, lookback_ms) = match current.period_sec {
        15 => (120, 7_200_000),
        60 => (60, 86_400_000),
        300 => (48, 86_400_000),
        _ => return None,
    };
    let step = i64::from(current.period_sec) * 1000;
    let earliest = current.open_time_ms.saturating_sub(lookback_ms);
    let mut by_time: BTreeMap<i64, &Bar> = BTreeMap::new();
    for bar in history.iter().filter(|bar| {
        bar.symbol == current.symbol
            && bar.period_sec == current.period_sec
            && bar.open_time_ms >= earliest
            && bar.open_time_ms < current.open_time_ms
    }) {
        // Never count a not-yet-closed bucket. Any resulting hole still prevents
        // an otherwise insufficient history from being declared ready.
        if !bar.complete {
            if bar.open_time_ms >= current.open_time_ms - required as i64 * step {
                return None;
            }
            continue;
        }
        if (current.open_time_ms - bar.open_time_ms) % step != 0 {
            return None;
        }
        if let Some(previous) = by_time.insert(bar.open_time_ms, bar) {
            // Provenance may change when the same completed market bucket is
            // restored from disk or matched with a live closing bucket.
            let mut comparable = previous.clone();
            comparable.historical = bar.historical;
            if comparable != *bar {
                return None;
            }
        }
    }
    let mut bars = Vec::with_capacity(by_time.len());
    let mut expected = current.open_time_ms - step;
    for (time, bar) in by_time.into_iter().rev() {
        if time != expected || !valid_bar(bar) {
            // Older outages cease to block a recovered, fully contiguous baseline.
            if bars.len() >= required {
                break;
            }
            return None;
        }
        bars.push(bar);
        expected -= step;
    }
    let ready = bars.len() >= required;
    let volume_median = ready
        .then(|| median(bars.iter().map(|bar| bar.quote_volume).collect()))
        .flatten();
    let return_median = ready
        .then(|| {
            median(
                bars.iter()
                    .filter_map(|bar| price_change(bar).map(f64::abs))
                    .collect(),
            )
        })
        .flatten();
    Some(Baseline {
        bars,
        required,
        volume_median,
        return_median,
    })
}

fn floors(daily: f64, period: u32) -> (f64, Option<f64>) {
    let (display, notify) = if daily >= 100_000_000.0 {
        (300_000.0, Some(1_000_000.0))
    } else if daily >= 20_000_000.0 {
        (100_000.0, Some(300_000.0))
    } else if daily >= 5_000_000.0 {
        (30_000.0, Some(100_000.0))
    } else if daily >= 1_000_000.0 {
        (10_000.0, Some(50_000.0))
    } else {
        (5_000.0, None)
    };
    let scale = match period {
        15 => 0.5,
        300 => 2.0,
        _ => 1.0,
    };
    (display * scale, notify.map(|amount| amount * scale))
}

/// Cheap shared prefilter. Full validity and evidence checks remain in evaluate.
pub fn meets_display_amount(amount: f64, period: u32, reference_volume_24h: f64) -> bool {
    amount.is_finite()
        && amount >= 0.0
        && reference_volume_24h.is_finite()
        && reference_volume_24h >= 0.0
        && matches!(period, 15 | 60 | 300)
        && meets(amount, floors(reference_volume_24h, period).0)
}

fn volume_multiple(volume: f64, base: &Baseline<'_>, display_floor: f64) -> Option<f64> {
    // A denominator below 1% of the liquidity-specific display floor is low
    // activity, not reliable relative evidence. Never substitute an epsilon.
    let denominator = base
        .volume_median
        .filter(|value| *value >= display_floor * 0.01)?;
    let ratio = volume / denominator;
    ratio.is_finite().then_some(ratio)
}

fn fresh(at: Option<i64>, now: i64, max_age_ms: i64) -> bool {
    at.and_then(|at| now.checked_sub(at))
        .is_some_and(|age| age >= 0 && age <= max_age_ms)
}

fn oi_change(context: &Context, end_ms: i64) -> Option<f64> {
    (context
        .oi_span_sec
        .is_some_and(|span| (285..=315).contains(&span))
        && fresh(context.oi_updated_at_ms, end_ms, OI_MAX_ENDPOINT_AGE_MS))
    .then_some(context.oi_change_pct_5m)
    .flatten()
    .filter(|value| value.is_finite())
}

fn funding_8h(context: &Context, end_ms: i64) -> Option<f64> {
    let hours = context
        .funding_interval_hours
        .filter(|hours| hours.is_finite() && *hours > 0.0 && *hours <= 24.0)?;
    if !fresh(
        context.funding_updated_at_ms,
        end_ms,
        (hours * 7_200_000.0) as i64,
    ) {
        return None;
    }
    let rate = context.funding_rate? * (8.0 / hours);
    rate.is_finite().then_some(rate)
}

fn signed_taker(bar: &Bar) -> f64 {
    2.0 * (bar.taker_buy_quote / bar.quote_volume) - 1.0
}
fn price_updates_observed(bar: &Bar) -> bool {
    bar.trades >= 2 && bar.high > bar.low
}

fn absorption_confirmed(
    current: &Bar,
    history: &[Bar],
    base: &Baseline<'_>,
    display: f64,
    notify: f64,
) -> bool {
    if current.period_sec != 60 || !price_updates_observed(current) {
        return false;
    }
    let Some(previous) = base.bars.first().copied() else {
        return false;
    };
    if previous.open_time_ms + 60_000 != current.open_time_ms || !price_updates_observed(previous) {
        return false;
    }
    let Some(previous_base) = baseline(previous, history) else {
        return false;
    };
    let Some(previous_multiple) = volume_multiple(previous.quote_volume, &previous_base, display)
    else {
        return false;
    };
    let Some(previous_volatility) = previous_base.return_median else {
        return false;
    };
    let current_limit = base.return_median.unwrap_or_default().max(0.15);
    let previous_limit = previous_volatility.max(0.15);
    let previous_net = signed_taker(previous);
    let current_net = signed_taker(current);
    let cumulative_pct = (current.close / previous.open - 1.0) * 100.0;
    meets(previous.quote_volume, notify)
        && meets(previous_multiple, 4.0)
        && meets(previous_net.abs(), 0.35)
        && previous_net.signum() == current_net.signum()
        && meets(
            previous_limit,
            price_change(previous).unwrap_or(f64::INFINITY).abs(),
        )
        && meets(
            current_limit,
            price_change(current).unwrap_or(f64::INFINITY).abs(),
        )
        && cumulative_pct.is_finite()
        && meets(
            2.0 * current_limit.min(previous_limit),
            cumulative_pct.abs(),
        )
}

/// Evaluate only information available by `current.end_ms()`. Historical input
/// may provide a baseline; a historical *current* produces replay-only evidence.
pub fn evaluate(current: &Bar, history: &[Bar], context: &Context) -> Option<Detection> {
    if !valid_bar(current)
        || current.quote_volume <= 0.0
        || current.trades == 0
        || !context.quote_volume_24h.is_finite()
        || context.quote_volume_24h < 0.0
    {
        return None;
    }
    let (display, notify) = floors(context.quote_volume_24h, current.period_sec);
    if !meets(current.quote_volume, display) {
        return None;
    }
    let end_ms = current.end_ms();
    let price = price_change(current)?;
    let net = signed_taker(current);
    let aligned = price != 0.0 && price.signum() == net.signum();
    let base = baseline(current, history)?;
    let ratio = volume_multiple(current.quote_volume, &base, display);
    let oi = oi_change(context, end_ms);
    let same_period_oi = oi.filter(|_| current.period_sec == 300);
    let oi_median = context
        .oi_abs_median_pct_5m
        .filter(|value| value.is_finite() && *value >= 0.0);
    let funding = funding_8h(context, end_ms);
    let mut missing = Vec::new();
    if oi.is_none() {
        missing.push("缺少对齐且新鲜的 5 分钟 OI 数量变化".into());
    }
    if oi_median.is_none() {
        missing.push("缺少同周期历史 OI 变化基线".into());
    }
    if funding.is_none() {
        missing.push("资金费率缺失、过期或结算周期无效".into());
    }
    let mut evidence = vec![format!(
        "{} 秒成交 {:.2} USDT；展示下限 {:.2}；净主动比例 {:.2}%；价格 {:+.4}%",
        current.period_sec,
        current.quote_volume,
        display,
        net * 100.0,
        price
    )];
    let (mut grade, mut kind, state) = if let Some(ratio) = ratio {
        let volatility = base.return_median?;
        let c_price = (2.0 * volatility).max(0.2);
        let c_evidence = meets(net.abs(), 0.20) || meets(price.abs(), c_price);
        let oi_b_evidence = meets(ratio, 3.0)
            && same_period_oi.is_some_and(|change| meets(change.abs(), 0.3))
            && price != 0.0;
        if !meets(ratio, 2.5) || !(c_evidence || oi_b_evidence) {
            return None;
        }
        evidence.push(format!(
            "基线 {}/{}；放量 {:.3} 倍；C 价格门槛 {:.4}%",
            base.bars.len(),
            base.required,
            ratio,
            c_price
        ));
        let mut grade = Grade::C;
        let mut kind = "volume";
        if meets(ratio, 3.0) {
            if meets(net.abs(), 0.25) && aligned && meets(price.abs(), c_price) {
                grade = Grade::B;
            }
            if oi_b_evidence {
                grade = Grade::B;
                kind = if same_period_oi.unwrap_or_default() > 0.0 {
                    "oi_build"
                } else {
                    "oi_unwind"
                };
            }
            if current.period_sec == 60
                && meets(net.abs(), 0.35)
                && meets(volatility.max(0.15), price.abs())
            {
                grade = Grade::B;
                kind = "absorption";
            }
        }
        if let Some(notify) = notify
            .filter(|_| current.period_sec != 15)
            .filter(|amount| meets(current.quote_volume, *amount))
        {
            let a_price = (3.0 * volatility).max(0.4);
            if meets(ratio, 4.0) && meets(net.abs(), 0.35) && aligned && meets(price.abs(), a_price)
            {
                grade = Grade::A;
                kind = "volume";
                evidence.push(format!(
                    "放量确认：R≥4，|D|≥35%，同向价格≥{a_price:.4}%，通知金额≥{notify:.2}"
                ));
            }
            if let (Some(change), Some(oi_median)) = (same_period_oi, oi_median) {
                let oi_threshold = (3.0 * oi_median).max(0.7);
                if meets(ratio, 3.0)
                    && meets(net.abs(), 0.25)
                    && aligned
                    && meets(change.abs(), oi_threshold)
                    && (change > 0.0 || meets(price.abs(), a_price))
                {
                    grade = Grade::A;
                    kind = if change > 0.0 {
                        "oi_build"
                    } else {
                        "oi_unwind"
                    };
                    evidence.push(format!("5 分钟 OI 数量 {change:+.4}%；确认下限 {oi_threshold:.4}%；价格与主动方向一致"));
                }
            }
            if current.period_sec == 60
                && meets(ratio, 4.0)
                && meets(net.abs(), 0.35)
                && absorption_confirmed(current, history, &base, display, notify)
            {
                grade = Grade::A;
                kind = "absorption";
                evidence.push(format!("连续两根独立 1 分钟窗口受阻；每根 R≥4、|D|≥35%、价格响应≤{:.4}%；累计位移受限且成交价格有更新", volatility.max(0.15)));
            }
            let extreme_price = meets(price.abs(), (6.0 * volatility).max(1.2));
            let extreme_oi = same_period_oi
                .zip(oi_median)
                .is_some_and(|(change, med)| meets(change.abs(), (6.0 * med).max(2.0)));
            if grade == Grade::A
                && kind != "absorption"
                && meets(ratio, 8.0)
                && meets(current.quote_volume, 3.0 * notify)
                && (extreme_price || extreme_oi)
            {
                grade = Grade::S;
                evidence.push(format!(
                    "极端异常：R≥8、金额≥{:.2}；价格门槛 {:.4}% 或有效同周期 OI 门槛 {:.4}%",
                    3.0 * notify,
                    (6.0 * volatility).max(1.2),
                    oi_median.map(|v| (6.0 * v).max(2.0)).unwrap_or(2.0)
                ));
            }
        }
        (grade, kind, "ready")
    } else {
        // Explicit provenance is mandatory: lack of data alone is never proof
        // that a mature coin is new, or permission to bypass a data outage.
        if current.period_sec != 60
            || current.historical
            || !context.startup_baseline
            || context
                .observed_since_ms
                .and_then(|since| end_ms.checked_sub(since))
                .is_none_or(|elapsed| elapsed < 60_000)
            || !aligned
            || !meets(net.abs(), 0.25)
            || !meets(price.abs(), 0.5)
        {
            return None;
        }
        let grade = if meets(current.quote_volume, 2.0 * display)
            && meets(net.abs(), 0.35)
            && meets(price.abs(), 1.0)
        {
            Grade::B
        } else {
            Grade::C
        };
        missing.push(format!(
            "起步基线：有效样本 {}/{}；相对放量不可用",
            base.bars.len(),
            base.required
        ));
        evidence.push("起步绝对规则；已连续观测至少 60 秒；仅展示 C/B".into());
        (grade, "volume", "startup")
    };
    // Keep this hard cap explicit even as individual rule branches evolve.
    if notify.is_none() || current.period_sec == 15 {
        grade = grade.min(Grade::B);
    }
    if grade == Grade::C {
        kind = "volume";
    }
    let direction_value = if kind == "absorption" || price == 0.0 {
        net
    } else {
        price
    };
    let direction = if direction_value >= 0.0 { "up" } else { "down" };
    // This is a transparent synchronized-move comparison, never a fitted beta
    // or a claim of independent alpha. Caller supplies the matching period.
    let market_wide = context
        .market_return_pct
        .filter(|value| value.is_finite())
        .is_some_and(|market| {
            market.signum() == price.signum()
                && market.abs() >= 0.2
                && (price - market).abs() <= base.return_median.unwrap_or(0.0).mul_add(3.0, 0.2)
        });
    if market_wide {
        evidence.push("市场共振：同周期市场方向一致且价格差异有限；未使用回归 beta".into());
    }
    // Notification policy is independent of the displayed anomaly grade.
    let eligible = grade == Grade::S && !current.historical;
    let reason = if current.historical {
        "historical_replay"
    } else if state == "startup" {
        "startup_observation_only"
    } else if notify.is_none() {
        "low_liquidity_observation_only"
    } else if current.period_sec == 15 {
        "early_15s_observation_only"
    } else if eligible {
        "strong_anomaly_confirmed"
    } else if grade == Grade::A {
        "仅 S 级推送 Discord，A/B/C 级仅展示"
    } else {
        "grade_c_b_display_only"
    };
    Some(Detection {
        symbol: current.symbol.clone(),
        timestamp_ms: end_ms,
        window_sec: current.period_sec,
        grade,
        kind: kind.into(),
        direction: direction.into(),
        notional_usd: current.quote_volume,
        reference_volume_24h: context.quote_volume_24h,
        volume_multiple: ratio,
        price_change_pct: price,
        net_taker_ratio: net,
        oi_change_pct: oi,
        oi_span_sec: oi.and(context.oi_span_sec),
        funding_rate_8h: funding,
        baseline_samples: base.bars.len(),
        baseline_required: base.required,
        baseline_state: state.into(),
        evidence,
        missing,
        market_wide,
        notification_eligible: eligible,
        notification_reason: reason.into(),
    })
}

/// Caller supplies the latest event for this symbol. Same-direction activity is
/// one event until three quiet minutes; old arrivals cannot mutate newer state.
pub fn merge_event(existing: Option<&Event>, detection: Detection) -> Event {
    if let Some(existing) = existing.filter(|event| event.detection.symbol == detection.symbol) {
        if detection.timestamp_ms < existing.updated_at_ms {
            return existing.clone();
        }
        if detection.timestamp_ms == existing.updated_at_ms
            && detection.grade <= existing.detection.grade
        {
            return existing.clone();
        }
        if !existing.closed
            && existing.detection.direction != detection.direction
            && detection
                .timestamp_ms
                .saturating_sub(existing.updated_at_ms)
                < QUIET_MS
            && detection.grade < Grade::B
        {
            // A small C counter-move does not establish the explicit reversal
            // needed to split a continuing directional event.
            return existing.clone();
        }
        if !existing.closed
            && existing.detection.direction == detection.direction
            && detection
                .timestamp_ms
                .saturating_sub(existing.updated_at_ms)
                < QUIET_MS
        {
            let mut event = existing.clone();
            event.updated_at_ms = detection.timestamp_ms;
            event.peak_grade = event.peak_grade.max(detection.grade);
            let mut detection = detection;
            detection.reference_volume_24h = existing.detection.reference_volume_24h;
            for evidence in &existing.detection.evidence {
                // Preserve a bounded set of behavior tags without appending an
                // unbounded history of every changing numeric measurement.
                if evidence.starts_with("已出现类型：") && !detection.evidence.contains(evidence)
                {
                    detection.evidence.push(evidence.clone());
                }
            }
            let old_kind = format!("已出现类型：{}", existing.detection.kind);
            if existing.detection.kind != detection.kind && !detection.evidence.contains(&old_kind)
            {
                detection.evidence.push(old_kind);
            }
            event.detection = detection;
            if matches!(event.notification_state.as_str(), "eligible" | "suppressed") {
                event
                    .notification_reason
                    .clone_from(&event.detection.notification_reason);
                event.notification_state = if event.detection.notification_eligible {
                    "eligible"
                } else {
                    "suppressed"
                }
                .into();
            }
            return event;
        }
    }
    Event {
        id: format!(
            "{}-{}-{}-{}",
            POLICY_VERSION, detection.symbol, detection.direction, detection.timestamp_ms
        ),
        opened_at_ms: detection.timestamp_ms,
        updated_at_ms: detection.timestamp_ms,
        peak_grade: detection.grade,
        closed: false,
        notification_state: if detection.notification_eligible {
            "eligible"
        } else {
            "suppressed"
        }
        .into(),
        notification_reason: detection.notification_reason.clone(),
        message_id: None,
        policy_version: POLICY_VERSION.into(),
        detection,
    }
}
