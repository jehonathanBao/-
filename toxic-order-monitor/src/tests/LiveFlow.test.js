import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { mergeFlow, normalizeFlowMessage } from '../components/data-stream/liveFlow.js';
import useLiveFlow from '../components/data-stream/useLiveFlow.js';

const now = 1791388800000;
const message = (extra = {}) => JSON.stringify({ type: 'contract_flow', symbol: 'BTC', sequence: 1, generatedAtMs: Date.now(), sourceTimeMs: Date.now(),
  batch: { buyVolume: 2, sellVolume: 0, buyCount: 3, sellCount: 0, venues: ['binance'] },
  window60s: { symbol: 'BTC', quantityUnit: 'BTC', buyVolume: 80, sellVolume: 20, updatedAtMs: Date.now() }, laggedEvents: 0, status: 'fresh', readOnly: true, ...extra });
class Socket {
  static instances = [];
  constructor(url) { this.url = url; Socket.instances.push(this); }
  close = vi.fn();
  open() { this.onopen?.(); }
  receive(value) { this.onmessage?.({ data: value }); }
}
beforeEach(() => { vi.useFakeTimers(); vi.setSystemTime(now); Socket.instances = []; vi.stubGlobal('WebSocket', Socket); });
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

describe('real trade transport validation', () => {
  it('accepts actual counts and independent canonical window with units', () => {
    expect(normalizeFlowMessage(message(), 'BTC', now)).toMatchObject({ status: 'fresh', flow: { buy: 2, sell: 0, buyCount: 3 }, window: { buyVolume: 80, sellVolume: 20 } });
  });
  it.each([
    { symbol: 'ETH' }, { readOnly: false }, { sequence: 0 }, { generatedAtMs: now + 1001 }, { sourceTimeMs: now - 5001 },
    { batch: { buyVolume: '2', sellVolume: 0, buyCount: 3, sellCount: 0, venues: ['binance'] } },
    { batch: { buyVolume: 2, sellVolume: 0, buyCount: 0, sellCount: 0, venues: ['binance'] } },
    { window60s: { symbol: 'BTC', quantityUnit: 'ETH', buyVolume: 80, sellVolume: 20, updatedAtMs: now } },
  ])('rejects invalid message %j at receipt', extra => { expect(normalizeFlowMessage(message(extra), 'BTC', now)).toBeNull(); });
  it('rejects malformed and duplicate payloads', () => {
    expect(normalizeFlowMessage('{', 'BTC', now)).toBeNull();
    expect(normalizeFlowMessage(message(), 'BTC', now, 1)).toBeNull();
  });
  it('never creates a pulse from heartbeat, degraded or missing source time', () => {
    expect(normalizeFlowMessage(message({ laggedEvents: 1, status: 'degraded' }), 'BTC', now)).toMatchObject({ status: 'degraded', flow: null });
    expect(normalizeFlowMessage(message({ batch: { buyVolume: 0, sellVolume: 0, buyCount: 0, sellCount: 0, venues: [] }, sourceTimeMs: null, status: 'waiting' }), 'BTC', now)).toMatchObject({ status: 'waiting', flow: null });
  });
  it('accepts configured Bitfinex evidence and resumes current fresh batches while preserving historical loss', () => {
    expect(normalizeFlowMessage(message({ laggedEvents: 1, batch: { buyVolume: 2, sellVolume: 0, buyCount: 3, sellCount: 0, venues: ['bitfinex'] } }), 'BTC', now))
      .toMatchObject({ status: 'fresh', laggedEvents: 1, flow: { buy: 2 } });
  });
  it('conserves quantities and counts when merging independently timed sides', () => {
    expect(mergeFlow({ buy: 2, sell: 0, buyCount: 3, sellCount: 0, sourceTime: now }, { buy: 0, sell: 5, buyCount: 0, sellCount: 7, sourceTime: now + 100 }))
      .toEqual({ buy: 2, sell: 5, buyCount: 3, sellCount: 7, sourceTime: now + 100 });
  });
});

