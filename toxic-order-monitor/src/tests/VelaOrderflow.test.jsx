import { describe, expect, it } from "vitest";
import { buildChartOption, buildIndicatorOption, buildVelaMarks } from "../components/BinanceOrderflowChart.jsx";
import { isMarket, isRange, readVelaViewport, toVelaBars } from "../charts/velaProtocol.js";

describe("Vela orderflow companion panes", () => {
  it("includes the future whitespace in the linked range instead of clipping at the newest real candle", () => {
    const coords = { barCount: 150, width: 1000, visibleLogicalRange: () => ({ from: 60, to: 209 }), logicalToTime: (index) => 60000 * (index + 1) };
    expect(readVelaViewport(coords)).toEqual({ from: 3660000, to: 12600000 });
    expect(readVelaViewport(coords).to).toBeGreaterThan(coords.logicalToTime(149));
    expect(readVelaViewport({})).toBeNull();
  });
  it("rejects wrong symbols, intervals, malformed OHLC and retains only real ordered candles", () => {
    const market = { symbol: "BTCUSDT", interval: "1h" };
    const candle = { time: 60000, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 };
    const payload = { ...market, candles: [{ ...candle, time: 120000 }, candle, { ...candle, high: 8 }, { ...candle, time: 180000, close: NaN }] };
    expect(toVelaBars(payload, market).map((bar) => bar.time)).toEqual([60000, 120000]);
    expect(toVelaBars(payload, { ...market, symbol: "ETHUSDT" })).toEqual([]);
    expect(toVelaBars(payload, { ...market, interval: "1m" })).toEqual([]);
    expect(isMarket({ ...market, interval: "__proto__" })).toBe(false);
    expect(isRange({ from: 60000, to: 120000 })).toBe(true);
    expect(isRange({ from: 120000, to: 60000 })).toBe(false);
    expect(isRange({ from: 1, to: Infinity })).toBe(false);
  });
  it("replaces price with Vela while preserving funding coverage, missing Delta and VPIN", () => {
    const candles = [0, 1].map((index) => ({ time: 60000 * (index + 1), open: 10, high: 12, low: 9, close: 11, deltaBase: index ? null : 0, buyBase: index ? null : 5, sellBase: index ? null : 5, vpin: index ? null : 0.4 }));
    const funding = { payload: { points: [{ time: 60000, close: 0.0001, sourceCount: 3 }, { time: 120000, close: 0.0002, sourceCount: 2, coverageChanged: true }] } };
    const option = buildIndicatorOption(candles, true, "BTCUSDT", "1m", undefined, "monitor", funding);
    expect(option.series.some((series) => series.type === "candlestick")).toBe(false);
    expect(option.grid).toHaveLength(3);
    expect(option.xAxis).toHaveLength(3);
    const original = buildChartOption(candles, true, "BTCUSDT", "1m", undefined, "monitor", funding);
    const deltaAxis = original.series.find((series) => series.name === "Delta").xAxisIndex - 1;
    expect(option.series.find((series) => series.name === "Delta")).toMatchObject({ xAxisIndex: deltaAxis, yAxisIndex: deltaAxis });
    expect(option.series.find((series) => series.name === "Delta").data[0].value).toBe(0);
    expect(option.series.find((series) => series.name === "Delta").data[1]).toBeNull();
    expect(option.series.find((series) => series.name === "聚合资金费率").data[1]).toBeNull();
    expect(option.series.find((series) => series.name === "资金费率覆盖变更观察").data[1].value).toBeCloseTo(0.02);
    expect(option.series.find((series) => series.name === "VPIN").data[1].value).toBeNull();
    expect(option.dataZoom.every((zoom) => zoom.xAxisIndex.join() === "0,1,2")).toBe(true);
  });
  it("preserves anomaly marks without promoting stale Delta", () => {
    const candle = { time: 60000, open: 10, high: 12, low: 9, close: 11, deltaBase: 2000, buyBase: 2500, sellBase: 500, vpin: 0.95, tofAlert: true };
    expect(buildVelaMarks([candle], "BTCUSDT", "1h").map((mark) => mark.glyph.letter)).toEqual(["!"]);
    expect(buildVelaMarks([{ ...candle, deltaStale: true, tofAlert: false }], "BTCUSDT", "1h")).toEqual([]);
  });
});
