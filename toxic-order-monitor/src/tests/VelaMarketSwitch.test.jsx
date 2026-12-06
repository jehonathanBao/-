import { afterEach, expect, it, vi } from "vitest";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import BinanceOrderflowChart from "../components/BinanceOrderflowChart.jsx";
import { fetchBinanceOrderflow } from '../api/binanceOrderflow.js';

vi.mock("../api/aggregatedFunding.js", () => ({ fetchAggregatedFunding: vi.fn(() => new Promise(() => {})) }));
vi.mock("../api/binanceOrderflow.js", () => ({ fetchBinanceOrderflow: vi.fn(({ symbol }) => symbol === "ETHUSDT" ? new Promise(() => {}) : Promise.resolve({ symbol: "BTCUSDT", interval: "1h", candles: [{ time: 60000, closeTime: 3659999, open: 70000, close: 70010, high: 70020, low: 69990, volumeBase: 30, buyBase: 20, sellBase: 10, deltaBase: 10, tradeCount: 12 }], asOfMs: 60000 })) }));
vi.mock("echarts", () => {
  const init = vi.fn(() => ({ setOption: vi.fn(), on: vi.fn(), dispatchAction: vi.fn(), resize: vi.fn(), dispose: vi.fn(), isDisposed: () => false }));
  return { default: { init }, init };
});
afterEach(cleanup);
it("clears the previous market price immediately while the next market is still loading", async () => {
  render(<BinanceOrderflowChart />);
  await screen.findByText("70,010", { selector: 'p' });
  fireEvent.click(screen.getByRole("button", { name: "ETHUSDT" }));
  expect(screen.queryByText("70,010", { selector: 'p' })).toBeNull();
  expect(screen.getByTestId("binance-orderflow-chart").textContent).toContain("0 根 K 线");
});
it('immediately restores a visited period while independently refreshing its current data', async () => {
  let hourlyCalls = 0;
  fetchBinanceOrderflow.mockImplementation(({ interval }) => interval === '5m' ? Promise.resolve({ symbol: 'BTCUSDT', interval: '5m', candles: [{ time: 60000, closeTime: 359999, open: 60010, close: 60020, high: 60030, low: 60000, volumeBase: 30, buyBase: 20, sellBase: 10, deltaBase: 10 }], asOfMs: Date.now() }) : ++hourlyCalls === 1 ? Promise.resolve({ symbol: 'BTCUSDT', interval: '1h', candles: [{ time: 60000, closeTime: 3659999, open: 70000, close: 70010, high: 70020, low: 69990, volumeBase: 30, buyBase: 20, sellBase: 10, deltaBase: 10 }], asOfMs: Date.now() }) : new Promise(() => {}));
  render(<BinanceOrderflowChart />);
  await screen.findByText('70,010', { selector: 'p' });
  fireEvent.click(screen.getByRole('button', { name: '5 分钟' }));
  expect(screen.queryByText('70,010', { selector: 'p' })).toBeNull();
  await screen.findByText('60,020', { selector: 'p' });
  fireEvent.click(screen.getByRole('button', { name: '1 小时' }));
  expect(screen.getByText('70,010', { selector: 'p' })).toBeTruthy();
  expect(screen.getByTestId('orderflow-live-status').textContent).toContain('缓存K线');
  expect(hourlyCalls).toBe(2);
});
it('retains the cached history window after the fresh short response arrives', async () => {
  const candle = (time, close) => ({ time, closeTime: time + 59999, open: close, high: close + 10, low: close - 10, close, volumeBase: 30, buyBase: 20, sellBase: 10, deltaBase: 10 });
  let hourlyCalls = 0, finishRefresh;
  fetchBinanceOrderflow.mockImplementation(({ interval }) => {
    if (interval === '5m') return Promise.resolve({ symbol: 'BTCUSDT', interval, candles: [candle(60000, 60020)], asOfMs: 1000 });
    if (++hourlyCalls === 1) return Promise.resolve({ symbol: 'BTCUSDT', interval, candles: [candle(60000, 70000), candle(120000, 70010)], asOfMs: 1000 });
    return new Promise((resolve) => { finishRefresh = resolve; });
  });
  render(<BinanceOrderflowChart />);
  await screen.findByText('70,010', { selector: 'p' });
  fireEvent.click(screen.getByRole('button', { name: '5 分钟' }));
  await screen.findByText('60,020', { selector: 'p' });
  fireEvent.click(screen.getByRole('button', { name: '1 小时' }));
  await act(async () => finishRefresh({ symbol: 'BTCUSDT', interval: '1h', candles: [candle(120000, 70011)], asOfMs: 2000 }));
  await screen.findByText('70,011', { selector: 'p' });
  expect(screen.getByTestId('binance-orderflow-chart').textContent).toContain('2 根 K 线');
});