describe('bounded live stream lifecycle', () => {
  it('opens no socket in demo/disabled mode', () => { renderHook(() => useLiveFlow('BTC', false)); expect(Socket.instances).toHaveLength(0); });
  it('coalesces accepted batches into one update without losing real quantities', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const socket = Socket.instances[0];
    expect(socket.url).toMatch(/\/ws\/contract-flow\?symbol=BTC$/);
    act(() => { socket.open(); socket.receive(message()); });
    act(() => vi.advanceTimersByTime(100));
    act(() => socket.receive(message({ sequence: 2 })));
    act(() => vi.advanceTimersByTime(100));
    expect(result.current.flow).toMatchObject({ buy: 4, sell: 0, buyCount: 6, sequence: 1 });
    act(() => socket.receive(message({ sequence: 2 })));
    expect(result.current).toMatchObject({ status: 'delayed', flow: null });
  });
  it('marks quiet/disconnected streams stale and retains exact last readings', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const socket = Socket.instances[0];
    act(() => { socket.open(); socket.receive(message()); vi.advanceTimersByTime(200); });
    act(() => vi.advanceTimersByTime(2800));
    expect(result.current).toMatchObject({ status: 'delayed', window: { buyVolume: 80 }, flow: null });
    act(() => socket.onclose());
    expect(result.current.status).toBe('reconnecting');
  });
  it('closes hidden sockets, ignores late callbacks and reconnects without replaying', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const first = Socket.instances[0];
    act(() => { first.open(); first.receive(message()); vi.advanceTimersByTime(200); });
    const late = first.onmessage;
    const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    act(() => document.dispatchEvent(new Event('visibilitychange')));
    expect(first.close).toHaveBeenCalled(); expect(result.current.flow).toBeNull();
    act(() => late({ data: message({ sequence: 2 }) }));
    visibility.mockReturnValue('visible'); act(() => document.dispatchEvent(new Event('visibilitychange')));
    const second = Socket.instances[1];
    act(() => { second.open(); second.receive(message()); vi.advanceTimersByTime(200); });
    expect(result.current.flow.sequence).toBe(2);
  });
  it('bounds reconnect retries and cleans pending work on unmount', () => {
    const { unmount } = renderHook(() => useLiveFlow('BTC', true));
    act(() => Socket.instances[0].onclose());
    act(() => vi.advanceTimersByTime(999)); expect(Socket.instances).toHaveLength(1);
    act(() => vi.advanceTimersByTime(1)); expect(Socket.instances).toHaveLength(2);
    const second = Socket.instances[1]; unmount();
    expect(second.close).toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(60000)); expect(Socket.instances).toHaveLength(2);
  });
  it('never promotes a rejected future payload later', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const socket = Socket.instances[0];
    const future = message({ generatedAtMs: now + 10000, sourceTimeMs: now + 10000 });
    act(() => { socket.open(); socket.receive(future); vi.advanceTimersByTime(11000); });
    expect(result.current.flow).toBeNull(); expect(result.current.window).toBeNull();
  });
  it('reconnects once when an open socket receives no initial heartbeat', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const first = Socket.instances[0];
    act(() => { first.open(); vi.advanceTimersByTime(5500); });
    expect(first.close).toHaveBeenCalledTimes(1); expect(result.current.status).toBe('reconnecting');
    act(() => vi.advanceTimersByTime(1000)); expect(Socket.instances).toHaveLength(2);
  });
  it('reconnects a half-open connection and rejects saved late callbacks before retry', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const first = Socket.instances[0];
    act(() => { first.open(); first.receive(message()); vi.advanceTimersByTime(200); });
    const late = first.onmessage;
    act(() => vi.advanceTimersByTime(5300));
    expect(first.close).toHaveBeenCalledTimes(1);
    act(() => late({ data: message({ sequence: 2 }) }));
    expect(result.current.status).toBe('reconnecting'); expect(result.current.flow).toBeNull();
  });
  it('keeps a quiet connection with valid zero-trade heartbeats and makes no pulses', () => {
    const { result } = renderHook(() => useLiveFlow('BTC', true)); const socket = Socket.instances[0]; act(() => socket.open());
    for (let sequence = 1; sequence <= 10; sequence += 1) {
      act(() => { vi.advanceTimersByTime(1000); socket.receive(message({ sequence, status: 'waiting', sourceTimeMs: null,
        batch: { buyVolume: 0, sellVolume: 0, buyCount: 0, sellCount: 0, venues: [] } })); vi.advanceTimersByTime(200); });
    }
    expect(socket.close).not.toHaveBeenCalled(); expect(result.current.status).toBe('waiting'); expect(result.current.flow).toBeNull();
  });
});
