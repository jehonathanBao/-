import { useEffect, useRef, useState } from 'react';
import { liveRetryDelay, liveSocketUrl, mergeFlow, normalizeFlowMessage } from './liveFlow.js';

const initial = { status: 'connecting', window: null, flow: null, session: 0, laggedEvents: 0 };
export default function useLiveFlow(symbol, enabled) {
  const [state, setState] = useState(initial);
  const flowSequence = useRef(0);
  useEffect(() => {
    if (!enabled || !['BTC', 'ETH'].includes(symbol)) return undefined;
    let disposed = false, socket, retry, flushTimer, watchdog, generation = 0, attempt = 0;
    let previousSequence = 0, lastReceipt = 0, lastSource = 0, connectedAt = 0, pending = null, window = null, status = 'connecting', session = 0, laggedEvents = 0;
    const visible = () => document.visibilityState !== 'hidden';
    const publish = () => {
      if (disposed || !visible()) return;
      clearTimeout(flushTimer);
      const flow = pending ? { ...pending, sequence: ++flowSequence.current } : null;
      pending = null; flushTimer = undefined;
      setState({ status, window, flow, session, laggedEvents });
    };
    const stop = () => {
      generation += 1;
      clearTimeout(retry); clearTimeout(flushTimer); clearInterval(watchdog);
      retry = flushTimer = watchdog = undefined; pending = null;
      const old = socket; socket = undefined;
      if (old) { old.onopen = old.onmessage = old.onclose = old.onerror = null; old.close(); }
    };
    const connect = () => {
      if (disposed || !visible()) return;
      const version = ++generation;
      const startedAt = Date.now();
      previousSequence = lastReceipt = lastSource = connectedAt = laggedEvents = 0; pending = null; status = 'connecting'; session += 1;
      publish();
      const scheduleRetry = () => {
        if (disposed || version !== generation || !visible()) return;
        generation += 1;
        clearTimeout(flushTimer); clearInterval(watchdog); watchdog = undefined;
        const old = socket; socket = undefined;
        if (old) { old.onopen = old.onmessage = old.onclose = old.onerror = null; old.close(); }
        pending = null; status = 'reconnecting'; publish();
        retry = windowTimer(() => { retry = undefined; connect(); }, liveRetryDelay(attempt++));
      };
      try { socket = new WebSocket(liveSocketUrl(symbol)); }
      catch { scheduleRetry(); return; }
      socket.onopen = () => { if (version === generation) { connectedAt = Date.now(); attempt = 0; status = 'waiting'; publish(); } };
      socket.onmessage = event => {
        if (disposed || version !== generation || !visible()) return;
        const now = Date.now();
        const message = normalizeFlowMessage(event.data, symbol, now, previousSequence);
        if (!message || (message.flow && message.sourceTime < lastSource)) {
          pending = null; status = 'delayed'; publish(); return;
        }
        previousSequence = message.sequence; lastReceipt = now; laggedEvents = message.laggedEvents;
        if (message.sourceTime !== null) lastSource = Math.max(lastSource, message.sourceTime);
        if (message.window && (!window || message.window.updatedAtMs > window.updatedAtMs)) window = message.window;
        status = message.status;
        if (status !== 'fresh') pending = null;
        else pending = mergeFlow(pending, message.flow);
        if (flushTimer === undefined) flushTimer = windowTimer(publish, 200);
      };
      socket.onerror = () => { if (version === generation) socket?.close(); };
      socket.onclose = scheduleRetry;
      clearInterval(watchdog);
      watchdog = globalThis.setInterval(() => {
        if (version !== generation || disposed || !visible()) return;
        // An open TCP socket does not prove delivery. Server heartbeats are
        // guaranteed each second, including when no real trades arrive.
        if (connectedAt && Date.now() - (lastReceipt || connectedAt) > 5000) { scheduleRetry(); return; }
        if (!connectedAt && Date.now() - startedAt > 10000) { scheduleRetry(); return; }
        if (status === 'fresh' && (!lastReceipt || Date.now() - lastReceipt > 2500 || Date.now() - lastSource > 5000)) {
          pending = null; status = 'delayed'; publish();
        }
      }, 500);
    };
    function windowTimer(fn, ms) { return globalThis.setTimeout(fn, ms); }
    const visibility = () => {
      stop();
      if (visible()) connect(); else setState(previous => ({ ...previous, status: 'paused', flow: null }));
    };
    document.addEventListener('visibilitychange', visibility);
    if (visible()) connect();
    return () => { disposed = true; stop(); document.removeEventListener('visibilitychange', visibility); };
  }, [symbol, enabled]);
  return enabled ? state : { ...state, status: 'paused', flow: null };
}
