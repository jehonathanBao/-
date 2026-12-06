use std::collections::BTreeMap;

use crate::{
    contract_whale_monitor::impact_forecast::ContractWhaleMultiHorizonImpactForecast,
    semantic::contract::{SemanticRiskState, SemanticType},
};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum ContractExchange {
    Binance,
    Okx,
    Bitfinex,
    Coinbase,
}

impl ContractExchange {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Binance => "binance",
            Self::Okx => "okx",
            Self::Bitfinex => "bitfinex",
            Self::Coinbase => "coinbase",
        }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhaleMarketType {
    Spot,
    #[default]
    Perp,
    Level2,
    Funding,
    Oi,
    Liquidation,
}

impl ContractWhaleMarketType {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Spot => "spot",
            Self::Perp => "perp",
            Self::Level2 => "level2",
            Self::Funding => "funding",
            Self::Oi => "oi",
            Self::Liquidation => "liquidation",
        }
    }

    pub fn as_env_key(self) -> &'static str {
        match self {
            Self::Spot => "SPOT",
            Self::Perp => "PERP",
            Self::Level2 => "LEVEL2",
            Self::Funding => "FUNDING",
            Self::Oi => "OI",
            Self::Liquidation => "LIQUIDATION",
        }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhaleSourceRole {
    Primary,
    Confirmation,
    #[default]
    Optional,
    Disabled,
}

