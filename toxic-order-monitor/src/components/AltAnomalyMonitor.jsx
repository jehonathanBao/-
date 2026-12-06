import { useEffect, useMemo, useRef, useState } from "react";
import { fetchAltAnomalyEvents, fetchAltAnomalySummary } from "../api/altAnomaly.js";
import "../styles/alt-anomaly.css";

const REFRESH_MS = 10_000;
const STALE_MS = 90_000;
const MAX_EVENTS = 500;
const number = (value, digits = 0) => Number.isFinite(value) ? value.toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits }) : "—";
const percent = (value, digits = 2) => Number.isFinite(value) ? `${value > 0 ? "+" : ""}${number(value, digits)}%` : "未取得";
const time = (value) => Number.isFinite(value) && value > 0 ? new Date(value).toLocaleString("zh-CN", { hour12: false }) : "尚无记录";
const duration = (seconds) => Number.isFinite(seconds) ? (seconds >= 60 ? `${number(seconds / 60, seconds % 60 ? 1 : 0)} 分钟` : `${number(seconds)} 秒`) : "周期未知";
const gb = (bytes) => Number.isFinite(bytes) ? number(bytes / 1_000_000_000, 2) : "—";
const mib = (bytes) => Number.isFinite(bytes) ? number(bytes / 1024 ** 2) : "—";

function mergeEvents(existing, incoming, preferIncoming) {
  const byId = new Map(existing.map((event) => [event.id, event]));
  for (const event of incoming) {
    const previous = byId.get(event.id);
    if (!previous || event.updatedAtMs > previous.updatedAtMs || (preferIncoming && event.updatedAtMs === previous.updatedAtMs)) byId.set(event.id, event);
  }
  return [...byId.values()].sort((a, b) => b.updatedAtMs - a.updatedAtMs || b.id.localeCompare(a.id)).slice(0, MAX_EVENTS);
}

function useAltAnomaly() {
  const [state, setState] = useState({ summary: null, items: [], loading: true, busy: false, error: null,
    hasMore: false, loadedAt: null, hidden: document.visibilityState === "hidden", now: Date.now() });
  const actions = useRef({ loadMore: () => {} });
  useEffect(() => {
    let current = null;
    let timer;
    let disposed = false;
    let cursor = null;
    let hasMore = false;
    let hasOlder = false;
    let retainedCount = 0;

    const run = async (older = false) => {
      if (disposed || current || document.visibilityState === "hidden" || (older && (!hasMore || retainedCount >= MAX_EVENTS))) return;
      window.clearTimeout(timer);
      const controller = new AbortController();
      current = controller;
      setState((previous) => ({ ...previous, busy: true }));
      const results = await Promise.allSettled([
        ...(older ? [] : [fetchAltAnomalySummary({ signal: controller.signal })]),
        fetchAltAnomalyEvents({ limit: 100, ...(older ? { before: cursor } : {}), signal: controller.signal }),
      ]);
      if (disposed || controller.signal.aborted || current !== controller) return;
      const summaryResult = older ? null : results[0];
      const eventResult = results[results.length - 1];
      const error = results.find((result) => result.status === "rejected")?.reason || null;
      if (eventResult.status === "fulfilled") {
        if (older) hasOlder = true;
        if (older || !hasOlder) {
          cursor = eventResult.value.nextCursor;
          hasMore = eventResult.value.hasMore;
        }
      }
      setState((previous) => {
        const items = eventResult.status === "fulfilled"
          ? (hasOlder ? mergeEvents(previous.items, eventResult.value.items, !older) : eventResult.value.items)
          : previous.items;
        retainedCount = items.length;
        return { ...previous, summary: summaryResult?.status === "fulfilled" ? summaryResult.value : previous.summary,
          items, loading: false, busy: false, error, hasMore,
          loadedAt: error ? previous.loadedAt : Date.now(), now: Date.now() };
      });
      current = null;
      timer = window.setTimeout(() => run(), REFRESH_MS);
    };
    const visibility = () => {
      window.clearTimeout(timer);
      current?.abort();
      current = null;
      const hidden = document.visibilityState === "hidden";
      setState((previous) => ({ ...previous, hidden, busy: false, now: Date.now() }));
      if (!hidden) void run();
    };
    actions.current.loadMore = () => run(true);
    document.addEventListener("visibilitychange", visibility);
    void run();
    return () => {
      disposed = true;
      window.clearTimeout(timer);
      current?.abort();
      document.removeEventListener("visibilitychange", visibility);
    };
  }, []);
  return { ...state, loadMore: () => actions.current.loadMore() };
}

