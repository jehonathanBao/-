use std::{net::SocketAddr, path::PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub enabled: bool,
    pub discord_enabled: bool,
    pub require_hard_limits: bool,
    pub data_dir: PathBuf,
    pub bind: SocketAddr,
    pub disk_limit_bytes: u64,
    pub memory_limit_bytes: u64,
    pub max_symbols: usize,
    pub queue_capacity: usize,
    pub rest_interval_ms: u64,
    pub hot_symbols: usize,
}

#[derive(Debug, thiserror::Error)]
#[error("invalid_setting:{0}")]
pub struct ConfigError(&'static str);

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }
    pub fn from_lookup(mut get: impl FnMut(&str) -> Option<String>) -> Result<Self, ConfigError> {
        fn boolean(
            get: &mut impl FnMut(&str) -> Option<String>,
            key: &'static str,
        ) -> Result<bool, ConfigError> {
            match get(key).as_deref() {
                None | Some("false") => Ok(false),
                Some("true") => Ok(true),
                _ => Err(ConfigError(key)),
            }
        }
        fn number(
            get: &mut impl FnMut(&str) -> Option<String>,
            key: &'static str,
            default: u64,
            min: u64,
            max: u64,
        ) -> Result<u64, ConfigError> {
            let n = get(key)
                .map(|v| v.parse::<u64>())
                .transpose()
                .map_err(|_| ConfigError(key))?
                .unwrap_or(default);
            if (min..=max).contains(&n) {
                Ok(n)
            } else {
                Err(ConfigError(key))
            }
        }
        Ok(Self {
            enabled: boolean(&mut get, "BACM_ENABLED")?,
            discord_enabled: boolean(&mut get, "BACM_DISCORD_ENABLED")?,
            require_hard_limits: match get("BACM_REQUIRE_HARD_LIMITS").as_deref() {
                None | Some("true") => true,
                Some("false") => false,
                _ => return Err(ConfigError("BACM_REQUIRE_HARD_LIMITS")),
            },
            data_dir: PathBuf::from(
                get("BACM_DATA_DIR").unwrap_or_else(|| ".runtime/bacm-anomaly".into()),
            ),
            bind: get("BACM_BIND")
                .unwrap_or_else(|| "127.0.0.1:3011".into())
                .parse()
                .map_err(|_| ConfigError("BACM_BIND"))?,
            disk_limit_bytes: number(
                &mut get,
                "BACM_DISK_LIMIT_BYTES",
                150_000_000_000,
                1_000_000_000,
                150_000_000_000,
            )?,
            memory_limit_bytes: number(
                &mut get,
                "BACM_MEMORY_LIMIT_BYTES",
                1536 * 1024 * 1024,
                256 * 1024 * 1024,
                1536 * 1024 * 1024,
            )?,
            max_symbols: number(&mut get, "BACM_MAX_SYMBOLS", 1200, 1, 1200)? as usize,
            queue_capacity: number(&mut get, "BACM_QUEUE_CAPACITY", 8192, 128, 8192)? as usize,
            rest_interval_ms: number(&mut get, "BACM_REST_INTERVAL_MS", 500, 500, 10_000)?,
            hot_symbols: number(&mut get, "BACM_HOT_SYMBOLS", 30, 1, 30)? as usize,
        })
    }
}
