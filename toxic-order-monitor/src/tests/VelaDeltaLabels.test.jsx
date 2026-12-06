import { describe, expect, it } from "vitest";
import { buildDeltaLabels } from "../charts/velaProtocol.js";

const market = { symbol: "BTCUSDT", interval: "1h" };
const candle = { time: 60000, high: 12, low: 9, buyBase: 3000, sellBase: 999, deltaBase: 2001 };
const payload = (candles, identity = market) => ({ ...identity, candles });
describe("Binance Delta on price candles", () => {
  it.each(['1h', '4h'])("shows %s absolute Delta strictly greater than 1000 in either direction", (interval) => {
    const identity = { ...market, interval };
    const labels = buildDeltaLabels(payload([candle, { ...candle, time: 120000, deltaBase: -2001 }], identity), identity);
    expect(labels).toHaveLength(2);
    expect(labels.map((label) => label.text)).toEqual(["Δ +2,001", "Δ -2,001"]);
    expect(labels[0].textColor).not.toBe(labels[1].textColor);
    expect(labels[0].x).toBe(candle.time);
  });
  it.each(['1h', '4h'])("hides zero, subthreshold and exact-threshold values on %s", (interval) => {
    const identity = { ...market, interval };
    expect(buildDeltaLabels(payload([-1000, -999.9, 0, 999.9, 1000].map((value, i) => ({ ...candle, time: (i + 1) * 60000, deltaBase: value })), identity), identity)).toEqual([]);
    expect(buildDeltaLabels(payload([{ ...candle, deltaBase: 1000.01 }], identity), identity)).toHaveLength(1);
  });
  it.each(['1h', '4h'])("uses the same base-asset threshold for ETH on %s", (interval) => {
    const identity = { symbol: "ETHUSDT", interval };
    expect(buildDeltaLabels(payload([candle], identity), identity)[0].tooltip).toContain("ETH");
  });
  it.each(["1m", "5m", "15m", "30m", "1d"])("hides price Delta labels on %s", (interval) => {
    const identity = { ...market, interval };
    expect(buildDeltaLabels(payload([candle], identity), identity)).toEqual([]);
  });
  it('rejects stale, missing and mismatched payloads on four-hour charts', () => {
    const identity = { ...market, interval: '4h' };
    expect(buildDeltaLabels(payload([candle]), identity)).toEqual([]);
    expect(buildDeltaLabels(payload([candle], identity), market)).toEqual([]);
    expect(buildDeltaLabels(payload([{ ...candle, deltaBase: null }, { ...candle, deltaStale: true }, { ...candle, buyBase: null }], identity), identity)).toEqual([]);
  });
  it("does not invent missing, stale or wrong-market Delta", () => {
    expect(buildDeltaLabels(payload([{ ...candle, deltaBase: null }, { ...candle, deltaStale: true }, { ...candle, buyBase: null }]), market)).toEqual([]);
    expect(buildDeltaLabels(payload([candle]), { symbol: "ETHUSDT", interval: "15m" })).toEqual([]);
    expect(buildDeltaLabels(payload([candle]), { ...market, interval: "15m" })).toEqual([]);
  });
});
