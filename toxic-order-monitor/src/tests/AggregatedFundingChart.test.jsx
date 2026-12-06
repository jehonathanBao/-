import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fetchAggregatedFunding } from "../api/aggregatedFunding.js";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
import BinanceOrderflowChart from "../components/BinanceOrderflowChart.jsx";

vi.mock("../api/aggregatedFunding.js", () => ({
  fetchAggregatedFunding: vi.fn(),
}));

vi.mock("../api/binanceOrderflow.js", () => ({
  fetchBinanceOrderflow: vi.fn(),
}));

const chart = {
  dispatchAction: vi.fn(),
  dispose: vi.fn(),
  getOption: vi.fn(() => ({ dataZoom: [{ type: "inside", start: 30, end: 90 }] })),
  isDisposed: vi.fn(() => false),
  on: vi.fn(),
  resize: vi.fn(),
  setOption: vi.fn(),
};

vi.mock("echarts", () => ({
  default: { init: vi.fn(() => chart) },
  init: vi.fn(() => chart),
}));

function orderflow(symbol = "BTCUSDT") {
  return {
    symbol,
    interval: "1h",
    monitorFlowCandles: 1,
    asOfMs: 1_788_750_060_000,
    candles: [{
      time: 1_788_750_000_000,
      closeTime: 1_788_753_599_999,
      open: 70_000,
      close: 70_010,
      low: 69_990,
      high: 70_020,
      buyBase: 20,
      sellBase: 10,
      deltaBase: 10,
      deltaPct: 33,
      volumeBase: 30,
      tradeCount: 12,
      closed: false,
      vpin: 0.5,
    }],
  };
}

function funding(symbol, close) {
  const point = {
    time: 1_788_750_000_000,
    observedAtMs: 1_788_750_050_000,
    close,
    sourceCount: 3,
    coverageKey: "binance,okx,bybit",
    coverageChanged: false,
    venues: [],
  };
  return {
    symbol,
    interval: "1h",
    enabled: true,
    status: "healthy",
    sourceAsOfMs: point.observedAtMs,
    collectionStartedAtMs: point.observedAtMs,
    latest: point,
    points: [point],
  };
}

describe("aggregated funding chart lifecycle", () => {
  beforeEach(() => {
    fetchBinanceOrderflow.mockReset();
    fetchAggregatedFunding.mockReset();
    chart.setOption.mockClear();
    fetchBinanceOrderflow.mockImplementation(({ symbol }) => Promise.resolve(orderflow(symbol)));
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("keeps price and Delta visible when the independent funding request fails", async () => {
    fetchAggregatedFunding.mockRejectedValue(new Error("funding unavailable"));

    render(<BinanceOrderflowChart />);

    expect(await screen.findByText("70,010")).toBeTruthy();
    expect(await screen.findByText("资金费率暂不可用，价格、Delta 与 VPIN 继续独立更新")).toBeTruthy();
    expect(fetchAggregatedFunding).toHaveBeenCalledWith(expect.objectContaining({
      symbol: "BTCUSDT",
      interval: "1h",
      startTime: 1_788_750_000_000,
      endTime: 1_788_753_599_999,
    }));
  });

  it("ignores a late response from the previous symbol", async () => {
    let resolveBtc;
    fetchAggregatedFunding.mockImplementation(({ symbol }) => {
      if (symbol === "BTCUSDT") return new Promise((resolve) => { resolveBtc = resolve; });
      return Promise.resolve(funding("ETHUSDT", 0.0002));
    });

    render(<BinanceOrderflowChart />);
    await waitFor(() => expect(fetchAggregatedFunding).toHaveBeenCalledWith(expect.objectContaining({ symbol: "BTCUSDT" })));
    fireEvent.click(screen.getByRole("button", { name: "ETHUSDT" }));
    await screen.findByText("+0.0200% / 8小时");

    resolveBtc(funding("BTCUSDT", 0.0009));
    await Promise.resolve();

    expect(screen.getByText("+0.0200% / 8小时")).toBeTruthy();
    expect(screen.queryByText("+0.0900% / 8小时")).toBeNull();
  });

  it("labels a retained value and its age after a refresh failure", async () => {
    vi.useFakeTimers();
    fetchAggregatedFunding
      .mockResolvedValueOnce(funding("BTCUSDT", 0.0002))
      .mockRejectedValue(new Error("refresh failed"));

    render(<BinanceOrderflowChart />);
    await act(async () => {
      await Promise.resolve();
      await Promise.resolve();
    });
    expect(screen.getByText("+0.0200% / 8小时")).toBeTruthy();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(5_000);
    });

    expect(screen.getByText("最后已知 +0.0200% / 8小时")).toBeTruthy();
    const status = screen.getByTestId("funding-live-status").textContent;
    expect(status).toContain("最后已知数据已保留");
    expect(status).toContain("来源");
    expect(status).toContain("最新观察");
    vi.useRealTimers();
  });

  it("ends loading with a clear error on a current-generation identity mismatch", async () => {
    fetchAggregatedFunding.mockResolvedValue(funding("BTCUSDT", 0.0002));
    fetchAggregatedFunding.mockImplementationOnce(() => Promise.resolve({
      ...funding("BTCUSDT", 0.0002),
      interval: "5m",
    }));

    render(<BinanceOrderflowChart />);

    expect(await screen.findByText("资金费率响应与当前交易对或周期不一致；价格、Delta 与 VPIN 继续独立更新")).toBeTruthy();
    expect(screen.queryByText("正在读取聚合资金费率…")).toBeNull();
  });
});
