//! This module is read-only. It never places orders, cancels orders,
//! blocks orders, transfers funds, or modifies exchange account state.

pub mod aggregator;
pub mod behavior_assessment;
pub mod behavior_diagnostics;
pub mod behavior_evaluation;
pub mod behavior_evaluation_runtime;
pub mod behavior_grade;
pub mod behavior_process;
pub mod classification;
pub mod cluster;
pub mod collector_binance;
pub mod collector_bitfinex;
pub mod collector_okx;
pub mod config;
pub mod context;
pub mod detector;
pub mod discord;
pub mod discord_gate;
pub mod discord_notifier;
pub mod emission;
pub mod event_lifecycle;
pub mod event_quality;
pub mod execution_process;
pub mod hourly_delta_alert;
pub mod hunter_case_ledger;
pub mod hunter_observer;
pub mod impact_baseline;
pub mod impact_episode;
pub mod impact_forecast;
pub mod impact_grade;
pub mod impact_v4_2;
pub mod impact_v4_2_gate;
pub mod impact_window_shadow;
pub mod intelligence;
pub mod merge;
pub mod normalizer;
pub mod outcome_calibration;
pub mod passive_execution;
pub mod passive_discovery;
pub mod raw_execution_observer;
pub mod persistence;
pub mod producer_liveness;
pub mod replay;
pub mod scoring;
pub mod sustained_flow;
pub mod trading;
pub mod trader_context;
pub mod trajectory;
pub mod types;
pub mod v4_backfill;
pub mod volume_grade_runtime;
pub mod volume_grade;

pub use config::ContractWhaleRuntimeConfig;

pub const LOG_TARGET: &str = "contract_whale_monitor";
pub const LOG_PREFIX: &str = "[cwm]";

pub mod log_events {
    pub const CONFIG_LOADED: &str = "cwm.config.loaded";
    pub const RUNTIME_STARTED: &str = "cwm.runtime.started";
    pub const RUNTIME_STOPPED: &str = "cwm.runtime.stopped";
    pub const RUNTIME_DISABLED: &str = "cwm.runtime.disabled";
    pub const WS_CONNECTED: &str = "cwm.ws.connected";
    pub const WS_DISCONNECTED: &str = "cwm.ws.disconnected";
    pub const TRADE_NORMALIZED: &str = "cwm.trade.normalized";
    pub const BUCKET_FLUSHED: &str = "cwm.bucket.flushed";
    pub const SIGNAL_GENERATED: &str = "cwm.signal.generated";
    pub const HEALTH_EVALUATED: &str = "cwm.health.evaluated";
    pub const DISCORD_ELIGIBLE: &str = "cwm.discord.eligible";
    pub const DISCORD_SENT: &str = "cwm.discord.sent";
    pub const DISCORD_SKIPPED: &str = "cwm.discord.skipped";
    pub const DISCORD_WOULD_SEND: &str = "cwm.discord.would_send";
    pub const RETENTION_PRUNED: &str = "cwm.retention.pruned";
    pub const ERROR: &str = "cwm.error";
    pub const HOURLY_DELTA_CLOSED: &str = "cwm.hourly_delta.closed";
    pub const HOURLY_DELTA_BACKFILL_OK: &str = "cwm.hourly_delta.backfill.ok";
    pub const HOURLY_DELTA_DISCORD_SENT: &str = "cwm.hourly_delta.discord.sent";
}

pub mod behavior_read_model;

pub(crate) mod read_deadline;
