// Disclosed fixed sample tape. Only the development-only preview imports this file.
const start = Date.UTC(2026, 8, 8, 3);
const closes = [64882,64918,64897,64935,64964,64922,64884,64811,64762,64808,64831,64792,64751,64703,64741,64810,64888,64931,64972,64944,65013,65041,64976,65028,65093,65164,65222,65191,65270,65249,65314,65286,65216,65196,65260,65331,65302,65362,65410,65373,65395,65464,65522,65492,65536,65601,65573,65622,65604,65568,65621,65683,65710,65692,65734,65790,65762,65828,65804,65841,65812,65766,65810,65874,65904,65872,65929,65976,65941,66022,65988,66048];
export const demoCandles = closes.map((close, index) => {
  const open = closes[index - 1] ?? 64914;
  return { time: start + index * 300_000, closeTime: start + (index + 1) * 300_000 - 1, open, close,
    high: Math.max(open, close) + 19 + index * 17 % 41, low: Math.min(open, close) - 13 - index * 13 % 37,
    buyBase: 180 + index * 139 % 520 + (close > open ? (close - open) * 5 : 0),
    sellBase: 140 + index * 97 % 460 + (close < open ? (open - close) * 5 : 0) };
});
export const demoEvents = [8, 14, 21, 27, 35, 42, 49, 55, 60, 65, 70].map((index, ordinal) => {
  const buy = ![0, 2, 6, 8].includes(ordinal);
  const candle = demoCandles[index];
  // Each 60s demonstration event is a subset of its containing 5m candle.
  const buyVolume = Math.round(buy ? candle.buyBase * .65 : Math.min(candle.buyBase * .18, candle.sellBase * .12));
  const sellVolume = Math.round(buy ? Math.min(candle.sellBase * .18, candle.buyBase * .12) : candle.sellBase * .65);
  const net = buyVolume - sellVolume, total = buyVolume + sellVolume;
  return { id: `flow-demo-${index}`, ts: demoCandles[index].time + 110_000, symbol: "BTC", mainExchange: "binance",
    triggerPriceUsd: demoCandles[index].close, direction: buy ? "buy" : "sell", impactLevel: ["B", "A", "B", "A", "A", "S", "B", "A", "B", "A", "S"][ordinal],
    displaySignalType: buy ? ordinal === 1 ? "下行承接" : "主动买入增强" : "主动卖出增强", windowSec: 60,
    totalVolumeBtc: total, netVolumeBtc: net, buyVolumeBtc: buyVolume, sellVolumeBtc: sellVolume,
    priceMovePct: Number(((demoCandles[index].close / demoCandles[index].open - 1) * 100).toFixed(2)),
    oiAvailable: ordinal !== 2, oiDeltaPct: buy ? .12 + ordinal * .07 : -.14 - ordinal * .03, dataQuality: 90 + ordinal % 8,
    reason: buy ? "主动买入占优，价格与持仓变化同步展示。是否形成持续建仓，仍需后续窗口确认。" : "主动卖出占优，结合价格响应与持仓变化，继续观察卖压的持续性。" };
});
