import { VelaWorkspace } from '@luxalgo/vela/workspace';
import { LazyPineEngine } from './lazy-pine-engine';
import { registerWttNative } from './wtt-native';
import { registerFxNative } from './fx-channel-native';
import { registerObvNative } from './obv-native';
import { installI18n } from './zh';
import { MonitorRenderer, fullVisibleRange } from './monitor-renderer';
import { registerDeltaNative, setDeltaPayload, DELTA_NATIVE_TYPE } from './delta-native';
import { TIMEFRAMES, INTERVAL_BY_TIMEFRAME, isMarket, isRange, toVelaBars, handleVelaRangeClick } from '../../src/charts/velaProtocol.js';
import './app.css';
import './embedded.css';

// Exact monitor perpetual candles; no spot, synthetic or execution APIs.
const params = new URLSearchParams(location.search);
let market = { symbol: params.get('symbol'), interval: params.get('interval') };
if (!isMarket(market)) market = { symbol: 'BTCUSDT', interval: '1h' };
let bars: ReturnType<typeof toVelaBars> = [];
const waiting = new Set<() => void>();
const subscribers = new Set<{ symbol: string; interval: string; callback: (bar: any) => void; lastTime: number }>();
const historyWaiters = new Map<string, { resolve: (value: any[]) => void; reject: (error: Error) => void; timer: ReturnType<typeof setTimeout>; endTime: number; limit: number }>();
let historySerial = 0;
let historyDepth = 150;
let historyExhausted = false;
let extending = false;
let historyFailed = false;
let marketEpoch = 0;
let historyGesture = false;
function extendHistory() {
  if (extending || historyWaiters.size || bars.length > 10000) return;
  const retry = historyFailed;
  extending = true; historyFailed = false; historyExhausted = false;
  historyDepth = Math.min(10500, bars.length + 500);
  const epoch = marketEpoch, depth = historyDepth, actualDepth = bars.length;
  // Vela retains a failed depth target. Reset only that retry, then extend again.
  const request = retry
    ? chart.setMarket({ bars: actualDepth }).then(() => { if (epoch === marketEpoch) return chart.setMarket({ bars: depth }); })
    : chart.setMarket({ bars: depth });
  void request.catch(() => { if (epoch === marketEpoch) historyFailed = true; })
    .finally(() => { if (epoch === marketEpoch) extending = false; });
}
function requestHistory(requested: any, endTime: number, limit: number): Promise<any[]> {
  const id = `history-${++historySerial}`;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { historyWaiters.delete(id); historyFailed = true; reject(new Error('History timeout')); }, 15000);
    historyWaiters.set(id, { resolve, reject, timer, endTime, limit });
    notify({ type: 'vela:history', ...requested, id, endTime: Math.floor(endTime), limit });
  });
}
const notify = (message: object) => parent.postMessage(message, location.origin);
const identity = (ticker: string, timeframe: string) => ({ symbol: ticker.replace(/^.*:/, ''), interval: INTERVAL_BY_TIMEFRAME[timeframe] });
const provider = {
  async listSymbols() { return ['BTCUSDT', 'ETHUSDT'].map((ticker) => ({ ticker, type: 'futures', description: `Binance ${ticker} 永续` })); },
  info() { return { name: 'monitor', displayName: 'Binance 永续', supportedTimeframes: Object.values(TIMEFRAMES), capabilities: { enumerate: true, stream: true, symbolInfo: false } }; },
  async getBars(ticker: string, timeframe: string, range: { from?: number; to?: number; limit?: number }) {
    const requested = identity(ticker, timeframe);
    if (!isMarket(requested)) throw new Error('Unsupported perpetual market');
    if (requested.symbol !== market.symbol || requested.interval !== market.interval) {
      const selected = identity(chart.market.symbol || '', chart.market.timeframe || '');
      if (selected.symbol !== requested.symbol || selected.interval !== requested.interval) return [];
    }
    const matches = () => requested.symbol === market.symbol && requested.interval === market.interval && bars.length > 0;
    if (!matches()) await new Promise<void>((resolve, reject) => {
      const done = () => { if (matches()) { clearTimeout(timer); waiting.delete(done); resolve(); } };
      const timer = setTimeout(() => { waiting.delete(done); reject(new Error('Waiting for monitor candles')); }, 15000);
      waiting.add(done);
    });
    const first = bars[0]?.time;
    if (range.to != null && first != null && range.to <= first) {
      const history = await requestHistory(requested, range.to - 1, Math.max(1, Math.min(500, range.limit || 500)));
      if (requested.symbol !== market.symbol || requested.interval !== market.interval) return [];
      if (!history.length) historyExhausted = true;
      return history;
    }
    return bars.filter((bar: any) => (range.from == null || bar.time >= range.from) && (range.to == null || bar.time <= range.to));
  },
  subscribe(ticker: string, timeframe: string, callback: (bar: any) => void) {
    const requested = identity(ticker, timeframe);
    const item = { ...requested, callback, lastTime: requested.symbol === market.symbol && requested.interval === market.interval ? bars.at(-1)?.time ?? -Infinity : -Infinity };
    subscribers.add(item);
    return () => subscribers.delete(item);
  },
};
registerWttNative(); registerFxNative(); registerObvNative(); registerDeltaNative();
const storage = {
  get(key: string) {
    try {
      const value = JSON.parse(localStorage.getItem(key) || 'null');
      if (value?.charts) for (const cell of value.charts) { cell.symbol = market.symbol; cell.timeframe = TIMEFRAMES[market.interval]; }
      return value == null ? null : JSON.stringify(value);
    } catch { return null; }
  },
  set(key: string, value: string) { try { localStorage.setItem(key, value); } catch { /* private mode/quota */ } },
};
const ws = new VelaWorkspace('#app', {
  layout: false, symbol: market.symbol, timeframe: TIMEFRAMES[market.interval],
  renderer: MonitorRenderer,
  bars: 150,
  timeframes: Object.values(TIMEFRAMES),
  providers: { monitor: () => provider },
  engines: { pine: () => new LazyPineEngine(() => import('@luxalgo/vela-pinets')) },
  defaultLanguage: 'pine', live: true, theme: 'dark', timezone: 'Asia/Shanghai', persist: 'monitor-vela-perpetual-v1', storage,
  autofocus: false,
  topbar: { left: ['style', 'indicators', 'undo-redo'], right: ['actions', 'panels'] },
});
installI18n();
const chart = ws.active.chart;
document.addEventListener('click', (event) => handleVelaRangeClick(event,
  (preset: any) => chart.setVisibleRangePreset(preset),
  () => notify({ type: 'vela:overview', ...market })), true);
