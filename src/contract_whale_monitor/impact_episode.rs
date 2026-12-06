//! Deterministic aggregation of adjacent contract shock fragments.

use std::collections::HashSet;

use sha2::{Digest, Sha256};

const MAX_EPISODE_SPAN_MS: i64 = 30 * 60 * 1_000;

pub use super::impact_grade::ContractImpactEpisode;

#[derive(Debug, Clone)]
pub struct ImpactBucketContribution {
    pub identity: String,
    pub source: String,
    pub volume_btc: f64,
    /// Buy minus sell volume for this exact flow bucket. None for liquidation
    /// buckets or legacy contributions without directional evidence.
    pub net_volume_btc: Option<f64>,
    pub notional_usd: f64,
}

#[derive(Debug, Clone)]
pub struct ImpactEventFragment {
    pub event_id: String,
    pub symbol: String,
    pub start_time_ms: i64,
    pub end_time_ms: i64,
    pub total_volume_btc: f64,
    pub total_notional_usd: f64,
    pub net_volume_btc: f64,
    pub unique_turnover_btc: Option<f64>,
    pub unique_turnover_notional_usd: Option<f64>,
    pub live_liquidation_btc: Option<f64>,
    pub live_liquidation_notional_usd: Option<f64>,
    pub peak_abs_price_move_pct: Option<f64>,
    pub peak_abs_oi_change_pct: Option<f64>,
    pub confirmed_sources: Vec<String>,
    pub data_quality: u8,
    pub robust_percentile: Option<f64>,
    pub robust_z: Option<f64>,
    pub baseline_sample_count: usize,
    /// Representative price used to prevent unrelated shocks being merged.
    pub anchor_price: Option<f64>,
    pub flow_buckets: Vec<ImpactBucketContribution>,
    pub liquidation_buckets: Vec<ImpactBucketContribution>,
}

pub fn aggregate_shock_episodes(
    mut fragments: Vec<ImpactEventFragment>,
    gap_seconds: i64,
) -> Vec<ContractImpactEpisode> {
    fragments.sort_by_key(|fragment| {
        (
            fragment.symbol.clone(),
            fragment.start_time_ms,
            fragment.event_id.clone(),
        )
    });
    let mut result = Vec::new();
    let mut current: Option<EpisodeAccumulator> = None;
    for fragment in fragments {
        let should_merge = current.as_ref().is_some_and(|episode| {
            episode.symbol == fragment.symbol
                && compatible_flow_direction(
                    episode.grouping_net_volume_btc,
                    fragment.net_volume_btc,
                )
                && price_is_continuous(episode.last_anchor_price, fragment.anchor_price)
                && flow_is_persistent(episode.grouping_net_volume_btc, fragment.net_volume_btc)
                && fragment.start_time_ms
                    <= episode
                        .end_time_ms
                        .saturating_add(gap_seconds.saturating_mul(1_000))
                && fragment.end_time_ms.saturating_sub(episode.start_time_ms) <= MAX_EPISODE_SPAN_MS
        });
        if !should_merge {
            if let Some(accumulator) = current.take() {
                result.push(accumulator.finish());
            }
            current = Some(EpisodeAccumulator::new(fragment));
        } else if let Some(accumulator) = current.as_mut() {
            accumulator.merge(fragment);
        }
    }
    if let Some(accumulator) = current {
        result.push(accumulator.finish());
    }
    result
}

fn price_is_continuous(previous: Option<f64>, next: Option<f64>) -> bool {
    match (previous, next) {
        (Some(previous), Some(next)) if previous > 0.0 && next > 0.0 => {
            ((next - previous).abs() / previous) <= 0.02
        }
        _ => true,
    }
}

fn flow_is_persistent(previous_net: f64, next_net: f64) -> bool {
    previous_net.abs() <= f64::EPSILON
        || next_net.abs() <= f64::EPSILON
        || (previous_net.signum() == next_net.signum()
            && next_net.abs() >= previous_net.abs() * 0.02)
}

fn compatible_flow_direction(current_net: f64, next_net: f64) -> bool {
    let current_sign = current_net.total_cmp(&0.0);
    let next_sign = next_net.total_cmp(&0.0);
    current_sign == std::cmp::Ordering::Equal
        || next_sign == std::cmp::Ordering::Equal
        || current_sign == next_sign
}

