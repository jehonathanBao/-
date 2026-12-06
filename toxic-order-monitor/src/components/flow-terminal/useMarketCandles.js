import { useEffect, useState } from "react";
import { fetchBinanceOrderflow } from "../../api/binanceOrderflow.js";

export default function useMarketCandles(symbol) {
  const [state, setState] = useState({ symbol, candles: [], loading: true, stale: false, source: null });
  useEffect(() => {
    let cancelled = false, running = false;
    setState({ symbol, candles: [], loading: true, stale: false, source: null });
    async function refresh() {
      if (cancelled || running || document.visibilityState === "hidden") return;
      running = true;
      try {
        const result = await fetchBinanceOrderflow({ symbol: `${symbol}USDT`, interval: "5m", limit: 72 });
        if (!cancelled) setState({ symbol, candles: result.candles, source: result.source, loading: false, stale: false });
      } catch {
        if (!cancelled) setState(previous => ({ ...previous, loading: false, stale: true }));
      } finally { running = false; }
    }
    refresh();
    const timer = window.setInterval(refresh, 15_000);
    document.addEventListener("visibilitychange", refresh);
    return () => { cancelled = true; window.clearInterval(timer); document.removeEventListener("visibilitychange", refresh); };
  }, [symbol]);
  return state.symbol === symbol ? state : { symbol, candles: [], loading: true, stale: false, source: null };
}
