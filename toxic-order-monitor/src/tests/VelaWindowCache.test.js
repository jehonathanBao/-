import { expect, it, vi } from 'vitest';
import { createMarketWindowCache } from '../charts/marketWindowCache.js';

it('keeps bounded windows isolated by symbol and interval, with a stable preview identity', () => {
  const cache = createMarketWindowCache({ maxEntries: 2, maxCandles: 2 });
  cache.remember({ symbol: 'BTCUSDT', interval: '1h', candles: [{ time: 1 }, { time: 2 }, { time: 3 }] });
  const preview = cache.read('BTCUSDT', '1h');
  expect(preview.candles.map((c) => c.time)).toEqual([2, 3]);
  expect(preview.cachedPreview).toBe(true);
  expect(cache.read('BTCUSDT', '1h')).toBe(preview);
  expect(cache.read('ETHUSDT', '1h')).toBeNull();
  cache.remember({ symbol: 'BTCUSDT', interval: '5m', candles: [{ time: 4 }] });
  cache.read('BTCUSDT', '1h');
  cache.remember({ symbol: 'ETHUSDT', interval: '1h', candles: [{ time: 5 }] });
  expect(cache.read('BTCUSDT', '5m')).toBeNull();
});

it('expires stale previews and never refreshes their age from a preview', () => {
  let now = 100;
  const cache = createMarketWindowCache({ ttlMs: 10, now: () => now });
  cache.remember({ symbol: 'BTCUSDT', interval: '1h', candles: [{ time: 1 }] });
  now = 109;
  cache.remember(cache.read('BTCUSDT', '1h'));
  now = 111;
  expect(cache.read('BTCUSDT', '1h')).toBeNull();
});

const makeSnapshot = (time = 1000000) => ({ symbol: 'BTCUSDT', interval: '1h', source: 'binance_monitor_flow_with_futures_kline', asOfMs: time,
  candles: [{ time: 3600000, open: 10, high: 12, low: 9, close: 11, volumeBase: 2, buyBase: 1, sellBase: 1, deltaBase: 0, vpin: null }] });
function store() { const data = new Map(); return { getItem: (key) => data.get(key), setItem: vi.fn((key, value) => data.set(key, value)) }; }

it('restores a bounded public snapshot on a fresh page without calling it live', () => {
  const storage = store(), options = { storage, now: () => 1000000 };
  const first = createMarketWindowCache(options); first.remember(makeSnapshot());
  const next = createMarketWindowCache(options), preview = next.read('BTCUSDT', '1h');
  expect(preview?.cachedPreview).toBe(true);
  expect(preview.asOfMs).toBe(1000000);
  expect(preview.candles[0]).toMatchObject({ deltaBase: 0, vpin: null });
  expect(next.read('ETHUSDT', '1h')).toBeNull();
});

it('ignores malformed, expired, future and identity-mismatched stored previews', () => {
  const storage = store(); createMarketWindowCache({ storage, now: () => 1000000 }).remember(makeSnapshot());
  const key = storage.setItem.mock.calls[0][0], original = storage.getItem(key);
  for (const mutate of [v => { v.entries[0].snapshot.symbol = 'ETHUSDT'; }, v => { v.entries[0].at = 1; }, v => { v.entries[0].at = 2000000; }, v => { v.entries[0].snapshot.candles[0].high = 1; }]) {
    const value = JSON.parse(original); mutate(value); storage.setItem(key, JSON.stringify(value));
    expect(createMarketWindowCache({ storage, now: () => 1000000 }).read('BTCUSDT', '1h')).toBeNull();
  }
  storage.setItem(key, 'not json');
  expect(createMarketWindowCache({ storage, now: () => 1000000 }).read('BTCUSDT', '1h')).toBeNull();
});

it('throttles storage writes and caps persistent candles independently of memory', () => {
  let now = 1000000; const storage = store(), cache = createMarketWindowCache({ storage, now: () => now });
  const snapshot = makeSnapshot(); snapshot.candles = Array.from({ length: 1000 }, (_, i) => ({ ...snapshot.candles[0], time: (i + 1) * 3600000 }));
  cache.remember(snapshot); now += 1000; cache.remember({ ...snapshot, asOfMs: now });
  expect(storage.setItem).toHaveBeenCalledOnce();
  expect(cache.read('BTCUSDT', '1h').candles).toHaveLength(1000);
  expect(createMarketWindowCache({ storage, now: () => now }).read('BTCUSDT', '1h').candles).toHaveLength(150);
});

it('keeps the page usable when storage access is denied or full', () => {
  const cache = createMarketWindowCache({ storage: { getItem() { throw new Error('denied'); }, setItem() { throw new Error('full'); } }, now: () => 1000000 });
  expect(() => cache.remember(makeSnapshot())).not.toThrow();
  expect(cache.read('BTCUSDT', '1h').candles).toHaveLength(1);
});
