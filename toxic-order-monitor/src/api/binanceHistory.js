import { isMarket } from '../charts/velaProtocol.js';
import { readHistoryJson as readJson, historyCancelled } from './historyJsonReader.js';

export const HISTORY_WINDOW = 10000;
const cache = new Map();
const indexCache = new Map();
let cachedRows = 0;
const manifests = new Map();
export async function getHistoryManifest(market, { signal } = {}) {
  if (signal?.aborted) throw historyCancelled();
  if (market && !isMarket(market)) throw new Error('历史请求无效');
  const key = market ? `${market.symbol}/${market.interval}` : 'all';
  const entry = manifests.get(key);
  if (!entry || Date.now() - entry.at > 60000) {
    const value = await readJson(market ? key + '/manifest.json.gz' : 'manifest.json', signal);
    if (value?.version !== 1 || value.source !== 'binance_usdm' || !value.symbols) throw new Error('历史清单无效');
    if (market && !value.symbols[market.symbol]?.intervals?.[market.interval]) throw new Error('历史清单身份无效');
    manifests.set(key, { at: Date.now(), value });
    return value;
  }
  return entry.value;
}
function parseRows(rows, step, entry) {
  if (!Array.isArray(rows) || rows.length !== entry.count || rows.length > 50000) throw new Error('历史文件条数无效');
  let previous = 0;
  return rows.map((row) => {
    if (!Array.isArray(row) || row.length !== 10 || !row.every(Number.isFinite)) throw new Error('历史K线格式无效');
    const [time, open, high, low, close, volumeBase, volumeQuote, tradeCount, buyBase, buyQuote] = row;
    if (!Number.isSafeInteger(time) || time <= previous || time % step !== 0 || low <= 0 || low > Math.min(open, close) || high < Math.max(open, close) || volumeBase < 0 || buyBase < 0 || buyBase > volumeBase + 1e-7) throw new Error('历史K线数值无效');
    previous = time;
    const sellBase = volumeBase - buyBase, sellQuote = volumeQuote - buyQuote;
    return { time, closeTime: time + step - 1, open, high, low, close, volumeBase, volumeQuote, tradeCount, buyBase, buyQuote, sellBase, sellQuote, deltaBase: buyBase - sellBase, deltaQuote: buyQuote - sellQuote, deltaPct: volumeBase > 0 ? (2 * buyBase - volumeBase) / volumeBase * 100 : 0, closed: true, vpin: null, tofAlert: false };
  });
}
async function readRows(expected, info, entry, signal) {
  const key = expected + ':' + (entry.sha256 || '');
  if (cache.has(key)) { const value = cache.get(key); cache.delete(key); cache.set(key, value); return value; }
    const rows = parseRows(await readJson(expected + (entry.sha256 ? '?v=' + entry.sha256 : ''), signal, entry.month === 'all' ? 30000 : 6000), info.stepMs, entry);
    if (rows[0]?.time !== entry.firstTime || rows.at(-1)?.time !== entry.lastTime) throw new Error('历史文件时间边界无效');
    if (cache.has(key)) return cache.get(key);
    if (rows.length <= 20000) {
      cache.set(key, rows); cachedRows += rows.length;
      while (cache.size > 32 || cachedRows > 20000) { const oldest = cache.keys().next().value; cachedRows -= cache.get(oldest).length; cache.delete(oldest); }
    }
    return rows;
}
async function readMonth(symbol, interval, info, entry, signal) {
  const expected = `${symbol}/${interval}/${entry.month}.json.gz`;
  if (!/^(\d{4}-\d{2}|all)$/.test(entry.month) || entry.file !== expected || (entry.month === 'all' && interval !== '1d')) throw new Error('历史文件路径无效');
  return readRows(expected, info, entry, signal);
}
async function readPagedMonth(symbol, interval, info, entry, endTime, limit, signal) {
  const prefix = `${symbol}/${interval}/${entry.month}`;
  const metadata = entry.pageIndex, checksum = /^[a-f0-9]{64}$/;
  if (!/^\d{4}-\d{2}$/.test(entry.month) || metadata.file !== prefix + '.pages.json.gz' || !checksum.test(metadata.sha256)) throw new Error('历史分页索引路径无效');
  const key = metadata.file + ':' + metadata.sha256;
  if (!indexCache.has(key)) {
    const value = await readJson(metadata.file + '?v=' + metadata.sha256, signal);
      if (value?.version !== 1 || value.symbol !== symbol || value.interval !== interval || value.month !== entry.month || value.sourceSha256 !== entry.sha256 || value.count !== entry.count || !Number.isInteger(value.pageSize) || value.pageSize < 1 || value.pageSize > 500 || !Array.isArray(value.pages) || value.pages.length !== metadata.count || !value.pages.length || value.pages.length > 1000) throw new Error('历史分页索引无效');
      let count = 0, previous = 0;
      value.pages.forEach((page, index) => {
        if (page.file !== `${prefix}.p${String(index).padStart(3, '0')}.json.gz` || !checksum.test(page.sha256) || !Number.isInteger(page.count) || page.count < 1 || page.count > value.pageSize || !Number.isSafeInteger(page.firstTime) || !Number.isSafeInteger(page.lastTime) || page.firstTime <= previous || page.lastTime < page.firstTime || page.firstTime % info.stepMs !== 0 || page.lastTime % info.stepMs !== 0) throw new Error('历史分页路径或边界无效');
        count += page.count; previous = page.lastTime;
      });
      if (count !== entry.count || value.pages[0].firstTime !== entry.firstTime || value.pages.at(-1).lastTime !== entry.lastTime) throw new Error('历史分页覆盖无效');
      indexCache.set(key, value.pages);
      while (indexCache.size > 16) indexCache.delete(indexCache.keys().next().value);
  }
  const pages = [...indexCache.get(key)].filter((page) => page.firstTime <= endTime).reverse();
  let candles = [], offset = 0;
  while (offset < pages.length && candles.length < limit) {
    const batch = []; let estimated = 0;
    while (offset < pages.length && batch.length < 2 && estimated < limit - candles.length) {
      const page = pages[offset++]; batch.push(page);
      estimated += Math.min(page.count, Math.floor((endTime - page.firstTime) / info.stepMs) + 1);
    }
    const values = await Promise.all(batch.map((page) => readRows(page.file, info, page, signal)));
    for (const rows of values) candles = rows.filter((row) => row.time <= endTime).concat(candles);
  }
  return candles.slice(-limit);
}
export async function fetchArchiveHistory({ signal, timeoutMs = 8000, ...query }) {
  if (signal?.aborted) throw historyCancelled();
  const controller = new AbortController(), abort = () => controller.abort();
  signal?.addEventListener('abort', abort, { once: true });
  const timer = setTimeout(abort, Math.max(100, Math.min(30000, timeoutMs)));
  try {
    const value = await readArchiveHistory(query, controller.signal);
    if (controller.signal.aborted) throw historyCancelled();
    return value;
  } finally { controller.abort(); clearTimeout(timer); signal?.removeEventListener('abort', abort); }
}
async function readArchiveHistory({ symbol, interval, endTime = Date.now(), limit = 500 }, signal) {
  if (!isMarket({ symbol, interval }) || !Number.isSafeInteger(endTime) || !Number.isInteger(limit) || limit < 1 || limit > HISTORY_WINDOW) throw new Error('历史请求无效');
  const manifest = await getHistoryManifest({ symbol, interval }, { signal });
  const info = manifest.symbols[symbol]?.intervals?.[interval];
  if (!info || !Array.isArray(info.months) || !Number.isFinite(info.stepMs) || info.stepMs <= 0) throw new Error('该周期历史归档尚未就绪');
  if (endTime > info.lastTime + info.stepMs) throw new Error('最新区间使用实时数据接口补齐');
  let candles = [];
  if (info.overview && limit >= info.count && endTime >= info.lastTime) {
    candles = await readMonth(symbol, interval, info, info.overview, signal);
    if (candles.length !== info.count) throw new Error('全历史条数与清单不符');
    return { symbol, interval, candles, exchange: 'binance', market: 'usdt_perpetual', source: 'binance_usdm_server_archive', readOnly: true, asOfMs: Date.now(), archiveFirstTime: info.firstTime, archiveLastTime: info.lastTime, archiveStatus: manifest.status };
  }
  const months = [...info.months].filter((entry) => entry.firstTime <= endTime).sort((a, b) => b.firstTime - a.firstTime);
  let offset = 0;
  while (offset < months.length && candles.length < limit) {
    const batch = [], remaining = limit - candles.length; let estimated = 0;
    while (offset < months.length && batch.length < 4 && estimated < remaining) {
      const entry = months[offset++]; batch.push(entry);
      estimated += Math.min(entry.count, Math.floor((endTime - entry.firstTime) / info.stepMs) + 1);
    }
    const values = await Promise.all(batch.map((entry) => entry.pageIndex?.count > 1
      ? readPagedMonth(symbol, interval, info, entry, endTime, remaining, signal)
      : readMonth(symbol, interval, info, entry, signal)));
    for (const rows of values) candles = rows.filter((row) => row.time <= endTime).concat(candles);
  }
  candles = candles.slice(-limit);
  return { symbol, interval, candles, exchange: 'binance', market: 'usdt_perpetual', source: 'binance_usdm_server_archive', readOnly: true, asOfMs: Date.now(), archiveFirstTime: info.firstTime, archiveLastTime: info.lastTime, archiveStatus: manifest.status };
}

// Continue through the complete server history using a bounded browser window.
export function rollHistoryWindow(current, history, max = HISTORY_WINDOW) {
  if (!current || current.symbol !== history?.symbol || current.interval !== history?.interval) return { payload: current, rolled: false };
  const rows = new Map((history.candles || []).map((row) => [row.time, row]));
  for (const row of current.candles || []) rows.set(row.time, row);
  const candles = [...rows.values()].sort((a, b) => a.time - b.time);
  return { payload: { ...current, candles: candles.slice(0, max) }, rolled: candles.length > max };
}