struct EpisodeAccumulator {
    episode_id: String,
    symbol: String,
    start_time_ms: i64,
    end_time_ms: i64,
    source_event_ids: Vec<String>,
    peak_window_volume_btc: f64,
    fallback_peak_notional_usd: f64,
    total_volume_btc: f64,
    total_notional_usd: f64,
    net_volume_btc: f64,
    /// Preserve detector-based grouping before and after raw enrichment.
    /// This overlapping snapshot sum must never be reported or graded.
    grouping_net_volume_btc: f64,
    raw_net_volume_btc: f64,
    raw_flow_net_complete: bool,
    fallback_net_volume_btc: f64,
    fallback_net_conflict: bool,
    fallback_unique_turnover_btc: Option<f64>,
    fallback_unique_turnover_notional_usd: Option<f64>,
    live_liquidation_btc: Option<f64>,
    live_liquidation_notional_usd: Option<f64>,
    fallback_live_liquidation_btc: Option<f64>,
    fallback_live_liquidation_notional_usd: Option<f64>,
    peak_abs_price_move_pct: Option<f64>,
    peak_abs_oi_change_pct: Option<f64>,
    confirmed_sources: HashSet<String>,
    data_quality: u8,
    robust_percentile: Option<f64>,
    robust_z: Option<f64>,
    baseline_sample_count: usize,
    last_anchor_price: Option<f64>,
    flow_bucket_ids: HashSet<String>,
    liquidation_bucket_ids: HashSet<String>,
    raw_flow_observed: bool,
    raw_liquidation_observed: bool,
}

impl EpisodeAccumulator {
    fn new(fragment: ImpactEventFragment) -> Self {
        let episode_id = deterministic_episode_id(&fragment.symbol, &fragment.event_id);
        let mut accumulator = Self {
            episode_id,
            symbol: fragment.symbol.clone(),
            start_time_ms: fragment.start_time_ms,
            end_time_ms: fragment.end_time_ms,
            source_event_ids: Vec::new(),
            peak_window_volume_btc: 0.0,
            fallback_peak_notional_usd: 0.0,
            total_volume_btc: 0.0,
            total_notional_usd: 0.0,
            net_volume_btc: 0.0,
            grouping_net_volume_btc: 0.0,
            raw_net_volume_btc: 0.0,
            raw_flow_net_complete: true,
            fallback_net_volume_btc: 0.0,
            fallback_net_conflict: false,
            fallback_unique_turnover_btc: None,
            fallback_unique_turnover_notional_usd: None,
            live_liquidation_btc: None,
            live_liquidation_notional_usd: None,
            fallback_live_liquidation_btc: None,
            fallback_live_liquidation_notional_usd: None,
            peak_abs_price_move_pct: None,
            peak_abs_oi_change_pct: None,
            confirmed_sources: HashSet::new(),
            data_quality: fragment.data_quality,
            robust_percentile: fragment.robust_percentile,
            robust_z: fragment.robust_z,
            baseline_sample_count: fragment.baseline_sample_count,
            last_anchor_price: fragment.anchor_price,
            flow_bucket_ids: HashSet::new(),
            liquidation_bucket_ids: HashSet::new(),
            raw_flow_observed: false,
            raw_liquidation_observed: false,
        };
        accumulator.merge(fragment);
        accumulator
    }

