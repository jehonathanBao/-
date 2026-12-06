import { isMarket, toVelaBars } from './velaProtocol.js';
import { normalizeBinanceOrderflow } from '../api/binanceOrderflow.js';

const STORAGE_KEY = 'monitor-public-candle-preview-v2';
const SOURCES = new Set(['binance_futures_kline', 'binance_monitor_flow_with_futures_kline', 'binance_futures_kline_public_fallback']);
export function browserMarketStorage() { try { return globalThis.localStorage; } catch { return null; } }

// Public prices only. A restored snapshot stays a preview until a fresh response arrives.
export function createMarketWindowCache({ maxEntries = 6, maxCandles = 1500, ttlMs = 300000, now = () => Date.now(), storage = null } = {}) {
  const entries = new Map();
  let lastWrite = -Infinity;
  const valid = (entry, key) => {
    const value = entry?.snapshot, at = now();
    return Number.isFinite(entry?.at) && at - entry.at <= ttlMs && entry.at <= at + 30000
      && isMarket(value) && key === `${value.symbol}:${value.interval}` && SOURCES.has(value.source)
      && Number.isFinite(value.asOfMs) && at - value.asOfMs <= ttlMs && value.asOfMs <= at + 30000
      && Array.isArray(value.candles) && value.candles.length > 0 && value.candles.length <= 150
      && toVelaBars(value, value).length === value.candles.length
      && value.candles.every((bar, i) => !i || value.candles[i - 1].time < bar.time);
  };
  try {
    const text = storage?.getItem(STORAGE_KEY);
    if (text && text.length <= 1000000) {
      const value = JSON.parse(text);
      if (value.version === 2 && Array.isArray(value.entries) && value.entries.length <= maxEntries) {
        for (const entry of value.entries) if (valid(entry, entry.key)) {
          entries.set(entry.key, { at: entry.at, snapshot: { ...normalizeBinanceOrderflow(entry.snapshot), cachedPreview: true } });
        }
      }
    }
  } catch { /* disabled, malformed or old storage: fetch normally */ }
  const persist = () => {
    if (!storage || now() - lastWrite < 15000) return;
    lastWrite = now();
    try {
      const saved = [...entries].map(([key, entry]) => {
        const snapshot = normalizeBinanceOrderflow({ ...entry.snapshot, candles: entry.snapshot.candles.slice(-150).map((bar) => ({ ...bar, tofReasons: [] })) });
        return { key, at: entry.at, snapshot };
      }).filter((entry) => valid(entry, entry.key));
      const text = JSON.stringify({ version: 2, entries: saved });
      if (text.length <= 1000000) storage.setItem(STORAGE_KEY, text);
    } catch { /* quota/private mode must not interrupt the live chart */ }
  };
  return {
    remember(payload) {
      if (!isMarket(payload) || payload.cachedPreview || !payload.candles?.length) return;
      const key = `${payload.symbol}:${payload.interval}`;
      entries.delete(key);
      entries.set(key, { at: now(), snapshot: { ...payload, candles: payload.candles.slice(-maxCandles), cachedPreview: true } });
      while (entries.size > maxEntries) entries.delete(entries.keys().next().value);
      persist();
    },
    read(symbol, interval) {
      const key = `${symbol}:${interval}`, entry = entries.get(key);
      if (!entry) return null;
      if (now() - entry.at > ttlMs) { entries.delete(key); return null; }
      entries.delete(key); entries.set(key, entry);
      return entry.snapshot;
    },
  };
}
