import { afterEach, expect, it, vi } from 'vitest';

const capture = vi.hoisted(() => ({ options: null, events: new Map(), chart: null, polling: null, deltaPayload: vi.fn() }));
vi.mock('@luxalgo/vela/workspace', () => ({ VelaWorkspace: class {
  constructor(_target, options) {
    capture.options = options;
    capture.chart = { market: { symbol: 'BTCUSDT', timeframe: '60' },
      ready: () => Promise.resolve(), on: (name, listener) => { capture.events.set(name, listener); return () => {}; },
      setMarket: vi.fn(async () => {}), setVisibleRange: vi.fn(), setVisibleRangePreset: vi.fn(), marks: { set: vi.fn() } };
    this.active = { chart: capture.chart, instances: [{ type: 'monitor-binance-delta' }], addNative: vi.fn(), setSymbol: vi.fn(), setTimeframe: vi.fn() };
  }
} }));
vi.mock('../../vela-chart/src/monitor-renderer', () => ({ MonitorRenderer: class {}, fullVisibleRange: () => ({ from: 3600000, to: 7200000 }) }));
vi.mock('../../vela-chart/src/zh', () => ({ installI18n() {} }));
vi.mock('../../vela-chart/src/wtt-native', () => ({ registerWttNative() {} }));
vi.mock('../../vela-chart/src/fx-channel-native', () => ({ registerFxNative() {} }));
vi.mock('../../vela-chart/src/obv-native', () => ({ registerObvNative() {} }));
vi.mock('../../vela-chart/src/delta-native', () => ({ registerDeltaNative() {}, setDeltaPayload: capture.deltaPayload, DELTA_NATIVE_TYPE: 'monitor-binance-delta' }));
let listeners = [];
afterEach(() => {
  for (const [name, listener] of listeners) window.removeEventListener(name, listener);
  listeners = []; capture.events.clear(); vi.restoreAllMocks(); vi.useRealTimers();
});
async function boot() {
  vi.useFakeTimers(); vi.resetModules();
  capture.polling = vi.spyOn(globalThis, 'setInterval');
  const add = window.addEventListener.bind(window);
  vi.spyOn(window, 'addEventListener').mockImplementation((name, listener, ...args) => { listeners.push([name, listener]); add(name, listener, ...args); });
  const notify = vi.spyOn(window.parent, 'postMessage');
  await import('../../vela-chart/src/main.ts');
  return notify;
}

it('routes the native market picker to the parent before fetching and only lists supported periods', async () => {
  const notify = await boot();
  expect(capture.options.timeframes).toEqual(['1', '5', '15', '30', '60', '240', 'D']);
  expect(capture.events.has('load:start')).toBe(true);
  capture.events.get('load:start')({ symbol: 'BTCUSDT', timeframe: '1', firstLoad: false });
  expect(notify).toHaveBeenLastCalledWith(expect.objectContaining({ type: 'vela:market', symbol: 'BTCUSDT', interval: '1m' }), window.location.origin);
});
it('changes identity and depth atomically for a host-selected market', async () => {
  await boot();
  window.dispatchEvent(new MessageEvent('message', { origin: window.location.origin, source: window.parent,
    data: { type: 'monitor:data', symbol: 'ETHUSDT', interval: '5m', payload: null } }));
  expect(capture.chart.setMarket).toHaveBeenCalledOnce();
  expect(capture.chart.setMarket).toHaveBeenCalledWith({ symbol: 'ETHUSDT', timeframe: '5', bars: 150 });
});
it('uses viewport events instead of continuously polling the renderer', async () => {
  await boot();
  expect(capture.events.has('viewport:changed')).toBe(true);
  expect(capture.polling.mock.calls.length).toBe(0);
});
it('clears native Delta labels on both supported periods while the shared hide flag is set', async () => {
  await boot();
  for (const interval of ['4h', '1h', '4h']) {
    const payload = { symbol: 'BTCUSDT', interval, candles: [] };
    const send = deltaVisible => window.dispatchEvent(new MessageEvent('message', { origin: window.location.origin, source: window.parent,
      data: { type: 'monitor:data', symbol: 'BTCUSDT', interval, payload, deltaVisible } }));
    send(false); expect(capture.deltaPayload).toHaveBeenLastCalledWith(null);
    send(true); expect(capture.deltaPayload).toHaveBeenLastCalledWith(payload);
  }
});
it('never declares an old chart load to be the current market', async () => {
  const notify = await boot(); notify.mockClear();
  capture.events.get('load:end')({ symbol: 'ETHUSDT', timeframe: '5', bars: 150 });
  expect(notify.mock.calls.length).toBe(0);
});

it('fulfills an outstanding initial backfill from a late bulk snapshot and cancels its redundant transport', async () => {
  const notify = await boot();
  const make = (hour) => ({ time: hour * 3600000, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 });
  const send = (candles) => window.dispatchEvent(new MessageEvent('message', { origin: window.location.origin, source: window.parent,
    data: { type: 'monitor:data', symbol: 'BTCUSDT', interval: '1h', payload: { symbol: 'BTCUSDT', interval: '1h', candles } } }));
  send([make(149), make(150), make(151)]);
  const provider = capture.options.providers.monitor();
  const pending = provider.getBars('BTCUSDT', '60', { to: 149 * 3600000, limit: 148 });
  send(Array.from({ length: 150 }, (_, i) => make(i + 2)));
  const rows = await pending;
  expect(rows).toHaveLength(147);
  expect(rows.at(-1).time).toBe(148 * 3600000);
  expect(notify.mock.calls.some(([message]) => message.type === 'vela:history-cancel')).toBe(true);
});

it('rejects an unsolicited secondary series without parking the primary chart', async () => {
  await boot();
  let result;
  capture.options.providers.monitor().getBars('ETHUSDT', '60', {}).then((rows) => { result = rows; }).catch(() => {});
  await Promise.resolve();
  expect(result).toEqual([]);
});

it('issues a fresh provider request when an unchanged history target failed previously', async () => {
  const notify = await boot();
  const send = (data) => window.dispatchEvent(new MessageEvent('message', { origin: window.location.origin, source: window.parent, data }));
  const market = { symbol: 'BTCUSDT', interval: '1h' };
  send({ type: 'monitor:data', ...market, payload: { ...market, candles: Array.from({ length: 150 }, (_, i) => ({ time: (i + 1) * 3600000, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 })) } });
  let configuredDepth = 150;
  // Pinned Vela stores depth before detached history loading, and skips identical targets.
  capture.chart.setMarket.mockImplementation(async ({ bars: target }) => {
    if (target === configuredDepth) return;
    const extend = target > configuredDepth;
    configuredDepth = target;
    if (extend) void capture.options.providers.monitor().getBars('BTCUSDT', '60', { to: 3600000, limit: 500 }).catch(() => {});
  });
  send({ type: 'monitor:older', ...market });
  await vi.advanceTimersByTimeAsync(0);
  const first = notify.mock.calls.map(([data]) => data).find((data) => data.type === 'vela:history');
  expect(first).toBeDefined();
  send({ type: 'monitor:history', ...market, id: first.id, error: true });
  await vi.advanceTimersByTimeAsync(0);
  send({ type: 'monitor:older', ...market });
  await vi.advanceTimersByTimeAsync(0);
  const requests = notify.mock.calls.map(([data]) => data).filter((data) => data.type === 'vela:history');
  expect(requests).toHaveLength(2);
  expect(requests[1].id).not.toBe(first.id);
  send({ type: 'monitor:history', ...market, id: requests[1].id, error: true });
});
