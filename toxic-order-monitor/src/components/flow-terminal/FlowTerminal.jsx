import { useId, useMemo, useState } from "react";
import { ArrowUpRightIcon, ArrowsPointingOutIcon } from "@heroicons/react/24/outline";
import { candleForEvent, candleDomain, clock, normalizeCandles, normalizeEvents, reading, signed, stamp } from "./model.js";

const directions = { buy: "买方", sell: "卖方", neutral: "中性" };
const tone = value => value === null ? "muted" : value > 0 ? "buy" : value < 0 ? "sell" : "muted";

export default function FlowTerminal({ candles = [], events = [], symbol = "BTC", interval = "5m", flowAvailable = true, loading = false, stale = false, paused = false, demo = false, onOpenEvent }) {
  const allCandles = useMemo(() => normalizeCandles(candles, symbol, flowAvailable), [candles, symbol, flowAvailable]);
  const allEvents = useMemo(() => normalizeEvents(events, symbol), [events, symbol]);
  const [recent, setRecent] = useState(false);
  const [mode, setMode] = useState("candles");
  const [filter, setFilter] = useState("all");
  const [picked, setPicked] = useState(null);
  const [hovered, setHovered] = useState(null);
  const rows = recent ? allCandles.slice(-24) : allCandles;
  const intervalMs = interval === "1h" ? 3_600_000 : 300_000;
  const domain = candleDomain(rows, intervalMs);
  const inRange = allEvents.filter(event => !domain || event.time >= domain[0] && event.time <= domain[1]);
  const latestEvent = inRange.at(-1) || allEvents.at(-1);
  const chosen = picked ? allEvents.find(event => event.id === picked) : latestEvent;
  const linkedCandle = candleForEvent(rows, chosen, intervalMs);
  const inspected = rows.find(row => row.time === hovered) || (chosen ? linkedCandle : rows.at(-1));
  const inspectEvent = hovered !== null ? inRange.filter(event => candleForEvent(rows, event, intervalMs)?.time === hovered).at(-1) : chosen;
  const current = rows.at(-1);
  const change = current && rows[0] ? (current.close / rows[0].close - 1) * 100 : null;
  const filtered = allEvents.filter(event => filter === "all" || event.direction === filter).slice(-7).reverse();
  function selectEvent(event) { setPicked(event.id); setHovered(null); }
  return <section className="flow-terminal" aria-label="价格与资金流联动工作台" data-paused={paused}>
    <header className="flow-market-header">
      <div className="flow-market-identity"><span className="flow-asset-icon" aria-hidden="true">{symbol === "BTC" ? "₿" : "Ξ"}</span><div><h2>{symbol}<span> / USDT</span></h2><p>永续合约 <i>·</i> BINANCE</p></div></div>
      <div className="flow-market-quote"><strong key={current?.close} className="flow-number-update">{reading(current?.close, 2)}</strong><span className={`flow-${tone(change)}`}>{signed(change, 2)}{change === null ? "" : "%"}<small>图示区间</small></span></div>
      <div className="flow-market-kpi"><span>最新 {interval} 买卖差</span><strong className={`flow-${tone(current?.delta ?? null)}`} key={current?.delta}>{signed(current?.delta)}<small>{symbol}</small></strong></div>
      <div className="flow-market-kpi"><span>图示区间事件</span><strong>{inRange.length.toString().padStart(2, "0")}<small>条</small></strong></div>
      <div className="flow-source-state"><i/><span>{demo ? "演示回放" : paused ? "已暂停" : loading ? "接入行情" : stale ? "保留快照" : current ? flowAvailable ? "行情已更新" : "仅价格行情" : "等待行情"}</span><small>{current ? stamp(current.time) : "—"}</small></div>
    </header>
    <div className="flow-workspace-grid">
      <section className="flow-chart-panel" aria-label="价格与买卖差图表">
        <header className="flow-panel-header"><div><span className="flow-section-tag">01</span><h3>价格 × 资金流</h3><span className="flow-panel-caption">{interval} · 同轴观察</span></div><div className="flow-chart-tools">
          <div className="flow-toggle" aria-label="行情样本范围"><button type="button" aria-pressed={!recent} onClick={() => { setRecent(false); setHovered(null); }}>完整区间</button><button type="button" aria-pressed={recent} onClick={() => { setRecent(true); setHovered(null); }}>最近 24 根</button></div>
          <div className="flow-toggle" aria-label="图表样式"><button type="button" aria-pressed={mode === "candles"} onClick={() => setMode("candles")}>K 线</button><button type="button" aria-pressed={mode === "line"} onClick={() => setMode("line")}>走势</button></div>
        </div></header>
        <div className="flow-chart-readout" aria-label="当前观察读数"><span>{inspected ? `${stamp(inspected.time)} · ${interval} 区间` : "对应行情待接入"}</span><span>收盘价 <b>{reading(inspected?.close, 2)}</b></span><span>主动买 <b className="flow-buy">{reading(inspected?.buy)}</b></span><span>主动卖 <b className="flow-sell">{reading(inspected?.sell)}</b></span><span>Δ <b className={`flow-${tone(inspected?.delta ?? null)}`}>{signed(inspected?.delta)}</b></span></div>
        <LinkedChart rows={rows} events={inRange} selected={chosen} inspected={inspected} mode={mode} intervalMs={intervalMs} onInspect={setHovered} onSelect={selectEvent} symbol={symbol}/>
        <footer className="flow-chart-footer"><span><i className="flow-legend-price"/>价格 <i className="flow-legend-buy"/>主动买入 <i className="flow-legend-sell"/>主动卖出 <i className="flow-legend-event"/>合约事件</span><span>{interval} 行情与事件窗口成交独立计量</span></footer>
      </section>
      <EventEvidence event={inspectEvent} inRange={!domain || Boolean(candleForEvent(rows, inspectEvent, intervalMs))} onOpenEvent={onOpenEvent} onFollow={() => { setPicked(null); setHovered(null); }} locked={picked !== null} symbol={symbol}/>
    </div>
    <section className="flow-event-tape" aria-label="事件时间轴">
      <header className="flow-panel-header"><div><span className="flow-section-tag">02</span><h3>资金事件</h3><span className="flow-panel-caption">点击一行，定位价格与证据</span></div><div className="flow-toggle" aria-label="资金事件方向筛选">{[["all", "全部"], ["buy", "买方"], ["sell", "卖方"]].map(([value, label]) => <button type="button" key={value} aria-pressed={filter === value} onClick={() => setFilter(value)}>{label}</button>)}</div></header>
      <div className="flow-tape-scroll"><div className="flow-tape-columns" aria-hidden="true"><span>时间 / 交易所</span><span>事件与方向</span><span>触发价</span><span>净主动成交</span><span>OI 变化</span><span>评级</span><span/></div>
      {filtered.length ? filtered.map(event => <button type="button" className={`flow-tape-row ${chosen?.id === event.id ? "is-selected" : ""}`} aria-label={`定位 ${clock(event.time)} ${directions[event.direction]}事件`} aria-pressed={chosen?.id === event.id} key={`${event.id}-${event.time}-${event.delta}`} onClick={() => selectEvent(event)}>
        <span><b>{clock(event.time)}</b><small>{event.venue.toUpperCase()}</small></span><span><i className={`flow-event-dot flow-${event.direction}`}/>{event.label}</span><span>{reading(event.price, 2)}</span><span className={`flow-${tone(event.delta)}`}>{signed(event.delta)}<small>{symbol}</small></span><span className={`flow-${tone(event.oi)}`}>{signed(event.oi, 2)}{event.oi === null ? "" : "%"}</span><span><b className={`flow-grade grade-${event.grade}`}>{event.grade}</b></span><ArrowUpRightIcon aria-hidden="true"/>
      </button>) : <div className="flow-tape-empty">{loading ? "正在接入资金事件…" : "当前方向暂无已加载事件"}</div>}</div>
      <footer className="flow-tape-footer"><span>{filtered.length} / {allEvents.length} 个已加载事件</span><span>评级沿用事件结论 · 公开成交行为观察</span></footer>
    </section>
  </section>;
}

