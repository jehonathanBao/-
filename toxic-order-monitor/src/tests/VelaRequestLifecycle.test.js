import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import axios from 'axios';
import { fetchBinanceOrderflow, normalizeBinanceOrderflow } from '../api/binanceOrderflow.js';
vi.mock('axios', () => ({ default: { get: vi.fn() } }));
beforeEach(() => { axios.get.mockReset(); });
afterEach(() => { vi.useRealTimers(); delete window.__velaInitialMarket; });

it('does not start a transport for an already cancelled market request', async () => {
  const controller = new AbortController(); controller.abort();
  await expect(fetchBinanceOrderflow({ signal: controller.signal })).rejects.toMatchObject({ code: 'ERR_CANCELED' });
  expect(axios.get).not.toHaveBeenCalled();
});
it('aborts the actual transport immediately on market cancellation', async () => {
  const controller = new AbortController();
  let transport;
  axios.get.mockImplementation((_url, options) => { transport = options.signal; return new Promise(() => {}); });
  const result = fetchBinanceOrderflow({ signal: controller.signal }).catch((error) => error);
  controller.abort();
  expect(transport?.aborted).toBe(true);
  expect(await result).toMatchObject({ code: 'ERR_CANCELED' });
});
it('cancels timed-out Axios work instead of leaving a hidden request in flight', async () => {
  vi.useFakeTimers();
  let transport;
  axios.get.mockImplementation((_url, options) => { transport = options.signal; return new Promise(() => {}); });
  const result = fetchBinanceOrderflow().catch((error) => error);
  await vi.advanceTimersByTimeAsync(50);
  expect(await result).toBeInstanceOf(Error);
  expect(transport?.aborted).toBe(true);
});
it('does not interpret unavailable VPIN and TOF volume as observed zero', () => {
  const next = normalizeBinanceOrderflow({ candles: [{ vpin: null, vpinZscore: null, vpinPercentile: null, tofVolumeBtc: null }, { vpin: 0, tofVolumeBtc: 0 }] });
  expect(next.candles[0]).toMatchObject({ vpin: null, vpinZscore: null, vpinPercentile: null, tofVolumeBtc: null });
  expect(next.candles[1]).toMatchObject({ vpin: 0, tofVolumeBtc: 0 });
});

it('reuses the early public snapshot across a cancelled mount without launching a duplicate request', async () => {
  let finish;
  window.__velaInitialMarket = { symbol: 'BTCUSDT', interval: '1h', limit: 150, startedAt: Date.now(), done: false, promise: new Promise(resolve => { finish = resolve; }) };
  const controller = new AbortController();
  const first = fetchBinanceOrderflow({ symbol: 'BTCUSDT', interval: '1h', limit: 150, signal: controller.signal }).catch(error => error);
  controller.abort();
  const next = fetchBinanceOrderflow({ symbol: 'BTCUSDT', interval: '1h', limit: 150 });
  finish({ symbol: 'BTCUSDT', interval: '1h', candles: [{ time: 1, close: 10 }] });
  expect(await first).toMatchObject({ code: 'ERR_CANCELED' });
  expect((await next).candles[0].close).toBe(10);
  expect(axios.get).not.toHaveBeenCalled();
  expect(window.__velaInitialMarket.done).toBe(true);
});
