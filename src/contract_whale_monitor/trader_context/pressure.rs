//! Observed response; neither account attribution nor forecast.
use super::types::*;
fn response(
    f: &WindowFlow,
    a: &ClockedPrice,
    b: &ClockedPrice,
    cutoff: i64,
) -> Option<(f64, f64, f64, f64)> {
    if !f.valid_at(cutoff)
        || !a.valid_at(cutoff)
        || !b.valid_at(cutoff)
        || a.source != b.source
        || !(0..=5000).contains(&(f.start_ms - a.source_at_ms))
        || !(0..=5000).contains(&(f.end_ms - b.source_at_ms))
    {
        return None;
    }
    let total = f.buy_usd + f.sell_usd;
    if !total.is_finite() || total <= 0.0 {
        return None;
    }
    let net = f.buy_usd - f.sell_usd;
    let im = net / total;
    let mv = 10000.0 * (b.price / a.price).ln();
    let aligned = if net == 0.0 { 0.0 } else { net.signum() * mv };
    [net, im, mv, aligned]
        .iter()
        .all(|v| v.is_finite())
        .then_some((net, im, mv, aligned))
}
pub fn build_pressure(i: &ContextInputs) -> PressureContext {
    let m = |u| Metric::unavailable(u, "aligned_window_not_observed");
    let mut p = PressureContext {
        return_convention: Some("log_bps".into()),
        window_sec: 0,
        aggressive_buy_btc: m("BTC"),
        aggressive_sell_btc: m("BTC"),
        aggressive_buy_notional_usd: m("USD"),
        aggressive_sell_notional_usd: m("USD"),
        net_notional_usd: m("USD"),
        imbalance: m("ratio"),
        price_move_bps: m("bps"),
        aligned_response_bps: m("bps"),
        response_per_million_net: m("bps_per_million_USD"),
        baseline_percentile: m("percentile"),
        baseline_median_response: m("bps_per_million_USD"),
        baseline_samples: 0,
        interpretation: "insufficient_evidence".into(),
    };
    p.baseline_percentile.status = EvidenceStatus::InsufficientSamples;
    p.baseline_percentile.reason_codes =
        vec!["fewer_than_200_independent_prior_same_scope_windows".into()];
    if i.validate().is_err() {
        return p;
    }
    let Some(f) = i.flow.as_ref().filter(|f| f.valid_at(i.cutoff_ms)) else {
        return p;
    };
    p.window_sec = ((f.end_ms - f.start_ms) / 1000) as u64;
    let fm = |v, u| Metric::observed(v, u, &f.source, f.end_ms, f.known_at_ms, i.cutoff_ms);
    p.aggressive_buy_notional_usd = fm(f.buy_usd, "USD");
    p.aggressive_sell_notional_usd = fm(f.sell_usd, "USD");
    p.aggressive_buy_btc = fm(f.buy_btc, "BTC");
    p.aggressive_sell_btc = fm(f.sell_btc, "BTC");
    let total = f.buy_usd + f.sell_usd;
    let net = f.buy_usd - f.sell_usd;
    if total.is_finite() && total > 0.0 {
        p.net_notional_usd = fm(net, "USD");
        p.imbalance = fm(net / total, "ratio");
    }
    let (Some(a), Some(b)) = (&i.window_start_price, &i.window_end_price) else {
        return p;
    };
    let Some((net, im, mv, aligned)) = response(f, a, b, i.cutoff_ms) else {
        return p;
    };
    let known = f.known_at_ms.max(a.received_at_ms).max(b.received_at_ms);
    let source = format!("{}+{}", f.source, a.source);
    let pm = |v, u| Metric::observed(v, u, &source, f.end_ms, known, i.cutoff_ms);
    p.price_move_bps = pm(mv, "bps");
    p.aligned_response_bps = pm(aligned, "bps");
    p.interpretation = if net == 0.0 {
        "balanced_flow"
    } else if aligned > 0.0 {
        "observed_aligned_response"
    } else {
        "weak_or_opposed_response"
    }
    .into();
    if net.abs() < 1_000_000.0 || im.abs() < 0.05 {
        p.response_per_million_net =
            Metric::unavailable("bps_per_million_USD", "net_below_stability_floor");
        return p;
    }
    let efficiency = aligned / (net.abs() / 1_000_000.0);
    p.response_per_million_net = pm(efficiency, "bps_per_million_USD");
    let mut prior = i
        .baseline
        .iter()
        .filter(|b| {
            b.start.source == a.source
                && b.end.source == b.start.source
                && b.flow.source == f.source
                && b.flow.venue == f.venue
                && b.flow.market == f.market
                && b.flow.end_ms - b.flow.start_ms == f.end_ms - f.start_ms
                && b.flow.end_ms <= f.start_ms
                && b.flow.start_ms >= f.start_ms.saturating_sub(7 * 86400000)
        })
        .collect::<Vec<_>>();
    prior.sort_by_key(|b| (b.flow.start_ms, b.flow.end_ms));
    let mut last_end = 0;
    let mut values = Vec::new();
    for b in prior {
        if b.flow.start_ms < last_end {
            continue;
        }
        if let Some((n, im, _, a)) = response(&b.flow, &b.start, &b.end, f.start_ms) {
            if n.signum() == net.signum() && n.abs() >= 1_000_000.0 && im.abs() >= 0.05 {
                values.push(a / (n.abs() / 1_000_000.0));
                last_end = b.flow.end_ms;
            }
        }
    }
    p.baseline_samples = values.len();
    if values.len() >= 200 {
        let rank = values.iter().filter(|v| **v <= efficiency).count() as f64 / values.len() as f64
            * 100.0;
        p.baseline_percentile = pm(rank, "percentile");
        values.sort_by(f64::total_cmp);
        let n = values.len();
        let median = if n % 2 == 0 {
            (values[n / 2 - 1] + values[n / 2]) / 2.0
        } else {
            values[n / 2]
        };
        p.baseline_median_response = pm(median, "bps_per_million_USD");
    }
    p
}
