import { afterEach, expect, it, vi } from 'vitest';
import { act, cleanup, render } from '@testing-library/react';
import BinanceOrderflowChart from '../components/BinanceOrderflowChart.jsx';
import { fetchAggregatedFunding } from '../api/aggregatedFunding.js';
import { fetchBinanceOrderflow } from '../api/binanceOrderflow.js';
vi.mock('../components/VelaPriceChart.jsx', () => ({ default: () => null }));
vi.mock('../api/aggregatedFunding.js', () => ({ fetchAggregatedFunding: vi.fn() }));
vi.mock('../api/binanceOrderflow.js', () => ({ fetchBinanceOrderflow: vi.fn(async ({ symbol, interval }) => ({ symbol, interval, asOfMs: Date.now(), candles: [{ time: 3600000, closeTime: 7199999, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 }] })) }));
afterEach(() => { cleanup(); vi.useRealTimers(); });

it('allows a slow funding response to finish across poll ticks and polls again after completion', async () => {
  vi.useFakeTimers(); let finish;
  fetchAggregatedFunding.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  render(<BinanceOrderflowChart />);
  await act(async () => {});
  expect(fetchAggregatedFunding).toHaveBeenCalledOnce();
  await act(async () => { await vi.advanceTimersByTimeAsync(10000); });
  expect(fetchAggregatedFunding).toHaveBeenCalledOnce();
  const signal = fetchAggregatedFunding.mock.calls[0][0].signal;
  expect(signal.aborted).toBe(false);
  await act(async () => { finish({ symbol: 'BTCUSDT', interval: '1h', points: [], status: 'unavailable' }); });
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(fetchAggregatedFunding).toHaveBeenCalledTimes(2);
});

it('loads funding history once and refreshes only its last three buckets', async () => {
  vi.useFakeTimers();
  fetchBinanceOrderflow.mockResolvedValueOnce({ symbol: 'BTCUSDT', interval: '1h', candles: Array.from({ length: 150 }, (_, i) => ({ time: i * 3600000, closeTime: (i + 1) * 3600000 - 1, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 })) });
  fetchAggregatedFunding.mockReset().mockResolvedValue({ symbol: 'BTCUSDT', interval: '1h', points: [], status: 'unavailable', collectionStartedAtMs: 1 });
  render(<BinanceOrderflowChart />);
  await act(async () => {});
  expect(fetchAggregatedFunding.mock.calls[0][0]).toMatchObject({ startTime: 0, endTime: 150 * 3600000 - 1 });
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(fetchAggregatedFunding.mock.calls[1][0]).toMatchObject({ startTime: 147 * 3600000, endTime: 150 * 3600000 - 1 });
});

it('retries the complete funding window after the service initially has no history store', async () => {
  vi.useFakeTimers();
  fetchBinanceOrderflow.mockResolvedValueOnce({ symbol: 'BTCUSDT', interval: '1h', candles: Array.from({ length: 150 }, (_, i) => ({ time: i * 3600000, closeTime: (i + 1) * 3600000 - 1, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 })) });
  const empty = { symbol: 'BTCUSDT', interval: '1h', enabled: true, status: 'unavailable', points: [], collectionStartedAtMs: null };
  fetchAggregatedFunding.mockReset().mockResolvedValueOnce(empty).mockResolvedValue({ ...empty, collectionStartedAtMs: 1 });
  render(<BinanceOrderflowChart />);
  await act(async () => {});
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(fetchAggregatedFunding.mock.calls[1][0].startTime).toBe(0);
  await act(async () => { await vi.advanceTimersByTimeAsync(5000); });
  expect(fetchAggregatedFunding.mock.calls[2][0].startTime).toBe(147 * 3600000);
});
