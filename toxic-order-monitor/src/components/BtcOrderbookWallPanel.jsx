import { useEffect, useState } from "react";
import { fetchBtcOrderbookWall } from "../api/btcOrderbookWall.js";
import "../styles/btc-orderbook-wall.css";

const POLL_MS = 2000;
const STALE_MS = 3000;
const LIMIT = 30;
const NOTIFICATIONS = {
  enabled: "通知已启用", dry_run: "演练模式，不发送通知", unconfigured: "通知未配置", disabled: "通知已关闭",
};
const DELIVERIES = {
  not_queued: "未入队", queued: "排队中", pending: "排队中", retry: "等待重试",
  sent: "已送达", delivered: "已送达", failed: "发送失败", suppressed: "已抑制",
  expired: "已过期", rejected: "已拒绝", uncertain: "送达未确认", sending: "发送中",
};
const EVENTS = {
  threshold_crossed: "已确认新增越线", first_observed: "首次观察，新增量未知",
  increased: "挂单明显加量", reduced: "挂单大幅减少", disappeared: "该价位挂单已消失",
};
const WALL_STATUSES = { active: "已观察", out_of_range: "范围外", unknown: "状态未确认", removed: "已消失" };
const ORIGINS = {
  first_observed: "首次观察", threshold_crossed: "已知新增越线", snapshot: "原有挂单",
  baseline: "原有挂单", existing: "原有挂单", entered_range: "旧挂单进入范围",
};
const format = (value, digits = 8) => value == null ? "未知"
  : value.toLocaleString("zh-CN", { maximumFractionDigits: digits });

function ObservationTime({ value }) {
  if (value == null) return <>未知</>;
  const date = new Date(value);
  return <time dateTime={date.toISOString()} title={date.toLocaleString("zh-CN", { hour12: false })}>
    {date.toLocaleString("zh-CN", { month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false })}
  </time>;
}

