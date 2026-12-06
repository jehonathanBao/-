import { afterEach, expect, it, vi } from 'vitest';
import { readHistoryJson } from '../api/historyJsonReader.js';
afterEach(() => { vi.unstubAllGlobals(); });
it('keeps a shared transport alive for a remaining consumer after one market cancels', async () => {
  let finish, transport;
  const fetch = vi.fn((_url, options) => { transport = options.signal; return new Promise((resolve) => { finish = resolve; }); });
  vi.stubGlobal('fetch', fetch);
  const first = new AbortController(), second = new AbortController();
  const a = readHistoryJson('shared-fixture.json', first.signal).catch((error) => error);
  const b = readHistoryJson('shared-fixture.json', second.signal);
  first.abort();
  expect((await a).code).toBe('ERR_CANCELED');
  expect(transport.aborted).toBe(false);
  finish({ ok: true, json: async () => ({ candles: [1, 2] }) });
  expect(await b).toEqual({ candles: [1, 2] });
  expect(fetch).toHaveBeenCalledTimes(1);
});
it('aborts the actual last-consumer transport and allows a fresh read immediately', async () => {
  const transports = [];
  vi.stubGlobal('fetch', vi.fn((_url, options) => {
    transports.push(options.signal);
    return new Promise((_resolve, reject) => { options.signal.addEventListener('abort', () => reject(new Error('aborted')), { once: true }); });
  }));
  const first = new AbortController();
  const a = readHistoryJson('cancel-fixture.json', first.signal).catch((error) => error);
  first.abort();
  expect((await a).code).toBe('ERR_CANCELED');
  expect(transports[0].aborted).toBe(true);
  const second = new AbortController();
  const b = readHistoryJson('cancel-fixture.json', second.signal).catch((error) => error);
  expect(transports).toHaveLength(2);
  second.abort(); await b;
});