function LinkedChart({ rows, events, selected, inspected, mode, intervalMs, onInspect, onSelect, symbol }) {
  const gradient = useId().replace(/:/g, "");
  const [start, end] = candleDomain(rows, intervalMs) || [events[0]?.time || 0, (events.at(-1)?.time || 0) + intervalMs];
  const values = [...rows.flatMap(row => [row.low, row.high]), ...events.map(event => event.price).filter(value => value !== null)];
  const min = values.length ? Math.min(...values) : 0, max = values.length ? Math.max(...values) : 1;
  const spread = Math.max(max - min, max * .001, 1);
  const x = time => 24 + (time - start) / Math.max(intervalMs, end - start) * 830;
  const y = price => 259 - (price - min + spread * .18) / (spread * 1.36) * 228;
  const flowMax = Math.max(1, ...rows.flatMap(row => [row.buy || 0, row.sell || 0]));
  const bodyWidth = Math.min(12, 630 / Math.max(1, rows.length));
  const path = rows.map((row, i) => `${i ? "L" : "M"}${x(row.time)},${y(row.close)}`).join(" ");
  const current = rows.at(-1);
  const hasFlow = rows.some(row => row.buy !== null && row.sell !== null);
  const selectedVisible = selected && selected.time >= start && selected.time <= end;
  const crossTime = inspected?.time ?? (selectedVisible ? selected.time : null);
  function pointer(event) {
    if (!rows.length) return;
    const box = event.currentTarget.getBoundingClientRect();
    const position = (event.clientX - box.left) / Math.max(1, box.width) * 950;
    const closest = rows.reduce((best, row) => Math.abs(x(row.time) - position) < Math.abs(x(best.time) - position) ? row : best, rows[0]);
    onInspect(closest.time);
  }
  function keyboard(event) {
    if (!rows.length || !["ArrowLeft", "ArrowRight", "Home", "End", "Escape"].includes(event.key)) return;
    event.preventDefault();
    const index = Math.max(0, rows.findIndex(row => row.time === inspected?.time));
    if (event.key === "Escape") onInspect(null);
    else onInspect(rows[event.key === "Home" ? 0 : event.key === "End" ? rows.length - 1 : Math.max(0, Math.min(rows.length - 1, index + (event.key === "ArrowLeft" ? -1 : 1)))].time);
  }
  return <div className="flow-chart-canvas" role="group" aria-label={`${symbol} 联动图表，左右方向键检查样本`} tabIndex={0} onKeyDown={keyboard}>
    <svg viewBox="0 0 950 432" role="img" aria-label={`${symbol} 价格、主动买卖量与合约事件共用时间轴`} onPointerMove={pointer} onPointerLeave={() => onInspect(null)}>
      <defs><linearGradient id={`area-${gradient}`} x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#83ada6" stopOpacity=".14"/><stop offset="1" stopColor="#83ada6" stopOpacity="0"/></linearGradient></defs>
      {[0, 1, 2, 3, 4].map(tick => { const price = min + spread * tick / 4; return <g className="flow-chart-grid" key={tick}><line x1="24" x2="860" y1={y(price)} y2={y(price)}/><text x="882" y={y(price) + 4}>{values.length ? reading(price, 0) : "—"}</text></g>; })}
      {[0, 1, 2, 3, 4, 5, 6].map(tick => <g className="flow-chart-grid" key={tick}><line x1={24 + tick * 138} x2={24 + tick * 138} y1="15" y2="408"/><text x={24 + tick * 138} y="427" textAnchor={tick === 0 ? "start" : "middle"}>{values.length ? clock(start + (end - start) * tick / 6) : "—"}</text></g>)}
      {inspected ? <rect className="flow-inspected-window" x={x(inspected.time) - bodyWidth} y="15" width={bodyWidth * 2} height="393"/> : null}
      {rows.length > 0 && (mode === "line" || !rows.every(row => row.ohlc)) ? <>{rows.length > 1 ? <path d={`${path} L${x(current.time)},279 L24,279 Z`} fill={`url(#area-${gradient})`}/> : null}<path d={path} className="flow-price-line" fill="none"/>{rows.length === 1 ? <circle cx={x(current.time)} cy={y(current.close)} r="3" fill="#b3d4c4"/> : null}</> : rows.map(row => <g className={`flow-candle flow-${tone(row.close - row.open)}`} key={row.time}><line x1={x(row.time)} x2={x(row.time)} y1={y(row.high)} y2={y(row.low)}/><rect x={x(row.time) - bodyWidth / 2} y={Math.min(y(row.open), y(row.close))} width={bodyWidth} height={Math.max(1.5, Math.abs(y(row.open) - y(row.close)))}/></g>)}
      {current ? <g className="flow-current-price"><line x1="24" x2="862" y1={y(current.close)} y2={y(current.close)}/><rect x="863" y={y(current.close) - 10} width="85" height="20" rx="2"/><text x="905" y={y(current.close) + 4} textAnchor="middle">{reading(current.close, 2)}</text></g> : null}
      <text x="24" y="312" className="flow-axis-title">主动成交 / {symbol}</text><line className="flow-volume-zero" x1="24" x2="860" y1="361" y2="361"/>
      {rows.map(row => row.buy !== null && row.sell !== null ? <g key={row.time} className="flow-volume-bars"><rect className="flow-volume-buy" x={x(row.time) - bodyWidth / 2} y={361 - row.buy / flowMax * 36} width={bodyWidth} height={row.buy / flowMax * 36}/><rect className="flow-volume-sell" x={x(row.time) - bodyWidth / 2} y="363" width={bodyWidth} height={row.sell / flowMax * 36}/></g> : null)}
      <text x="883" y="345" className="flow-buy">买入</text><text x="883" y="391" className="flow-sell">卖出</text>
      {!hasFlow ? <text x="435" y="350" textAnchor="middle" className="flow-missing-label">{rows.length ? "买卖量待接入 · 价格可独立观察" : "等待成交样本"}</text> : null}
      {events.map(event => { const eventY = event.price === null ? 281 : y(event.price); return <g key={event.id} className={`flow-chart-event flow-${event.direction} ${selected?.id === event.id ? "is-selected" : ""}`} role="button" tabIndex={0} aria-label={`定位图中 ${clock(event.time)} ${directions[event.direction]}事件`} onPointerMove={event => event.stopPropagation()} onClick={() => onSelect(event)} onKeyDown={key => { if (key.key === "Enter" || key.key === " ") { key.preventDefault(); onSelect(event); } }}>
        <line x1={x(event.time)} x2={x(event.time)} y1={eventY} y2="290"/><circle className="flow-event-hit" cx={x(event.time)} cy={eventY} r="14"/><circle className="flow-event-ring" cx={x(event.time)} cy={eventY} r={selected?.id === event.id ? "10" : "6"}/><circle cx={x(event.time)} cy={eventY} r="3"/><text x={x(event.time)} y={eventY - 16} textAnchor="middle">{event.grade}</text><title>{event.label} · {event.price === null ? "触发价缺失" : reading(event.price, 2)} · Δ {signed(event.delta)} {symbol}</title>
      </g>; })}
      {crossTime !== null ? <g className="flow-crosshair"><line x1={x(crossTime)} x2={x(crossTime)} y1="15" y2="408"/>{inspected ? <circle cx={x(crossTime)} cy={y(inspected.close)} r="3.5"/> : null}<rect x={Math.min(787, Math.max(24, x(crossTime) - 32))} y="408" width="64" height="22" rx="2"/><text x={Math.min(819, Math.max(56, x(crossTime)))} y="423" textAnchor="middle">{clock(crossTime)}</text></g> : null}
    </svg>
    {!values.length ? <div className="flow-chart-empty"><ArrowsPointingOutIcon aria-hidden="true"/><strong>等待市场数据</strong><p>价格与成交接入后在同一时间轴展示</p></div> : !rows.length ? <span className="flow-chart-fallback">仅显示事件触发价 · 连续行情待接入</span> : null}
  </div>;
}