impl ContractWhaleSourceRole {
    pub fn as_key(self) -> &'static str {
        match self {
            Self::Primary => "primary",
            Self::Confirmation => "confirmation",
            Self::Optional => "optional",
            Self::Disabled => "disabled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContractTradeSide {
    Buy,
    Sell,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractTrade {
    pub ts: i64,
    pub exchange: ContractExchange,
    pub symbol: String,
    pub market: String,
    pub price: f64,
    pub qty_btc: f64,
    pub notional_usd: f64,
    pub side: ContractTradeSide,
    pub raw_trade_count: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContractLiquidationSide {
    Long,
    Short,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractLiquidationOrder {
    pub ts: i64,
    pub exchange: ContractExchange,
    pub symbol: String,
    pub price: f64,
    pub qty_btc: f64,
    pub notional_usd: f64,
    pub side: ContractLiquidationSide,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractLiquidationBucket {
    pub ts_bucket: i64,
    pub exchange: String,
    pub symbol: String,
    pub long_liq_btc: f64,
    pub short_liq_btc: f64,
    pub liq_notional_usd: f64,
    pub order_count: u64,
    pub max_single_liq_btc: f64,
    pub vwap: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractOiSnapshot {
    pub ts: i64,
    pub exchange: ContractExchange,
    pub symbol: String,
    pub oi_btc: f64,
    pub oi_notional_usd: Option<f64>,
    #[serde(default = "default_true")]
    pub ct_val_available: bool,
    #[serde(default)]
    pub evidence_degraded_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractFundingSnapshot {
    pub ts: i64,
    pub exchange: ContractExchange,
    pub symbol: String,
    pub funding_rate: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractReferencePriceSnapshot {
    pub ts_bucket: i64,
    pub exchange: ContractExchange,
    pub symbol: String,
    pub price_source: String,
    pub price: f64,
    #[serde(default)]
    pub premium_bps: Option<f64>,
    pub event_time_ms: i64,
    pub received_at_ms: i64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleLiquidationContext {
    pub long_liq_btc: f64,
    pub short_liq_btc: f64,
    pub total_liq_btc: f64,
    pub liq_notional_usd: f64,
    pub liq_to_volume_ratio: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleMarketContext {
    #[serde(default)]
    pub context_expected: bool,
    #[serde(default)]
    pub ct_val_available: bool,
    #[serde(default)]
    pub evidence_degraded: bool,
    #[serde(default)]
    pub evidence_reason: Option<String>,
    #[serde(default)]
    pub oi_available: bool,
    #[serde(default)]
    pub oi_reason: Option<String>,
    #[serde(default)]
    pub funding_available: bool,
    #[serde(default)]
    pub funding_reason: Option<String>,
    #[serde(default)]
    pub oi_change_1m_btc: Option<f64>,
    #[serde(default)]
    pub oi_change_5m_btc: Option<f64>,
    #[serde(default)]
    pub oi_change_pct: Option<f64>,
    #[serde(default)]
    pub oi_bias: Option<String>,
    #[serde(default)]
    pub funding_rate: Option<f64>,
    #[serde(default)]
    pub funding_bias: Option<String>,
}

impl Default for ContractWhaleMarketContext {
    fn default() -> Self {
        Self {
            context_expected: false,
            ct_val_available: true,
            evidence_degraded: false,
            evidence_reason: None,
            oi_available: false,
            oi_reason: Some("missing".to_string()),
            funding_available: false,
            funding_reason: Some("missing".to_string()),
            oi_change_1m_btc: None,
            oi_change_5m_btc: None,
            oi_change_pct: None,
            oi_bias: None,
            funding_rate: None,
            funding_bias: None,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractFlowBucket {
    pub ts_bucket: i64,
    pub exchange: String,
    pub symbol: String,
    #[serde(default)]
    pub market_type: ContractWhaleMarketType,
    #[serde(default)]
    pub source_role: ContractWhaleSourceRole,
    #[serde(default)]
    pub product_id: Option<String>,
    pub buy_volume_btc: f64,
    pub sell_volume_btc: f64,
    pub buy_notional_usd: f64,
    pub sell_notional_usd: f64,
    pub trade_count: u64,
    pub max_single_trade_btc: f64,
    pub vwap: Option<f64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleActiveSourceEntry {
    pub exchange: String,
    #[serde(default)]
    pub market_type: ContractWhaleMarketType,
    #[serde(default)]
    pub source_role: ContractWhaleSourceRole,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub product_id: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleActiveSources {
    #[serde(default)]
    pub contract: Vec<ContractWhaleActiveSourceEntry>,
    #[serde(default)]
    pub spot: Vec<ContractWhaleActiveSourceEntry>,
    #[serde(default = "default_threshold_profile")]
    pub threshold_profile: String,
    #[serde(default)]
    pub threshold_profile_reason: String,
    #[serde(default)]
    pub configured_contract_sources: Vec<String>,
    #[serde(default)]
    pub eligible_contract_sources: Vec<String>,
    #[serde(default)]
    pub active_contract_sources: Vec<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleSpotConfirmationContext {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub confirmation_type: String,
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub score: u8,
    #[serde(default)]
    pub latest_signal_id: Option<String>,
    #[serde(default)]
    pub latest_signal_at: Option<i64>,
    #[serde(default)]
    pub signal_type: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
    #[serde(default)]
    pub total_volume_btc: Option<f64>,
    #[serde(default)]
    pub net_volume_btc: Option<f64>,
    #[serde(default)]
    pub dominance: Option<f64>,
    #[serde(default)]
    pub coinbase_premium_pct: Option<f64>,
    #[serde(default)]
    pub final_result: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleDiscordDryRunStats {
    #[serde(default)]
    pub signals_1h: usize,
    #[serde(default)]
    pub high_1h: usize,
    #[serde(default)]
    pub critical_1h: usize,
    #[serde(default)]
    pub s_1h: usize,
    #[serde(default)]
    pub would_send_1h: usize,
    #[serde(default)]
    pub skipped_low_score_1h: usize,
    #[serde(default)]
    pub skipped_cooldown_1h: usize,
    #[serde(default)]
    pub skipped_data_quality_1h: usize,
    #[serde(default)]
    pub skipped_warmup_1h: usize,
    #[serde(default)]
    pub skipped_display_only_1h: usize,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleMarketStructureLite {
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub regime_type: String,
    #[serde(default)]
    pub main_force_score: u8,
    #[serde(default)]
    pub extreme_impact_score: u8,
    #[serde(default)]
    pub structure_bias: i16,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub data_quality: u8,
    #[serde(default)]
    pub spot_score: u8,
    #[serde(default)]
    pub contract_score: u8,
    #[serde(default)]
    pub cross_confirm_score: u8,
    #[serde(default)]
    pub main_force_confirmed: bool,
    #[serde(default)]
    pub extreme_impact_confirmed: bool,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeFlowContribution {
    pub exchange: String,
    pub buy_volume_btc: f64,
    pub sell_volume_btc: f64,
    pub total_volume_btc: f64,
    #[serde(default)]
    pub buy_share: f64,
    #[serde(default)]
    pub sell_share: f64,
    pub buy_notional_usd: f64,
    pub sell_notional_usd: f64,
    pub total_notional_usd: f64,
    pub net_volume_btc: f64,
    #[serde(default)]
    pub dominance: f64,
    #[serde(default)]
    pub net_contribution_share: f64,
    pub trade_count: u64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleWindowStats {
    pub symbol: String,
    pub window_sec: u64,
    pub ts: i64,
    pub buy_volume_btc: f64,
    pub sell_volume_btc: f64,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub dominance: f64,
    pub buy_notional_usd: f64,
    pub sell_notional_usd: f64,
    pub total_notional_usd: f64,
    pub price_move_pct: Option<f64>,
    pub exchange_count: usize,
    pub main_exchange: Option<String>,
    pub exchanges: Vec<ExchangeFlowContribution>,
    #[serde(default)]
    pub dominant_venue_net_contribution_share: Option<f64>,
    pub dynamic_multiple: Option<f64>,
    #[serde(default)]
    pub dynamic_baseline_btc: Option<f64>,
    #[serde(default)]
    pub dynamic_threshold_level: String,
    pub percentile_level: Option<f64>,
    pub multi_exchange_confirmed: bool,
    pub liquidation_context: ContractWhaleLiquidationContext,
    pub market_context: ContractWhaleMarketContext,
    pub price_reversal_ratio: Option<f64>,
    pub data_quality: u8,
    pub ws_latency_ms: Option<i64>,
    pub startup_age_ms: Option<i64>,
    pub liquidation_driven: bool,
    pub price_jump_anomaly: bool,
    #[serde(default)]
    pub micro_volatility: ContractWhaleMicroVolatility,
}

#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum ContractWhaleSeverity {
    #[default]
    Calm,
    Medium,
    High,
    Critical,
    S,
}

impl ContractWhaleSeverity {
    pub fn rank(self) -> u8 {
        match self {
            Self::Calm => 0,
            Self::Medium => 1,
            Self::High => 2,
            Self::Critical => 3,
            Self::S => 4,
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhaleSignalType {
    AggressiveBuy,
    AggressiveSell,
    DownsideAbsorption,
    UpsideSuppression,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhalePriceResponseType {
    TrendFollowUp,
    TrendFollowDown,
    DownsideAbsorption,
    UpsideResistance,
    #[default]
    NoClearResponse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhaleActiveFlowDirection {
    BuyDominant,
    SellDominant,
    Balanced,
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhaleStructureInterpretation {
    MainForcePushUp,
    MainForceDumpDown,
    ActiveBuyPressure,
    ActiveSellPressure,
    DownsideAbsorption,
    UpsideSuppression,
    #[default]
    UnclearDirectionalFlow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractWhaleOiContextTag {
    NewLongBuild,
    NewShortBuild,
    ShortCovering,
    LongUnwind,
    OiNotConfirmed,
    #[default]
    OiUnavailable,
}

impl ContractWhaleOiContextTag {
    pub fn label(self) -> &'static str {
        match self {
            Self::NewLongBuild => "偏多新增仓位候选",
            Self::NewShortBuild => "偏空新增仓位候选",
            Self::ShortCovering => "空头回补",
            Self::LongUnwind => "多头平仓",
            Self::OiNotConfirmed => "OI 不确认",
            Self::OiUnavailable => "OI 不可用",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleOiExchangeDelta {
    pub exchange: ContractExchange,
    pub before_ts: i64,
    pub after_ts: i64,
    pub oi_before_btc: f64,
    pub oi_after_btc: f64,
    pub oi_delta_btc: f64,
    pub oi_delta_pct: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleOiWindowContext {
    #[serde(default)]
    pub exchanges: Vec<ContractWhaleOiExchangeDelta>,
    #[serde(default)]
    pub consistent_sources: Vec<String>,
    #[serde(default)]
    pub excluded_sources: Vec<String>,
    #[serde(default)]
    pub source_coverage_changed: bool,
    #[serde(default)]
    pub cross_exchange_consensus: Option<bool>,
    #[serde(default)]
    pub evidence_degraded: bool,
    #[serde(default)]
    pub evidence_reason: Option<String>,
    #[serde(default)]
    pub oi_before: Option<f64>,
    #[serde(default)]
    pub oi_after: Option<f64>,
    #[serde(default)]
    pub oi_delta: Option<f64>,
    #[serde(default)]
    pub oi_delta_pct: Option<f64>,
    #[serde(default)]
    pub before_ts: Option<i64>,
    #[serde(default)]
    pub after_ts: Option<i64>,
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleResolvedOiContext {
    #[serde(default)]
    pub oi_context: ContractWhaleOiContextTag,
    #[serde(default)]
    pub oi_context_label: String,
    #[serde(default)]
    pub oi_delta: Option<f64>,
    #[serde(default)]
    pub oi_delta_pct: Option<f64>,
    #[serde(default)]
    pub oi_available: bool,
    #[serde(default)]
    pub oi_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleDynamicPriceThresholds {
    #[serde(default)]
    pub no_follow_pct: f64,
    #[serde(default)]
    pub follow_pct: f64,
    #[serde(default)]
    pub strong_follow_pct: f64,
    #[serde(default)]
    pub volatility_source: String,
    #[serde(default)]
    pub micro_volatility_pct: Option<f64>,
    #[serde(default)]
    pub volatility_sample_count: usize,
    #[serde(default)]
    pub volatility_stale: bool,
}

impl Default for ContractWhaleDynamicPriceThresholds {
    fn default() -> Self {
        Self {
            no_follow_pct: 0.05,
            follow_pct: 0.12,
            strong_follow_pct: 0.20,
            volatility_source: "fallback".to_string(),
            micro_volatility_pct: None,
            volatility_sample_count: 0,
            volatility_stale: true,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleMicroVolatility {
    #[serde(default)]
    pub value_pct: Option<f64>,
    #[serde(default)]
    pub sample_count: usize,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub stale: bool,
}

impl Default for ContractWhaleMicroVolatility {
    fn default() -> Self {
        Self {
            value_pct: None,
            sample_count: 0,
            source: "fallback".to_string(),
            stale: true,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", content = "value", rename_all = "snake_case")]
pub enum ContractWhaleEvidenceState<T> {
    Available(T),
    Missing,
    Stale,
    InsufficientSamples,
    QueryFailed,
}

impl<T> Default for ContractWhaleEvidenceState<T> {
    fn default() -> Self {
        Self::Missing
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleEvidenceSummary {
    #[serde(default)]
    pub dynamic_multiple: ContractWhaleEvidenceState<f64>,
    #[serde(default)]
    pub percentile_level: ContractWhaleEvidenceState<f64>,
    #[serde(default)]
    pub oi: ContractWhaleEvidenceState<f64>,
    #[serde(default)]
    pub funding: ContractWhaleEvidenceState<f64>,
    #[serde(default)]
    pub multi_exchange_confirmation: ContractWhaleEvidenceState<bool>,
    #[serde(default)]
    pub liquidation_status: String,
    #[serde(default)]
    pub liquidation_reason: Option<String>,
    #[serde(default)]
    pub evidence_degraded: bool,
    #[serde(default)]
    pub evidence_reason: Option<String>,
    #[serde(default)]
    pub degradation_reasons: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleClassificationV2 {
    #[serde(default)]
    pub legacy_signal_type: String,
    #[serde(default)]
    pub display_signal_type: String,
    #[serde(default)]
    pub structure_interpretation: ContractWhaleStructureInterpretation,
    #[serde(default)]
    pub flow_direction: ContractWhaleActiveFlowDirection,
    #[serde(default)]
    pub price_response_type_v2: ContractWhalePriceResponseType,
    #[serde(default)]
    pub oi_context: ContractWhaleOiContextTag,
    #[serde(default)]
    pub oi_context_label: String,
    #[serde(default)]
    pub oi_delta: Option<f64>,
    #[serde(default)]
    pub oi_delta_pct: Option<f64>,
    #[serde(default)]
    pub oi_available: bool,
    #[serde(default)]
    pub oi_reason: Option<String>,
    #[serde(default)]
    pub oi_consistent_sources: Vec<String>,
    #[serde(default)]
    pub oi_excluded_sources: Vec<String>,
    #[serde(default)]
    pub oi_source_coverage_changed: bool,
    #[serde(default)]
    pub oi_cross_exchange_consensus: Option<bool>,
    #[serde(default)]
    pub oi_evidence_degraded: bool,
    #[serde(default)]
    pub oi_evidence_reason: Option<String>,
    #[serde(default)]
    pub intent_confidence: u8,
    #[serde(default)]
    pub is_strong_main_force_intent: bool,
    #[serde(default)]
    pub classification_version: String,
    #[serde(default)]
    pub semantic_mismatch: bool,
    #[serde(default)]
    pub classification_reasons: Vec<String>,
    #[serde(default)]
    pub dynamic_thresholds: ContractWhaleDynamicPriceThresholds,
    #[serde(default)]
    pub price_efficiency: f64,
    #[serde(default)]
    pub price_efficiency_version: String,
    #[serde(default)]
    pub evidence: ContractWhaleEvidenceSummary,
}

impl Default for ContractWhaleClassificationV2 {
    fn default() -> Self {
        Self {
            legacy_signal_type: String::new(),
            display_signal_type: String::new(),
            structure_interpretation: ContractWhaleStructureInterpretation::UnclearDirectionalFlow,
            flow_direction: ContractWhaleActiveFlowDirection::Unknown,
            price_response_type_v2: ContractWhalePriceResponseType::NoClearResponse,
            oi_context: ContractWhaleOiContextTag::OiUnavailable,
            oi_context_label: ContractWhaleOiContextTag::OiUnavailable.label().to_string(),
            oi_delta: None,
            oi_delta_pct: None,
            oi_available: false,
            oi_reason: None,
            oi_consistent_sources: Vec::new(),
            oi_excluded_sources: Vec::new(),
            oi_source_coverage_changed: false,
            oi_cross_exchange_consensus: None,
            oi_evidence_degraded: false,
            oi_evidence_reason: None,
            intent_confidence: 0,
            is_strong_main_force_intent: false,
            classification_version: String::new(),
            semantic_mismatch: false,
            classification_reasons: Vec::new(),
            dynamic_thresholds: ContractWhaleDynamicPriceThresholds::default(),
            price_efficiency: 0.0,
            price_efficiency_version: String::new(),
            evidence: ContractWhaleEvidenceSummary::default(),
        }
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum ContractWhaleDirection {
    Buy,
    Sell,
    Absorption,
    Suppression,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleScoreBreakdown {
    pub volume_score: f64,
    pub notional_score: f64,
    pub dynamic_anomaly_score: f64,
    pub directional_strength_score: f64,
    pub price_response_score: f64,
    pub multi_source_score: f64,
    pub data_quality_score: f64,
    pub dominant_venue_score: f64,
    pub oi_context_score: f64,
    pub penalty_score: f64,
    pub final_score: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleSignalCluster {
    #[serde(default)]
    pub cluster_id: String,
    #[serde(default)]
    pub signal_count: usize,
    #[serde(default)]
    pub dominant_intent: String,
    #[serde(default)]
    pub started_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub intensity: f64,
    #[serde(default)]
    pub price_range_pct: Option<f64>,
}

impl Default for ContractWhaleSignalCluster {
    fn default() -> Self {
        Self {
            cluster_id: String::new(),
            signal_count: 1,
            dominant_intent: "single_signal".to_string(),
            started_at: 0,
            updated_at: 0,
            duration_ms: 0,
            intensity: 0.0,
            price_range_pct: None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhalePersistenceState {
    #[serde(default)]
    pub persistence_score: f64,
    #[serde(default)]
    pub signal_half_life_ms: u64,
    #[serde(default)]
    pub regime_stability: f64,
    #[serde(default)]
    pub redundant_with_previous: bool,
    #[serde(default)]
    pub redundant_reason: String,
}

impl Default for ContractWhalePersistenceState {
    fn default() -> Self {
        Self {
            persistence_score: 0.0,
            signal_half_life_ms: 60_000,
            regime_stability: 1.0,
            redundant_with_previous: false,
            redundant_reason: String::new(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleAction {
    #[serde(default)]
    pub ts: i64,
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub action_type: String,
    #[serde(default)]
    pub volume: f64,
    #[serde(default)]
    pub price_impact: f64,
    #[serde(default)]
    pub exchange: String,
}

impl Default for ContractWhaleAction {
    fn default() -> Self {
        Self {
            ts: 0,
            symbol: String::new(),
            action_type: "unknown".to_string(),
            volume: 0.0,
            price_impact: 0.0,
            exchange: "unknown".to_string(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleStealthProfile {
    #[serde(default)]
    pub gamma: f64,
    #[serde(default)]
    pub fragmentation: f64,
    #[serde(default)]
    pub entropy: f64,
    #[serde(default)]
    pub cross_exchange_dispersion: f64,
}

impl Default for ContractWhaleStealthProfile {
    fn default() -> Self {
        Self {
            gamma: 0.0,
            fragmentation: 0.0,
            entropy: 0.0,
            cross_exchange_dispersion: 0.0,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTrajectory {
    #[serde(default)]
    pub trajectory_id: String,
    #[serde(default)]
    pub start_ts: i64,
    #[serde(default)]
    pub end_ts: i64,
    #[serde(default)]
    pub duration_ms: u64,
    #[serde(default)]
    pub actions: Vec<ContractWhaleAction>,
    #[serde(default)]
    pub intent: String,
    #[serde(default)]
    pub regime_path: Vec<String>,
    #[serde(default)]
    pub stealth_profile: ContractWhaleStealthProfile,
    #[serde(default)]
    pub aggressiveness_curve: Vec<f64>,
    #[serde(default)]
    pub conclusion: String,
}

impl Default for ContractWhaleTrajectory {
    fn default() -> Self {
        Self {
            trajectory_id: String::new(),
            start_ts: 0,
            end_ts: 0,
            duration_ms: 0,
            actions: Vec::new(),
            intent: "unknown".to_string(),
            regime_path: Vec::new(),
            stealth_profile: ContractWhaleStealthProfile::default(),
            aggressiveness_curve: Vec::new(),
            conclusion: String::new(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleLiquidationZone {
    #[serde(default)]
    pub side: String,
    #[serde(default)]
    pub low_price_usd: Option<f64>,
    #[serde(default)]
    pub high_price_usd: Option<f64>,
    #[serde(default)]
    pub estimated_size_usd: f64,
    #[serde(default)]
    pub intensity: u8,
    #[serde(default)]
    pub reason: String,
}

impl Default for ContractWhaleLiquidationZone {
    fn default() -> Self {
        Self {
            side: "neutral".to_string(),
            low_price_usd: None,
            high_price_usd: None,
            estimated_size_usd: 0.0,
            intensity: 0,
            reason: String::new(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleForcedFlowAttribution {
    #[serde(default = "unknown_attribution_share")]
    pub unknown_pct: f64,
    #[serde(default)]
    pub semantics: String,
    #[serde(default)]
    pub whale_pct: f64,
    #[serde(default)]
    pub retail_pct: f64,
    #[serde(default)]
    pub liquidation_pct: f64,
    #[serde(default)]
    pub dominant_driver: String,
}

impl Default for ContractWhaleForcedFlowAttribution {
    fn default() -> Self {
        Self {
            unknown_pct: 1.0,
            semantics: "participant_identity_unavailable_sampled_liquidations_only".into(),
            whale_pct: 0.0,
            retail_pct: 0.0,
            liquidation_pct: 0.0,
            dominant_driver: "active_flow_unattributed".to_string(),
        }
    }
}

fn unknown_attribution_share() -> f64 {
    1.0
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhalePriceImpactAttribution {
    #[serde(default)]
    pub whale_impact: f64,
    #[serde(default)]
    pub liquidation_cascade: f64,
    #[serde(default)]
    pub stop_loss_sweep: f64,
    #[serde(default)]
    pub passive_absorption: f64,
}

impl Default for ContractWhalePriceImpactAttribution {
    fn default() -> Self {
        Self {
            whale_impact: 0.0,
            liquidation_cascade: 0.0,
            stop_loss_sweep: 0.0,
            passive_absorption: 0.0,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleLiquidationForce {
    #[serde(default)]
    pub active_zone: String,
    #[serde(default)]
    pub primary_driver: String,
    #[serde(default)]
    pub long_liquidation_pressure: u8,
    #[serde(default)]
    pub short_squeeze_pressure: u8,
    #[serde(default)]
    pub stop_hunt_probability: u8,
    #[serde(default)]
    pub cascade_intensity: u8,
    #[serde(default)]
    pub estimated_forced_size_usd: f64,
    #[serde(default)]
    pub zones: Vec<ContractWhaleLiquidationZone>,
    #[serde(default)]
    pub flow_attribution: ContractWhaleForcedFlowAttribution,
    #[serde(default)]
    pub price_impact: ContractWhalePriceImpactAttribution,
}

impl Default for ContractWhaleLiquidationForce {
    fn default() -> Self {
        Self {
            active_zone: "neutral".to_string(),
            primary_driver: "active_flow_unattributed".to_string(),
            long_liquidation_pressure: 0,
            short_squeeze_pressure: 0,
            stop_hunt_probability: 0,
            cascade_intensity: 0,
            estimated_forced_size_usd: 0.0,
            zones: Vec::new(),
            flow_attribution: ContractWhaleForcedFlowAttribution::default(),
            price_impact: ContractWhalePriceImpactAttribution::default(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleMarketDriverComponent {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub score: u8,
    #[serde(default)]
    pub weight_pct: f64,
}

impl Default for ContractWhaleMarketDriverComponent {
    fn default() -> Self {
        Self {
            key: "whale_intent".to_string(),
            score: 0,
            weight_pct: 0.0,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleMarketDriver {
    #[serde(default)]
    pub primary_driver: String,
    #[serde(default)]
    pub market_state: String,
    #[serde(default)]
    pub whale_intent_pct: f64,
    #[serde(default)]
    pub liquidity_forcing_pct: f64,
    #[serde(default)]
    pub derivatives_pressure_pct: f64,
    #[serde(default)]
    pub reflexivity_pct: f64,
    #[serde(default)]
    pub components: Vec<ContractWhaleMarketDriverComponent>,
    #[serde(default)]
    pub interpretation: String,
}

impl Default for ContractWhaleMarketDriver {
    fn default() -> Self {
        Self {
            primary_driver: "active_flow_unattributed".to_string(),
            market_state: "unknown".to_string(),
            whale_intent_pct: 0.0,
            liquidity_forcing_pct: 0.0,
            derivatives_pressure_pct: 0.0,
            reflexivity_pct: 0.0,
            components: Vec::new(),
            interpretation: "主导行为证据不足，交易者身份不可识别。".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContractWhaleEventStatus {
    #[default]
    Active,
    Closed,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleSignalSnapshot {
    pub ts: i64,
    pub window_sec: u64,
    pub signal_type: ContractWhaleSignalType,
    pub direction: ContractWhaleDirection,
    pub severity: ContractWhaleSeverity,
    pub score: u8,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub total_notional_usd: f64,
    #[serde(default)]
    pub order_price_usd: Option<f64>,
    #[serde(default)]
    pub price_move_pct: Option<f64>,
    #[serde(default)]
    pub display_signal_type: String,
    #[serde(default)]
    pub structure_interpretation: ContractWhaleStructureInterpretation,
    #[serde(default)]
    pub classification_version: String,
    #[serde(default)]
    pub oi_delta_pct: Option<f64>,
    #[serde(default)]
    pub oi_context: ContractWhaleOiContextTag,
    #[serde(default)]
    pub evidence_degraded: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleEventLifecycle {
    /// Earliest covered raw window; independent from the winning peak snapshot.
    #[serde(default)]
    pub flow_start_time: i64,
    /// Sum of actual USD amounts in distinct public trade buckets, never a price conversion.
    #[serde(default)]
    pub unique_turnover_notional_usd: Option<f64>,
    #[serde(default)]
    pub event_id: String,
    #[serde(default)]
    pub start_time: i64,
    #[serde(default)]
    pub last_update_time: i64,
    #[serde(default)]
    pub status: ContractWhaleEventStatus,
    #[serde(default)]
    pub latest_window_volume_btc: f64,
    #[serde(default)]
    pub peak_window_volume_btc: f64,
    #[serde(default)]
    pub unique_turnover_btc: Option<f64>,
    #[serde(default)]
    pub unique_turnover_available: bool,
    #[serde(default)]
    pub unique_turnover_reason: Option<String>,
    #[serde(default)]
    pub net_oi_delta_btc: Option<f64>,
    #[serde(default)]
    pub peak_abs_oi_delta_btc: Option<f64>,
    #[serde(default)]
    pub latest_snapshot_ts: i64,
    #[serde(default)]
    pub peak_snapshot_ts: i64,
    #[serde(default)]
    pub display_snapshot_kind: String,
    #[serde(default)]
    pub latest_snapshot: Option<ContractWhaleSignalSnapshot>,
    #[serde(default)]
    pub peak_snapshot: Option<ContractWhaleSignalSnapshot>,
    #[serde(default)]
    pub volume_accumulated: f64,
    #[serde(default)]
    pub oi_accumulated: f64,
    #[serde(default)]
    pub update_count: usize,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleEventQuality {
    #[serde(default)]
    pub quality_score: f64,
    #[serde(default)]
    pub merge_similarity_score: f64,
    #[serde(default)]
    pub valid: bool,
    #[serde(default)]
    pub false_event_flags: Vec<String>,
}

impl Default for ContractWhaleEventQuality {
    fn default() -> Self {
        Self {
            quality_score: 1.0,
            merge_similarity_score: 1.0,
            valid: true,
            false_event_flags: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleSignal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sustained_flow: Option<super::sustained_flow::SustainedFlowEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passive_execution: Option<super::passive_execution::PassiveExecutionEvidence>,
    pub id: String,
    pub ts: i64,
    pub symbol: String,
    pub window_sec: u64,
    pub signal_type: ContractWhaleSignalType,
    pub direction: ContractWhaleDirection,
    pub severity: ContractWhaleSeverity,
    pub score: u8,
    #[serde(default)]
    pub main_force_score: Option<u8>,
    #[serde(default)]
    pub spot_score: Option<u8>,
    #[serde(default)]
    pub contract_score: Option<u8>,
    #[serde(default)]
    pub base_asset: String,
    #[serde(default)]
    pub quantity_unit: String,
    #[serde(default)]
    pub total_volume: f64,
    #[serde(default)]
    pub net_volume: f64,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub total_notional_usd: f64,
    pub dominance: f64,
    #[serde(default)]
    pub order_price_usd: Option<f64>,
    #[serde(default)]
    pub current_market_price_usd: Option<f64>,
    #[serde(default)]
    pub price_deviation_pct: Option<f64>,
    #[serde(default)]
    pub price_deviation_filtered: bool,
    pub price_move_pct: Option<f64>,
    #[serde(default)]
    pub price_move_5s_pct: Option<f64>,
    #[serde(default)]
    pub price_move_15s_pct: Option<f64>,
    #[serde(default)]
    pub price_move_30s_pct: Option<f64>,
    #[serde(default)]
    pub price_response_type: ContractWhalePriceResponseType,
    #[serde(default, flatten)]
    pub classification_v2: ContractWhaleClassificationV2,
    pub main_exchange: Option<String>,
    #[serde(default)]
    pub market_type: ContractWhaleMarketType,
    #[serde(default)]
    pub source_role: ContractWhaleSourceRole,
    pub exchanges: Vec<ExchangeFlowContribution>,
    #[serde(default)]
    pub dominant_venue_net_contribution_share: Option<f64>,
    pub dynamic_multiple: Option<f64>,
    #[serde(default)]
    pub dynamic_baseline_btc: Option<f64>,
    #[serde(default)]
    pub dynamic_threshold_level: String,
    #[serde(default)]
    pub percentile_level: Option<f64>,
    #[serde(default)]
    pub impact_level: Option<String>,
    #[serde(default)]
    pub signal_level: Option<String>,
    #[serde(default)]
    pub signal_label: Option<String>,
    #[serde(default)]
    pub normalized_strength: Option<String>,
    #[serde(default)]
    pub impact_score: Option<f64>,
    #[serde(default)]
    pub impact_z_score: Option<f64>,
    /// Persisted V3 lifecycle metadata, populated by API decoration after
    /// the event-owned assessment is loaded from SQLite.
    #[serde(default)]
    pub impact_grade_state: Option<String>,
    #[serde(default)]
    pub impact_grade_version: Option<String>,
    #[serde(default)]
    pub impact_reason_codes: Vec<String>,
    /// Persisted evidence from the same canonical assessment as the grade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact_evidence: Option<super::impact_grade::ImpactGradeEvidence>,
    /// Immutable V4.1 T0 forecast snapshot, populated by API decoration as
    /// soon as the event row is durable. It is separate from later outcomes.
    #[serde(default)]
    pub multi_horizon_impact: Option<ContractWhaleMultiHorizonImpactForecast>,
    #[serde(default)]
    pub multi_exchange_confirmed: bool,
    #[serde(default)]
    pub liquidation_suspected: bool,
    #[serde(default)]
    pub liquidation_long_btc: f64,
    #[serde(default)]
    pub liquidation_short_btc: f64,
    #[serde(default)]
    pub liquidation_notional_usd: f64,
    #[serde(default)]
    pub liquidation_ratio: Option<f64>,
    #[serde(default)]
    pub price_reversal_ratio: Option<f64>,
    #[serde(default)]
    pub oi_change_1m_btc: Option<f64>,
    #[serde(default)]
    pub oi_change_5m_btc: Option<f64>,
    #[serde(default)]
    pub oi_change_pct: Option<f64>,
    #[serde(default)]
    pub oi_bias: Option<String>,
    #[serde(default)]
    pub funding_rate: Option<f64>,
    #[serde(default)]
    pub funding_bias: Option<String>,
    pub data_quality: u8,
    #[serde(default)]
    pub score_breakdown: ContractWhaleScoreBreakdown,
    #[serde(default = "default_threshold_profile")]
    pub threshold_profile: String,
    #[serde(default)]
    pub threshold_profile_reason: String,
    #[serde(default)]
    pub configured_contract_sources: Vec<String>,
    #[serde(default)]
    pub eligible_contract_sources: Vec<String>,
    #[serde(default)]
    pub active_contract_sources: Vec<String>,
    #[serde(default)]
    pub active_sources: ContractWhaleActiveSources,
    #[serde(default)]
    pub spot_confirmation: ContractWhaleSpotConfirmationContext,
    pub discord_eligible: bool,
    pub discord_sent: bool,
    #[serde(default)]
    pub discord_sent_at: Option<i64>,
    pub discord_reason: String,
    #[serde(default)]
    pub discord_would_send: bool,
    pub final_result: String,
    #[serde(default)]
    pub cluster: ContractWhaleSignalCluster,
    #[serde(default)]
    pub persistence: ContractWhalePersistenceState,
    #[serde(default)]
    pub whale_action: ContractWhaleAction,
    #[serde(default)]
    pub trajectory: ContractWhaleTrajectory,
    #[serde(default)]
    pub liquidation_force: ContractWhaleLiquidationForce,
    #[serde(default)]
    pub market_driver: ContractWhaleMarketDriver,
    #[serde(default)]
    pub event_lifecycle: ContractWhaleEventLifecycle,
    #[serde(default)]
    pub event_quality: ContractWhaleEventQuality,
    pub read_only: bool,
    pub analysis_only: bool,
    pub execution_enabled: bool,
    #[serde(default)]
    pub merged_from: Vec<String>,
}

impl ContractWhaleSignalSnapshot {
    pub fn from_signal(signal: &ContractWhaleSignal) -> Self {
        Self {
            ts: signal.ts,
            window_sec: signal.window_sec,
            signal_type: signal.signal_type,
            direction: signal.direction,
            severity: signal.severity,
            score: signal.score,
            total_volume_btc: signal.total_volume_btc,
            net_volume_btc: signal.net_volume_btc,
            total_notional_usd: signal.total_notional_usd,
            order_price_usd: signal.order_price_usd,
            price_move_pct: signal.price_move_pct,
            display_signal_type: signal.classification_v2.display_signal_type.clone(),
            structure_interpretation: signal.classification_v2.structure_interpretation,
            classification_version: signal.classification_v2.classification_version.clone(),
            oi_delta_pct: signal.classification_v2.oi_delta_pct,
            oi_context: signal.classification_v2.oi_context,
            evidence_degraded: signal.classification_v2.evidence.evidence_degraded
                || signal.classification_v2.oi_evidence_degraded,
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleEmissionFingerprint {
    pub source_window_end_ts: i64,
    pub severity: ContractWhaleSeverity,
    pub impact_level: Option<String>,
    pub classification: ContractWhaleStructureInterpretation,
    pub score: u8,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub last_emitted_at: i64,
}

fn default_threshold_profile() -> String {
    "three_exchange".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleSummary {
    pub status: String,
    pub health_status: String,
    pub health_reason: String,
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub base_asset: String,
    #[serde(default)]
    pub quantity_unit: String,
    #[serde(default = "default_contract_summary_market_type")]
    pub market_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ContractWhaleResponseMeta>,
    #[serde(default)]
    pub threshold_profile: String,
    #[serde(default)]
    pub threshold_profile_reason: String,
    #[serde(default)]
    pub configured_contract_sources: Vec<String>,
    #[serde(default)]
    pub eligible_contract_sources: Vec<String>,
    #[serde(default)]
    pub active_exchange_count: usize,
    #[serde(default)]
    pub enabled_exchanges: Vec<String>,
    #[serde(default)]
    pub disabled_exchanges: Vec<String>,
    #[serde(default)]
    pub active_contract_exchanges: Vec<String>,
    pub direction: String,
    pub latest_direction: String,
    pub latest_severity: ContractWhaleSeverity,
    pub latest_signal_at: Option<i64>,
    pub latest_pushed_at_ms: Option<i64>,
    pub last_discord_sent_at: Option<i64>,
    pub updated_at_ms: i64,
    pub signal_count: usize,
    pub read_only: bool,
    pub enabled: bool,
    pub dry_run: bool,
    #[serde(default)]
    pub contract_data_quality: u8,
    #[serde(default)]
    pub spot_data_quality: u8,
    #[serde(default)]
    pub overall_data_quality: u8,
    pub warmup: bool,
    pub warmup_until_ms: Option<i64>,
    pub warmup_remaining_ms: Option<i64>,
    pub trend_60s: ContractWhaleTrend60s,
    #[serde(default)]
    pub discord_dry_run_stats: ContractWhaleDiscordDryRunStats,
    #[serde(default)]
    pub market_structure_lite: ContractWhaleMarketStructureLite,
    #[serde(default)]
    pub noise_suppression: ContractWhaleNoiseSuppressionSummary,
    #[serde(default)]
    pub trade_opportunities: Vec<ContractWhaleTradeOpportunity>,
    pub exchanges: BTreeMap<String, ContractWhaleExchangeStatus>,
    #[serde(default)]
    pub platforms: BTreeMap<String, ContractWhalePlatformCapability>,
}

fn default_contract_summary_market_type() -> String {
    "perp".to_string()
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleNoiseSuppressionSummary {
    #[serde(default)]
    pub raw_candidates: usize,
    #[serde(default)]
    pub merged_events: usize,
    #[serde(default)]
    pub lifecycle_events: usize,
    #[serde(default)]
    pub filtered_events: usize,
    #[serde(default)]
    pub tradeable_setups: usize,
    #[serde(default)]
    pub suppressed_duplicates: usize,
    #[serde(default)]
    pub noise_reduction_pct: u8,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTradeOpportunity {
    #[serde(default)]
    pub signal_id: String,
    #[serde(default)]
    pub rank: usize,
    #[serde(default)]
    pub setup_type: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub direction_bias: String,
    #[serde(default)]
    pub trade_score: u8,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub severity: ContractWhaleSeverity,
    #[serde(default)]
    pub window_sec: u64,
    #[serde(default)]
    pub regime_context: String,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTradingEntryZone {
    #[serde(default)]
    pub low_price: f64,
    #[serde(default)]
    pub high_price: f64,
    #[serde(default)]
    pub label: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTradingInvalidation {
    #[serde(default)]
    pub price_level: f64,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTradingSetup {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub risk_state: SemanticRiskState,
    #[serde(default)]
    pub signal_id: String,
    #[serde(default)]
    pub rank: usize,
    #[serde(default)]
    pub direction_bias: String,
    #[serde(default)]
    pub setup_type: String,
    #[serde(default)]
    pub score: u8,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub confidence_label: String,
    #[serde(default)]
    pub regime_context: String,
    #[serde(default)]
    pub window_sec: u64,
    #[serde(default)]
    pub pressure_zone: ContractWhaleTradingEntryZone,
    #[serde(default)]
    pub risk_boundary: ContractWhaleTradingInvalidation,
    #[serde(default)]
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleNoTradeZone {
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub range_label: String,
    #[serde(default)]
    pub low_price: f64,
    #[serde(default)]
    pub high_price: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTradingDecisionResponse {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub risk_state: SemanticRiskState,
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub market_bias: String,
    #[serde(default)]
    pub bias_confidence: u8,
    #[serde(default)]
    pub bias_reason: String,
    #[serde(default)]
    pub noise_suppression: ContractWhaleNoiseSuppressionSummary,
    #[serde(default)]
    pub strategy_status: String,
    #[serde(default)]
    pub strategy_production_ready: bool,
    #[serde(default)]
    pub strategy_gate_reason: String,
    #[serde(default)]
    pub top_setups: Vec<ContractWhaleTradingSetup>,
    #[serde(default)]
    pub no_trade_zones: Vec<ContractWhaleNoTradeZone>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleRegimeSnapshot {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub regime: String,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub reason: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleLiquidityBehavior {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub behavior: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub strength_score: u8,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub range_label: String,
    #[serde(default)]
    pub low_price: f64,
    #[serde(default)]
    pub high_price: f64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleSignalCompressionSummary {
    #[serde(default)]
    pub quality_score: u8,
    #[serde(default)]
    pub top_signal_count: usize,
    #[serde(default)]
    pub discarded_count: usize,
    #[serde(default)]
    pub compression_reason: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTradeIdea {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub risk_state: SemanticRiskState,
    #[serde(default)]
    pub signal_id: String,
    #[serde(default)]
    pub rank: usize,
    #[serde(default)]
    pub setup_type: String,
    #[serde(default)]
    pub direction_bias: String,
    #[serde(default)]
    pub score: u8,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub confidence_label: String,
    #[serde(default)]
    pub pressure_zone: ContractWhaleTradingEntryZone,
    #[serde(default)]
    pub risk_boundary: ContractWhaleTradingInvalidation,
    #[serde(default)]
    pub structure_context: String,
    #[serde(default)]
    pub regime_context: String,
    #[serde(default)]
    pub window_sec: u64,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleRiskContext {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub risk_state: SemanticRiskState,
    #[serde(default)]
    pub no_trade_zones: Vec<ContractWhaleNoTradeZone>,
    #[serde(default)]
    pub fake_breakout_risk: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleRankedEvent {
    #[serde(default)]
    pub semantic_type: SemanticType,
    #[serde(default)]
    pub signal_id: String,
    #[serde(default)]
    pub rank: usize,
    #[serde(default)]
    pub event_type: String,
    #[serde(default)]
    pub direction_bias: String,
    #[serde(default)]
    pub strength_score: u8,
    #[serde(default)]
    pub strength_label: String,
    #[serde(default)]
    pub regime_alignment: String,
    #[serde(default)]
    pub liquidity_behavior: String,
    #[serde(default)]
    pub window_sec: u64,
    #[serde(default)]
    pub rationale: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleOpportunityZone {
    #[serde(default)]
    pub zone_type: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub low_price: f64,
    #[serde(default)]
    pub high_price: f64,
    #[serde(default)]
    pub range_label: String,
    #[serde(default)]
    pub strength_score: u8,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleIntelligenceResponse {
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub market_regime: ContractWhaleRegimeSnapshot,
    #[serde(default)]
    pub liquidity_behaviors: Vec<ContractWhaleLiquidityBehavior>,
    #[serde(default)]
    pub ranked_events: Vec<ContractWhaleRankedEvent>,
    #[serde(default)]
    pub opportunity_map: Vec<ContractWhaleOpportunityZone>,
    #[serde(default)]
    pub noise_suppression: ContractWhaleNoiseSuppressionSummary,
    #[serde(default)]
    pub signal_compression: ContractWhaleSignalCompressionSummary,
    #[serde(default)]
    pub trade_ideas: Vec<ContractWhaleTradeIdea>,
    #[serde(default)]
    pub risk_context: ContractWhaleRiskContext,
    #[serde(default)]
    pub strategy_status: String,
    #[serde(default)]
    pub strategy_production_ready: bool,
    #[serde(default)]
    pub strategy_gate_reason: String,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleTrend60s {
    #[serde(default)]
    pub symbol: String,
    #[serde(default)]
    pub base_asset: String,
    #[serde(default)]
    pub quantity_unit: String,
    #[serde(default)]
    pub buy_volume: f64,
    #[serde(default)]
    pub sell_volume: f64,
    #[serde(default)]
    pub total_volume: f64,
    #[serde(default)]
    pub net_volume: f64,
    pub buy_volume_btc: f64,
    pub sell_volume_btc: f64,
    pub total_volume_btc: f64,
    pub net_volume_btc: f64,
    pub dominance: f64,
    pub buy_ratio: f64,
    pub sell_ratio: f64,
    pub updated_at_ms: Option<i64>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleExchangeStatus {
    pub connected: bool,
    pub status: String,
    pub last_trade_at: Option<i64>,
    pub latency_ms: Option<i64>,
    pub reconnect_count: u64,
    #[serde(default)]
    pub platform_enabled: bool,
    #[serde(default)]
    pub contract_enabled: bool,
    #[serde(default)]
    pub enabled_markets: Vec<String>,
    #[serde(default)]
    pub market_roles: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhalePlatformCapability {
    pub platform_enabled: bool,
    pub status: String,
    pub markets: BTreeMap<String, ContractWhaleMarketCapability>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleMarketCapability {
    pub enabled: bool,
    pub status: String,
    pub role: String,
    #[serde(default)]
    pub product: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub requires_auth: bool,
    #[serde(default)]
    pub market_data_only: bool,
    #[serde(default)]
    pub auth_configured: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleLatestResponse {
    pub summary: ContractWhaleSummary,
    pub items: Vec<ContractWhaleSignal>,
    pub filter: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<ContractWhaleResponseMeta>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhaleResponseMeta {
    pub exchange: Option<String>,
    pub market_type: Option<String>,
    pub exchange_status: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractWhalePercentileThreshold {
    pub computed_at: i64,
    pub symbol: String,
    pub exchange: String,
    pub window_sec: u64,
    pub p99_0_btc: f64,
    pub p99_5_btc: f64,
    pub p99_9_btc: f64,
    pub sample_count: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct ContractWhaleThresholds {
    pub high_btc: f64,
    pub critical_btc: f64,
    pub s_btc: f64,
}

impl ContractWhaleThresholds {
    pub fn for_window(window_sec: u64) -> Self {
        match window_sec {
            5 => Self {
                high_btc: 800.0,
                critical_btc: 1500.0,
                s_btc: 2500.0,
            },
            15 => Self {
                high_btc: 1500.0,
                critical_btc: 2800.0,
                s_btc: 4500.0,
            },
            60 => Self {
                high_btc: 3500.0,
                critical_btc: 6500.0,
                s_btc: 10000.0,
            },
            _ => Self {
                high_btc: f64::INFINITY,
                critical_btc: f64::INFINITY,
                s_btc: f64::INFINITY,
            },
        }
    }

    pub fn binance_bitfinex_for_window(window_sec: u64) -> Self {
        match window_sec {
            5 => Self {
                high_btc: 650.0,
                critical_btc: 1200.0,
                s_btc: 2000.0,
            },
            15 => Self {
                high_btc: 1200.0,
                critical_btc: 2200.0,
                s_btc: 3600.0,
            },
            60 => Self {
                high_btc: 2800.0,
                critical_btc: 5200.0,
                s_btc: 8000.0,
            },
            _ => Self {
                high_btc: f64::INFINITY,
                critical_btc: f64::INFINITY,
                s_btc: f64::INFINITY,
            },
        }
    }
}