    fn merge(&mut self, fragment: ImpactEventFragment) {
        let had_fragment = !self.source_event_ids.is_empty();
        self.end_time_ms = self.end_time_ms.max(fragment.end_time_ms);
        self.last_anchor_price = fragment.anchor_price.or(self.last_anchor_price);
        self.source_event_ids.push(fragment.event_id);
        self.grouping_net_volume_btc += fragment.net_volume_btc;
        // Preserve detector-provided event turnover separately from the raw
        // market-window aggregate below. The latter is deduplicated bucket
        // volume, not unique trader turnover.
        self.fallback_unique_turnover_btc = max_opt(
            self.fallback_unique_turnover_btc,
            fragment.unique_turnover_btc,
        );
        self.fallback_unique_turnover_notional_usd = max_opt(
            self.fallback_unique_turnover_notional_usd,
            fragment.unique_turnover_notional_usd,
        );
        self.peak_window_volume_btc = self
            .peak_window_volume_btc
            .max(fragment.total_volume_btc.max(0.0));
        self.fallback_peak_notional_usd = self
            .fallback_peak_notional_usd
            .max(fragment.total_notional_usd.max(0.0));
        // Overlapping detector windows are snapshots, not additive flows.
        // Without raw buckets retain at most one observed signed net amount;
        // conflicting or invalid snapshots cannot establish directional flow.
        if fragment.net_volume_btc.is_finite() && fragment.total_volume_btc.is_finite() {
            let net = fragment.net_volume_btc.signum()
                * fragment
                    .net_volume_btc
                    .abs()
                    .min(fragment.total_volume_btc.max(0.0));
            if self.fallback_net_volume_btc != 0.0
                && net != 0.0
                && self.fallback_net_volume_btc.signum() != net.signum()
            {
                self.fallback_net_conflict = true;
            }
            if net.abs() > self.fallback_net_volume_btc.abs() {
                self.fallback_net_volume_btc = net;
            }
        } else {
            self.fallback_net_conflict = true;
        }
        if fragment.flow_buckets.is_empty() {
            // No raw market buckets: retain the detector-provided turnover
            // captured above as the only available event-level evidence.
        } else {
            self.raw_flow_observed = true;
            for bucket in fragment.flow_buckets {
                if self.flow_bucket_ids.insert(bucket.identity) {
                    self.total_volume_btc += bucket.volume_btc;
                    self.total_notional_usd += bucket.notional_usd;
                    match bucket.net_volume_btc.filter(|net| {
                        net.is_finite()
                            && bucket.volume_btc.is_finite()
                            && net.abs() <= bucket.volume_btc.max(0.0)
                    }) {
                        Some(net) => self.raw_net_volume_btc += net,
                        None => self.raw_flow_net_complete = false,
                    }
                }
            }
        }
        self.net_volume_btc = if self.raw_flow_observed {
            if self.raw_flow_net_complete && self.raw_net_volume_btc.is_finite() {
                self.raw_net_volume_btc
            } else {
                // Never mix a full snapshot numerator with a partial/raw
                // denominator when bucket-level directional evidence is absent.
                0.0
            }
        } else if self.fallback_net_conflict {
            0.0
        } else {
            self.fallback_net_volume_btc
        };
        let mut liquidation_btc = 0.0;
        let mut liquidation_usd = 0.0;
        if fragment.liquidation_buckets.is_empty() {
            self.fallback_live_liquidation_btc = max_opt(
                self.fallback_live_liquidation_btc,
                fragment.live_liquidation_btc,
            );
            self.fallback_live_liquidation_notional_usd = max_opt(
                self.fallback_live_liquidation_notional_usd,
                fragment.live_liquidation_notional_usd,
            );
        } else {
            self.raw_liquidation_observed = true;
            for bucket in fragment.liquidation_buckets {
                if self.liquidation_bucket_ids.insert(bucket.identity) {
                    liquidation_btc += bucket.volume_btc;
                    liquidation_usd += bucket.notional_usd;
                }
            }
        }
        if self.raw_liquidation_observed {
            self.live_liquidation_btc =
                Some(self.live_liquidation_btc.unwrap_or_default() + liquidation_btc);
            self.live_liquidation_notional_usd =
                Some(self.live_liquidation_notional_usd.unwrap_or_default() + liquidation_usd);
        }
        self.peak_abs_price_move_pct = max_opt(
            self.peak_abs_price_move_pct,
            fragment.peak_abs_price_move_pct,
        );
        self.peak_abs_oi_change_pct =
            max_opt(self.peak_abs_oi_change_pct, fragment.peak_abs_oi_change_pct);
        self.confirmed_sources.extend(fragment.confirmed_sources);
        // Evidence quality is conjunctive across an episode: one degraded
        // fragment must not be hidden by a stronger neighboring fragment.
        self.data_quality = self.data_quality.min(fragment.data_quality);
        // Relative scores belong to the complete episode volume and must be
        // recomputed against its baseline after aggregation. Never promote by
        // taking the maximum fragment percentile/z-score.
        if had_fragment {
            self.robust_percentile = None;
            self.robust_z = None;
            self.baseline_sample_count = 0;
        }
    }

