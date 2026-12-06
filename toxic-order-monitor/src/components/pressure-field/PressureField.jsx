import { useEffect, useId, useMemo, useState } from "react";
import { ArrowUpRightIcon, PauseIcon, PlayIcon } from "@heroicons/react/24/outline";
import { clock, normalizeEvents, reading, signed, stamp } from "../flow-terminal/model.js";
import { pressureGeometry, pressureScale } from "./model.js";
import usePressureHistory from "./usePressureHistory.js";

const directionName = delta => delta > 0 ? "买方占优" : delta < 0 ? "卖方占优" : "买卖均衡";
const side = delta => delta > 0 ? "buy" : delta < 0 ? "sell" : "neutral";

export default function PressureField({ trend, events = [], symbol = "BTC", loading = false, stale = false, eventsStale = false, paused = false, demo = false, now, onOpenEvent }) {
  // A symbol-keyed inner workspace cannot inherit paused snapshots or event locks.
  return <PressureWorkspace key={symbol} {...{ trend, events, symbol, loading, stale, eventsStale, paused, demo, now, onOpenEvent }}/>;
}

function PressureWorkspace({ trend, events, symbol, loading, stale, eventsStale, paused, demo, now, onOpenEvent }) {
  const [held, setHeld] = useState(false);
  const [selected, setSelected] = useState(null);
  const [filter, setFilter] = useState("all");
  const stopped = held || paused;
  const { current, history, delayed, motion, now: observedNow } = usePressureHistory(trend, symbol, { paused: stopped, stale, now });
  const normalizedEvents = useMemo(() => normalizeEvents(events, symbol), [events, symbol]);
  const [lastEvents, setLastEvents] = useState(normalizedEvents);
  useEffect(() => { if (!eventsStale) setLastEvents(normalizedEvents); }, [normalizedEvents, eventsStale]);
  const loadedEvents = eventsStale ? lastEvents : normalizedEvents;
  const event = selected || loadedEvents.at(-1);
  const rows = loadedEvents.filter(item => filter === "all" || item.direction === filter).slice(-8).reverse();
  const scale = pressureScale(history, symbol);
  const state = stopped ? "画面已暂停" : delayed ? "数据已延迟" : !current ? (loading ? "正在接入" : "等待数据") : demo ? "样本回放" : "实时快照";

  return <section className="pf-studio" aria-label="资金压力场工作台" data-motion={motion ? "on" : "off"} data-source-time={current?.time ?? ""}>
    <header className="pf-header">
      <div className="pf-title"><span className="pf-asset">{symbol}</span><div><h2>资金压力场</h2><p>永续合约 · 主动成交行为</p></div></div>
      <div className="pf-live-state"><span className={`pf-status ${delayed ? "is-delayed" : ""}`}><i/>{state}</span><time>{current ? stamp(current.time) : "尚无有效快照"}</time></div>
      <button className="pf-pause" type="button" disabled={paused} aria-pressed={stopped} onClick={() => setHeld(value => !value)}>{stopped ? <PlayIcon aria-hidden="true"/> : <PauseIcon aria-hidden="true"/>}{stopped ? "继续画面" : "暂停画面"}</button>
    </header>

    <div className="pf-layout">
      <div className="pf-live-workspace">
        <div className="pf-field-caption"><span><b>60 秒</b>滚动成交窗口</span><span>厚度映射成交量 · 交界映射买方占比</span></div>
        <div className="pf-readings">
          <div className="pf-reading pf-buy"><span><i/>主动买入</span><strong aria-label="实时主动买量">{reading(current?.buy)}<small>{symbol}</small></strong></div>
          <div className="pf-balance-reading"><span>{current?.total === 0 ? "当前窗口无主动成交" : current ? directionName(current.delta) : "等待真实成交流"}</span><strong aria-label="实时买方占比">{current && current.total > 0 ? `${reading(current.buyRatio * 100)}%` : "—"}</strong><small>买方占比</small></div>
          <div className="pf-reading pf-sell"><span>主动卖出<i/></span><strong aria-label="实时主动卖量">{reading(current?.sell)}<small>{symbol}</small></strong></div>
        </div>
        <PressureCanvas current={current} scale={scale} symbol={symbol}/>
        <div className="pf-field-ledger"><span>净主动成交 <strong className={`pf-${side(current?.delta)}`}>{signed(current?.delta)} <small>{symbol}</small></strong></span><span>双边总量 <b>{reading(current?.total)} {symbol}</b></span><span>厚度满刻度 <b>{reading(scale, 0)} {symbol}</b></span></div>
        {delayed ? <p className="pf-notice" role="status">保留最后有效快照；数据恢复前，流带停止变化。</p> : !current ? <p className="pf-notice">接入有效买卖量后显示压力形态；缺失数据不按零成交处理。</p> : null}
        <SessionHistory history={history}/>
      </div>
      <EventEvidence event={event} symbol={symbol} observedNow={observedNow} eventsStale={eventsStale} onOpenEvent={onOpenEvent} locked={selected !== null} onFollow={() => setSelected(null)}/>
    </div>

    <section className="pf-events" aria-label="资金事件轨迹">
      <header><div><h3>资金事件轨迹</h3><span>点击事件，展开当时的成交证据</span></div><div className="pf-filters" aria-label="资金事件方向筛选">{[["all", "全部"], ["buy", "买方"], ["sell", "卖方"]].map(([value, label]) => <button type="button" key={value} aria-pressed={filter === value} onClick={() => setFilter(value)}>{label}</button>)}</div></header>
      <div className="pf-event-rail">{rows.length ? rows.map(item => <button key={item.id} type="button" className={`pf-event ${event?.id === item.id ? "is-selected" : ""}`} aria-label={`查看事件 ${clock(item.time)} ${item.label}`} aria-pressed={event?.id === item.id} onClick={() => setSelected(item)}>
        <div><time>{clock(item.time)}</time><span className={`pf-grade pf-grade-${item.grade}`}>{item.grade}</span></div><span className="pf-event-name"><i className={`pf-event-direction pf-${item.direction}`}/>{item.label}</span><strong className={`pf-${side(item.delta)}`}>{signed(item.delta)} <small>{symbol}</small></strong><span className="pf-event-source">{item.venue} · {item.window ? `${item.window}s` : "窗口待确认"}<ArrowUpRightIcon aria-hidden="true"/></span>
      </button>) : <div className="pf-event-empty">{loading ? "正在读取事件" : "当前方向暂无已加载事件"}<span>实时压力场独立更新，不需要等待事件触发。</span></div>}</div>
      <footer><span>显示 {rows.length} / {loadedEvents.length} 个已加载事件</span><span>历史事件与上方实时 60 秒窗口独立计量</span></footer>
    </section>
  </section>;
}

