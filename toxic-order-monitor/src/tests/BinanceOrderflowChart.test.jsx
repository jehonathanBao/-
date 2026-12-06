import { describe, expect, it } from "vitest";
import {
  buildChartOption,
  formatFundingChange,
} from "../components/BinanceOrderflowChart.jsx";

const samples = (count) => Array.from({ length: count }, (_, index) => ({
  time: 1_788_750_000_000 + index * 60_000,
  open: 70_000 + index, close: 70_010 + index, low: 69_990 + index, high: 70_020 + index,
  deltaBase: 20, deltaPct: 10, vpin: 0.5,
  buyBase: 30, sellBase: 10, volumeBase: 40, tradeCount: 10,
}));

describe("orderflow chart observation viewport", () => {
  it.each([1, 24])("keeps actual candles inside the default view with only %i samples", (count) => {
    const option = buildChartOption(samples(count), true);
    const categories = option.xAxis[0].data.length;
    const firstVisibleIndex = Math.floor((categories - 1) * option.dataZoom[0].start / 100);
    expect(firstVisibleIndex).toBeLessThan(count);
    expect(categories).toBe(count + Math.floor(count * 0.4));
    expect(option.series[0].data).toHaveLength(count);
  });

  it("preserves the established long-history gutter and never invents series values", () => {
    const option = buildChartOption(samples(150), true);
    expect(option.xAxis[0].data).toHaveLength(210);
    expect(option.series[0].data).toHaveLength(150);
    expect(option.dataZoom[0]).toMatchObject({ start: 30, end: 90 });
    const empty = buildChartOption([], false);
    expect(empty.xAxis[0].data).toHaveLength(0);
    expect(empty.series[0].data).toHaveLength(0);
  });

  it("adds funding directly below price and links all four axes", () => {
    const candles = samples(3);
    const funding = {
      points: candles.map((candle, index) => ({
        time: candle.time,
        close: 0.0001 + index * 0.00001,
        sourceCount: 3,
        coverageKey: "binance,okx,bybit",
        coverageChanged: false,
        venues: [],
      })),
    };

    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", { payload: funding });

    expect(option.grid).toHaveLength(4);
    expect(option.xAxis).toHaveLength(4);
    expect(option.yAxis).toHaveLength(4);
    expect(option.dataZoom.every((zoom) => zoom.xAxisIndex.join(",") === "0,1,2,3")).toBe(true);
    expect(option.axisPointer.link).toEqual([{ xAxisIndex: "all" }]);
    expect(option.series.find((series) => series.name === "聚合资金费率")?.xAxisIndex).toBe(1);
    expect(option.series.find((series) => series.name === "Delta")?.xAxisIndex).toBe(2);
    expect(option.series.find((series) => series.name === "VPIN")?.xAxisIndex).toBe(3);
  });

  it("keeps zero inside the funding axis domain for one-sided rates", () => {
    const option = buildChartOption(samples(2), true, "BTCUSDT", "1h", undefined, "monitor", {
      payload: {
        points: samples(2).map((candle) => ({
          time: candle.time,
          close: 0.0001,
          sourceCount: 3,
          coverageChanged: false,
          venues: [],
        })),
      },
    });
    const fundingAxis = option.yAxis[1];

    expect(fundingAxis.min({ min: 0.01, max: 0.02 })).toBe(0);
    expect(fundingAxis.max({ min: 0.01, max: 0.02 })).toBe(0.02);
    expect(fundingAxis.min({ min: -0.02, max: -0.01 })).toBe(-0.02);
    expect(fundingAxis.max({ min: -0.02, max: -0.01 })).toBe(0);
  });

  it("shows isolated healthy and partial observations without joining their gaps", () => {
    const candles = samples(4);
    const funding = {
      points: [
        { time: candles[0].time, close: 0.0001, sourceCount: 3, coverageChanged: false, venues: [] },
        { time: candles[2].time, close: 0.0002, sourceCount: 2, coverageChanged: false, venues: [] },
      ],
    };

    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", { payload: funding });
    const healthy = option.series.find((series) => series.name === "聚合资金费率");
    const partial = option.series.find((series) => series.name === "聚合资金费率（部分来源）");

    expect(healthy).toMatchObject({ showSymbol: true, connectNulls: false });
    expect(partial).toMatchObject({ showSymbol: true, connectNulls: false });
    expect(healthy.data.map((item) => item?.value ?? item)).toEqual([0.01, null, null, null, null]);
    expect(partial.data.map((item) => item?.value ?? item)).toEqual([null, null, 0.02, null, null]);
  });

  it("aligns funding by exact candle time, dashes two-source points, and hides one-source points", () => {
    const candles = samples(4);
    const funding = {
      points: [
        { time: candles[0].time, close: 0.0001, sourceCount: 3, coverageKey: "all", coverageChanged: false, venues: [] },
        { time: candles[1].time, close: 0.0002, sourceCount: 2, coverageKey: "two", coverageChanged: true, venues: [] },
        { time: candles[2].time, close: 0.0003, sourceCount: 2, coverageKey: "two", coverageChanged: false, venues: [] },
        { time: candles[3].time, close: 0.0004, sourceCount: 1, coverageKey: "one", coverageChanged: true, venues: [] },
      ],
    };

    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", { payload: funding });
    const healthy = option.series.find((series) => series.name === "聚合资金费率");
    const partial = option.series.find((series) => series.name === "聚合资金费率（部分来源）");

    expect(healthy.data.map((item) => item?.value ?? item)).toEqual([0.01, null, null, null, null]);
    expect(partial.lineStyle.type).toBe("dashed");
    expect(partial.data.map((item) => item?.value ?? item)).toEqual([null, null, 0.03, null, null]);
  });

  it("never adds funding values to future chart padding and can show fixed venue comparisons", () => {
    const candles = samples(3);
    const funding = {
      points: [{
        time: candles[2].time,
        close: 0.0001,
        sourceCount: 3,
        coverageKey: "all",
        coverageChanged: false,
        venues: [
          { exchange: "binance", rate8h: 0.00011, status: "healthy" },
          { exchange: "okx", rate8h: null, status: "healthy" },
        ],
      }],
    };

    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", { payload: funding, showVenues: true });
    const aggregate = option.series.find((series) => series.name === "聚合资金费率");
    const binance = option.series.find((series) => series.name === "Binance");

    expect(option.xAxis[1].data).toHaveLength(4);
    expect(aggregate.data.at(-1)).toBeNull();
    expect(binance.data.slice(0, 2)).toEqual([null, null]);
    expect(binance.data[2].value).toBeCloseTo(0.011, 8);
    expect(binance.data[3]).toBeNull();
    expect(option.series.some((series) => series.name === "OKX")).toBe(true);
    expect(option.series.find((series) => series.name === "OKX").lineStyle.color).toBe("#64748b");
  });

  it("does not extend venue comparison lines with stale or unavailable values", () => {
    const candles = samples(3);
    const funding = {
      points: candles.map((candle, index) => ({
        time: candle.time,
        close: 0.0001,
        sourceCount: index === 0 ? 3 : 2,
        coverageKey: index === 0 ? "all" : "two",
        coverageChanged: false,
        venues: [{
          exchange: "binance",
          rate8h: 0.00011 + index * 0.00001,
          status: index === 0 ? "healthy" : index === 1 ? "stale" : "unavailable",
        }],
      })),
    };

    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", { payload: funding, showVenues: true });
    const binance = option.series.find((series) => series.name === "Binance");

    expect(binance.data[0].value).toBeCloseTo(0.011, 8);
    expect(binance.data.slice(1)).toEqual([null, null, null]);
  });

  it("keeps a coverage-transition observation inspectable while breaking the line", () => {
    const candles = samples(3);
    const transition = {
      time: candles[1].time,
      observedAtMs: candles[1].time + 10_000,
      close: 0.0002,
      sourceCount: 2,
      coverageKey: "binance,okx",
      coverageChanged: true,
      venues: [{
        exchange: "binance",
        rate: 0.0001,
        rate8h: 0.0001,
        intervalHours: 8,
        weight: 0.6,
        sourceTimeMs: candles[1].time,
        nextFundingTimeMs: candles[1].time + 8 * 60 * 60 * 1000,
        status: "healthy",
      }],
    };
    const funding = {
      points: [
        { ...transition, time: candles[0].time, observedAtMs: candles[0].time, close: 0.0001, sourceCount: 3, coverageChanged: false },
        transition,
        { ...transition, time: candles[2].time, observedAtMs: candles[2].time, close: 0.0003, coverageChanged: false },
      ],
    };

    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", { payload: funding });
    const partial = option.series.find((series) => series.name === "聚合资金费率（部分来源）");
    const observations = option.series.find((series) => series.name === "资金费率覆盖变更观察");

    expect(partial.data[1]).toBeNull();
    expect(observations.data[1]).toMatchObject({ value: 0.02, fundingPoint: transition });
    const tooltip = option.tooltip.formatter([
      { data: option.series[0].data[1] },
      { data: observations.data[1] },
    ]);
    expect(tooltip).toContain("聚合 +0.0200% / 8小时");
    expect(tooltip).not.toContain("该时点无聚合资金费率观察");
  });

  it("resolves complete tooltip evidence from funding-only and price-only axis params", () => {
    const candles = samples(3);
    const point = {
      time: candles[1].time,
      observedAtMs: candles[1].time + 10_000,
      close: 0.0002,
      sourceCount: 3,
      coverageChanged: false,
      venues: [{
        exchange: "okx",
        rate: 0.0001,
        rate8h: 0.0002,
        intervalHours: 4,
        weight: 0.4,
        sourceTimeMs: candles[1].time,
        nextFundingTimeMs: candles[1].time + 4 * 60 * 60 * 1000,
        status: "healthy",
      }],
    };
    const option = buildChartOption(candles, true, "BTCUSDT", "1h", undefined, "monitor", {
      payload: { points: [point] },
    });
    const fundingSeries = option.series.find((series) => series.name === "聚合资金费率");

    const fromFundingPane = option.tooltip.formatter([{ dataIndex: 1, data: fundingSeries.data[1] }]);
    const fromPricePane = option.tooltip.formatter([{ dataIndex: 1, data: option.series[0].data[1] }]);

    expect(fromFundingPane).toContain("开 70,001");
    expect(fromFundingPane).toContain("聚合 +0.0200% / 8小时");
    expect(fromPricePane).toContain("开 70,001");
    expect(fromPricePane).toContain("聚合 +0.0200% / 8小时");
  });

  it("formats decimal differences as percentage points", () => {
    expect(formatFundingChange(0.000025)).toBe("+0.0025 个百分点");
    expect(formatFundingChange(null)).toBe("—");
  });
});