    fn finish(self) -> ContractImpactEpisode {
        let mut source_event_ids = self.source_event_ids;
        source_event_ids.sort();
        source_event_ids.dedup();
        let mut confirmed_sources: Vec<String> = self.confirmed_sources.into_iter().collect();
        confirmed_sources.sort();
        let (
            total_volume_btc,
            total_notional_usd,
            unique_turnover_btc,
            unique_turnover_notional_usd,
        ) = if self.raw_flow_observed {
            (
                self.total_volume_btc,
                self.total_notional_usd,
                self.fallback_unique_turnover_btc
                    .filter(|value| *value > 0.0),
                self.fallback_unique_turnover_notional_usd
                    .filter(|value| *value > 0.0),
            )
        } else {
            (
                self.peak_window_volume_btc,
                self.fallback_peak_notional_usd,
                self.fallback_unique_turnover_btc,
                self.fallback_unique_turnover_notional_usd,
            )
        };
        let (live_liquidation_btc, live_liquidation_notional_usd) = if self.raw_liquidation_observed
        {
            (
                self.live_liquidation_btc.filter(|value| *value > 0.0),
                self.live_liquidation_notional_usd
                    .filter(|value| *value > 0.0),
            )
        } else {
            (
                self.fallback_live_liquidation_btc,
                self.fallback_live_liquidation_notional_usd,
            )
        };
        ContractImpactEpisode {
            episode_id: self.episode_id,
            symbol: self.symbol,
            start_time_ms: self.start_time_ms,
            end_time_ms: self.end_time_ms,
            source_event_ids,
            peak_window_volume_btc: self.peak_window_volume_btc,
            total_volume_btc,
            total_notional_usd,
            net_volume_btc: self.net_volume_btc,
            unique_turnover_btc,
            unique_turnover_notional_usd,
            live_liquidation_btc,
            live_liquidation_notional_usd,
            peak_abs_price_move_pct: self.peak_abs_price_move_pct,
            peak_abs_oi_change_pct: self.peak_abs_oi_change_pct,
            confirmed_sources,
            data_quality: self.data_quality,
            robust_percentile: self.robust_percentile,
            robust_z: self.robust_z,
            baseline_sample_count: self.baseline_sample_count,
            baseline_context: None,
            volume_basis: Some(
                if self.raw_flow_observed {
                    "raw_deduplicated"
                } else {
                    "peak_fallback"
                }
                .to_string(),
            ),
        }
    }
}

fn max_opt(left: Option<f64>, right: Option<f64>) -> Option<f64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}

fn deterministic_episode_id(symbol: &str, first_event_id: &str) -> String {
    let payload = format!("cwm-impact-episode:v3:{symbol}:{first_event_id}");
    let digest = Sha256::digest(payload.as_bytes());
    let digest_hex = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("episode-{digest_hex}")
}

#[cfg(test)]
mod net_volume_tests {
    use super::*;

    fn overlapping_snapshot(id: &str, minute: i64) -> ImpactEventFragment {
        ImpactEventFragment {
            event_id: id.to_string(),
            symbol: "BTC".to_string(),
            start_time_ms: minute * 60_000,
            end_time_ms: (minute + 15) * 60_000,
            total_volume_btc: 3000.0,
            total_notional_usd: 210_000_000.0,
            net_volume_btc: 450.0,
            unique_turnover_btc: None,
            unique_turnover_notional_usd: None,
            live_liquidation_btc: None,
            live_liquidation_notional_usd: None,
            peak_abs_price_move_pct: Some(0.5),
            peak_abs_oi_change_pct: None,
            confirmed_sources: vec!["binance".to_string()],
            data_quality: 90,
            robust_percentile: None,
            robust_z: None,
            baseline_sample_count: 0,
            anchor_price: Some(70_000.0),
            flow_buckets: Vec::new(),
            liquidation_buckets: Vec::new(),
        }
    }

    #[test]
    fn overlapping_snapshots_without_raw_flow_do_not_sum_net_volume() {
        let episodes = aggregate_shock_episodes(
            (0..3)
                .map(|minute| overlapping_snapshot(&format!("raw-{minute}"), minute))
                .collect(),
            60,
        );
        assert_eq!(episodes.len(), 1);
        assert_eq!(episodes[0].total_volume_btc, 3000.0);
        assert_eq!(episodes[0].net_volume_btc, 450.0);
    }