function monitorStatus(state) {
  const summary = state.summary;
  if (summary && (!summary.readOnly || summary.executionEnabled)) return { label: "运行边界异常", tone: "danger", detail: "服务未确认只读边界，请核对运行配置。本页面仅提供查询。" };
  if (state.error) {
    const code = state.error.code;
    const detail = code === "invalid_response" ? "接口数据格式异常。" : code === "http_401" || code === "http_403" ? "当前无权读取监控数据。" : code === "http_503" ? "服务暂不可达。" : "读取监控数据失败。";
    return { label: "连接失败", tone: "warning", detail: `${detail}${summary || state.items.length ? "保留上次结果，数据可能过期。" : "尚未取得有效结果，无法判断监控是否启用。"}` };
  }
  if (!summary) return { label: "正在读取", tone: "neutral", detail: "等待服务返回运行状态与真实事件。" };
  if (!summary.enabled || summary.status === "disabled") return { label: "未启用", tone: "neutral", detail: "当前未采集行情；保留的历史记录不代表实时监控。" };
  if (summary.status === "reconnecting") {
    const handshake = /^handshake_http_(\d{3})$/.exec(summary.lastWsError || "");
    const failure = { connect_timeout: "行情连接超时", heartbeat_timeout: "行情心跳超时", connection_refused: "行情连接被拒绝", network_address_unavailable: "行情网络地址不可用", network_io: "行情网络连接失败", websocket_url: "行情连接地址无效", websocket_closed: "行情连接已断开", websocket_protocol: "行情连接协议异常", websocket_capacity: "行情消息超过接收上限", consumer_backpressure: "行情处理队列已满", tls_error: "行情安全连接失败", websocket_error: "行情连接异常" }[summary.lastWsError] || (handshake ? `行情握手失败（HTTP ${handshake[1]}）` : "实时行情连接尚未恢复");
    return { label: "正在重连", tone: "warning", detail: `${failure}；${summary.lastDataAtMs ? "保留的数据可能过期，不能代表当前行情。" : "尚未收到实时行情；已有历史基线不等于订阅在线。"}` };
  }
  if (summary.status === "stale" || (summary.lastDataAtMs && state.now - summary.lastDataAtMs > STALE_MS)) return { label: "数据过期", tone: "warning", detail: "最新行情超过 90 秒未更新；保留的数据不能代表当前行情。" };
  if (summary.status === "degraded" && summary.droppedMessages > 0 && summary.windowCompleteness === "unknown") return { label: "降级运行", tone: "warning", detail: "曾发生进程内丢弃；分析窗口完整性尚未核验。近期背压与行情新鲜度见下方诊断。" };
  if (summary.status === "degraded" || summary.resources.pressure !== "normal" || summary.resources.backfillPaused || summary.resources.writesPaused) return { label: "降级运行", tone: "warning", detail: "部分数据或资源受限，请结合下方资源与事件缺项判断。" };
  if (["warming", "starting", "startup", "warming_up"].includes(summary.status) || !summary.lastDataAtMs) return { label: "起步基线", tone: "neutral", detail: "等待真实样本形成基线；起步事件仅作 C/B 观察。" };
  if (!["online", "live", "active", "healthy", "running"].includes(summary.status)) return { label: "状态待确认", tone: "warning", detail: "服务状态尚未识别，请核对运行状态。" };
  return { label: "在线", tone: "ok", detail: "只读公共行情。C/B 先观察，A/S 是否通知由服务端状态决定。" };
}

