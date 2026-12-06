import { expect, it } from 'vitest';
import { fundingRefreshStart, mergeFundingRefresh } from '../charts/fundingWindow.js';
const HOUR = 3600000;
it('refreshes three aligned buckets after the complete history was loaded', () => {
  expect(fundingRefreshStart(0, 650 * HOUR - 1, '1h')).toBe(647 * HOUR);
  expect(fundingRefreshStart(649 * HOUR, 650 * HOUR - 1, '1h')).toBe(649 * HOUR);
});
it('retains old history while replacing the entire refreshed window, including gaps and nulls', () => {
  const old = { symbol: 'BTCUSDT', interval: '1h', points: [0, 1, 2, 3].map(time => ({ time, close: 1 })) };
  const next = { symbol: 'BTCUSDT', interval: '1h', status: 'partial', sourceAsOfMs: 9, points: [{ time: 2, close: null }, { time: 3, close: 0 }] };
  expect(mergeFundingRefresh(old, next, 1, 3)).toEqual({ ...next, points: [{ time: 0, close: 1 }, ...next.points] });
});
it('never merges data from a different market identity', () => {
  const next = { symbol: 'ETHUSDT', interval: '1m', points: [] };
  expect(mergeFundingRefresh({ symbol: 'BTCUSDT', interval: '1h', points: [{ time: 0 }] }, next, 1, 3)).toBe(next);
});
