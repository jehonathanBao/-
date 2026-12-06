const start = Date.UTC(2026, 8, 8, 4, 0);
// Finite synthetic snapshots for the dev-only preview, not ticks or backend evidence.
export const pressureSamples = [[84, 31], [102, 36], [138, 44], [122, 62], [90, 91], [67, 126], [39, 149], [51, 132], [77, 95], [118, 64], [147, 43], [109, 58]].map(([buyVolume, sellVolume], index) => ({ symbol: "BTC", buyVolume, sellVolume, updatedAtMs: start + index * 5000 }));
export const pressureEvents = [
  { id: "pressure-preview-buy", symbol: "BTC", ts: start - 180000, signalType: "active_buy_pressure", impactLevel: "A", buyVolumeBtc: 382, sellVolumeBtc: 114, netVolumeBtc: 268, triggerPriceUsd: 63218.5, priceMovePct: .32, oiDeltaPct: .18, dataQuality: 94, windowSec: 60, mainExchange: "binance" },
  { id: "pressure-preview-sell", symbol: "BTC", ts: start + 25000, signalType: "active_sell_pressure", impactLevel: "B", buyVolumeBtc: 67, sellVolumeBtc: 126, netVolumeBtc: -59, triggerPriceUsd: 63112.8, priceMovePct: -.17, oiDeltaPct: -.06, dataQuality: 91, windowSec: 60, mainExchange: "binance" },
];