const notificationModes = { dry_run: "模拟通知 · 不外发", "dry-run": "模拟通知 · 不外发", disabled: "通知未启用", unconfigured: "专用频道未配置", missing_webhook: "专用频道未配置", invalid_webhook: "专用频道配置无效", live: "正式通知模式", enabled: "正式通知模式" };
const notificationStates = { eligible: "符合通知条件 · 待评估", suppressed: "未通知", pending: "等待通知", queued: "等待通知", sending: "发送中", sent: "已确认送达", delivered: "已确认送达", confirmed: "已确认送达", unknown: "结果未知 · 不自动重发", failed: "发送失败", retry: "等待重试", dry_run: "模拟通知 · 不外发", simulated: "模拟通知 · 不外发", disabled: "通知未启用" };
const reasons = {
  queued: "已进入持久化通知队列", delivery_started: "已开始发送，等待有效回执",
  restart_during_delivery: "发送过程中服务重启，结果待核查，禁止自动重发",
  event_closed: "事件已结束，不补发旧提醒", stale_or_previous_run: "事件超时或属于上次运行，不补发旧提醒",
  symbol_cooldown: "同币冷却期间，暂不重复通知",
  delivery_confirmed: "服务已验证 Discord 消息回执", delivery_unconfirmed: "回执不完整或目标不匹配，禁止自动重发",
  delivery_timeout: "发送超时，结果未知，禁止自动重发", delivery_transport_unknown: "发送连接中断，结果未知，禁止自动重发",
  discord_server_unknown: "通知服务返回错误，结果未知，禁止自动重发", invalid_webhook: "专用通知频道配置无效",
  notification_ineligible: "事件未通过 A/S 通知资格检查", invalid_event: "事件数据不完整，未发送通知",
  invalid_batch: "通知批次无效，未发送通知", client_build_failed: "通知连接初始化失败，未发送通知",
  historical_replay: "历史回放不补推", startup_observation_only: "起步基线仅观察",
  low_liquidity_observation_only: "低流动性，仅作观察", early_15s_observation_only: "15 秒早期异动仅作观察",
  strong_anomaly_confirmed: "强异常证据已确认，仍需通过发送检查", grade_c_b_display_only: "C/B 只作观察，不发送即时通知",
  observation_only: "C/B 只作观察，不发送即时通知", grade_below_a: "等级尚未达到 A/S", below_a: "等级尚未达到 A/S",
  historical: "历史回放不补推", historical_event: "历史回放不补推", startup: "起步基线仅观察", startup_baseline: "起步基线仅观察",
  low_liquidity: "低流动性，仅作观察", cooldown: "同币冷却期间，暂不重复通知", duplicate: "已归并同一事件，避免重复通知",
  rate_limited: "达到通知频率上限，等待合并", budget_exhausted: "小时通知预算已用尽", missing_webhook: "专用通知频道未配置",
  dry_run: "当前为模拟模式，不发送外部消息", disabled: "通知尚未启用", eligible: "证据达到通知条件，仍需通过发送检查",
  unknown: "发送结果不明确，禁止自动重发", transport_unknown: "发送结果不明确，禁止自动重发",
};
function reason(value) {
  if (/^discord_http_4\d\d$/.test(value || "")) return value === "discord_http_429" ? "Discord 限频，本次未送达" : "Discord 拒绝了本次通知";
  return reasons[value] || (/\p{Script=Han}/u.test(value || "") ? value : "具体原因待服务补充");
}
function eventType(event) {
  const up = event.direction === "up";
  if (!["up", "down"].includes(event.direction)) return "方向待确认";
  return {
    volume: up ? "放量上冲" : "放量下挫",
    oi_build: up ? "增仓上行 · 买盘占优" : "增仓下行 · 卖盘占优",
    oi_unwind: up ? "减仓急拉 · 挤空候选" : "减仓急跌 · 多头去杠杆候选",
    absorption: up ? "买盘受压候选" : "卖盘获撑候选",
  }[event.kind] || "异常类型待确认";
}

