import "../styles/orderflow-chart.css";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { fetchAggregatedFunding } from "../api/aggregatedFunding.js";
import { fundingRefreshStart, mergeFundingRefresh } from "../charts/fundingWindow.js";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
import VelaPriceChart from "./VelaPriceChart.jsx";
import { rollHistoryWindow } from "../api/binanceHistory.js";
import { createMarketWindowCache, browserMarketStorage } from "../charts/marketWindowCache.js";
import { timelineRangeToZoom, timelineZoomToRange, panTimelineZoom } from "../charts/timeline.js";
import { supportsDeltaLabels } from "../charts/velaProtocol.js";

const echartsLoader = () => import("../charts/orderflowEcharts.js");

const INTERVALS = [
  ["1m", "1 分钟"],
  ["5m", "5 分钟"],
  ["15m", "15 分钟"],
  ["30m", "30 分钟"],
  ["1h", "1 小时"],
  ["4h", "4 小时"],
  ["1d", "1 天"],
];

const SYMBOLS = ["BTCUSDT", "ETHUSDT"];
const FUTURE_SLOTS = 60;
const DEFAULT_ZOOM = { start: 30, end: 90 };
const HISTORY_REFRESH_MS = 15_000;
const LIVE_REFRESH_MS = 5_000;
const FUNDING_REFRESH_MS = 5_000;
const FUNDING_IDENTITY_ERROR = "identity_mismatch";
const FUNDING_VENUES = [
  ["binance", "Binance", "#f59e0b"],
  ["okx", "OKX", "#64748b"],
  ["bybit", "Bybit", "#a78bfa"],
];
const DELTA_MARK_RULES = {
  BTCUSDT: { mode: "base", threshold: 1000, description: "|Delta| ≥ 1,000 BTC" },
  ETHUSDT: { mode: "quote", threshold: 40_000_000, description: "|Delta| ≥ 4,000 万 USDT" },
};