    #[test]
    fn overlapping_raw_buckets_keep_net_and_total_on_the_same_union() {
        let fragments = (0..3)
            .map(|minute| {
                let mut fragment = overlapping_snapshot(&format!("raw-{minute}"), minute);
                fragment.flow_buckets = (minute..minute + 15)
                    .map(|bucket| ImpactBucketContribution {
                        identity: format!("BTC:binance:{bucket}"),
                        source: "binance".to_string(),
                        volume_btc: 200.0,
                        net_volume_btc: Some(30.0),
                        notional_usd: 14_000_000.0,
                    })
                    .collect();
                fragment
            })
            .collect();
        let episodes = aggregate_shock_episodes(fragments, 60);
        assert_eq!(episodes.len(), 1);
        assert_eq!(episodes[0].total_volume_btc, 3400.0);
        assert_eq!(episodes[0].net_volume_btc, 510.0);
        assert_eq!(
            episodes[0].net_volume_btc / episodes[0].total_volume_btc,
            0.15
        );
    }

    #[test]
    fn missing_raw_bucket_net_cannot_borrow_a_snapshot_numerator() {
        let mut fragment = overlapping_snapshot("partial-raw", 0);
        fragment.flow_buckets = vec![ImpactBucketContribution {
            identity: "partial".to_string(),
            source: "binance".to_string(),
            volume_btc: 200.0,
            net_volume_btc: None,
            notional_usd: 14_000_000.0,
        }];
        let episodes = aggregate_shock_episodes(vec![fragment], 60);
        assert_eq!(episodes[0].net_volume_btc, 0.0);
    }

    #[test]
    fn opposing_snapshot_directions_are_not_combined_into_dominant_flow() {
        let first = overlapping_snapshot("buy", 0);
        let mut second = overlapping_snapshot("sell", 1);
        second.net_volume_btc = -400.0;
        let episodes = aggregate_shock_episodes(vec![first, second], 60);
        assert_eq!(episodes.len(), 2);
        assert_eq!(episodes[0].net_volume_btc, 450.0);
        assert_eq!(episodes[1].net_volume_btc, -400.0);
    }

    #[test]
    fn raw_net_direction_does_not_change_detector_episode_grouping() {
        let mut fragments = vec![
            overlapping_snapshot("first", 0),
            overlapping_snapshot("second", 1),
        ];
        let original_count = aggregate_shock_episodes(fragments.clone(), 60).len();
        for (index, fragment) in fragments.iter_mut().enumerate() {
            fragment.flow_buckets = vec![ImpactBucketContribution {
                identity: format!("raw-{index}"),
                source: "binance".to_string(),
                volume_btc: 200.0,
                net_volume_btc: Some(-10.0),
                notional_usd: 14_000_000.0,
            }];
        }
        let episodes = aggregate_shock_episodes(fragments, 60);
        assert_eq!(original_count, 1);
        assert_eq!(
            episodes.len(),
            original_count,
            "raw enrichment cannot split a detector episode"
        );
        assert_eq!(episodes[0].net_volume_btc, -20.0);
    }

    #[test]
    fn missing_raw_net_does_not_merge_opposing_detector_episodes() {
        let first = overlapping_snapshot("first", 0);
        let mut second = overlapping_snapshot("second", 1);
        second.net_volume_btc = -400.0;
        let mut fragments = vec![first, second];
        let original_count = aggregate_shock_episodes(fragments.clone(), 60).len();
        fragments[0].flow_buckets = vec![ImpactBucketContribution {
            identity: "missing-net".to_string(),
            source: "binance".to_string(),
            volume_btc: 200.0,
            net_volume_btc: None,
            notional_usd: 14_000_000.0,
        }];
        let episodes = aggregate_shock_episodes(fragments, 60);
        assert_eq!(original_count, 2);
        assert_eq!(
            episodes.len(),
            original_count,
            "missing raw net cannot merge detector episodes"
        );
        assert_eq!(episodes[0].net_volume_btc, 0.0);
        assert_eq!(episodes[1].net_volume_btc, -400.0);
    }
}