function PressureCanvas({ current, scale, symbol }) {
  const id = useId().replace(/:/g, "");
  const geometry = pressureGeometry(current, scale);
  const { boundary, buyPath, sellPath, buyThickness, sellThickness } = geometry;
  return <div className="pf-canvas"><svg viewBox="0 0 1000 310" role="img" aria-label={`${symbol} 买卖成交压力，厚度为成交量，交界为买方占比`}>
    <defs>
      <linearGradient id={`${id}-buy`} x1="0" x2="1"><stop offset="0%" stopColor="#c1dfdc"/><stop offset="58%" stopColor="#68b1aa"/><stop offset="100%" stopColor="#177b73"/></linearGradient>
      <linearGradient id={`${id}-sell`} x1="0" x2="1"><stop offset="0%" stopColor="#b46375"/><stop offset="48%" stopColor="#cc91a0"/><stop offset="100%" stopColor="#eddae0"/></linearGradient>
      <linearGradient id={`${id}-sheen`} x1="0" x2="0" y1="0" y2="1"><stop offset="0%" stopColor="#fff" stopOpacity=".7"/><stop offset="50%" stopColor="#fff" stopOpacity="0"/><stop offset="100%" stopColor="#193450" stopOpacity=".16"/></linearGradient>
    </defs>
    <g className="pf-grid" aria-hidden="true">{[0, 1, 2, 3, 4].map(index => <g key={index}><line x1={100 + index * 200} x2={100 + index * 200} y1="36" y2="265"/><text x={100 + index * 200} y="295" textAnchor="middle">{index * 25}%</text></g>)}<line x1="40" x2="960" y1="170" y2="170"/><line x1="40" x2="960" y1="266" y2="266"/></g>
    {current ? <g className="pf-ribbons">
      <path data-testid="pressure-buy-ribbon" data-thickness={buyThickness} className="pf-ribbon pf-buy-ribbon" d={buyPath} style={{ d: `path('${buyPath}')` }} fill={`url(#${id}-buy)`} opacity={buyThickness > 0 ? 1 : 0}/>
      <path data-testid="pressure-sell-ribbon" data-thickness={sellThickness} className="pf-ribbon pf-sell-ribbon" d={sellPath} style={{ d: `path('${sellPath}')` }} fill={`url(#${id}-sell)`} opacity={sellThickness > 0 ? 1 : 0}/>
      {[buyPath, sellPath].map((d, index) => <path key={index} className="pf-ribbon pf-ribbon-sheen" d={d} style={{ d: `path('${d}')` }} fill={`url(#${id}-sheen)`} opacity={(index ? sellThickness : buyThickness) > 0 ? .65 : 0}/>)}
      <g className="pf-interface" style={{ transform: `translateX(${boundary}px)` }}><line x1="0" x2="0" y1="44" y2="266"/><circle cx="0" cy="170" r="5"/><rect x="-44" y="24" width="88" height="27" rx="4"/><text x="0" y="42" textAnchor="middle">{current.total ? `${reading(current.buyRatio * 100)}%` : "无成交"}</text><path d="M -4 270 L 0 266 L 4 270"/></g>
      <text className="pf-flow-label pf-buy-fill" x="42" y="72">买方</text><text className="pf-flow-label pf-sell-fill" x="958" y="72" textAnchor="end">卖方</text>
    </g> : <text className="pf-waiting" x="500" y="176" textAnchor="middle">等待买卖量形成真实压力</text>}
  </svg></div>;
}

