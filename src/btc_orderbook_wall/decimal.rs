use anyhow::{anyhow, Result};

pub(super) const SCALE: i64 = 100_000_000;

/// Strict unsigned plain decimal. Floating point is reserved for display DTOs.
pub(super) fn parse(value: &str) -> Result<i64> {
    if value.is_empty() || value.len() > 32 {
        return Err(anyhow!("btc_wall_invalid_decimal"));
    }
    let mut parts = value.split('.');
    let whole = parts.next().unwrap_or_default();
    let fraction = parts.next();
    if parts.next().is_some()
        || whole.is_empty()
        || !whole.bytes().all(|b| b.is_ascii_digit())
        || fraction
            .is_some_and(|f| f.is_empty() || f.len() > 8 || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(anyhow!("btc_wall_invalid_decimal"));
    }
    let integer = whole
        .parse::<i64>()
        .map_err(|_| anyhow!("btc_wall_decimal_overflow"))?;
    let fraction = fraction.unwrap_or("");
    let fractional = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<i64>()
            .map_err(|_| anyhow!("btc_wall_invalid_decimal"))?
            * 10_i64.pow(8 - fraction.len() as u32)
    };
    integer
        .checked_mul(SCALE)
        .and_then(|n| n.checked_add(fractional))
        .ok_or_else(|| anyhow!("btc_wall_decimal_overflow"))
}

pub(super) fn display(value: i64) -> f64 {
    value as f64 / SCALE as f64
}
