import { registerNativeIndicator } from '@luxalgo/vela';
import { buildDeltaLabels, INTERVAL_BY_TIMEFRAME } from '../../src/charts/velaProtocol.js';

const TYPE = 'monitor-binance-delta';
let payload: any = null;
const updates = new Set<() => void>();
export function setDeltaPayload(next: any) { payload = next; for (const update of updates) update(); }
export function registerDeltaNative() {
  registerNativeIndicator({ type: TYPE, title: '币安 Delta · 1小时/4小时且绝对值超过1000', shortTitle: '币安 Δ >1000', overlay: true,
    paneHint: 'price', inputsSchema: () => [], defaultInputs: () => ({}), create: () => {
      let context: any = null;
      const update = () => {
        if (!context) return;
        const market = { symbol: context.symbol.replace(/^.*:/, ''), interval: INTERVAL_BY_TIMEFRAME[context.timeframe] };
        context.emit({ labels: buildDeltaLabels(payload, market) });
      };
      return { start(ctx: any) { context = ctx; updates.add(update); update(); ctx.setStatus('live'); }, onBars: update,
        onViewport: update, setInputs() { update(); }, suspend() {}, resume: update,
        stop() { updates.delete(update); context = null; } };
    } });
}
export const DELTA_NATIVE_TYPE = TYPE;