function EventEvidence({ event, inRange, symbol, onOpenEvent, onFollow, locked }) {
  const total = event?.buy !== null && event?.sell !== null ? (event?.buy || 0) + (event?.sell || 0) : null;
  const ratio = total > 0 ? event.buy / total : null;
  return <aside className="flow-evidence" aria-label="联动事件证据">
    <header className="flow-panel-header"><div><span className="flow-section-tag">↗</span><h3>事件透视</h3></div><button className={`flow-follow ${locked ? "is-locked" : ""}`} type="button" onClick={onFollow}>{locked ? "返回最新" : "跟随最新"}</button></header>
    {event ? <div className="flow-evidence-body">
      <div className="flow-evidence-eyebrow"><span>{stamp(event.time)}</span><span className={`flow-grade grade-${event.grade}`}>{event.grade}</span></div>
      <h4 key={event.id}><i className={`flow-event-dot flow-${event.direction}`}/>{event.label}</h4>
      <p className="flow-evidence-subtitle">{event.venue.toUpperCase()} <i>·</i> {event.window ? `${event.window}s 观察窗口` : "事件窗口待确认"}<span>{event.flowLabel}</span></p>
      <div className="flow-evidence-delta"><span>净主动成交</span><strong className={`flow-${tone(event.delta)}`} key={`${event.id}-${event.delta}`}>{signed(event.delta)}<small>{symbol}</small></strong></div>
      <div className="flow-pressure-labels"><span>买方 <b className="flow-buy">{reading(event.buy)}</b></span><span>卖方 <b className="flow-sell">{reading(event.sell)}</b></span></div>
      <div className="flow-pressure-meter" aria-label={ratio === null ? "买卖占比缺失" : `买方占比 ${reading(ratio * 100)}%`}><i className="flow-pressure-buy" style={{ transform: `scaleX(${ratio ?? 0})` }}/><i className="flow-pressure-sell" style={{ transform: `scaleX(${ratio === null ? 0 : 1 - ratio})` }}/></div>
      <dl className="flow-evidence-facts"><div><dt>触发价格</dt><dd>{reading(event.price, 2)}<small>USDT</small></dd></div><div><dt>窗口价格变化</dt><dd className={`flow-${tone(event.priceMove)}`}>{signed(event.priceMove, 2)}{event.priceMove === null ? "" : "%"}</dd></div><div><dt>持仓变化 OI</dt><dd className={`flow-${tone(event.oi)}`}>{signed(event.oi, 2)}{event.oi === null ? "" : "%"}</dd></div><div><dt>{event.qualityLabel}</dt><dd>{reading(event.quality, 0)}<small>/100</small></dd></div></dl>
      <div className="flow-evidence-note"><span>观察依据</span><p>{event.reason || (event.delta === null ? "主动成交证据待补充。" : `${event.delta >= 0 ? "买方" : "卖方"}净主动成交 ${reading(Math.abs(event.delta))} ${symbol}。${event.oi === null ? "持仓证据暂缺。" : `同步窗口 OI ${signed(event.oi, 2)}%。`}`)}</p></div>
      {!inRange ? <p className="flow-outside-note">此事件在当前行情区间之外</p> : null}
      {onOpenEvent ? <button className="flow-open-detail" type="button" onClick={() => onOpenEvent(event.rawId)}>查看完整事件证据 <ArrowUpRightIcon aria-hidden="true"/></button> : null}
    </div> : <div className="flow-evidence-empty"><span>↗</span><h4>等待资金事件</h4><p>选择图上的事件标记，价格、买卖量与持仓证据将在这里联动。</p></div>}
  </aside>;
}
