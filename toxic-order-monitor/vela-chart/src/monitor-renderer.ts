import { NativeRenderer } from '@luxalgo/vela';
import { readVelaViewport } from '../../src/charts/velaProtocol.js';

let active: MonitorRenderer | null = null;
export class MonitorRenderer extends NativeRenderer {
  constructor(...args: ConstructorParameters<typeof NativeRenderer>) { super(...args); active = this; }
  fullVisibleRange() {
    // Vela 0.8.4 getVisibleRange clips to real bars, excluding the future gutter.
    // Keep this version-pinned coordinate read isolated from the host protocol.
    return readVelaViewport((this as any).coords);
  }
}
export function fullVisibleRange() { return active?.fullVisibleRange() ?? null; }
