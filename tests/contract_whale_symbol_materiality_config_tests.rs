use btc_toxic_flow_monitor_rs::contract_whale_monitor::config::{
    load_contract_whale_runtime_config_from_settings, ContractWhaleImpactGradeConfig,
    ContractWhaleMaterialityConfig,
};

fn load(toml: &str) -> ContractWhaleImpactGradeConfig {
    let settings = config::Config::builder()
        .add_source(config::File::from_str(toml, config::FileFormat::Toml))
        .build()
        .unwrap();
    load_contract_whale_runtime_config_from_settings(&settings).impact_grade_v3
}

fn profile(symbol: &str, b: &str, a: &str, liquidation: &str, turnover: &str) -> String {
    format!(
        "[contract_whale_monitor.impact_grade_v3.symbol_materiality.\"{symbol}\"]\n\
         b_min_event_notional_usd = {b}\n\
         a_min_event_notional_usd = {a}\n\
         s_min_live_liquidation_notional_usd = {liquidation}\n\
         s_min_unique_turnover_notional_usd = {turnover}\n"
    )
}

#[test]
fn defaults_separate_eth_amounts_while_preserving_btc_thresholds() {
    let config = ContractWhaleImpactGradeConfig::default();
    let eth = config.materiality_for_symbol(" eth ");
    assert_eq!(eth.b_min_event_notional_usd, 40_000_000.0);
    assert_eq!(eth.a_min_event_notional_usd, 120_000_000.0);
    assert_eq!(eth.s_min_live_liquidation_notional_usd, 250_000_000.0);
    assert_eq!(eth.s_min_unique_turnover_notional_usd, 800_000_000.0);
    let btc = config.materiality_for_symbol("BTC");
    assert_eq!(btc.b_min_event_notional_usd, 50_000_000.0);
    assert_eq!(btc.a_min_event_notional_usd, 150_000_000.0);
    assert_eq!(btc.s_min_live_liquidation_notional_usd, 250_000_000.0);
    assert_eq!(btc.s_min_unique_turnover_notional_usd, 1_000_000_000.0);
    assert_eq!(config.b.min_event_volume_btc, Some(800.0));
    assert_eq!(config.a.min_event_volume_btc, Some(2_500.0));
    assert_eq!(config.s.min_live_liquidation_btc, Some(2_500.0));
    assert_eq!(config.s.min_unique_turnover_btc, Some(20_000.0));
    assert_eq!(load("").materiality_for_symbol("ETH"), eth);
}

#[test]
fn explicit_eth_profile_does_not_change_btc_or_non_amount_evidence_gates() {
    let defaults = ContractWhaleImpactGradeConfig::default();
    let configured = load(&profile(
        "eth",
        "30000000",
        "90000000",
        "200000000",
        "700000000",
    ));
    assert_eq!(
        configured
            .materiality_for_symbol("ETH")
            .b_min_event_notional_usd,
        30_000_000.0
    );
    assert_eq!(
        configured.materiality_for_symbol("BTC"),
        defaults.materiality_for_symbol("BTC")
    );
    assert_eq!(
        configured.b.min_robust_percentile,
        defaults.b.min_robust_percentile
    );
    assert_eq!(configured.a.min_robust_z, defaults.a.min_robust_z);
    assert_eq!(configured.s.min_data_quality, defaults.s.min_data_quality);
    assert_eq!(configured.grade_version, defaults.grade_version);
}

#[test]
fn changing_legacy_btc_amounts_does_not_recalibrate_eth() {
    let mut config = ContractWhaleImpactGradeConfig::default();
    let eth_before = config.materiality_for_symbol("ETH");
    config.b.min_event_notional_usd = Some(70_000_000.0);
    config.a.min_event_notional_usd = Some(200_000_000.0);
    config.s.min_live_liquidation_notional_usd = Some(350_000_000.0);
    config.s.min_unique_turnover_notional_usd = Some(2_000_000_000.0);
    assert_eq!(config.materiality_for_symbol("ETH"), eth_before);
    assert_eq!(
        config
            .materiality_for_symbol("btc")
            .b_min_event_notional_usd,
        70_000_000.0
    );
}

#[test]
fn absent_legacy_usd_thresholds_remain_fail_closed_for_fallback_symbols() {
    let mut config = ContractWhaleImpactGradeConfig::default();
    config.b.min_event_notional_usd = None;
    config.a.min_event_notional_usd = None;
    config.s.min_live_liquidation_notional_usd = None;
    config.s.min_unique_turnover_notional_usd = None;
    let fallback = config.materiality_for_symbol("SOL");
    assert!(fallback.b_min_event_notional_usd.is_infinite());
    assert!(fallback.a_min_event_notional_usd.is_infinite());
    assert!(fallback.s_min_live_liquidation_notional_usd.is_infinite());
    assert!(fallback.s_min_unique_turnover_notional_usd.is_infinite());
    assert!(config
        .materiality_for_symbol("ETH")
        .b_min_event_notional_usd
        .is_finite());
}

#[test]
fn invalid_symbol_materiality_configuration_is_rejected_without_default_fallback() {
    let valid = profile("ETH", "40000000", "120000000", "250000000", "800000000");
    let invalid = [
        valid.replace("b_min_event_notional_usd = 40000000\n", ""),
        format!("{valid}misspelled_amount = 1\n"),
        valid.replace("40000000", "0"),
        valid.replace("40000000", "-1"),
        valid.replace("40000000", "nan"),
        valid.replace("40000000", "inf"),
        valid.replace("40000000", "120000000"),
        valid.replace("40000000", "\"not_a_number\""),
        valid.replace("\"ETH\"", "\"EHT\""),
        format!(
            "{valid}{}",
            profile(" eth ", "30000000", "90000000", "250000000", "800000000")
        ),
        "[contract_whale_monitor.impact_grade_v3]\nsymbol_materiality = 1\n".into(),
    ];
    for (index, input) in invalid.iter().enumerate() {
        assert!(
            std::panic::catch_unwind(|| load(input)).is_err(),
            "invalid case {index} accepted"
        );
    }
}

#[test]
fn programmatic_materiality_validation_rejects_non_finite_and_inverted_values() {
    for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY, 120_000_000.0] {
        let mut config = ContractWhaleImpactGradeConfig::default();
        config
            .symbol_materiality
            .get_mut("ETH")
            .unwrap()
            .b_min_event_notional_usd = invalid;
        assert!(config.validate().is_err());
    }
    let mut config = ContractWhaleImpactGradeConfig::default();
    config.symbol_materiality.insert(
        "EHT".into(),
        ContractWhaleMaterialityConfig {
            b_min_event_notional_usd: 40_000_000.0,
            a_min_event_notional_usd: 120_000_000.0,
            s_min_live_liquidation_notional_usd: 250_000_000.0,
            s_min_unique_turnover_notional_usd: 800_000_000.0,
        },
    );
    assert!(config.validate().is_err());
}

#[test]
fn checked_in_config_exposes_the_independent_eth_profile() {
    let config = load(include_str!("../config/default.toml"));
    assert_eq!(
        config.materiality_for_symbol("ETH"),
        ContractWhaleImpactGradeConfig::default().materiality_for_symbol("ETH")
    );
    assert!(config.validate().is_ok());
}