function useWallObservation() {
  const [observation, setObservation] = useState({ data: null, failed: false, expiresAt: null });
  const [visible, setVisible] = useState(() => document.visibilityState !== "hidden");
  const [motion, setMotion] = useState(false);
  const [clock, setClock] = useState(() => performance.now());

  useEffect(() => {
    let stopped = false;
    let request = null;
    let pollTimer;
    const media = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    const isVisible = () => document.visibilityState !== "hidden";
    const refreshMotion = () => setMotion(!media?.matches && document.documentElement.dataset.motion !== "off");

    async function refresh() {
      if (stopped || request || !isVisible()) return;
      const controller = new AbortController();
      request = controller;
      const startedAt = performance.now();
      try {
        const data = await fetchBtcOrderbookWall({ limit: LIMIT, signal: controller.signal });
        if (!stopped && !controller.signal.aborted && isVisible()) {
          // Server timestamps share a clock; local monotonic time accounts for
          // the entire request and display age without trusting the PC clock.
          const expiresAt = data.asOfMs != null && data.sourceAsOfMs != null
            && data.sourceAsOfMs <= data.asOfMs + 1000
            ? startedAt + STALE_MS - Math.max(0, data.asOfMs - data.sourceAsOfMs) : null;
          setObservation(previous => ({ data, failed: false,
            expiresAt: expiresAt != null && previous.expiresAt != null
              && previous.data?.sourceAsOfMs === data.sourceAsOfMs
              ? Math.min(expiresAt, previous.expiresAt) : expiresAt }));
          setClock(performance.now());
        }
      } catch {
        if (!stopped && !controller.signal.aborted && isVisible()) {
          setObservation(previous => ({ ...previous, failed: true }));
          setClock(performance.now());
        }
      } finally {
        request = null;
        // A visibility return waits for the aborted request to settle before resuming.
        if (!stopped && controller.signal.aborted && isVisible()) void refresh();
      }
    }

    function onVisibility() {
      const active = isVisible();
      setVisible(active);
      setClock(performance.now());
      window.clearInterval(pollTimer);
      if (active) {
        void refresh();
        pollTimer = window.setInterval(refresh, POLL_MS);
      } else {
        request?.abort();
      }
    }

    const observer = new MutationObserver(refreshMotion);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-motion"] });
    media?.addEventListener?.("change", refreshMotion);
    document.addEventListener("visibilitychange", onVisibility);
    refreshMotion();
    onVisibility();
    return () => {
      stopped = true;
      window.clearInterval(pollTimer);
      request?.abort();
      observer.disconnect();
      media?.removeEventListener?.("change", refreshMotion);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  const expiresAt = observation.expiresAt;
  useEffect(() => {
    if (!visible || expiresAt == null) return undefined;
    const delay = expiresAt + 1 - performance.now();
    if (delay <= 0) return undefined;
    const timer = window.setTimeout(() => setClock(performance.now()), delay);
    return () => window.clearTimeout(timer);
  }, [expiresAt, visible]);

  return { ...observation, visible, motion, now: Math.max(clock, performance.now()) };
}

export default function BtcOrderbookWallPanel() {
  const { data, failed, expiresAt, visible, motion, now } = useWallObservation();
  const sourceFresh = expiresAt != null && now <= expiresAt;
  const live = Boolean(data?.enabled && data.midPrice != null && ["live", "live_partial"].includes(data.status)
    && data.sourceStatus === "live" && sourceFresh && !failed && !data.errorCode);
  const syncing = data?.status === "syncing" || data?.sourceStatus === "syncing";
  const stale = Boolean(failed || (data?.enabled && (data.status === "stale" || data.sourceStatus === "stale"
    || data.status === "storage_unavailable" || data.errorCode || (data.sourceAsOfMs != null && !sourceFresh)
    || (!syncing && !live))));
  let status = "正在读取盘口";
  if (failed) status = "数据过期 · 接口读取失败";
  else if (data?.status === "storage_unavailable") status = "数据过期 · 记录存储不可用";
  else if (data && (!data.enabled || data.status === "disabled")) status = "监测未启用";
  else if (syncing) status = stale ? "数据过期 · 同步中，状态未确认" : "同步中 · 状态未确认";
  else if (data && !live) status = "数据过期 · 状态未确认";
  else if (live) status = data.coverage.fullBandCovered ? "连续更新中" : "连续更新中，但存量覆盖不完整";

  const walls = data?.walls ?? [];
  const events = data?.recentEvents ?? [];
  const plotted = walls.filter(wall => wall.status === "active" && wall.quantityBtc > 1000
    && wall.price != null && wall.distancePct > 0 && wall.distancePct <= 2);
  const scale = Math.max(1000, ...plotted.map(wall => wall.quantityBtc));
  const coverageWidth = value => Math.min(2, Math.max(0, value ?? 0)) / 4 * 100;
  const bidUnknown = live ? 50 - coverageWidth(data?.coverage.bidPct) : 50;
  const askUnknown = live ? 50 - coverageWidth(data?.coverage.askPct) : 50;

  return <section className="btc-wall-panel console-panel" aria-label="BTC 盘口大单"
    data-motion={live && visible && motion ? "on" : "off"} data-current={live ? "true" : "false"} data-stale={stale ? "true" : "false"}>
    <header className="btc-wall-header">
      <div><h2>BTC 盘口大单</h2><p>Binance · BTCUSDT · USDT 本位永续</p></div>
      <div className="btc-wall-boundary">只读观察 · 交易执行关闭</div>
    </header>
    <div className="btc-wall-status-row">
      <span className="btc-wall-status" role="status">{status}</span>
      <span aria-label="通知状态">{NOTIFICATIONS[data?.notification.status] ?? "通知状态未知"}</span>
    </div>
    <p className="btc-wall-rule">单一价位挂单量 &gt; 1,000 BTC，距盘口中间价上下各 2%（含边界）；不跨价位累计。</p>
    <div className="btc-wall-metrics">
      <span aria-label="盘口中间价">盘口中间价 <strong>{format(data?.midPrice, 2)}</strong> USDT</span>
      <span>行情时间 <ObservationTime value={data?.sourceAsOfMs} /></span>
      <span>接口时间 <ObservationTime value={data?.asOfMs} /></span>
    </div>
    <div className="btc-wall-chart" role="img" aria-label="盘口大单距离图：左侧买墙，右侧卖墙，灰色为存量未确认区域">
      <div className="btc-wall-axis-band">
        <div className="btc-wall-unknown btc-wall-unknown-bid" data-testid="btc-wall-unknown-bid" style={{ width: `${bidUnknown}%` }} />
        <div className="btc-wall-unknown btc-wall-unknown-ask" data-testid="btc-wall-unknown-ask" style={{ width: `${askUnknown}%` }} />
        <div className="btc-wall-midline" />
        <span className="btc-wall-side-label btc-wall-side-bid">买墙 · 下方托盘</span>
        <span className="btc-wall-side-label btc-wall-side-ask">卖墙 · 上方压单</span>
        {plotted.map(wall => <div key={wall.wallId} className="btc-wall-bar" data-testid={`btc-wall-${wall.wallId}`}
          data-side={wall.side} aria-label={`${wall.side === "bid" ? "买墙" : "卖墙"} ${format(wall.price)} USDT，${format(wall.quantityBtc)} BTC`}
          title={`${format(wall.price)} USDT · ${format(wall.quantityBtc)} BTC`}
          style={{ left: `${50 + (wall.side === "bid" ? -1 : 1) * wall.distancePct * 25}%`, height: `${wall.quantityBtc / scale * 80}px` }} />)}
      </div>
      <div className="btc-wall-axis-labels"><span>−2%</span><span>−1%</span><span>中间价 · 0%</span><span>+1%</span><span>+2%</span></div>
    </div>
    <div className="btc-wall-chart-notes">
      <span>柱高共用线性刻度：满高 {format(scale)} BTC</span>
        <span>{live ? "连续存量覆盖" : "上次观察覆盖"}：买方 {format(data?.coverage.bidPct, 4)}% · 卖方 {format(data?.coverage.askPct, 4)}%</span>
    </div>
    <p className="btc-wall-coverage">{!live ? "当前覆盖未确认；保留的数量与覆盖范围仅为上次观察，不代表当前盘口。" : data?.coverage.fullBandCovered
      ? "当前已覆盖目标区间；仅代表公开盘口可见挂单。"
      : "存量覆盖不完整：灰色为未确认区域，未覆盖区域的存量挂单未知；远端已观察价位不代表中间区域完整。"}</p>
    {!live && walls.length > 0 && <p className="btc-wall-warning">保留最后一次观察，图中挂单当前状态未确认。</p>}
    <div className="btc-wall-table-scroll" role="region" aria-label="已观察挂单表格，可横向滚动" tabIndex={0}>
      <table aria-label="已观察挂单"><caption>已观察挂单 · 最多 {LIMIT} 条</caption>
        <thead><tr><th scope="col">方向</th><th scope="col">价格 / USDT</th><th scope="col">数量 / BTC</th>
          <th scope="col">距中间价</th><th scope="col">状态 / 来源</th><th scope="col">首次观察</th><th scope="col">最近观察</th></tr></thead>
        <tbody>{walls.length ? walls.map(wall => <tr key={wall.wallId}>
          <td data-side={wall.side}>{wall.side === "bid" ? "买墙" : "卖墙"}</td>
          <td>{format(wall.price, 2)}</td><td>{format(wall.quantityBtc)}</td>
          <td>{wall.distancePct == null ? "未知" : `${wall.side === "bid" ? "−" : "+"}${format(wall.distancePct, 4)}%`}</td>
          <td>{live ? WALL_STATUSES[wall.status] : WALL_STATUSES.unknown} · {ORIGINS[wall.origin] ?? "来源未确认"}</td>
          <td><ObservationTime value={wall.firstSeenMs} /></td><td><ObservationTime value={wall.lastSeenMs} /></td>
        </tr>) : <tr><td colSpan={7}>{live ? "未发现已观察到的大单" : "暂无可确认的挂单记录"}</td></tr>}</tbody>
      </table>
    </div>
    <div className="btc-wall-table-scroll" role="region" aria-label="最近盘口事件表格，可横向滚动" tabIndex={0}>
      <table aria-label="最近盘口事件"><caption>最近盘口事件 · 最多 {LIMIT} 条</caption>
        <thead><tr><th scope="col">事件</th><th scope="col">方向</th><th scope="col">价格 / USDT</th>
          <th scope="col">观察时 / BTC</th><th scope="col">前值 / BTC</th><th scope="col">净变化 / BTC</th>
          <th scope="col">观察时间</th><th scope="col">通知状态</th></tr></thead>
        <tbody>{events.length ? events.map(event => <tr key={event.eventId}>
          <td>{event.transient ? "短暂大挂单（已结束）" : EVENTS[event.eventType]}{event.transient && <div>{EVENTS[event.eventType]} · 消失时间 <ObservationTime value={event.endedAtMs} /></div>}</td><td data-side={event.side}>{event.side === "bid" ? "买墙" : "卖墙"}</td>
          <td>{format(event.price, 2)}</td><td>{format(event.quantityBtc)}</td>
          <td>{format(event.previousQuantityBtc)}</td><td>{format(event.addedQuantityBtc)}</td>
          <td><ObservationTime value={event.observedAtMs} /></td><td>{DELIVERIES[event.deliveryStatus] ?? "送达状态未知"}</td>
        </tr>) : <tr><td colSpan={8}>暂无已记录事件</td></tr>}</tbody>
      </table>
    </div>
    <p className="btc-wall-disclaimer">公开盘口是同一价位的挂单汇总，不是某个人的一笔委托，也不是已成交量。挂单变化不直接归因为撤单或成交，不构成交易建议。</p>
  </section>;
}