export default function BinanceOrderflowChart() {
  const [symbol, setSymbol] = useState("BTCUSDT");
  const [interval, setInterval] = useState("1h");
  const [payload, setPayload] = useState(null);
  const [historical, setHistorical] = useState(false);
  const [velaEpoch, setVelaEpoch] = useState(0);
  const [focusRange, setFocusRange] = useState(null);
  const [priceReady, setPriceReady] = useState(false);
  const onPriceReady = useCallback(() => setPriceReady(true), []);
  const historicalRef = useRef(false);
  const historyIdentity = useRef(null);
  const [requestState, setRequestState] = useState({ phase: "loading", error: null });
  const [livePhase, setLivePhase] = useState("idle");
  const [fundingPayload, setFundingPayload] = useState(null);
  const [fundingState, setFundingState] = useState({ phase: "idle", error: null });
  const [showFundingVenues, setShowFundingVenues] = useState(false);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const chartRef = useRef(null);
  const chartInstanceRef = useRef(null);
  const chartOptionRef = useRef(null);
  const velaRef = useRef(null);
  const velaRangeRef = useRef(null);
  const payloadRef = useRef(null);
  const marketWindows = useRef(null);
  if (!marketWindows.current) marketWindows.current = createMarketWindowCache({ storage: browserMarketStorage() });
  payloadRef.current = payload?.symbol === symbol && payload?.interval === interval ? payload : historical ? null : marketWindows.current.read(symbol, interval);
  useEffect(() => { if (!historical) marketWindows.current.remember(payload); }, [payload, historical]);
  useEffect(() => {
    if (historical || (payload?.symbol === symbol && payload?.interval === interval)) return;
    const snapshot = marketWindows.current.read(symbol, interval);
    if (snapshot) setPayload(snapshot);
  }, [symbol, interval, payload, historical]);
  const zoomRef = useRef(DEFAULT_ZOOM);
  const userZoomedRef = useRef(false);
  const requestGenerationRef = useRef(0);
  const bulkAbortRef = useRef(null);
  const liveAbortRef = useRef(null);
  const invalidateRequests = useCallback(() => {
    ++requestGenerationRef.current;
    bulkAbortRef.current?.abort(); liveAbortRef.current?.abort();
  }, []);
  const fundingGenerationRef = useRef(0);
  const fundingAbortRef = useRef(null);

  const load = useCallback(async () => {
    if (historicalRef.current) return;
    const generation = requestGenerationRef.current;
    bulkAbortRef.current?.abort();
    const controller = new AbortController(); bulkAbortRef.current = controller;
    try {
      setRequestState((current) => ({ ...current, phase: current.phase === "ready" ? "refreshing" : "loading", error: null }));
      const next = await fetchBinanceOrderflow({ symbol, interval, limit: 150, signal: controller.signal });
      if (controller.signal.aborted || generation !== requestGenerationRef.current || historicalRef.current) return;
      if (next.symbol !== symbol || next.interval !== interval) throw new Error("行情响应与当前交易对或周期不一致");
      setPayload((current) => mergeBinanceOrderflowPayload(current, { ...next, cachedPreview: false }, 10000));
      setRequestState({ phase: "ready", error: null });
    } catch (error) {
      if (controller.signal.aborted || generation !== requestGenerationRef.current) return;
      setRequestState({ phase: "error", error: error?.response?.data?.error || error?.message || "Binance 数据读取失败" });
    } finally {
      if (bulkAbortRef.current === controller) bulkAbortRef.current = null;
    }
  }, [interval, symbol]);

  useEffect(() => {
    invalidateRequests();
    load();
    const timer = window.setInterval(load, HISTORY_REFRESH_MS);
    return () => { invalidateRequests(); window.clearInterval(timer); };
  }, [load, invalidateRequests]);

  const refreshLatest = useCallback(async () => {
    if (historicalRef.current) return;
    if (liveAbortRef.current && !liveAbortRef.current.signal.aborted) return;
    const generation = requestGenerationRef.current;
    const controller = new AbortController(); liveAbortRef.current = controller;
    try {
      setLivePhase("refreshing");
      const next = await fetchBinanceOrderflow({ symbol, interval, limit: 3, signal: controller.signal });
      if (controller.signal.aborted || generation !== requestGenerationRef.current || historicalRef.current) return;
      if (next.symbol !== symbol || next.interval !== interval) throw new Error("行情标识不一致");
      setPayload((current) => mergeBinanceOrderflowPayload(current, { ...next, cachedPreview: false }, 10000));
      setLivePhase("ready");
    } catch {
      if (controller.signal.aborted || generation !== requestGenerationRef.current) return;
      // Keep the chart visible while a single live tick is retried.
      setLivePhase("degraded");
    } finally {
      if (liveAbortRef.current === controller) liveAbortRef.current = null;
    }
  }, [interval, symbol]);

  useEffect(() => {
    const timer = window.setInterval(refreshLatest, LIVE_REFRESH_MS);
    return () => window.clearInterval(timer);
  }, [refreshLatest]);

  const fundingBounds = useMemo(() => {
    if (payload?.symbol !== symbol || payload?.interval !== interval || !payload?.candles?.length) return null;
    const first = payload.candles[0];
    const last = payload.candles[payload.candles.length - 1];
    const startTime = Number(first?.time);
    const endTime = Number(last?.closeTime || last?.time);
    return Number.isFinite(startTime) && Number.isFinite(endTime) && endTime >= startTime
      ? { startTime, endTime }
      : null;
  }, [
    interval,
    payload?.candles?.[0]?.time,
    payload?.candles?.[payload?.candles?.length - 1]?.closeTime,
    payload?.candles?.[payload?.candles?.length - 1]?.time,
    payload?.interval,
    payload?.symbol,
    symbol,
  ]);

  useEffect(() => {
    fundingGenerationRef.current += 1;
    fundingAbortRef.current?.abort();
    setFundingPayload((current) => current?.symbol === symbol && current?.interval === interval ? current : null);
    setFundingState({ phase: fundingBounds ? "loading" : "idle", error: null });
    if (!fundingBounds) return undefined;

    let disposed = false;
    let windowLoaded = false;
    const loadFunding = async () => {
      if (fundingAbortRef.current && !fundingAbortRef.current.signal.aborted) return;
      const generation = ++fundingGenerationRef.current;
      const controller = new AbortController();
      fundingAbortRef.current?.abort();
      fundingAbortRef.current = controller;
      setFundingState((current) => ({
        phase: current.phase === "ready" ? "refreshing" : "loading",
        error: null,
      }));
      try {
        const incremental = windowLoaded;
        const startTime = incremental ? fundingRefreshStart(fundingBounds.startTime, fundingBounds.endTime, interval) : fundingBounds.startTime;
        const next = await fetchAggregatedFunding({
          symbol,
          interval,
          limit: 150,
          startTime,
          endTime: fundingBounds.endTime,
          signal: controller.signal,
        });
        if (disposed || generation !== fundingGenerationRef.current) return;
        if (next.symbol !== symbol || next.interval !== interval) {
          setFundingState({ phase: "error", error: FUNDING_IDENTITY_ERROR });
          return;
        }
        setFundingPayload(current => incremental ? mergeFundingRefresh(current, next, startTime, fundingBounds.endTime) : next);
        windowLoaded = next.enabled !== false && (next.points?.length > 0 || Number.isFinite(next.collectionStartedAtMs));
        setFundingState({ phase: "ready", error: null });
      } catch (error) {
        if (disposed || generation !== fundingGenerationRef.current || error?.code === "ERR_CANCELED") return;
        setFundingState({
          phase: "error",
          error: error?.response?.data?.error || error?.message || "聚合资金费率读取失败",
        });
      } finally {
        if (fundingAbortRef.current === controller) fundingAbortRef.current = null;
      }
    };

    loadFunding();
    const timer = window.setInterval(loadFunding, FUNDING_REFRESH_MS);
    return () => {
      disposed = true;
      window.clearInterval(timer);
      fundingGenerationRef.current += 1;
      fundingAbortRef.current?.abort();
    };
  }, [fundingBounds, interval, symbol]);

  useEffect(() => {
    const timer = window.setInterval(() => setNowMs(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    if (!priceReady || !chartRef.current) return undefined;
    let disposed = false;
    let chart = null;
    let observer = null;
    let pan = null;
    let panCleanup = null;
    const resize = () => {
      if (chart && !chart.isDisposed()) chart.resize();
    };
    echartsLoader().then((module) => {
      if (disposed || !chartRef.current) return;
      const echarts = module;
      chart = echarts.init(chartRef.current);
      chartInstanceRef.current = chart;
      chart.setOption(chartOptionRef.current || buildIndicatorOption([]), true);
      chart.on("datazoom", (event = {}) => {
        // The event payload is the authoritative range for both inside and
        // slider zooms. Reading the slider from getOption() here can lag one
        // frame behind an inside drag and would save the old right-anchored
        // range back over the user's viewport on the next poll.
        let start = Number(event.start);
        let end = Number(event.end);
        if (!Number.isFinite(start) || !Number.isFinite(end)) {
          const option = chart.getOption();
          const zoom = option?.dataZoom?.find((item) => item.type === "inside") || option?.dataZoom?.[0];
          start = Number(zoom?.start);
          end = Number(zoom?.end);
        }
        if (Number.isFinite(start) && Number.isFinite(end)) {
          zoomRef.current = { start, end };
          // A partial range is an explicit user viewport. Polling updates must
          // never snap it back to the newest candle; returning to the far right
          // restores the normal follow-latest behaviour.
          userZoomedRef.current = end < 99.5 || start > 0.5;
          const candles = payloadRef.current?.candles || [];
          if (candles.length > 1) {
            const range = timelineZoomToRange(candles, { start, end }, payloadRef.current.interval);
            velaRangeRef.current = range;
            velaRef.current?.setRange(range);
          }
        }
      });
      const element = chartRef.current;
      const onPointerDown = (event) => {
        if (event.pointerType === "mouse" && event.button !== 0) return;
        const rect = element.getBoundingClientRect();
        if (event.clientY - rect.top > rect.height - 44) return;
        const { start, end } = zoomRef.current;
        pan = { pointerId: event.pointerId, x: event.clientX, start, end };
        element.setPointerCapture?.(event.pointerId);
        event.preventDefault();
      };
      const onPointerMove = (event) => {
        if (!pan || event.pointerId !== pan.pointerId) return;
        const { start, end } = panTimelineZoom(pan, event.clientX - pan.x, element.clientWidth);
        zoomRef.current = { start, end };
        userZoomedRef.current = start > 0.5 || end < 99.5;
        chart.dispatchAction({ type: "dataZoom", start, end });
        event.preventDefault();
      };
      const onPointerUp = (event) => {
        if (pan && event.pointerId === pan.pointerId) pan = null;
      };
      // Native pointer events are used on the plot container so dragging the
      // candle area pans the linked axes reliably, independent of ECharts'
      // internal gesture handling.
      element.addEventListener("pointerdown", onPointerDown, true);
      element.addEventListener("pointermove", onPointerMove, true);
      element.addEventListener("pointerup", onPointerUp, true);
      element.addEventListener("pointercancel", onPointerUp, true);
      panCleanup = () => {
        element.removeEventListener("pointerdown", onPointerDown, true);
        element.removeEventListener("pointermove", onPointerMove, true);
        element.removeEventListener("pointerup", onPointerUp, true);
        element.removeEventListener("pointercancel", onPointerUp, true);
      };
      if (typeof ResizeObserver === "function") {
        observer = new ResizeObserver(resize);
        observer.observe(chartRef.current);
      }
      window.addEventListener("resize", resize);
    });
    return () => {
      disposed = true;
      observer?.disconnect();
      window.removeEventListener("resize", resize);
      panCleanup?.();
      panCleanup = null;
      chart?.dispose();
      chartInstanceRef.current = null;
    };
  }, [priceReady]);

  useEffect(() => {
    if (historicalRef.current && historyIdentity.current !== `${symbol}:${interval}`) {
      historicalRef.current = false; historyIdentity.current = null;
      setHistorical(false); setFocusRange(null); setVelaEpoch((value) => value + 1);
      setPayload(null); void load();
    }
    zoomRef.current = DEFAULT_ZOOM;
    velaRangeRef.current = null;
    userZoomedRef.current = false;
    const chart = chartInstanceRef.current;
    if (chart && !chart.isDisposed()) {
      chart.dispatchAction({ type: "dataZoom", start: DEFAULT_ZOOM.start, end: DEFAULT_ZOOM.end });
    }
  }, [interval, symbol]);

  const activePayload = payloadRef.current;
  const velaMarks = useMemo(() => buildVelaMarks(activePayload?.candles || [], symbol, interval), [activePayload?.candles, symbol, interval]);
  const activeSymbol = activePayload?.symbol || symbol;
  const hasMonitorFlow = (activePayload?.monitorFlowCandles || 0) > 0;
  // Binance futures K-lines include taker-buy volume, which gives a reliable
  // historical Delta even before the local monitor stream has warmed up.
  // Public fallback K-lines intentionally omit those fields.
  const hasKlineDelta = activePayload?.candles?.some(hasCandleDelta) || false;
  const hasDelta = hasKlineDelta;
  const deltaSource = hasMonitorFlow ? "monitor" : hasKlineDelta ? "kline" : "none";
  const chartOption = useMemo(
    () => buildIndicatorOption(
      activePayload?.candles || [],
      hasDelta,
      activeSymbol,
      interval,
      zoomRef.current,
      deltaSource,
      { payload: fundingPayload, showVenues: showFundingVenues },
    ),
    [activeSymbol, deltaSource, fundingPayload, hasDelta, interval, payload, showFundingVenues],
  );
  chartOptionRef.current = chartOption;

  useEffect(() => {
    const chart = chartInstanceRef.current;
    if (chart && !chart.isDisposed()) {
      // Keep dataZoom out of polling updates. Including it in every setOption
      // call makes ECharts treat the newest candle as the active anchor and
      // causes a manually dragged viewport to jump back to the right edge.
      const chartOptionWithoutZoom = { ...chartOption };
      delete chartOptionWithoutZoom.dataZoom;
      chart.setOption(chartOptionWithoutZoom, {
        lazyUpdate: false,
        notMerge: false,
        replaceMerge: ["series", "xAxis", "yAxis"],
      });
      const range = velaRangeRef.current;
      const candles = payloadRef.current?.candles || [];
      if (range && candles.length > 1) {
        const { start, end } = timelineRangeToZoom(candles, range, payloadRef.current.interval);
        zoomRef.current = { start, end };
        chart.dispatchAction({ type: "dataZoom", start, end }, { silent: true });
      } else if (!userZoomedRef.current) {
        chart.dispatchAction({ type: "dataZoom", start: zoomRef.current.start, end: zoomRef.current.end });
      }
    }
  }, [chartOption]);

  const latest = activePayload?.candles?.[activePayload.candles.length - 1] || null;
  const latestFunding = fundingPayload?.latest || fundingPayload?.points?.[fundingPayload.points.length - 1] || null;
  const fundingIsRetained = fundingState.phase === "error" && latestFunding != null;

  return (
    <section className="orderflow-chart rounded-2xl border border-cyan-400/20 bg-slate-950/80 p-4 shadow-glow" data-testid="binance-orderflow-chart">
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-slate-800 pb-4">
        <div>
        <p className="mt-1 text-xs text-slate-500">Binance USDⓈ-M 永续 · Delta = 主动买 - 主动卖 · VPIN/TOF 异常自动标记 · {supportsDeltaLabels(interval) ? "K线买卖差标注：|Delta| > 1,000 " + activeSymbol.replace("USDT", "") : "K线买卖差标注：当前周期隐藏（仅1h、4h显示）"} · 只读数据</p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <div className="flex rounded-lg border border-slate-700/70 bg-slate-900/80 p-1" role="group" aria-label="选择交易对">
            {SYMBOLS.map((item) => (
              <button
                className={`rounded-md px-3 py-1.5 text-xs font-semibold transition ${symbol === item ? "bg-cyan-400/15 text-cyan-200" : "text-slate-500 hover:text-slate-200"}`}
                key={item}
                onClick={() => setSymbol(item)}
                type="button"
              >
                {item}
              </button>
            ))}
          </div>
          <div className="flex flex-wrap rounded-lg border border-slate-700/70 bg-slate-900/80 p-1" role="group" aria-label="选择周期">
            {INTERVALS.map(([value, label]) => (
              <button
                aria-label={label}
                className={`rounded-md px-2.5 py-1.5 text-xs transition ${interval === value ? "bg-cyan-400/15 font-semibold text-cyan-200" : "text-slate-500 hover:text-slate-200"}`}
                key={value}
                onClick={() => setInterval(value)}
                type="button"
              >
                {value}
              </button>
            ))}
          </div>
        </div>
      </div>

      <div className="research-readouts mt-3">
        <Metric label={historical ? "历史窗口末价" : "最新价"} value={latest ? formatPrice(latest.close) : "—"} />
        <Metric label="主动买" value={hasCandleDelta(latest) ? formatQuantity(latest.buyBase, activeSymbol) : "—"} tone="buy" />
        <Metric label="主动卖" value={hasCandleDelta(latest) ? formatQuantity(latest.sellBase, activeSymbol) : "—"} tone="sell" />
        <Metric label="当前 Delta" value={hasCandleDelta(latest) ? formatSignedQuantity(latest.deltaBase, activeSymbol) : "—"} tone={latest?.deltaBase >= 0 ? "buy" : "sell"} />
        <Metric label="VPIN" value={latest?.vpin == null ? "—" : latest.vpin.toFixed(3)} tone={latest?.vpinExtreme || latest?.tofAlert ? "alert" : latest?.vpinSpike ? "warn" : undefined} />
      </div>

      {requestState.phase === "error" ? (
        <div className="mt-4 rounded-lg border border-red-400/30 bg-red-500/10 px-3 py-2 text-sm text-red-200" role="alert">
          {requestState.error}
        </div>
      ) : null}
      <VelaPriceChart key={velaEpoch} ref={velaRef} symbol={symbol} interval={interval} historical={historical} focusRange={focusRange} payload={payloadRef.current} marks={velaMarks} onReady={onPriceReady}
        onArchiveWindow={(next, range) => {
          invalidateRequests(); historicalRef.current = true; historyIdentity.current = `${next.symbol}:${next.interval}`;
          setHistorical(true); setSymbol(next.symbol); setInterval(next.interval); setPayload(next);
          setFocusRange(range); velaRangeRef.current = range; setVelaEpoch((value) => value + 1);
          setRequestState({ phase: "ready", error: null }); setLivePhase("idle");
        }}
        onReturnLive={() => {
          invalidateRequests(); historicalRef.current = false; historyIdentity.current = null;
          setHistorical(false); setFocusRange(null); setPayload(null); setVelaEpoch((value) => value + 1); void load();
        }}
        onHistoryData={(history) => {
          const result = rollHistoryWindow(payloadRef.current, history);
          setPayload(result.payload);
          if (result.rolled) {
            invalidateRequests(); historicalRef.current = true; historyIdentity.current = `${symbol}:${interval}`;
            setHistorical(true); setFocusRange(velaRangeRef.current); setVelaEpoch((value) => value + 1); setLivePhase("idle");
          }
        }}
        onMarketChange={({ symbol: nextSymbol, interval: nextInterval }) => { setSymbol(nextSymbol); setInterval(nextInterval); }}
        onRangeChange={(range) => {
          velaRangeRef.current = range;
          const candles = payloadRef.current?.candles || [];
          if (candles.length < 2) return;
          const { start, end } = timelineRangeToZoom(candles, range, interval);
          zoomRef.current = { start, end };
          userZoomedRef.current = true;
          chartInstanceRef.current?.dispatchAction({ type: "dataZoom", start, end }, { silent: true });
        }} />
      <div className="mt-4 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-slate-800 bg-slate-900/70 px-3 py-2">
        <div>
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-sm font-semibold text-slate-100">聚合资金费率</h3>
            <span className="text-sm font-semibold text-cyan-200">
              {fundingIsRetained ? "最后已知 " : ""}{formatFundingRate(latestFunding?.close)}
            </span>
            <span className="text-xs text-slate-400">{fundingIsRetained ? "最后已知1小时变化" : "1小时变化"} {formatFundingChange(fundingPayload?.change1h)}</span>
          </div>
          <p className="mt-1 text-[11px] text-slate-500">
            Binance / OKX / Bybit OI 加权 · 八小时等值 · 实时观察值未必为最终结算值 · 仅显示开始采集后的历史
          </p>
        </div>
        <button
          aria-pressed={showFundingVenues}
          className={`rounded-md border px-2.5 py-1 text-xs transition ${showFundingVenues ? "border-cyan-400/50 bg-cyan-400/15 text-cyan-200" : "border-slate-700 text-slate-400 hover:text-slate-200"}`}
          onClick={() => setShowFundingVenues((value) => !value)}
          type="button"
        >
          单所对比
        </button>
        <div className="w-full text-[11px] text-slate-500" data-testid="funding-live-status" role="status" aria-live="polite">
          {formatFundingStatus(fundingPayload, fundingState, nowMs)}
        </div>
      </div>
      <div aria-label="聚合资金费率、买卖差与 VPIN 图表" className="mt-3 h-[420px] w-full" ref={chartRef} role="img" style={{ touchAction: "none" }} />
      <div className="mt-2 flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-500">
        <span>{activePayload?.candles?.length || 0} 根 K 线 · 历史 {HISTORY_REFRESH_MS / 1000} 秒刷新</span>
        <span className="flex flex-wrap items-center gap-2" data-testid="orderflow-live-status" role="status" aria-live="polite">
          <span className={`inline-flex items-center gap-1.5 ${livePhase === "degraded" ? "text-amber-300" : "text-emerald-300"}`}>
            <span aria-hidden="true" className={`h-1.5 w-1.5 rounded-full ${livePhase === "degraded" ? "bg-amber-300" : "bg-emerald-300"}`} />
            {historical ? "历史浏览 · 实时拼接已暂停" : activePayload?.cachedPreview ? "缓存K线已显示，正在刷新最新行情…" : livePhase === "refreshing" ? "实时更新中" : livePhase === "degraded" ? "实时链路降级，自动重试" : `实时 ${LIVE_REFRESH_MS / 1000} 秒`}
          </span>
          <span>最后更新 {formatAgeLabel(activePayload?.asOfMs, nowMs)}</span>
          <span>{latest && !hasCandleDelta(latest) ? "当前 K 线买卖差暂无数据，价格继续更新" : latest?.deltaStale ? "买卖差为上次有效值，等待恢复；价格继续更新" : latest?.closed === false ? "当前 K 线未收盘，持续更新" : requestState.phase === "refreshing" ? "历史数据刷新中…" : payload && !hasMonitorFlow && hasKlineDelta ? "Binance K线主动买卖差 · 监控流预热中" : payload && !hasDelta ? "监控买卖差暂无，K线仍保留" : payload ? `数据时间 ${formatTime(payload.asOfMs)}` : "等待 Binance 数据"}</span>
        </span>
      </div>
    </section>
  );
}

function Metric({ label, value, tone }) {
  return (
    <div className="rounded-lg border border-slate-800 bg-slate-900/70 px-3 py-2">
      <p className="text-[10px] uppercase tracking-[0.12em] text-slate-500">{label}</p>
    <p className={`mt-1 text-sm font-semibold ${tone === "buy" ? "text-cyan-200" : tone === "sell" ? "text-rose-200" : tone === "alert" ? "text-red-300" : tone === "warn" ? "text-amber-300" : "text-slate-100"}`}>{value}</p>
    </div>
  );
}

export function buildIndicatorOption(...args) {
  const option = buildChartOption(...args);
  const showVpin = args[6]?.showVpin !== false;
  option.grid = [
    { left: 44, right: 64, top: 36, height: showVpin ? "24%" : "34%" },
    { left: 44, right: 64, top: showVpin ? "40%" : "54%", height: showVpin ? "23%" : "30%" },
    { left: 44, right: 64, top: "73%", height: showVpin ? "15%" : 0 },
  ];
  option.legend.data = option.legend.data.filter((name) => name !== "K线");
  option.xAxis = option.xAxis.slice(1).map((axis, gridIndex) => ({ ...axis, gridIndex }));
  option.yAxis = option.yAxis.slice(1).map((axis, gridIndex) => ({ ...axis, gridIndex }));
  option.dataZoom = option.dataZoom.map((zoom) => ({ ...zoom, xAxisIndex: [0, 1, 2] }));
  option.series = option.series.filter((series) => series.type !== "candlestick").map((series) => ({ ...series, xAxisIndex: series.xAxisIndex - 1, yAxisIndex: series.yAxisIndex - 1 }));
  return option;
}

export function buildVelaMarks(candles, symbol, interval) {
  let index = 0;
  return candles.flatMap((candle) => {
    if (!candle.vpinSpike && !candle.vpinHigh && !candle.vpinExtreme && !candle.tofAlert) return [];
    const extreme = candle.vpinExtreme || candle.tofAlert;
    const title = extreme ? "TOF" : "VPIN";
    return [{ id: `monitor-${candle.time}-${index++}`, time: candle.time, title, tooltip: title,
      glyph: { color: extreme ? "#ef4444" : "#ffbf7e", letter: "!" } }];
  });
}

export function buildChartOption(candles = [], hasDelta, symbol = "BTCUSDT", interval = "1h", zoom = DEFAULT_ZOOM, deltaSource = "monitor", funding = null) {
  // Extra category slots create a right-side gutter without adding synthetic
  // series values (ECharts leaves those future categories empty).
  // Scale the gutter down for short histories so the default zoom still contains real candles.
  const futureSlots = Math.min(FUTURE_SLOTS, Math.floor(candles.length * 0.4));
  const categories = [
    ...candles.map((candle) => formatTime(candle.time)),
    ...Array.from({ length: futureSlots }, () => ""),
  ];
  const fundingPayload = funding?.payload || null;
  const showFundingVenues = funding?.showVenues === true;
  const fundingByTime = new Map((fundingPayload?.points || []).map((point) => [Number(point.time), point]));
  const alignedFunding = candles.map((candle) => fundingByTime.get(Number(candle.time)) || null);
  const toFundingValue = (point, sourceCount) => {
    if (!point || point.coverageChanged || point.sourceCount !== sourceCount || point.close == null || !Number.isFinite(Number(point.close))) return null;
    return { value: Number(point.close) * 100, fundingPoint: point };
  };
  const healthyFunding = [...alignedFunding.map((point) => toFundingValue(point, 3)), ...Array(futureSlots).fill(null)];
  const partialFunding = [...alignedFunding.map((point) => toFundingValue(point, 2)), ...Array(futureSlots).fill(null)];
  const positiveFundingFill = [
    ...alignedFunding.map((point) => point?.close != null && Number.isFinite(Number(point.close)) && point.sourceCount >= 2 && !point.coverageChanged && point.close >= 0
      ? Number(point.close) * 100
      : null),
    ...Array(futureSlots).fill(null),
  ];
  const negativeFundingFill = [
    ...alignedFunding.map((point) => point?.close != null && Number.isFinite(Number(point.close)) && point.sourceCount >= 2 && !point.coverageChanged && point.close < 0
      ? Number(point.close) * 100
      : null),
    ...Array(futureSlots).fill(null),
  ];
  const coverageChangeObservations = [
    ...alignedFunding.map((point) => point?.coverageChanged && point.sourceCount >= 2 && point.close != null && Number.isFinite(Number(point.close))
      ? { value: Number(point.close) * 100, fundingPoint: point }
      : null),
    ...Array(futureSlots).fill(null),
  ];
  const markRule = getDeltaMarkRule(symbol, interval);
  const largeDeltaMarkers = hasDelta ? candles.flatMap((candle, index) => {
    if (!hasCandleDelta(candle) || candle.deltaStale) return [];
    const deltaBase = Number(candle.deltaBase);
    const thresholdDelta = markRule.mode === "quote" ? Number(candle.deltaQuote || 0) : deltaBase;
    if (Math.abs(thresholdDelta) < markRule.threshold) return [];
    const positive = deltaBase >= 0;
    return [{
      coord: [index, candle.close],
      value: deltaBase,
      itemStyle: { color: positive ? "#22d3ee" : "#fb7185", borderColor: "#0f172a", borderWidth: 1 },
      label: {
        show: true,
        position: positive ? "top" : "bottom",
        color: positive ? "#a5f3fc" : "#fecdd3",
        fontSize: 10,
        fontWeight: 700,
        backgroundColor: "rgba(15,23,42,0.92)",
        borderColor: positive ? "#155e75" : "#9f1239",
        borderWidth: 1,
        borderRadius: 3,
        padding: [2, 4],
        formatter: `Δ ${formatSignedQuantity(deltaBase, symbol)}`,
      },
    }];
  }) : [];
  const tofMarkers = candles.flatMap((candle, index) => {
    if (!candle.vpinSpike && !candle.vpinHigh && !candle.vpinExtreme && !candle.tofAlert) return [];
    const extreme = candle.vpinExtreme || candle.tofAlert;
    return [{
      coord: [index, candle.close],
      value: candle.vpin,
      itemStyle: { color: extreme ? "#ef4444" : "#f59e0b", borderColor: "#0f172a", borderWidth: 1 },
      label: {
        show: true,
        position: "top",
        color: extreme ? "#fecaca" : "#fde68a",
        fontSize: 9,
        fontWeight: 700,
        backgroundColor: "rgba(15,23,42,0.92)",
        padding: [2, 3],
        formatter: extreme ? "TOF" : "VPIN",
      },
    }];
  });
  return {
    animation: false,
    backgroundColor: "transparent",
    axisPointer: { link: [{ xAxisIndex: "all" }] },
    grid: [
      { left: 64, right: 20, top: 36, height: "34%" },
      { left: 64, right: 20, top: "42%", height: "15%" },
      { left: 64, right: 20, top: "62%", height: "14%" },
      { left: 64, right: 20, top: "81%", height: "10%" },
    ],
    legend: {
      data: ["K线", "聚合资金费率", ...(showFundingVenues ? FUNDING_VENUES.map(([, label]) => label) : []), "Delta", "VPIN"],
      textStyle: { color: "#94a3b8" },
      top: 4,
      right: 18,
    },
    tooltip: {
      trigger: "axis",
      axisPointer: { type: "cross", lineStyle: { color: "#64748b" } },
      backgroundColor: "rgba(15, 23, 42, 0.96)",
      borderColor: "#334155",
      textStyle: { color: "#e2e8f0", fontSize: 12 },
      formatter: (params) => formatTooltip(params, hasDelta, symbol, deltaSource, candles, alignedFunding),
    },
    xAxis: [
      xAxis(categories, 0, false),
      xAxis(categories, 1, false),
      xAxis(categories, 2, false),
      xAxis(categories, 3, true),
    ],
    yAxis: [
      { type: "value", gridIndex: 0, scale: true, axisLabel: { color: "#94a3b8" }, splitLine: { lineStyle: { color: "#1e293b" } } },
      {
        type: "value",
        gridIndex: 1,
        scale: true,
        min: ({ min }) => Math.min(0, min),
        max: ({ max }) => Math.max(0, max),
        axisLabel: { color: "#94a3b8", formatter: (value) => `${Number(value).toFixed(3)}%` },
        splitLine: { lineStyle: { color: "#1e293b" } },
      },
      { type: "value", gridIndex: 2, scale: true, axisLabel: { color: "#94a3b8", formatter: compactNumber }, splitLine: { lineStyle: { color: "#1e293b" } } },
      { type: "value", gridIndex: 3, min: 0, max: 1, axisLabel: { color: "#94a3b8", formatter: (value) => Number(value).toFixed(1) }, splitLine: { lineStyle: { color: "#1e293b" } } },
    ],
    dataZoom: [
      {
        type: "inside",
        xAxisIndex: [0, 1, 2, 3],
        filterMode: "none",
        realtime: true,
        throttle: 16,
        start: zoom.start,
        end: zoom.end,
        // Keep panning available even when the pointer is over a candle.
        moveOnMouseMove: false,
        moveOnMouseWheel: true,
        zoomOnMouseWheel: true,
      },
      {
        type: "slider",
        xAxisIndex: [0, 1, 2, 3],
        bottom: 8,
        height: 18,
        borderColor: "#334155",
        backgroundColor: "#0f172a",
        fillerColor: "rgba(34,211,238,0.16)",
        handleStyle: { color: "#22d3ee" },
        realtime: true,
        throttle: 16,
        start: zoom.start,
        end: zoom.end,
        moveOnMouseMove: true,
      },
    ],
    series: [
      {
        name: "K线",
        type: "candlestick",
        xAxisIndex: 0,
        yAxisIndex: 0,
        data: candles.map((candle) => ({ value: [candle.open, candle.close, candle.low, candle.high], candle })),
        itemStyle: { color: "#22c55e", color0: "#f43f5e", borderColor: "#4ade80", borderColor0: "#fb7185" },
        markPoint: {
          silent: true,
          symbol: "circle",
          symbolSize: 8,
          data: [...largeDeltaMarkers, ...tofMarkers],
        },
      },
      {
        name: "资金费率正区间",
        type: "line",
        xAxisIndex: 1,
        yAxisIndex: 1,
        showSymbol: false,
        silent: true,
        tooltip: { show: false },
        connectNulls: false,
        lineStyle: { opacity: 0 },
        areaStyle: { color: "rgba(251,146,60,0.12)", origin: 0 },
        data: positiveFundingFill,
      },
      {
        name: "资金费率负区间",
        type: "line",
        xAxisIndex: 1,
        yAxisIndex: 1,
        showSymbol: false,
        silent: true,
        tooltip: { show: false },
        connectNulls: false,
        lineStyle: { opacity: 0 },
        areaStyle: { color: "rgba(34,211,238,0.10)", origin: 0 },
        data: negativeFundingFill,
      },
      {
        name: "聚合资金费率",
        type: "line",
        xAxisIndex: 1,
        yAxisIndex: 1,
        showSymbol: true,
        symbolSize: 5,
        connectNulls: false,
        lineStyle: { color: "#2563eb", width: 2 },
        itemStyle: { color: "#2563eb" },
        data: healthyFunding,
        markLine: { silent: true, symbol: "none", lineStyle: { color: "#475569" }, data: [{ yAxis: 0 }] },
      },
      {
        name: "聚合资金费率（部分来源）",
        type: "line",
        xAxisIndex: 1,
        yAxisIndex: 1,
        showSymbol: true,
        symbolSize: 5,
        connectNulls: false,
        lineStyle: { color: "#2563eb", width: 2, type: "dashed" },
        itemStyle: { color: "#2563eb" },
        data: partialFunding,
      },
      {
        name: "资金费率覆盖变更观察",
        type: "scatter",
        xAxisIndex: 1,
        yAxisIndex: 1,
        symbol: "circle",
        symbolSize: 7,
        itemStyle: { color: "#2563eb", borderColor: "#bfdbfe", borderWidth: 1 },
        data: coverageChangeObservations,
        z: 6,
      },
      ...(showFundingVenues ? FUNDING_VENUES.map(([exchange, label, color]) => ({
        name: label,
        type: "line",
        xAxisIndex: 1,
        yAxisIndex: 1,
        showSymbol: false,
        connectNulls: false,
        lineStyle: { color, width: 1, opacity: 0.8 },
        itemStyle: { color },
        data: [
          ...alignedFunding.map((point) => {
            const venue = point?.venues?.find((item) => item.exchange === exchange);
            return venue?.status === "healthy" && venue.rate8h != null && Number.isFinite(Number(venue.rate8h))
              ? { value: Number(venue.rate8h) * 100, fundingPoint: point }
              : null;
          }),
          ...Array(futureSlots).fill(null),
        ],
      })) : []),
      {
        name: "Delta",
        type: "bar",
        xAxisIndex: 2,
        yAxisIndex: 2,
        barMaxWidth: 18,
        data: hasDelta ? candles.map((candle) => !hasCandleDelta(candle) ? null : ({ value: candle.deltaBase, candle, itemStyle: { color: candle.deltaBase >= 0 ? "#22d3ee" : "#fb7185", opacity: Math.min(1, 0.45 + Math.abs(candle.deltaPct ?? 0) / 100) } })) : [],
        markLine: { silent: true, symbol: "none", lineStyle: { color: "#475569" }, data: [{ yAxis: 0 }] },
      },
      {
        name: "VPIN",
        type: "line",
        xAxisIndex: 3,
        yAxisIndex: 3,
        showSymbol: false,
        connectNulls: false,
        lineStyle: { color: "#f59e0b", width: 1.5 },
        data: candles.map((candle) => ({ value: candle.vpin, candle })),
        markLine: { silent: true, symbol: "none", lineStyle: { color: "#92400e", type: "dashed" }, data: [{ yAxis: 0.7 }, { yAxis: 0.85 }] },
      },
    ],
  };
}

function xAxis(data, gridIndex, showLabels) {
  return {
    type: "category",
    gridIndex,
    data,
    boundaryGap: true,
    axisLine: { lineStyle: { color: "#334155" } },
    axisLabel: { color: "#64748b", show: showLabels, hideOverlap: true },
    axisTick: { show: false },
  };
}

function formatTooltip(params, hasDelta, symbol = "BTCUSDT", deltaSource = "monitor", candles = [], alignedFunding = []) {
  const entries = Array.isArray(params) ? params : [params];
  const indexedEntry = entries.find((item) => Number.isInteger(Number(item?.dataIndex)));
  const dataIndex = indexedEntry ? Number(indexedEntry.dataIndex) : -1;
  const candle = entries.find((item) => item.data?.candle)?.data?.candle
    || (dataIndex >= 0 ? candles[dataIndex] : null);
  const fundingPoint = entries.find((item) => item.data?.fundingPoint)?.data?.fundingPoint
    || (dataIndex >= 0 ? alignedFunding[dataIndex] : null);
  if (!candle) return "";
  const lines = [
    `<div style="margin-bottom:6px;color:#cbd5e1">${formatTime(candle.time)}</div>`,
    `开 ${formatPrice(candle.open)}　高 ${formatPrice(candle.high)}`,
    `低 ${formatPrice(candle.low)}　收 ${formatPrice(candle.close)}`,
    ...(hasDelta && hasCandleDelta(candle) ? [
      `<span style="color:#67e8f9">主动买 ${formatQuantity(candle.buyBase, symbol)}</span>`,
      `<span style="color:#fda4af">主动卖 ${formatQuantity(candle.sellBase, symbol)}</span>`,
      `<b>Delta ${formatSignedQuantity(candle.deltaBase, symbol)} (${candle.deltaPct == null ? "—" : candle.deltaPct.toFixed(2)}%)</b>`,
      ...(deltaSource === "kline" ? ["<span style=\"color:#94a3b8\">来源：Binance K线主动买量（实时监控流预热中）</span>"] : []),
    ] : ["<span style=\"color:#94a3b8\">监控买卖差暂无数据</span>"]),
    ...(candle.deltaStale ? ["<b>买卖差为上次有效值，等待恢复</b>"] : []),
    ...(candle.vpin == null ? [] : [
      `<span style="color:#fbbf24">VPIN ${candle.vpin.toFixed(3)}${candle.vpinZscore == null ? "" : ` · Z ${candle.vpinZscore.toFixed(2)}`}</span>`,
      candle.tofAlert || candle.vpinExtreme ? `<b style="color:#fca5a5">TOF ${candle.tofSeverity || "EXTREME"}</b>` : candle.vpinSpike ? "<span style=\"color:#fde68a\">VPIN SPIKE</span>" : "",
    ].filter(Boolean)),
    ...formatFundingTooltip(fundingPoint),
    `成交量 ${formatQuantity(candle.volumeBase, symbol)} · ${candle.tradeCount.toLocaleString()} 笔`,
  ];
  return `<div style="max-width:520px;white-space:normal;line-height:1.45">${lines.join("<br/>")}</div>`;
}

function formatFundingTooltip(point) {
  if (!point) return ["<span style=\"color:#94a3b8\">该时点无聚合资金费率观察</span>"];
  const sourceLabel = point.sourceCount >= 3 ? "3/3 来源" : point.sourceCount === 2 ? "2/3 来源（部分）" : "来源不足";
  const venues = FUNDING_VENUES.map(([exchange, label]) => {
    const venue = point.venues?.find((item) => item.exchange === exchange);
    if (!venue) return `<span style="color:#64748b">${label} 暂无</span>`;
    const native = formatNativeFundingRate(venue.rate, venue.intervalHours);
    const equivalent = formatFundingRate(venue.rate8h);
    const weight = venue.weight == null ? "OI 权重 —" : `OI 权重 ${(Number(venue.weight) * 100).toFixed(1)}%`;
    const sourceStatus = venue.status === "healthy" ? "正常" : venue.status === "stale" ? "过期" : "不可用";
    const observed = venue.sourceTimeMs == null ? "观察时间 —" : `观察 ${formatTime(venue.sourceTimeMs)}`;
    const settlement = venue.nextFundingTimeMs == null ? "下次结算 —" : `下次结算 ${formatTime(venue.nextFundingTimeMs)}`;
    return `<span style="color:#cbd5e1">${label} ${sourceStatus} · 原始 ${native} · 等值 ${equivalent} · ${weight} · ${observed} · ${settlement}</span>`;
  });
  return [
    `<b style="color:#93c5fd">聚合 ${formatFundingRate(point.close)} · ${sourceLabel}</b>`,
    `<span style="color:#94a3b8">实际观察 ${formatTime(point.observedAtMs || point.time)}</span>`,
    ...venues,
  ];
}

const timeFormatter = new Intl.DateTimeFormat("zh-CN", { timeZone: "Asia/Shanghai", year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false });
const timeLabels = new Map();
function formatTime(value) {
  const time = Number(value);
  if (!time || !Number.isFinite(time)) return "—";
  if (!timeLabels.has(time)) {
    if (timeLabels.size >= 20000) timeLabels.clear();
    timeLabels.set(time, timeFormatter.format(time));
  }
  return timeLabels.get(time);
}

function formatAgeLabel(value, now = Date.now()) {
  const timestamp = Number(value);
  if (!Number.isFinite(timestamp) || timestamp <= 0) return "等待数据";
  const ageMs = Math.max(0, Number(now) - timestamp);
  if (ageMs < 1_000) return "刚刚";
  if (ageMs < 60_000) return `${Math.floor(ageMs / 1_000)} 秒前`;
  return `${Math.floor(ageMs / 60_000)} 分钟前`;
}

export function formatFundingChange(value) {
  if (value === null || value === undefined || !Number.isFinite(Number(value))) return "—";
  const points = Number(value) * 100;
  return `${points >= 0 ? "+" : ""}${points.toFixed(4)} 个百分点`;
}

function formatFundingRate(value) {
  if (value === null || value === undefined || !Number.isFinite(Number(value))) return "—";
  const percent = Number(value) * 100;
  return `${percent >= 0 ? "+" : ""}${percent.toFixed(4)}% / 8小时`;
}

function formatNativeFundingRate(rate, intervalHours) {
  if (rate === null || rate === undefined || !Number.isFinite(Number(rate))) return "—";
  const hours = Number.isFinite(Number(intervalHours)) && Number(intervalHours) > 0 ? Number(intervalHours) : null;
  const percent = Number(rate) * 100;
  return `${percent >= 0 ? "+" : ""}${percent.toFixed(4)}%${hours == null ? "" : ` / ${hours}小时`}`;
}

function formatFundingStatus(payload, state, now) {
  if (state.phase === "error" && !payload) {
    return state.error === FUNDING_IDENTITY_ERROR
      ? "资金费率响应与当前交易对或周期不一致；价格、Delta 与 VPIN 继续独立更新"
      : "资金费率暂不可用，价格、Delta 与 VPIN 继续独立更新";
  }
  if (!payload) return state.phase === "loading" ? "正在读取聚合资金费率…" : "等待价格区间后读取聚合资金费率";
  if (payload.status === "disabled" || payload.enabled === false) return "聚合资金费率采集未启用；价格、Delta 与 VPIN 不受影响";
  const status = payload.status === "healthy" ? "3/3 来源正常" : payload.status === "partial" ? "2/3 来源，曲线以虚线显示" : "可用来源不足，曲线留空";
  const sourceFreshness = payload.sourceAsOfMs == null ? "来源时间未知" : `来源 ${formatAgeLabel(payload.sourceAsOfMs, now)}`;
  const observed = payload.latest?.observedAtMs == null ? "尚无观察点" : `最新观察 ${formatTime(payload.latest.observedAtMs)}`;
  const started = payload.collectionStartedAtMs == null ? "采集起点未知" : `采集始于 ${formatTime(payload.collectionStartedAtMs)}`;
  if (state.phase === "error") {
    const failure = state.error === FUNDING_IDENTITY_ERROR ? "响应标识不一致" : "刷新失败";
    return `最后已知数据已保留 · ${failure} · ${sourceFreshness} · ${observed} · ${started} · 启动前历史不补值；价格、Delta 与 VPIN 继续独立更新`;
  }
  const refreshing = state.phase === "refreshing" ? " · 刷新中" : "";
  return `${status} · ${sourceFreshness} · ${observed} · ${started} · 启动前历史不补值${refreshing}`;
}

export function mergeBinanceOrderflowPayload(current, next, maxCandles = 150) {
  if (!next) return current;
  if (!current || current.symbol !== next.symbol || current.interval !== next.interval) return next;
  const currentAsOf = Number(current.asOfMs);
  const nextAsOf = Number(next.asOfMs);
  // History and live requests run concurrently; ignore an older response so
  // it cannot roll the current, still-open candle back to stale values.
  if (!Array.isArray(next.candles) || next.candles.length === 0) return current;
  if (Number.isFinite(currentAsOf) && Number.isFinite(nextAsOf) && nextAsOf < currentAsOf) {
    const byTime = new Map(next.candles.map((candle) => [Number(candle.time), candle]));
    for (const candle of current.candles || []) byTime.set(Number(candle.time), candle);
    const candles = [...byTime.values()].sort((left, right) => left.time - right.time).slice(-maxCandles);
    return { ...current, candles };
  }
  const byTime = new Map((current.candles || []).map((candle) => [Number(candle.time), candle]));
  next.candles.forEach((candle) => {
    const previous = byTime.get(Number(candle.time));
    if (!hasCandleDelta(candle) && hasCandleDelta(previous)) {
      const retained = Object.fromEntries(
        ["buyBase", "sellBase", "buyQuote", "sellQuote", "deltaBase", "deltaQuote", "deltaPct"].map((key) => [key, previous[key]]),
      );
      byTime.set(Number(candle.time), { ...candle, ...retained, deltaStale: true });
    } else {
      byTime.set(Number(candle.time), candle);
    }
  });
  const candles = [...byTime.values()]
    .filter((candle) => Number.isFinite(Number(candle.time)))
    .sort((left, right) => Number(left.time) - Number(right.time))
    .slice(-maxCandles);
  const monitorFlowCandles = Math.max(Number(current.monitorFlowCandles || 0), Number(next.monitorFlowCandles || 0));
  return {
    ...current,
    ...next,
    monitorFlowCandles,
    source: monitorFlowCandles > 0 ? (current.source?.includes("monitor_flow") ? current.source : "binance_monitor_flow_with_futures_kline") : next.source,
    candles,
  };
}

function formatPrice(value) {
  return Number(value || 0).toLocaleString("en-US", { maximumFractionDigits: 2 });
}


function getDeltaMarkRule(symbol, interval = "1h") {
  const baseRule = DELTA_MARK_RULES[String(symbol || "BTCUSDT").toUpperCase()] || DELTA_MARK_RULES.BTCUSDT;
  const intervalMinutes = {
    "1m": 1,
    "5m": 5,
    "15m": 15,
    "30m": 30,
    "1h": 60,
    "4h": 240,
    "1d": 1440,
  }[interval] || 60;
  // Keep the user's 1h floors (BTC 1,000 coins / ETH 40M USDT), while
  // scaling the visual gate with sqrt(time) so a 1m candle is not silent and
  // a 1d candle is not marked on nearly every bar.
  const scale = Math.sqrt(intervalMinutes / 60);
  const threshold = baseRule.threshold * scale;
  return {
    ...baseRule,
    threshold,
    description: `${baseRule.mode === "quote" ? "|Delta|" : "|Delta|"} ≥ ${formatThreshold(threshold, baseRule.mode)}`,
  };
}

function formatThreshold(value, mode) {
  if (mode === "quote") {
    return `${(value / 1_000_000).toFixed(value >= 10_000_000 ? 1 : 2)}M USDT`;
  }
  return `${Math.round(value).toLocaleString("en-US")} BTC`;
}

function formatQuantity(value, symbol = "BTCUSDT") {
  const number = Number(value || 0);
  const absolute = Math.abs(number);
  const digits = absolute >= 100 ? 1 : absolute >= 1 ? 2 : absolute >= 0.01 ? 3 : 4;
  const asset = String(symbol || "BTCUSDT").toUpperCase().replace(/USDT$/, "");
  return `${number.toFixed(digits)} ${asset}`;
}

function formatSignedQuantity(value, symbol = "BTCUSDT") {
  const number = Number(value || 0);
  return `${number >= 0 ? "+" : "-"}${formatQuantity(Math.abs(number), symbol)}`;
}

function compactNumber(value) {
  const number = Number(value || 0);
  const absolute = Math.abs(number);
  if (absolute >= 1e9) return `${(number / 1e9).toFixed(2)}B`;
  if (absolute >= 1e6) return `${(number / 1e6).toFixed(2)}M`;
  if (absolute >= 1e3) return `${(number / 1e3).toFixed(1)}K`;
  return number.toFixed(0);
}

function hasCandleDelta(candle) {
  return Boolean(candle) && [candle.buyBase, candle.sellBase, candle.deltaBase].every((value) => (
    value != null && value !== "" && Number.isFinite(Number(value))
  ));
}