function Metric({ label, children, note }) {
  return <div className="alt-anomaly-metric"><dt>{label}</dt><dd>{children}</dd>{note && <small>{note}</small>}</div>;
}
function EventCard({ event }) {
  const startup = event.baselineState === "startup";
  const oiKnown = Number.isFinite(event.oiChangePct) && Number.isFinite(event.oiSpanSec) && event.oiSpanSec > 0;
  return (
    <article className={`alt-anomaly-event alt-anomaly-direction-${event.direction}`} aria-label={`${event.symbol} ${event.grade} 级异常`}>
      <header className="alt-anomaly-event-heading">
        <div className="alt-anomaly-event-title"><span className={`alt-anomaly-grade alt-anomaly-grade-${event.grade}`}>{event.grade}</span><strong>{event.symbol}</strong><span>{eventType(event)}</span></div>
        <div className="alt-anomaly-event-meta"><span>峰值 {event.peakGrade}</span><span>{event.closed ? "已结束" : "跟踪中"}</span><time>{time(event.updatedAtMs)}</time></div>
      </header>
      <dl className="alt-anomaly-event-metrics">
        <Metric label={`${duration(event.windowSec)}成交额`}>{Number.isFinite(event.notionalUsd) ? `${number(event.notionalUsd)} USDT` : "未取得"}</Metric>
        <Metric label="放量倍数" note={startup ? "起步规则，不冒充成熟基线" : undefined}>{Number.isFinite(event.volumeMultiple) ? `${number(event.volumeMultiple, 2)} 倍` : "不可用"}</Metric>
        <Metric label="价格变化">{percent(event.priceChangePct)}</Metric>
        <Metric label="净主动比例" note={Number.isFinite(event.netTakerRatio) ? `主动买入占比 ${number((event.netTakerRatio + 1) * 50, 1)}%` : undefined}>{percent(event.netTakerRatio === null ? null : event.netTakerRatio * 100, 1)}</Metric>
        <Metric label="持仓数量变化" note={oiKnown ? `实际跨度 ${duration(event.oiSpanSec)}` : "缺失不等于零变化"}>{oiKnown ? percent(event.oiChangePct) : "OI 未取得"}</Metric>
        <Metric label="等效 8 小时资金费率">{percent(event.fundingRate8h === null ? null : event.fundingRate8h * 100, 4)}</Metric>
      </dl>
      <div className="alt-anomaly-event-footer"><span>{startup ? "起步基线" : event.baselineState === "ready" ? "基线就绪" : "基线待确认"} · {number(event.baselineSamples)} / {number(event.baselineRequired)} 个同周期样本</span><span>{event.marketWide ? "市场共振 · 独立异常判断受限" : "未标记市场共振"}</span></div>
      <p className="alt-anomaly-notification"><strong>{notificationStates[event.notificationState] || "通知状态待确认"}</strong><span>{reason(event.notificationReason)}</span></p>
      <details className="alt-anomaly-details">
        <summary>查看触发证据与数据缺项{event.missing.length ? `（${event.missing.length} 项缺失）` : ""}</summary>
        <div className="alt-anomaly-evidence">
          <div><h4>触发证据与阈值</h4>{event.evidence.length ? <ul>{event.evidence.map((item, index) => <li key={index}>{item === "volume_expansion" ? "成交高于自身同周期常态" : item}</li>)}</ul> : <p>服务未提供具体证据，不能补造触发阈值。</p>}</div>
          <div><h4>数据缺项</h4>{event.missing.length ? <ul>{event.missing.map((item, index) => <li key={index}>{({ oi: "持仓数量数据未取得", funding: "资金费率未取得" })[item] || item}</li>)}</ul> : <p>本条事件未报告缺项。</p>}</div>
          <p>开始时间 {time(event.openedAtMs)} · 最近更新 {time(event.updatedAtMs)} · 规则 {event.policyVersion || "未提供"}</p>
          <p>通知资格：{event.notificationEligible ? "达到异常条件，送达状态以上方回执为准" : reason(event.qualificationReason)}</p>
        </div>
      </details>
    </article>
  );
}

