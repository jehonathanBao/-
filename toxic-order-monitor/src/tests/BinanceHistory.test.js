import { afterEach, describe, expect, it, vi } from 'vitest';
const row = (time, price = 10) => [time, price, price + 2, price - 1, price + 1, 7, 70, 3, 4, 40];
afterEach(() => { vi.unstubAllGlobals(); vi.resetModules(); });
describe('server Binance archive', () => {
  it('does not download unrelated months when one month satisfies the cursor', async () => {
    const months = ['2019-09', '2019-10', '2019-11', '2019-12'].map((month, i) => ({ month, file: `BTCUSDT/1d/${month}.json.gz`, count: 1, firstTime: (i + 1) * 86400000, lastTime: (i + 1) * 86400000 }));
    const fetch = vi.fn(async (url) => ({ ok: true, json: async () => /manifest\.json(?:\.gz)?$/.test(url) ? { version: 1, source: 'binance_usdm', symbols: { BTCUSDT: { intervals: { '1d': { stepMs: 86400000, firstTime: 86400000, lastTime: 4 * 86400000, months } } } } } : [row(4 * 86400000)] }));
    vi.stubGlobal('fetch', fetch);
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    await fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1d', endTime: 4 * 86400000, limit: 1 });
    expect(fetch).toHaveBeenCalledTimes(2);
  });
  function pagedFixture() {
    const sourceSha256 = 'a'.repeat(64), checksum = 'b'.repeat(64);
    const prefix = 'BTCUSDT/1m/2019-09';
    const pages = [1, 2].map((value, i) => ({ file: `${prefix}.p00${i}.json.gz`, count: i ? 1 : 2, firstTime: (i ? 3 : 1) * 60000, lastTime: (i ? 3 : 2) * 60000, sha256: checksum }));
    const entry = { month: '2019-09', file: prefix + '.json.gz', count: 3, firstTime: 60000, lastTime: 180000, sha256: sourceSha256, pageIndex: { file: prefix + '.pages.json.gz', count: 2, sha256: checksum } };
    const index = { version: 1, symbol: 'BTCUSDT', interval: '1m', month: '2019-09', count: 3, pageSize: 2, sourceSha256, pages };
    const files = { 'manifest.json': { version: 1, source: 'binance_usdm', symbols: { BTCUSDT: { intervals: { '1m': { stepMs: 60000, firstTime: 60000, lastTime: 180000, months: [entry] } } } } }, [entry.pageIndex.file]: index, [pages[0].file]: [row(60000), row(120000)], [pages[1].file]: [row(180000)] };
    const fetch = vi.fn(async (url) => ({ ok: true, json: async () => files[url.includes('/manifest.json.gz') ? 'manifest.json' : url.replace('/history/binance/', '').split('?')[0]] }));
    vi.stubGlobal('fetch', fetch);
    return { fetch, index };
  }
  it('reads only bounded pages across a page boundary and keeps canonical Delta', async () => {
    const { fetch } = pagedFixture();
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    const next = await fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1m', endTime: 180000, limit: 2 });
    expect(next.candles.map((c) => c.time)).toEqual([120000, 180000]);
    expect(next.candles[0].deltaBase).toBe(1);
    expect(fetch).toHaveBeenCalledTimes(4);
    expect(fetch.mock.calls.some(([url]) => url.includes('2019-09.json.gz'))).toBe(false);
  });
  it('shares concurrent page downloads and reuses parsed page data', async () => {
    const { fetch } = pagedFixture();
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    const request = { symbol: 'BTCUSDT', interval: '1m', endTime: 180000, limit: 1 };
    const results = await Promise.all([fetchArchiveHistory(request), fetchArchiveHistory(request)]);
    expect(results.every((r) => r.candles.length === 1)).toBe(true);
    await fetchArchiveHistory(request);
    expect(fetch).toHaveBeenCalledTimes(3);
    expect(fetch.mock.calls[0][0]).toBe('/history/binance/BTCUSDT/1m/manifest.json.gz');
  });
  it('rejects a page index that attempts to escape its market and month', async () => {
    const { index, fetch } = pagedFixture();
    index.pages[0].file = '../private.json.gz';
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    await expect(fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1m', endTime: 180000, limit: 1 })).rejects.toThrow(/分页/);
    expect(fetch).toHaveBeenCalledTimes(2);
  });
  it('loads the complete daily overview in one file and retries a transient HTTP failure', async () => {
    const rows = [row(86400000), row(172800000)];
    const overview = { month: 'all', file: 'BTCUSDT/1d/all.json.gz', count: 2, firstTime: 86400000, lastTime: 172800000 };
    let attempts = 0;
    const fetch = vi.fn(async (url) => {
      if (/manifest\.json(?:\.gz)?$/.test(url)) return { ok: true, json: async () => ({ version: 1, source: 'binance_usdm', symbols: { BTCUSDT: { intervals: { '1d': { ...overview, stepMs: 86400000, months: [], overview } } } } }) };
      if (++attempts === 1) return { ok: false, status: 502 };
      return { ok: true, json: async () => rows };
    });
    vi.stubGlobal('fetch', fetch);
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    const next = await fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1d', endTime: 172800000, limit: 10000 });
    expect(next.candles).toHaveLength(2);
    expect(attempts).toBe(2);
    expect(fetch).toHaveBeenCalledTimes(3);
  });
  it('loads older months across a boundary and keeps Binance taker Delta', async () => {
    const files = { 'manifest.json': { version: 1, source: 'binance_usdm', status: 'complete', symbols: { BTCUSDT: { intervals: { '1d': { stepMs: 86400000, firstTime: 86400000, lastTime: 3 * 86400000, months: [{ month: '2019-09', file: 'BTCUSDT/1d/2019-09.json.gz', count: 2, firstTime: 86400000, lastTime: 2 * 86400000 }, { month: '2019-10', file: 'BTCUSDT/1d/2019-10.json.gz', count: 1, firstTime: 3 * 86400000, lastTime: 3 * 86400000 }] } } } } }, 'BTCUSDT/1d/2019-09.json.gz': [row(86400000), row(2 * 86400000)], 'BTCUSDT/1d/2019-10.json.gz': [row(3 * 86400000)] };
    vi.stubGlobal('fetch', vi.fn(async (url) => ({ ok: true, json: async () => files[url.includes('/manifest.json.gz') ? 'manifest.json' : url.replace('/history/binance/', '')] })));
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    const result = await fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1d', endTime: 3 * 86400000, limit: 2 });
    expect(result.candles.map((c) => c.time)).toEqual([2 * 86400000, 3 * 86400000]);
    expect(result.candles[0].deltaBase).toBe(1);
    expect(result.candles[0].vpin).toBe(null);
    expect(result.readOnly).toBe(true);
  });
  it('rolls off newer offscreen rows instead of preventing access to older history', async () => {
    const { rollHistoryWindow } = await import('../api/binanceHistory.js');
    const identity = { symbol: 'BTCUSDT', interval: '1m' };
    const result = rollHistoryWindow({ ...identity, candles: [{ time: 2 }, { time: 3 }, { time: 4 }] }, { ...identity, candles: [{ time: 1 }, { time: 2, close: 99 }] }, 3);
    expect(result.rolled).toBe(true);
    expect(result.payload.candles).toEqual([{ time: 1 }, { time: 2 }, { time: 3 }]);
  });
  it('rejects unsafe markets, bounds and unreadable archives without returning a fabricated origin', async () => {
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false })));
    const { fetchArchiveHistory } = await import('../api/binanceHistory.js');
    await expect(fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1m', limit: 10001 })).rejects.toThrow('历史请求无效');
    await expect(fetchArchiveHistory({ symbol: 'BTCUSDT', interval: '1m' })).rejects.toThrow('暂不可用');
  });
});
