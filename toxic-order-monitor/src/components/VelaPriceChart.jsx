import { forwardRef, useEffect, useImperativeHandle, useRef, useState } from "react";
import { isMarket, isRange, toVelaBars, supportsDeltaLabels } from "../charts/velaProtocol.js";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
import { fetchArchiveHistory, getHistoryManifest } from "../api/binanceHistory.js";

const VelaPriceChart = forwardRef(function VelaPriceChart({ symbol, interval, payload, marks, onReady, onMarketChange, onRangeChange, onHistoryData, onArchiveWindow, onReturnLive, historical = false, focusRange }, ref) {
  const frame = useRef(null);
  const [frameReady, setFrameReady] = useState(false);
  const pendingOlder = useRef(false);
  const [deltaVisible, setDeltaVisible] = useState(() => {
    try { return localStorage.getItem("monitor-vela-delta-visible-v1") !== "false"; } catch { return true; }
  });
  const latest = useRef(null);
  latest.current = { symbol, interval, payload, marks, onReady, onMarketChange, onRangeChange, onHistoryData, onArchiveWindow, focusRange, deltaVisible };
  const historyRequests = useRef(new Map());
  const historyEpoch = useRef(0);
  const jumpAbort = useRef(null);
  const [historyLoading, setHistoryLoading] = useState(false);
  const [historyStatus, setHistoryStatus] = useState("服务器全历史 · 向左连续读取 · 浏览器使用滚动窗口");
  const [date, setDate] = useState("2019-01-01");
  const [jumpLoading, setJumpLoading] = useState(false);
  const focusSent = useRef(false);
  const [status, setStatus] = useState("图表加载中…");
  const [src] = useState(() => `/vela/index.html?symbol=${encodeURIComponent(symbol)}&interval=${encodeURIComponent(interval)}`);
  const send = (data) => frame.current?.contentWindow?.postMessage(data, window.location.origin);
  useImperativeHandle(ref, () => ({ setRange: (range) => { if (isRange(range)) send({ type: "monitor:range", symbol: latest.current.symbol, interval: latest.current.interval, range }); } }), []);
  useEffect(() => {
    let disposed = false;
    const receive = (event) => {
      if (event.origin !== window.location.origin || event.source !== frame.current?.contentWindow) return;
      const message = event.data;
      if (!message || typeof message !== "object") return;
      const current = latest.current;
      if (message.type === "vela:ready") {
        send({ type: "monitor:data", symbol: current.symbol, interval: current.interval, payload: current.payload, marks: current.marks, deltaVisible: current.deltaVisible });
      } else if (message.type === "vela:market" && isMarket(message)) {
        current.onMarketChange(message);
      } else if (message.symbol === current.symbol && message.interval === current.interval) {
        if (message.type === "vela:history-cancel" && typeof message.id === "string") {
          const request = historyRequests.current.get(message.id);
          if (request) { request.cancelled = true; clearTimeout(request.timer); request.controller.abort(); historyRequests.current.delete(message.id); setHistoryLoading(historyRequests.current.size > 0); }
          return;
        }
        if (message.type === "vela:history" && isMarket(message) && typeof message.id === "string" && message.id.length <= 80 && Number.isSafeInteger(message.endTime) && message.endTime > 0 && Number.isInteger(message.limit) && message.limit >= 1 && message.limit <= 500 && historyRequests.current.size < 2 && !historyRequests.current.has(message.id)) {
          const epoch = historyEpoch.current, controller = new AbortController();
          const timer = setTimeout(() => controller.abort(), 13000);
          const request = { controller, timer };
          historyRequests.current.set(message.id, request);
          setHistoryLoading(true);
          setHistoryStatus("正在读取币安历史 K 线…");
          const query = { symbol: message.symbol, interval: message.interval, limit: message.limit, endTime: message.endTime };
          fetchArchiveHistory({ ...query, signal: controller.signal }).catch((error) => {
            if (controller.signal.aborted) throw error;
            return fetchBinanceOrderflow({ ...query, signal: controller.signal });
          }).then((history) => {
            if (disposed || request.cancelled || epoch !== historyEpoch.current) return;
            if (controller.signal.aborted) throw new Error('History deadline exceeded');
            if (history.symbol !== message.symbol || history.interval !== message.interval) throw new Error("History identity mismatch");
            if (!Array.isArray(history.candles) || history.candles.length > message.limit || toVelaBars(history, message).length !== history.candles.length || history.candles.some((candle) => candle.time > message.endTime)) throw new Error("History range mismatch");
            latest.current.onHistoryData?.(history);
            send({ type: "monitor:history", id: message.id, symbol: message.symbol, interval: message.interval, payload: history });
            setHistoryStatus(history.candles?.length ? "历史已载入 · 向左继续读取服务器历史" : "已到达该永续合约的可用历史起点");
          }).catch(() => {
            if (disposed || request.cancelled || epoch !== historyEpoch.current) return;
            send({ type: "monitor:history", id: message.id, symbol: message.symbol, interval: message.interval, error: true });
            setHistoryStatus("历史暂不可用，请点击加载更早重试");
          }).finally(() => {
            clearTimeout(timer);
            if (historyRequests.current.get(message.id) === request) historyRequests.current.delete(message.id);
            if (!disposed && epoch === historyEpoch.current) setHistoryLoading(historyRequests.current.size > 0);
          });
        }
        if (message.type === "vela:range" && isRange(message.range)) current.onRangeChange?.(message.range);
        if (message.type === "vela:loaded") {
          setStatus(message.bars > 0 ? "Binance 永续 · 与订单流同源" : "暂无价格数据，等待更新");
          if (message.bars > 0) {
            setFrameReady(true); current.onReady?.();
            if (pendingOlder.current) { pendingOlder.current = false; send({ type: 'monitor:older', symbol: current.symbol, interval: current.interval }); }
          }
          if (message.bars > 0 && !focusSent.current && isRange(current.focusRange)) {
            focusSent.current = true; send({ type: "monitor:range", symbol: current.symbol, interval: current.interval, range: current.focusRange });
          }
        }
        if (message.type === "vela:overview") current.openOverview?.();
        if (message.type === "vela:error") setStatus("价格数据暂不可用，等待恢复");
      }
    };
    window.addEventListener("message", receive);
    return () => { disposed = true; window.removeEventListener("message", receive); };
  }, []);
  useEffect(() => {
    const cancel = () => {
      ++historyEpoch.current;
      for (const request of historyRequests.current.values()) { clearTimeout(request.timer); request.controller.abort(); }
      historyRequests.current.clear(); jumpAbort.current?.abort();
    };
    cancel(); setHistoryLoading(false); setJumpLoading(false); setFrameReady(false); pendingOlder.current = false;
    setStatus("正在切换永续行情…"); setHistoryStatus("服务器全历史 · 向左连续读取 · 浏览器使用滚动窗口"); focusSent.current = false;
    return cancel;
  }, [symbol, interval]);
  useEffect(() => {
    send({ type: "monitor:data", symbol, interval, payload, marks: latest.current.marks, deltaVisible });
    try { localStorage.setItem("monitor-vela-delta-visible-v1", String(deltaVisible)); } catch { /* storage unavailable */ }
  }, [symbol, interval, payload, deltaVisible]);
  const jump = async (all = false) => {
    const requested = { symbol, interval: all ? "1d" : interval };
    const epoch = historyEpoch.current, controller = new AbortController();
    jumpAbort.current?.abort(); jumpAbort.current = controller;
    const timer = setTimeout(() => controller.abort(), 30000);
    setJumpLoading(true); setHistoryStatus("正在读取服务器历史归档…");
    try {
      const manifest = await getHistoryManifest(requested, { signal: controller.signal });
      const info = manifest.symbols[requested.symbol]?.intervals?.[requested.interval];
      if (!info?.count) throw new Error("该周期历史归档尚未就绪");
      const selected = Date.parse(date + "T00:00:00Z");
      if (!all && !Number.isFinite(selected)) throw new Error("请选择有效日期");
      const target = Math.max(info.firstTime, Math.min(info.lastTime, selected));
      const endTime = all ? info.lastTime : Math.min(info.lastTime, target + 250 * info.stepMs);
      const next = await fetchArchiveHistory({ ...requested, endTime, limit: all ? 10000 : 1000, signal: controller.signal, timeoutMs: all ? 30000 : 20000 });
      if (epoch !== historyEpoch.current || controller.signal.aborted) return;
      if (!next.candles.length) throw new Error("该日期没有可用历史");
      const from = all ? next.candles[0].time : Math.max(next.candles[0].time, target - 50 * info.stepMs);
      const to = all ? next.candles.at(-1).time + info.stepMs : Math.min(next.candles.at(-1).time + info.stepMs, target + 100 * info.stepMs);
      latest.current.onArchiveWindow?.(next, { from, to });
      setHistoryStatus("历史归档已载入");
    } catch (error) { if (epoch === historyEpoch.current) setHistoryStatus(controller.signal.aborted ? "历史读取超时，请重试" : error.message || "历史归档暂不可用，请重试"); }
    finally { clearTimeout(timer); if (jumpAbort.current === controller) jumpAbort.current = null; if (epoch === historyEpoch.current) setJumpLoading(false); }
  };
  latest.current.openOverview = () => jump(true);
  return <div className="mt-3 overflow-hidden rounded-lg border border-slate-700 bg-[#131722]" data-testid="vela-price-chart">
    <div className="flex flex-wrap items-center gap-2 border-b border-slate-700 px-3 py-2 text-xs text-slate-300">
      <label>历史日期（UTC）<input aria-label="历史日期（UTC）" type="date" value={date} min="2019-01-01" max={new Date().toISOString().slice(0, 10)} onChange={(event) => setDate(event.target.value)} className="ml-2 rounded border border-slate-600 bg-slate-900 px-2 py-1" /></label>
      <button type="button" className="rounded border border-slate-600 px-2 py-1" disabled={jumpLoading} onClick={() => jump(false)}>跳转历史</button>
      <button type="button" className="rounded border border-slate-600 px-2 py-1" disabled={jumpLoading} onClick={() => jump(true)}>全部历史（日线）</button>
      <button type="button" aria-pressed={!deltaVisible} className="rounded border border-cyan-600 px-2 py-1" onClick={() => setDeltaVisible((visible) => !visible)}>{deltaVisible ? "隐藏买卖差" : "显示买卖差"}</button>
      {historical && <><span className="text-amber-300">历史浏览 · 当前窗口末价非实时价格</span><button type="button" className="rounded border border-cyan-600 px-2 py-1" onClick={onReturnLive}>返回实时</button></>}
    </div>
    <div className="flex justify-between gap-3 px-3 py-2 text-xs text-slate-400"><span>Vela · 永续 K 线 · 画线 / 指标</span><span role="status">{status}</span></div>
    <div className="relative w-full" data-testid="vela-workspace-stage" aria-busy={!frameReady} style={{ height: 'clamp(420px, 68vh, 680px)' }}>
      {!frameReady && <div className="absolute inset-0 flex items-center justify-center bg-[#141517] text-center text-xs text-slate-300" data-testid="vela-workspace-loading" role="status">
        <div><p className="font-medium">{symbol} · {interval}</p><p className="mt-2">{status}</p></div>
      </div>}
      <iframe ref={frame} title="Vela 永续 K 线" src={src} className="absolute inset-0 block h-full w-full border-0" aria-hidden={!frameReady} tabIndex={frameReady ? 0 : -1}
        style={{ opacity: frameReady ? 1 : 0, pointerEvents: frameReady ? 'auto' : 'none' }}
        onLoad={() => { const current = latest.current; send({ type: "monitor:data", symbol: current.symbol, interval: current.interval, payload: current.payload, marks: current.marks, deltaVisible: current.deltaVisible }); }} />
    </div>
    <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-xs text-slate-400"><span role="status" data-testid="vela-history-status">{historyStatus}{supportsDeltaLabels(interval) ? " · 仅显示绝对值超过1000的币安 Delta（单位：" + symbol.replace("USDT", "") + "；放大查看）" : ""}</span><button type="button" className="rounded border border-slate-600 px-2 py-1" disabled={historyLoading} onClick={() => {
      if (frameReady) send({ type: 'monitor:older', symbol, interval });
      else { pendingOlder.current = true; setHistoryStatus('增强图表加载后继续读取更早历史…'); }
    }}>加载更早</button></div>
  </div>;
});

export default VelaPriceChart;
