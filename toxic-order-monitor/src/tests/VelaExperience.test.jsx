import { afterEach, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import BinanceOrderflowChart, { buildVelaMarks, mergeBinanceOrderflowPayload } from '../components/BinanceOrderflowChart.jsx';
import { fetchBinanceOrderflow } from '../api/binanceOrderflow.js';

const observed = vi.hoisted(() => ({ props: null }));
const adapter = vi.hoisted(() => ({ init: vi.fn(() => ({ setOption() {}, on() {}, dispatchAction() {}, resize() {}, dispose() {}, isDisposed: () => false })) }));
vi.mock('../components/VelaPriceChart.jsx', () => ({ default: (props) => { observed.props = props; return null; } }));
vi.mock('../api/binanceOrderflow.js', () => ({ fetchBinanceOrderflow: vi.fn() }));
vi.mock('../api/aggregatedFunding.js', () => ({ fetchAggregatedFunding: vi.fn(() => new Promise(() => {})) }));
vi.mock('echarts', () => {
  const init = () => ({ setOption() {}, on() {}, dispatchAction() {}, resize() {}, dispose() {}, isDisposed: () => false });
  return { default: { init }, init };
});
vi.mock('../charts/orderflowEcharts.js', () => ({ init: adapter.init }));
const row = (time, close = 70000) => ({ time, closeTime: time + 3599999, open: close, high: close + 10, low: close - 10, close, volumeBase: 30, buyBase: 20, sellBase: 10, deltaBase: 10, vpin: null });
const payload = (candles, asOfMs) => ({ symbol: 'BTCUSDT', interval: '1h', candles, asOfMs });

afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.useRealTimers(); observed.props = null; });

it('keeps newer overlapping prices while adding missing history from a late bulk response', () => {
  const current = payload([row(7200000, 70050)], 200);
  const merged = mergeBinanceOrderflowPayload(current, payload([row(3600000), row(7200000, 70010)], 100), 10000);
  expect(merged.candles.map((c) => [c.time, c.close])).toEqual([[3600000, 70000], [7200000, 70050]]);
  expect(merged.asOfMs).toBe(200);
});

it('keeps the loaded chart when a refresh returns no candles', () => {
  const current = payload([row(3600000)], 100);
  expect(mergeBinanceOrderflowPayload(current, payload([], 200)).candles).toEqual(current.candles);
});

it('does not discard the first bulk window after the five-second live tick', async () => {
  vi.useFakeTimers();
  let finishBulk;
  fetchBinanceOrderflow.mockImplementation(({ limit }) => limit === 150
    ? new Promise((resolve) => { finishBulk = resolve; })
    : Promise.resolve(payload([row(7200000, 70050)], 200)));
  render(<BinanceOrderflowChart />);
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(screen.getByText('70,050')).toBeTruthy();
  await act(async () => { finishBulk(payload([row(3600000), row(7200000, 70010)], 100)); });
  expect(observed.props.payload.candles).toHaveLength(2);
  expect(observed.props.payload.candles.at(-1).close).toBe(70050);
});

it('does not format every candle date to generate sparse price anomaly marks', () => {
  const candles = Array.from({ length: 10000 }, (_, i) => row((i + 1) * 3600000));
  candles[50].vpinSpike = true;
  candles[9000].tofAlert = true;
  const format = vi.spyOn(Date.prototype, 'toLocaleString');
  const start = performance.now();
  const marks = buildVelaMarks(candles, 'BTCUSDT', '1h');
  console.info(JSON.stringify({ priceMarks10000Ms: Math.round((performance.now() - start) * 100) / 100, formattedDates: format.mock.calls.length }));
  expect(marks.map((m) => m.title)).toEqual(['VPIN', 'TOF']);
  expect(format.mock.calls.length).toBe(0);
});

it('keeps anomaly mark identity stable when only the age text updates', async () => {
  vi.useFakeTimers();
  fetchBinanceOrderflow.mockResolvedValue(payload([row(3600000)], 100));
  render(<BinanceOrderflowChart />);
  await act(async () => {});
  const marks = observed.props.marks;
  await act(async () => { await vi.advanceTimersByTimeAsync(1000); });
  expect(observed.props.marks).toBe(marks);
});

it('cancels both bulk and live requests when the chart unmounts', async () => {
  vi.useFakeTimers();
  const signals = [];
  fetchBinanceOrderflow.mockImplementation(({ signal }) => { signals.push(signal); return new Promise(() => {}); });
  const view = render(<BinanceOrderflowChart />);
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(signals).toHaveLength(2);
  view.unmount();
  expect(signals.map((signal) => signal?.aborted)).toEqual([true, true]);
});

it('starts the secondary charts only after a usable native price chart is shown', async () => {
  adapter.init.mockClear();
  fetchBinanceOrderflow.mockResolvedValue(payload([row(3600000)], 100));
  render(<BinanceOrderflowChart />);
  await act(async () => {});
  expect(adapter.init.mock.calls.length).toBe(0);
  expect(typeof observed.props.onReady).toBe('function');
  await act(async () => { observed.props.onReady(); });
  expect(adapter.init.mock.calls.length).toBe(1);
});

it('describes the one-hour and four-hour label filter and hides labels on other periods', async () => {
  fetchBinanceOrderflow.mockResolvedValue(payload([row(3600000)], 100));
  render(<BinanceOrderflowChart />);
  await act(async () => {});
  expect(screen.getByTestId('binance-orderflow-chart').textContent).toContain('K线买卖差标注：|Delta| > 1,000 BTC');
  fireEvent.click(screen.getByRole('button', { name: '4 小时' }));
  expect(screen.getByTestId('binance-orderflow-chart').textContent).toContain('K线买卖差标注：|Delta| > 1,000 BTC');
  fireEvent.click(screen.getByRole('button', { name: '1 分钟' }));
  expect(screen.getByTestId('binance-orderflow-chart').textContent).toContain('K线买卖差标注：当前周期隐藏（仅1h、4h显示）');
});

it('lets a slow live response finish instead of aborting and restarting it every tick', async () => {
  vi.useFakeTimers(); fetchBinanceOrderflow.mockClear();
  fetchBinanceOrderflow.mockImplementation(({ limit }) => limit === 150 ? Promise.resolve(payload([row(3600000)], 100)) : new Promise(() => {}));
  render(<BinanceOrderflowChart />);
  await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
  const live = fetchBinanceOrderflow.mock.calls.map(([query]) => query).filter((query) => query.limit === 3);
  expect(live).toHaveLength(1);
  expect(live[0].signal.aborted).toBe(false);
  fireEvent.click(screen.getByRole('button', { name: '1 分钟' }));
  expect(live[0].signal.aborted).toBe(true);
});
