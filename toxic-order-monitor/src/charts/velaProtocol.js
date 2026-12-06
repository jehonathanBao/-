export const TIMEFRAMES = { "1m": "1", "5m": "5", "15m": "15", "30m": "30", "1h": "60", "4h": "240", "1d": "D" };
export const INTERVAL_BY_TIMEFRAME = Object.fromEntries(Object.entries(TIMEFRAMES).map(([key, value]) => [value, key]));
export function isMarket(value) {
  return value != null && ["BTCUSDT", "ETHUSDT"].includes(value.symbol) && Object.hasOwn(TIMEFRAMES, value.interval);
}
export function isRange(value) {
  return value != null && Number.isFinite(value.from) && Number.isFinite(value.to) && value.from > 0 && value.to > value.from;
}
export function readVelaViewport(coords) {
  if (!coords?.barCount || !coords.width || typeof coords.visibleLogicalRange !== "function" || typeof coords.logicalToTime !== "function") return null;
  const logical = coords.visibleLogicalRange();
  const range = { from: coords.logicalToTime(logical.from), to: coords.logicalToTime(logical.to) };
  return isRange(range) ? range : null;
}
export function supportsDeltaLabels(interval) { return interval === "1h" || interval === "4h"; }
export function buildDeltaLabels(payload, market) {
  if (!isMarket(market) || !supportsDeltaLabels(market.interval) || payload?.symbol !== market.symbol || payload?.interval !== market.interval) return [];
  const asset = market.symbol.replace("USDT", "");
  return (payload.candles || []).flatMap((candle) => {
    if (candle.deltaStale || ![candle.time, candle.high, candle.low, candle.buyBase, candle.sellBase, candle.deltaBase].every(Number.isFinite)) return [];
    const value = candle.deltaBase;
    if (Math.abs(value) <= 1000) return [];
    const number = Math.abs(value).toLocaleString("en-US", { maximumFractionDigits: 2, notation: Math.abs(value) >= 10000 ? "compact" : "standard" });
    return [{ id: `binance-delta-${candle.time}`, paneId: "", xloc: "bar_time", x: candle.time,
      y: value >= 0 ? candle.low : candle.high, yloc: value >= 0 ? "belowbar" : "abovebar",
      text: `Δ ${value > 0 ? "+" : value < 0 ? "-" : ""}${number}`, style: "none", noFill: true,
      textColor: value > 0 ? "#22d3ee" : value < 0 ? "#fb7185" : "#94a3b8", size: "tiny", textAlign: "center", fontFamily: "monospace",
      tooltip: `Binance ${asset} · 主动买 - 主动卖 = ${value.toLocaleString("en-US", { maximumFractionDigits: 4 })} ${asset}` }];
  });
}
export function mergeOrderflowHistory(current, history, maxCandles = 10000) {
  if (!current || current.symbol !== history?.symbol || current.interval !== history?.interval) return current;
  const byTime = new Map((history.candles || []).map((candle) => [candle.time, candle]));
  for (const candle of current.candles || []) byTime.set(candle.time, candle);
  return { ...current, candles: [...byTime.values()].sort((a, b) => a.time - b.time).slice(-maxCandles) };
}
export function toVelaBars(payload, market) {
  if (!isMarket(market) || payload?.symbol !== market.symbol || payload?.interval !== market.interval || !Array.isArray(payload.candles)) return [];
  const byTime = new Map();
  for (const candle of payload.candles) {
    if (![candle.time, candle.open, candle.high, candle.low, candle.close, candle.volumeBase].every(Number.isFinite)
      || candle.time <= 0 || candle.low <= 0 || candle.high < Math.max(candle.open, candle.close) || candle.low > Math.min(candle.open, candle.close) || candle.volumeBase < 0) continue;
    byTime.set(candle.time, { time: candle.time, open: candle.open, high: candle.high, low: candle.low, close: candle.close, volume: candle.volumeBase });
  }
  return [...byTime.values()].sort((a, b) => a.time - b.time);
}
// The bundled range chips otherwise select weekly/other timeframes independently
// of the monitor. Keep range selection on the shared candle identity.
export function handleVelaRangeClick(event, setRange, openOverview) {
  const button = event.target?.closest?.(".vela-bb-range");
  const label = button?.textContent?.trim();
  const presets = { "1D": "1D", "7D": "1W", "1M": "1M", "3M": "3M", "6M": "6M", YTD: "YTD", "1Y": "1Y", "5Y": "5Y", ALL: "ALL" };
  if (!Object.hasOwn(presets, label)) return;
  event.preventDefault(); event.stopImmediatePropagation();
  if (label === "ALL") openOverview();
  else setRange(presets[label]);
}