function UsageBar({ label, used, limit, formatter, unit }) {
  const known = Number.isFinite(used) && Number.isFinite(limit) && limit > 0;
  const value = known ? Math.max(0, Math.min(100, used / limit * 100)) : 0;
  return <div className="alt-anomaly-usage"><div><strong>{label}</strong><span>{formatter(used)} / {formatter(limit)} {unit}</span></div>
    <div className="alt-anomaly-bar" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} {...(known ? { "aria-valuenow": Math.round(value) } : {})} aria-valuetext={known ? `${formatter(used)} / ${formatter(limit)} ${unit}` : "用量尚未取得"}><span style={{ width: `${value}%` }} /></div>
  </div>;
}
function Resources({ summary }) {
  const resources = summary.resources;
  const pressure = { normal: "资源正常", warning: "接近资源预警线", reclaim: "回收历史数据", reclaiming: "回收历史数据", critical: "资源严重不足", emergency: "紧急回收数据", exhausted: "资源预算已耗尽", write_paused: "磁盘接近上限", writes_paused: "磁盘接近上限", memory_pressure: "内存压力", low_disk: "文件系统可用空间不足", host_space_low: "宿主磁盘可用空间不足" }[resources.pressure] || "资源状态待确认";
  return <section className="alt-anomaly-resources" aria-label="资源预算">
    <div className="alt-anomaly-section-heading"><h3>150 GB 数据总预算</h3><span>{pressure}</span></div>
    <div className="alt-anomaly-resource-grid"><UsageBar label="数据磁盘用量" used={resources.diskUsedBytes} limit={resources.diskLimitBytes} formatter={gb} unit="GB" /><UsageBar label="进程内存用量" used={resources.memoryRssBytes} limit={resources.memoryLimitBytes} formatter={mib} unit="MiB" /></div>
    <div className="alt-anomaly-resource-facts"><span>外部日志及运维预留 {gb(resources.diskReservedBytes)} GB（计入总预算，非已用量）</span><span>文件系统可用 {gb(resources.filesystemFreeBytes)} GB</span><span>已回收 {gb(resources.reclaimedBytes)} GB</span><span>最近清理 {time(resources.lastCleanupMs)}</span></div>
    {(resources.backfillPaused || resources.writesPaused) && <div className="alt-anomaly-pause">{resources.backfillPaused && <p><strong>历史补齐已暂停</strong>：为资源和实时采集保留空间，缺少的历史样本仍标为未就绪。</p>}{resources.writesPaused && <p><strong>普通写入已暂停</strong>：资源保护正在限制数据落盘，不能把停止写入理解为市场没有异常。</p>}</div>}
    <details className="alt-anomaly-details"><summary>查看资源阈值与核验状态</summary><div className="alt-anomaly-evidence"><p>磁盘按十进制计算：1 GB = 1,000,000,000 字节。100 GB 提醒，120 GB 回收至 100 GB，135 GB 停非必要写入，145 GB 暂停普通写入。</p><p>内存按 MiB 计算：900 MiB 开始降级，1,200 MiB 暂停历史补齐，1,350 MiB 持续压力触发保存后退出；容器计划上限 1,536 MiB。</p><p>磁盘硬配额：{summary.quotaEnforced ? "服务报告已核验" : "尚未核验"}。内存硬限制：{summary.memoryHardLimitVerified ? "服务报告已核验" : "尚未核验"}。上限由服务报告，不代表本页面已验证硬配额。</p></div></details>
  </section>;
}

