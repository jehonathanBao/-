use crate::contract_whale_monitor::types::ContractWhaleTradingSetup;

#[derive(Debug, Clone)]
pub struct MarketBiasSnapshot {
    pub market_bias: String,
    pub confidence: u8,
    pub reason: String,
}

pub fn derive_market_bias(setups: &[ContractWhaleTradingSetup]) -> MarketBiasSnapshot {
    let long_score: u32 = setups
        .iter()
        .filter(|setup| setup.direction_bias == "BULLISH_BIAS")
        .map(|setup| u32::from(setup.score))
        .sum();
    let short_score: u32 = setups
        .iter()
        .filter(|setup| setup.direction_bias == "BEARISH_BIAS")
        .map(|setup| u32::from(setup.score))
        .sum();
    let total = long_score + short_score;
    if total == 0 {
        return MarketBiasSnapshot {
            market_bias: "NEUTRAL".to_string(),
            confidence: 0,
            reason: "当前没有通过交易门槛的 setup，保持中性观察。规则证据强度，不代表胜率或概率。"
                .to_string(),
        };
    }

    let relative_gap = long_score.abs_diff(short_score) as f64 / total as f64;
    if relative_gap <= 0.10 {
        return MarketBiasSnapshot {
            market_bias: "NEUTRAL".to_string(),
            confidence: 0,
            reason: format!("多头规则分 {long_score}、空头规则分 {short_score}，相对差不超过 10%，方向规则强度为 0/100，保持中性观察。规则证据强度，不代表胜率或概率。"),
        };
    }

    let (market_bias, dominant, opposing) = if long_score > short_score {
        ("BULLISH", long_score, short_score)
    } else {
        ("BEARISH", short_score, long_score)
    };
    let weighted_strength: f64 = setups
        .iter()
        .filter(|setup| {
            matches!(
                setup.direction_bias.as_str(),
                "BULLISH_BIAS" | "BEARISH_BIAS"
            )
        })
        .map(|setup| f64::from(setup.score) * f64::from(setup.confidence.min(100)))
        .sum::<f64>()
        / total as f64;
    let confidence = (relative_gap * weighted_strength).round().clamp(0.0, 100.0) as u8;
    let reason = if market_bias == "BULLISH" {
        format!("多头规则分 {dominant}、空头规则分 {opposing}；结合多空相对差与输入证据，方向规则强度为 {confidence}/100。规则证据强度，不代表胜率或概率。")
    } else {
        format!("空头规则分 {dominant}、多头规则分 {opposing}；结合多空相对差与输入证据，方向规则强度为 {confidence}/100。规则证据强度，不代表胜率或概率。")
    };
    MarketBiasSnapshot {
        market_bias: market_bias.to_string(),
        confidence,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(direction: &str, score: u8, confidence: u8) -> ContractWhaleTradingSetup {
        ContractWhaleTradingSetup {
            direction_bias: direction.to_string(),
            score,
            confidence,
            ..Default::default()
        }
    }

    #[test]
    fn equal_opposing_scores_are_neutral_with_zero_strength() {
        let bias =
            derive_market_bias(&[setup("BULLISH_BIAS", 80, 90), setup("BEARISH_BIAS", 80, 50)]);
        assert_eq!(bias.market_bias, "NEUTRAL");
        assert_eq!(bias.confidence, 0);
        assert!(bias.reason.contains("规则证据强度，不代表胜率或概率"));
    }

    #[test]
    fn near_tie_and_exact_ten_percent_boundary_are_neutral_symmetrically() {
        for (long, short) in [(80, 75), (75, 80), (55, 45), (45, 55)] {
            let bias = derive_market_bias(&[
                setup("BULLISH_BIAS", long, 80),
                setup("BEARISH_BIAS", short, 80),
            ]);
            assert_eq!(bias.market_bias, "NEUTRAL", "scores {long}/{short}");
            assert_eq!(bias.confidence, 0);
            assert!(bias.reason.contains("规则证据强度，不代表胜率或概率"));
        }
    }

    #[test]
    fn weak_dominance_uses_gap_times_weighted_strength_without_floor() {
        let bias =
            derive_market_bias(&[setup("BULLISH_BIAS", 60, 70), setup("BEARISH_BIAS", 40, 50)]);
        assert_eq!(bias.market_bias, "BULLISH");
        // Relative gap 0.2 times score-weighted strength 62.
        assert_eq!(bias.confidence, 12);
        assert!(bias.reason.contains("规则强度"));
        assert!(bias.reason.contains("规则证据强度，不代表胜率或概率"));
    }

    #[test]
    fn reversed_scores_preserve_strength_and_reverse_direction() {
        let bias =
            derive_market_bias(&[setup("BULLISH_BIAS", 40, 50), setup("BEARISH_BIAS", 60, 70)]);
        assert_eq!(bias.market_bias, "BEARISH");
        assert_eq!(bias.confidence, 12);
        assert!(bias.reason.contains("规则证据强度，不代表胜率或概率"));
    }

    #[test]
    fn single_setup_keeps_its_input_strength() {
        for (direction, expected) in [("BULLISH_BIAS", "BULLISH"), ("BEARISH_BIAS", "BEARISH")] {
            let bias = derive_market_bias(&[setup(direction, 70, 70)]);
            assert_eq!(bias.market_bias, expected);
            assert_eq!(bias.confidence, 70);
            assert!(bias.reason.contains("规则证据强度，不代表胜率或概率"));
        }
    }

    #[test]
    fn empty_zero_score_and_non_directional_inputs_stay_neutral() {
        for setups in [
            vec![],
            vec![setup("BULLISH_BIAS", 0, 100)],
            vec![setup("NEUTRAL_BIAS", 100, 100)],
        ] {
            let bias = derive_market_bias(&setups);
            assert_eq!(bias.market_bias, "NEUTRAL");
            assert_eq!(bias.confidence, 0);
            assert!(bias.reason.contains("规则证据强度，不代表胜率或概率"));
        }
    }
}