void chart.ready().then(() => {
  if (!ws.active.instances.some((item: any) => item.type === DELTA_NATIVE_TYPE)) ws.active.addNative(DELTA_NATIVE_TYPE);
});
let lastRange = '';
window.addEventListener('message', (event) => {
  if (event.source !== parent || event.origin !== location.origin) return;
  const message = event.data;
  if (!message || typeof message !== 'object') return;
  if (message.type === 'monitor:older' && message.symbol === market.symbol && message.interval === market.interval && !extending && historyWaiters.size === 0 && bars.length <= 10000) {
    extendHistory();
    return;
  }
  if (message.type === 'monitor:history' && message.symbol === market.symbol && message.interval === market.interval && typeof message.id === 'string') {
    const pending = historyWaiters.get(message.id);
    if (!pending) return;
    clearTimeout(pending.timer); historyWaiters.delete(message.id);
    if (message.error) { historyFailed = true; pending.reject(new Error('History unavailable')); }
    else pending.resolve(toVelaBars(message.payload, market));
    return;
  }
  if (message.type === 'monitor:data' && isMarket(message)) {
    const changed = message.symbol !== market.symbol || message.interval !== market.interval;
    market = { symbol: message.symbol, interval: message.interval };
    bars = toVelaBars(message.payload, market);
    setDeltaPayload(message.deltaVisible === false ? null : message.payload);
    if (changed) {
      ++marketEpoch; historyGesture = false; lastRange = '';
      for (const request of historyWaiters.values()) { clearTimeout(request.timer); request.resolve([]); }
      historyWaiters.clear(); historyDepth = 150; historyExhausted = false; extending = false; historyFailed = false;
      void chart.setMarket({ symbol: market.symbol, timeframe: TIMEFRAMES[market.interval], bars: historyDepth });
    }
    for (const [id, request] of historyWaiters) {
      const available = bars.filter((bar: any) => bar.time <= request.endTime).slice(-request.limit);
      if (available.length && (available.length >= request.limit || bars.length >= historyDepth)) {
        clearTimeout(request.timer); historyWaiters.delete(id); request.resolve(available);
        notify({ type: 'vela:history-cancel', ...market, id });
      }
    }
    chart.marks.set(bars.length && Array.isArray(message.marks) ? message.marks : []);
    for (const done of waiting) done();
    if (bars.length) for (const item of subscribers) {
      if (item.symbol === market.symbol && item.interval === market.interval) {
        for (const bar of bars.filter((value: any) => value.time >= item.lastTime)) { item.callback(bar); item.lastTime = bar.time; }
        notify({ type: 'vela:loaded', ...market, bars: bars.length });
      }
    }
  } else if (message.type === 'monitor:range' && message.symbol === market.symbol && message.interval === market.interval && isRange(message.range)) {
    chart.setVisibleRange(message.range);
    lastRange = `${message.range.from}:${message.range.to}`;
  }
});
chart.on('load:start', ({ symbol, timeframe }) => {
  const requested = identity(symbol, timeframe);
  if (!isMarket(requested)) {
    queueMicrotask(() => { void chart.setMarket({ symbol: market.symbol, timeframe: TIMEFRAMES[market.interval], bars: historyDepth }); });
  } else if (requested.symbol !== market.symbol || requested.interval !== market.interval) {
    notify({ type: 'vela:market', ...requested });
  }
});
chart.on('load:end', ({ symbol, timeframe, bars: count }) => {
  const loaded = identity(symbol, timeframe);
  if (loaded.symbol === market.symbol && loaded.interval === market.interval) notify({ type: 'vela:loaded', ...loaded, bars: count });
});
let rangeFrame = 0;
function publishViewport() {
  rangeFrame = 0;
  const range = fullVisibleRange();
  if (!isRange(range)) return;
  const key = `${range.from}:${range.to}`;
  if (key !== lastRange) { lastRange = key; notify({ type: 'vela:range', ...market, range }); }
  const step = bars.length > 1 ? bars[1].time - bars[0].time : 0;
  if (historyGesture && step > 0 && !historyFailed && !extending && !historyExhausted && historyWaiters.size === 0 && bars.length <= 10000 && range.from < bars[0].time + 20 * step) {
    extendHistory();
  }
}
chart.on('viewport:changed', () => { if (!rangeFrame) rangeFrame = requestAnimationFrame(publishViewport); });
const gesture = (event: Event) => { if (event.target instanceof HTMLCanvasElement) historyGesture = true; };
document.addEventListener('pointerdown', gesture, true);
document.addEventListener('wheel', gesture, { passive: true, capture: true });
document.addEventListener('keydown', gesture, true);
// The attachment's OBV/WTT/布林大法 are available in the native indicator picker.
(window as any).__vela = ws;
notify({ type: 'vela:ready' });