export default function AltAnomalyMonitor() {
  const state = useAltAnomaly();
  const [filter, setFilter] = useState("early");
  const status = monitorStatus(state);
  const groups = useMemo(() => ({ early: state.items.filter((event) => !event.closed && ["C", "B"].includes(event.grade)), strong: state.items.filter((event) => !event.closed && ["A", "S"].includes(event.grade)), closed: state.items.filter((event) => event.closed) }), [state.items]);
  const summary = state.summary;
  const emptyText = state.loading ? "正在读取事件" : status.label === "在线" ? "当前筛选暂无异常" : "当前没有可展示的事件记录";
  return <section className="alt-anomaly" aria-label="山寨异常监控">
    <div className={`alt-anomaly-status alt-anomaly-status-${status.tone}`} role="status" aria-live="polite"><strong>{status.label}</strong><span>{status.detail}</span></div>
    {state.hidden && <p className="alt-anomaly-note">页面在后台，已暂停刷新；返回后重新读取。</p>}
    <div className="alt-anomaly-intro"><p>覆盖 Binance 加密资产 USDT 永续合约，排除 BTC / ETH。异常等级表示该币的异常强度，不代表交易指令或收益概率。</p><span>{notificationModes[summary?.notificationMode] || "通知模式待确认"}</span></div>
    <dl className="alt-anomaly-overview"><Metric label="发现合约">{number(summary?.universeCount)}</Metric><Metric label="订阅覆盖">{number(summary?.connectedSymbols)}</Metric><Metric label="基线就绪">{number(summary?.baselineReadySymbols)}</Metric><Metric label={summary?.lossScope === "process_cumulative" ? "进程累计丢弃消息" : "丢弃消息（范围未说明）"}>{number(summary?.droppedMessages)}</Metric><Metric label="处理队列">{number(summary?.queueDepth)}</Metric><Metric label="最新行情">{time(summary?.lastDataAtMs)}</Metric></dl>
    <p className="alt-anomaly-note">当前背压：{summary?.backpressureState === "active" ? "正在发生丢弃" : summary?.backpressureState === "clear" ? "未观测到近期丢弃" : "未知"}；行情新鲜度：{summary?.inputFreshness === "fresh" ? "新鲜" : summary?.inputFreshness === "stale" ? "过期" : "未知"}；分析窗口完整性：{summary?.windowCompleteness === "unknown" ? "未知" : "未核验"}。累计计数只覆盖本进程，最近丢弃：{time(summary?.lastDropAtMs)}。</p>
    <div className="alt-anomaly-feed">
      <div className="alt-anomaly-section-heading"><h3>异常事件</h3><span>最近成功读取 {time(state.loadedAt)}</span></div>
      <div className="alt-anomaly-filters" role="group" aria-label="事件视图">{[["early", "早期异动 C/B"], ["strong", "强异常 A/S"], ["closed", "已结束"]].map(([key, label]) => <button type="button" key={key} aria-pressed={filter === key} onClick={() => setFilter(key)}>{label}<span>{groups[key].length}</span></button>)}</div>
      <p className="alt-anomaly-note">筛选与计数仅针对已读取的 {number(state.items.length)} 条记录。每次读取最多 100 条，页面最多保留 500 条。{filter === "early" ? "C 为初始异动，B 为明显异常，均不发送独立即时通知。" : filter === "strong" ? "A 为强异常，S 为极端异常；是否送达以事件通知回执为准。" : "已结束事件保留当时证据和峰值等级。"}</p>
      <div className="alt-anomaly-events" aria-busy={state.loading}>{groups[filter].length ? groups[filter].map((event) => <EventCard key={event.id} event={event} />) : <div className="alt-anomaly-empty"><strong>{emptyText}</strong><p>{status.label === "在线" ? "当前已读取记录没有符合此筛选的事件；可切换视图或读取更早记录。" : "请先结合顶部运行状态判断数据是否有效。"}</p></div>}</div>
      <div className="alt-anomaly-pagination">{state.hasMore && state.items.length < MAX_EVENTS ? <button type="button" disabled={state.busy || state.hidden} onClick={state.loadMore}>{state.busy ? "正在读取" : "加载更早事件"}</button> : <span>{state.items.length >= MAX_EVENTS ? "已达到页面 500 条展示上限" : state.loading ? "" : "已读取至当前记录末尾"}</span>}</div>
    </div>
    {summary ? <Resources summary={summary} /> : <section className="alt-anomaly-resources" aria-label="资源预算"><h3>资源状态尚未取得</h3><p>等待服务报告实际磁盘与内存用量。</p></section>}
  </section>;
}
