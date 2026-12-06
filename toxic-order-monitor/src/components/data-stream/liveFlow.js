const venues = new Set(['binance', 'bybit', 'okx', 'bitfinex']);
const finite = value => typeof value === 'number' && Number.isFinite(value);
const quantity = value => finite(value) && value >= 0;
const count = value => Number.isSafeInteger(value) && value >= 0;
const time = value => finite(value) && value > 0 && value <= 8.64e15;

export const liveRetryDelay = attempt => Math.min(15000, 1000 * 2 ** Math.min(4, Math.max(0, attempt)));
export function liveSocketUrl(symbol) {
  const protocol = window.location.protocol === 'https:' ? 'wss' : 'ws';
  return `${protocol}://${window.location.host}/ws/contract-flow?symbol=${symbol}`;
}

// Validate at receipt. Rejected future/old messages cannot become fresh later.
export function normalizeFlowMessage(raw, symbol, now, previousSequence = 0) {
  let value;
  try {
    if (typeof raw !== 'string' || raw.length > 32768) return null;
    value = JSON.parse(raw);
  } catch { return null; }
  if (!['BTC', 'ETH'].includes(symbol) || value?.type !== 'contract_flow' || value.symbol !== symbol || value.readOnly !== true
    || !Number.isSafeInteger(value.sequence) || value.sequence <= previousSequence || value.sequence <= 0
    || !time(value.generatedAtMs) || value.generatedAtMs > now + 1000 || now - value.generatedAtMs > 5000
    || !count(value.laggedEvents) || !['fresh', 'waiting', 'delayed', 'degraded'].includes(value.status)) return null;
  const batch = value.batch;
  if (!batch || !quantity(batch.buyVolume) || !quantity(batch.sellVolume) || !finite(batch.buyVolume + batch.sellVolume)
    || !count(batch.buyCount) || !count(batch.sellCount) || !Number.isSafeInteger(batch.buyCount + batch.sellCount)
    || (batch.buyVolume > 0) !== (batch.buyCount > 0) || (batch.sellVolume > 0) !== (batch.sellCount > 0)
    || !Array.isArray(batch.venues) || batch.venues.length > 4 || batch.venues.some(venue => !venues.has(venue))) return null;
  const hasTrades = batch.buyCount + batch.sellCount > 0;
  if (value.sourceTimeMs !== null && (!time(value.sourceTimeMs) || value.sourceTimeMs > now + 1000)) return null;
  if (hasTrades && (!time(value.sourceTimeMs) || now - value.sourceTimeMs > 5000 || !batch.venues.length)) return null;
  let window = null;
  if (value.window60s !== null) {
    const row = value.window60s;
    if (!row || row.symbol !== symbol || row.quantityUnit !== symbol || !quantity(row.buyVolume) || !quantity(row.sellVolume)
      || !finite(row.buyVolume + row.sellVolume) || !time(row.updatedAtMs) || row.updatedAtMs > now + 1000
      || now - row.updatedAtMs > 20000) return null;
    window = { symbol, quantityUnit: symbol, buyVolume: row.buyVolume, sellVolume: row.sellVolume, updatedAtMs: row.updatedAtMs };
  }
  const fresh = value.status === 'fresh' && time(value.sourceTimeMs) && now - value.sourceTimeMs <= 5000;
  return { sequence: value.sequence, sourceTime: value.sourceTimeMs, window, laggedEvents: value.laggedEvents, status: fresh ? 'fresh' : value.status === 'fresh' ? 'delayed' : value.status,
    flow: fresh && hasTrades ? { buy: batch.buyVolume, sell: batch.sellVolume, buyCount: batch.buyCount, sellCount: batch.sellCount, sourceTime: value.sourceTimeMs } : null };
}

export function mergeFlow(previous, next) {
  if (!next) return previous;
  if (!previous) return { ...next };
  const merged = { buy: previous.buy + next.buy, sell: previous.sell + next.sell, buyCount: previous.buyCount + next.buyCount,
    sellCount: previous.sellCount + next.sellCount, sourceTime: Math.max(previous.sourceTime, next.sourceTime) };
  return finite(merged.buy + merged.sell) && Number.isSafeInteger(merged.buyCount + merged.sellCount) ? merged : null;
}