function SessionHistory({ history }) {
  return <section className="pf-history" aria-label="本页快照记录"><div><h3>力量留痕</h3><span>{history.length} 个快照 · 本页开始记录</span></div><div className="pf-history-strip">{history.length ? history.map(row => <div key={row.time} className="pf-history-sample" title={`${stamp(row.time)} · 买 ${reading(row.buy)} / 卖 ${reading(row.sell)} · ${row.symbol}`}><i style={{ transform: `scaleY(${row.total ? row.buyRatio : 0})` }}/><b style={{ transform: `scaleY(${row.total ? 1 - row.buyRatio : 0})` }}/></div>) : <span>等待首个有效快照</span>}</div><p>每格是一次 60 秒窗口快照，青色占比为买方；窗口互相重叠，不累加为成交量。</p></section>;
}

function EventEvidence({ event, symbol, observedNow, eventsStale, onOpenEvent, locked, onFollow }) {
  const historical = event && observedNow - event.time > 60000;
  return <aside className="pf-evidence" aria-label="事件证据"><header><h3>事件透镜</h3>{locked ? <button type="button" onClick={onFollow}>跟随最新</button> : <span>最近已加载事件</span>}</header>
    {eventsStale ? <p className="pf-notice">事件更新延迟，保留已加载证据。</p> : null}
    {event ? <div className="pf-evidence-content"><div className="pf-evidence-time"><span>{historical ? "历史事件" : "近期事件"} · {stamp(event.time)}</span><b className={`pf-grade pf-grade-${event.grade}`}>{event.grade}</b></div><h4>{event.label}</h4><p className="pf-evidence-source">{event.venue} · {event.window ? `${event.window}s 观察窗口` : "窗口待确认"}</p><div className="pf-event-delta"><span>事件净主动成交</span><strong className={`pf-${side(event.delta)}`}>{signed(event.delta)}<small>{symbol}</small></strong></div>
      <div className="pf-event-split"><span>买 {reading(event.buy)}</span><span>卖 {reading(event.sell)}</span></div>{event.buy !== null && event.sell !== null && event.buy + event.sell > 0 ? <div className="pf-event-meter" aria-label="事件买卖比例"><i style={{ transform: `scaleX(${event.buy / (event.buy + event.sell)})` }}/></div> : <p className="pf-evidence-note">事件双边成交量缺失</p>}
      <dl><div><dt>触发价格</dt><dd>{reading(event.price, 2)}<small>USDT</small></dd></div><div><dt>价格变化</dt><dd>{signed(event.priceMove, 2)}{event.priceMove === null ? "" : "%"}</dd></div><div><dt>持仓变化 OI</dt><dd>{signed(event.oi, 2)}{event.oi === null ? "" : "%"}</dd></div><div><dt>{event.qualityLabel}</dt><dd>{reading(event.quality, 0)}<small>/ 100</small></dd></div></dl>
      <p className="pf-evidence-note">{event.flowLabel}。事件评级沿用后端结论，不代表上方实时窗口。</p>{typeof onOpenEvent === "function" ? <button className="pf-detail-link" type="button" onClick={() => onOpenEvent(event.rawId)}>完整事件证据<ArrowUpRightIcon aria-hidden="true"/></button> : null}</div> : <div className="pf-evidence-empty"><span>—</span><h4>等待资金事件</h4><p>达到现有事件条件后，这里展开成交量、价格响应与持仓证据。</p></div>}
  </aside>;
}
