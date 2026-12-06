import { useEffect, useState } from 'react';
import axios from 'axios';
import { fetchAggregatedFunding } from '../../api/aggregatedFunding.js';

export default function useStreamContext(symbol, enabled) {
  const [context, setContext] = useState({});
  useEffect(() => {
    if (!enabled) return undefined;
    let stopped = false, timer, request, generation = 0;
    const visible = () => document.visibilityState !== 'hidden';
    async function refresh() {
      if (stopped || !visible() || request) return;
      const controller = new AbortController(); request = controller;
      const version = ++generation;
      const base = (import.meta.env.VITE_API_BASE_URL || '').replace(/\/$/, '');
      const [inbox, funding] = await Promise.allSettled([
        axios.get(`${base}/api/toxicity/signal-inbox/recent`, { params: { symbol: `${symbol}-PERP` }, signal: controller.signal, timeout: 6000 }),
        fetchAggregatedFunding({ symbol: `${symbol}USDT`, interval: '1m', limit: 2, signal: controller.signal }),
      ]);
      if (stopped || controller.signal.aborted || version !== generation) return;
      setContext(previous => ({
        receivedAtMs: Date.now(),
        inbox: inbox.status === 'fulfilled' && Array.isArray(inbox.value.data?.items) ? inbox.value.data : previous.inbox,
        inboxFailed: inbox.status !== 'fulfilled' || !Array.isArray(inbox.value.data?.items),
        funding: funding.status === 'fulfilled' ? funding.value : previous.funding,
        fundingFailed: funding.status !== 'fulfilled',
      }));
      request = null;
      timer = window.setTimeout(refresh, 30000);
    }
    function visibility() {
      window.clearTimeout(timer);
      if (!visible()) { generation++; request?.abort(); request = null; }
      else void refresh();
    }
    document.addEventListener('visibilitychange', visibility);
    visibility();
    return () => { stopped = true; generation++; window.clearTimeout(timer); request?.abort(); document.removeEventListener('visibilitychange', visibility); };
  }, [symbol, enabled]);
  return context;
}
