import { useEffect, useMemo, useRef, useState } from 'react';
import usePressureHistory from '../pressure-field/usePressureHistory.js';
import { pressureScale } from '../pressure-field/model.js';
import { clock, normalizeEvents, reading, signed, stamp } from '../flow-terminal/model.js';
import { readStreamContext, streamGeometry } from './model.js';
import useStreamContext from './useStreamContext.js';
import useLiveFlow from './useLiveFlow.js';
import { createStreamRenderer } from './renderer.js';
const EMPTY_EVENTS = [];
const sourceClock = time => typeof time === 'number' && time > 0 && time <= 8.64e15 ? new Date(time).toLocaleTimeString('zh-CN', {hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false}) : '—';

export default function DataStreamWorkspace(props) {
  return <StreamWorkspace key={props.symbol || 'BTC'} {...props}/>;
}

function StreamWorkspace({ symbol = 'BTC', trend, events = EMPTY_EVENTS, loading = false, stale = false, eventsStale = false, onOpenEvent, demo = false, now, context }) {
  const [held, setHeld] = useState(false);
  const [selected, setSelected] = useState(null);
  const [renderActive, setRenderActive] = useState(false);
  const liveWanted = !demo && now === undefined;
  const live = useLiveFlow(symbol, liveWanted && !held);
  const streamBlocked = liveWanted && live.status !== 'fresh';
  const { current, history, delayed, motion, visible, now: observedNow } = usePressureHistory(liveWanted && live.window ? live.window : trend, symbol,
    { paused: held, stale: liveWanted && live.window ? streamBlocked : stale, now });
  const observedContext = useStreamContext(symbol, context === undefined && !demo);
  const receivedContext = context ?? observedContext;
  // Freeze the receipt clock by payload identity, including injected previews.
  const sourceContext = useMemo(() => ({ ...receivedContext, receivedAtMs: receivedContext.receivedAtMs ?? observedNow }), [receivedContext]);
  const [frozenContext, setFrozenContext] = useState(sourceContext);
  useEffect(() => { if (!held && visible) setFrozenContext(sourceContext); }, [sourceContext, held, visible]);
  const metrics = readStreamContext(held ? frozenContext : sourceContext, symbol, observedNow);
  // Reject future events when the payload arrives, not on later clock ticks.
  const normalizedEvents = useMemo(() => normalizeEvents(events, symbol).filter(event => event.time <= observedNow + 5000), [events, symbol]);
  const [retainedEvents, setRetainedEvents] = useState(normalizedEvents);
  useEffect(() => { if (!eventsStale && !held && visible) setRetainedEvents(normalizedEvents); }, [normalizedEvents, eventsStale, held, visible]);
  const loaded = eventsStale || held ? retainedEvents : normalizedEvents;
  const event = selected || loaded.at(-1);
  const rows = loaded.slice(-6).reverse();
  const scale = pressureScale(history, symbol);
  const active = Boolean(motion && current?.total > 0 && renderActive && !streamBlocked);
  const streamLabels = { connecting: '正在接入成交流', waiting: '等待真实成交', reconnecting: '成交流重连中', delayed: '成交流已延迟', degraded: '成交流数据不完整', paused: '成交流已暂停', fresh: '实时成交流' };
  const state = held ? '画面已暂停' : liveWanted ? streamLabels[live.status] : delayed ? '数据已延迟' : !current ? (loading ? '正在接入' : '等待真实数据') : demo ? '样本回放' : current.total === 0 ? '当前窗口无主动成交' : '实时快照';
  const direction = current?.total ? (current.delta > 0 ? '买方占优' : current.delta < 0 ? '卖方占优' : '买卖均衡') : '等待成交压力';
  const plot = streamGeometry(history);
  const sent = loaded.filter(row => row.sent).length;
  const stages = [
    ['采集快照', current ? sourceClock(current.time) : '等待', Boolean(current && !delayed)],
    ['主动成交', current ? `${signed(current.delta)} ${symbol}` : '未观测', Boolean(current && !delayed)],
    ['盘口观察', metrics.bid !== null ? `买侧 ${reading(metrics.bid)}%` : '等待证据', metrics.bid !== null],
    ['VPIN / TOF', metrics.tof !== null ? `${reading(metrics.tof)} / 100` : '等待证据', metrics.tof !== null],
    ['合约事件', `${loaded.length} 条已加载`, !eventsStale && loaded.length > 0],
    ['Discord 回执', `已加载事件中 ${sent} 条已送`, !eventsStale && sent > 0],
  ];

  return <section className="ds-workspace" aria-label="三维数据流工作台" data-motion={active ? 'on' : 'off'} data-source-time={current?.time ?? ''} data-stream-state={liveWanted ? live.status : 'demo'}>
    <header className="ds-header">
      <div className="ds-brand"><span className="ds-pixel-mark" aria-hidden="true">▦</span><div><p>{symbol} PERPETUAL / FLOW OBSERVATORY</p><h2>合约数据流 <small>成交压力与事件证据</small></h2></div></div>
      <div className="ds-header-state"><span aria-live="polite" className={delayed || streamBlocked ? 'ds-status is-stale' : 'ds-status'}><i/>{state}</span><time aria-label="源快照时间">{current ? `${stamp(current.time).slice(0,5)} ${sourceClock(current.time)}` : '尚无有效快照'}</time></div>
      <button type="button" aria-pressed={held} onClick={() => setHeld(value => !value)}>{held ? '继续画面' : '暂停画面'}</button>
    </header>
    <div className="ds-pipeline" aria-label="观察数据链路">{stages.map(([name, value, ready], index) => <div key={name} className={ready ? 'is-ready' : ''}><span><b>{String(index + 1).padStart(2, '0')}</b>{name}</span><strong>{value}</strong></div>)}</div>
    <div className="ds-main">
      <div className="ds-orbit-area">
        <div className="ds-orbit-caption"><span>60 秒<span>滚动成交窗口</span></span><span>双边共用满刻度 {reading(scale, 0)} {symbol}</span></div>
        <Orbit current={current} scale={scale} animate={active} live={liveWanted} flow={live.flow} onRenderState={setRenderActive} event={event} eventLive={!eventsStale && !held && event && observedNow - event.time <= 60000} direction={direction} symbol={symbol} nodes={rows.slice(0, 3)} metrics={metrics} now={observedNow} history={history}/>
        <div className="ds-live-readings">
          <div className="ds-buy"><span>主动买入</span><strong aria-label="实时主动买量">{reading(current?.buy)}<small>{symbol}</small></strong></div>
          <div className="ds-share"><span>{direction}</span><strong aria-label="实时买方占比">{current?.total > 0 ? `${reading(current.buyRatio * 100)}%` : '—'}</strong><small>买方成交占比</small></div>
          <div className="ds-sell"><span>主动卖出</span><strong aria-label="实时主动卖量">{reading(current?.sell)}<small>{symbol}</small></strong></div>
        </div>
        <div className="ds-orbit-foot"><span>净主动成交 <b className={current?.delta < 0 ? 'ds-sell' : 'ds-buy'}>{signed(current?.delta)} {symbol}</b></span><span>{liveWanted ? '真实成交分批驱动流动；数字为 60 秒滚动窗口，粒子非逐笔成交。' : '仅新快照量变化时推进；窗口变化示意，非逐笔成交。'}</span></div>
        {(delayed || streamBlocked) && <p className="ds-notice" role={liveWanted ? undefined : 'status'}>{liveWanted ? '保留最后有效读数；收到新鲜且完整的真实成交后恢复流动。' : '保留最后有效快照；数据恢复前停止流动。'}</p>}
        {liveWanted && live.laggedEvents > 0 && <p className="ds-notice">本次连接累计丢失 {live.laggedEvents} 条行情消息；流动仅表示当前已收到的成交。</p>}
      </div>
      <aside className="ds-instruments" aria-label="当前独立观察指标">
        <header><span>RISK / LIQUIDITY</span><h3>风险与流动性</h3></header>
        <div className="ds-risk-gauges"><Gauge name="TOF" value={metrics.tof}/><Gauge name="VPIN" value={metrics.vpin}/></div>
        <p className="ds-risk-direction">{metrics.direction}<small>当前观测压力 · 风险评分非概率</small></p>
        <div className="ds-depth"><h4>盘口深度减少 <span>近价观察</span></h4><Depth label="买侧" value={metrics.bid} side="buy"/><Depth label="卖侧" value={metrics.ask} side="sell"/></div>
        <dl className="ds-metrics"><div><dt>聚合资金费率</dt><dd>{metrics.funding === null ? '—' : `${signed(metrics.funding * 100, 4)}%`}<small>/ 8 小时等值</small></dd></div><div><dt>聚合持仓名义额</dt><dd>{metrics.oi === null ? '—' : `$${compact(metrics.oi)}`}<small>{metrics.sourceCount ? `${metrics.sourceCount} 个有效来源` : '等待独立观测'}</small></dd></div></dl>
        <footer>TOF 来源 {metrics.metricsAt ? sourceClock(metrics.metricsAt) : '未确认'}<br/>资费来源 {metrics.fundingAt ? sourceClock(metrics.fundingAt) : '未确认'} · 观察值非最终结算值</footer>
      </aside>
      <EventEvidence event={event} locked={selected !== null} onFollow={() => setSelected(null)} symbol={symbol} now={observedNow} eventsStale={eventsStale} onOpenEvent={onOpenEvent}/>
    </div>
    <div className="ds-history" aria-label="本页快照记录"><header><h3>成交力量留痕</h3><span>{history.length} 个快照 · 本页开始记录</span><div><i className="ds-buy"/>主动买入 <i className="ds-sell"/>主动卖出</div></header><svg viewBox="0 0 900 110" role="img" aria-label="本页买卖量快照趋势"><path className="ds-gridline" d="M12 94H888 M12 55H888 M12 16H888"/><path className="ds-buy-line" d={plot.buy}/><path className="ds-sell-line" d={plot.sell}/>{history.map((row, index) => <g key={row.time}><circle className="ds-buy-point" cx={12 + index / Math.max(1, history.length - 1) * 876} cy={94 - row.buy / plot.scale * 78} r="2.8"/><circle className="ds-sell-point" cx={12 + index / Math.max(1, history.length - 1) * 876} cy={94 - row.sell / plot.scale * 78} r="2.8"/></g>)}</svg><footer><span>{history.length ? clock(history[0].time) : '等待首个快照'}</span><span>60 秒窗口互相重叠，不累计为成交量</span><span>{history.length ? clock(history.at(-1).time) : '—'}</span></footer></div>
    <section className="ds-events" aria-label="资金事件轨迹"><header><h3>资金事件轨迹 <small>点击锁定当时证据</small></h3><span>{rows.length} / {loaded.length} 个已加载事件</span></header><div className="ds-event-rail">{rows.length ? rows.map(row => <button type="button" key={row.id} aria-label={`查看事件 ${clock(row.time)} ${row.label}`} aria-pressed={event?.id === row.id} onClick={() => setSelected(row)}><div><time>{clock(row.time)}</time><b className={`ds-grade ds-grade-${row.grade}`}>{row.grade}</b></div><strong>{row.label}</strong><span className={row.delta < 0 ? 'ds-sell' : 'ds-buy'}>{signed(row.delta)} {symbol}</span><small>{row.venue} · {row.window ? `${row.window}s` : '窗口待确认'}</small></button>) : <p>当前暂无已加载事件；实时压力独立更新。</p>}</div></section>
  </section>;
}

function Orbit({ current, scale, animate, live, flow, event, eventLive, direction, onRenderState, symbol, nodes, metrics, now, history }) {
  const canvas = useRef(null), renderer = useRef(null), drag = useRef(null), stage = useRef(null);
  const [available, setAvailable] = useState(false), [onScreen, setOnScreen] = useState(true), [revision, setRevision] = useState(0);
  const view = useRef({ yaw: .32, pitch: .68 });
  const lastDragAt = useRef(0);
  useEffect(() => {
    const element = canvas.current;
    renderer.current = createStreamRenderer(element, { diagnostics: new URLSearchParams(window.location.search).get('streamDiagnostics') === '1' });
    setAvailable(Boolean(renderer.current));
    const loss = event => { event.preventDefault(); renderer.current?.dispose(); renderer.current = null; setAvailable(false); };
    const restore = () => setRevision(value => value + 1);
    element.addEventListener('webglcontextlost', loss); element.addEventListener('webglcontextrestored', restore);
    return () => { renderer.current?.dispose(); renderer.current = null; element.removeEventListener('webglcontextlost', loss); element.removeEventListener('webglcontextrestored', restore); };
  }, [revision]);
  useEffect(() => { onRenderState(available && onScreen); }, [available, onScreen, onRenderState]);
  useEffect(() => {
    if (!window.IntersectionObserver) return undefined;
    const observer = new IntersectionObserver(entries => setOnScreen(entries[0]?.isIntersecting !== false), { threshold: .05 });
    observer.observe(stage.current); return () => observer.disconnect();
  }, []);
  useEffect(() => {
    renderer.current?.update({ sourceTime: current?.time ?? null, buy: current?.buy ?? 0, sell: current?.sell ?? 0, scale, animate: animate && onScreen, live, flow: flow ?? undefined, pulse: eventLive ? (event?.grade === 'S' ? 1 : .45) : 0 });
  }, [current, scale, animate, live, flow, onScreen, eventLive, event?.grade, available]);
  const turn = (yaw = 0, pitch = 0) => { view.current = { yaw: view.current.yaw + yaw, pitch: Math.max(-1, Math.min(1, view.current.pitch + pitch)) }; renderer.current?.setView(view.current.yaw, view.current.pitch); };
  return <div className="ds-orbit" ref={stage} data-renderer={available ? 'webgl' : 'static'}>
    <canvas ref={canvas} role="img" aria-label="三维成交压力网络，青色买方、红色卖方，粒子密度对应当前窗口成交量"
      onPointerDown={event => { if (!available) return; drag.current = [event.clientX, event.clientY]; event.currentTarget.setPointerCapture?.(event.pointerId); }}
      onPointerMove={event => { if (!drag.current || performance.now() - lastDragAt.current < 34) return; lastDragAt.current = performance.now(); turn((event.clientX - drag.current[0]) * .008, (event.clientY - drag.current[1]) * .005); drag.current = [event.clientX, event.clientY]; }}
      onPointerUp={() => { drag.current = null; }} onPointerCancel={() => { drag.current = null; }}/>
    {!available && <div className="ds-orbit-fallback"><svg viewBox="0 0 600 390" aria-hidden="true">{Array.from({ length: 18 }, (_, index) => <ellipse key={index} cx="300" cy="195" rx={150 + index * 3} ry={50 + index * 5} transform={`rotate(${index * 10} 300 195)`}/>)}</svg><p>静态视图 · 三维加速不可用</p></div>}
    {available && <>
      <svg className="ds-network-guides" viewBox="0 0 1000 600" preserveAspectRatio="none" aria-hidden="true">
        <ellipse cx="500" cy="298" rx="377" ry="244"/><ellipse cx="500" cy="298" rx="362" ry="234"/>
        <path d="M500 35v22 M500 542v22 M109 298h24 M867 298h24 M232 113l15 15 M754 467l15 15 M232 482l15-15 M754 128l15-15"/>
        {nodes.map((row, index) => <path key={row.id} className={row.delta < 0 ? 'is-sell' : 'is-buy'} d={index % 2 === 0 ? `M160 ${170 + index * 150}H224L335 ${235 + index * 50}` : 'M840 270H782L676 240'}/>)}
        {metrics.tof !== null && <path className="is-risk" d="M840 435H792L703 354"/>}
      </svg>
      <div className="ds-orbit-core"><span>{symbol} / 60S</span><strong aria-label="窗口净主动成交" className={current?.delta < 0 ? 'ds-sell' : 'ds-buy'}>{signed(current?.delta)}</strong><small>{symbol} · 窗口净成交</small></div>
      <div className="ds-orbit-nodes" aria-label="环形网络证据节点">{nodes.map((row, index) => <div key={row.id} className={`ds-network-node ds-network-event ds-node-${index} ${row.delta < 0 ? 'is-sell' : 'is-buy'}`}>
        <span><i/>{now - row.time > 60000 ? '历史' : '近期'} · {clock(row.time)}</span><b>{row.grade} · {row.label}</b><small>{signed(row.delta)} {symbol}</small>
      </div>)}{metrics.tof !== null && <div className="ds-network-node ds-network-risk"><span><i/>独立风险观测</span><b>TOF {reading(metrics.tof)}</b><small>{clock(metrics.metricsAt)} · {metrics.direction}</small></div>}</div>
      <div className="ds-snapshot-strip" aria-label="环内快照留痕"><span>OBSERVED WINDOWS</span><div>{history.slice(-8).map(row => <div key={row.time} title={`${clock(row.time)} · 买 ${reading(row.buy)} / 卖 ${reading(row.sell)} ${symbol}`}><i className="ds-snapshot-buy" style={{height:`${row.buy / scale * 100}%`}}/><i className="ds-snapshot-sell" style={{height:`${row.sell / scale * 100}%`}}/></div>)}</div></div>
    </>}
    <div className="ds-orbit-label ds-orbit-label-top"><span>ACTIVE FLOW</span><b>{direction}</b><small>60 秒成交快照</small></div>
    <div className="ds-orbit-label ds-orbit-label-bottom"><span>{event ? 'EVENT TRACE' : 'SOURCE WINDOW'}</span><b>{event ? `${event.grade} · ${event.label}` : '等待资金事件'}</b><small>{event ? `${clock(event.time)} · ${eventLive ? '近期已加载事件' : '历史已加载事件'}` : '成交与事件独立观察'}</small></div>
    <div className="ds-view-controls"><span>{available ? '拖动旋转' : '保留数据读数'}</span><button type="button" aria-label="向左旋转" disabled={!available} onClick={() => turn(-.2)}>←</button><button type="button" aria-label="向右旋转" disabled={!available} onClick={() => turn(.2)}>→</button><button type="button" aria-label="复位视角" disabled={!available} onClick={() => { view.current = { yaw: .32, pitch: .68 }; renderer.current?.resetView(); }}>复位</button></div>
  </div>;
}

function Gauge({ name, value }) {
  const progress = value === null ? 0 : value;
  return <div className="ds-gauge"><svg viewBox="0 0 100 100" aria-hidden="true"><circle className="ds-gauge-track" cx="50" cy="50" r="40"/><circle className="ds-gauge-value" cx="50" cy="50" r="40" pathLength="100" strokeDasharray={`${progress} ${100 - progress}`}/></svg><div><strong>{reading(value, 1)}</strong><span>{name} / 100</span></div></div>;
}
function Depth({ label, value, side }) { return <div className={`ds-depth-row ds-${side}`}><span>{label}</span><div><i style={{ width: `${value ?? 0}%` }}/></div><b>{value === null ? '—' : `${reading(value)}%`}</b></div>; }
function compact(value) { return value >= 1e9 ? `${reading(value / 1e9, 2)}B` : value >= 1e6 ? `${reading(value / 1e6, 2)}M` : reading(value, 0); }

function EventEvidence({ event, locked, onFollow, symbol, now, eventsStale, onOpenEvent }) {
  return <aside className="ds-evidence" aria-label="事件证据"><header><span>EVENT LENS</span><h3>事件透镜</h3>{locked && <button type="button" onClick={onFollow}>跟随最新</button>}</header>
    {eventsStale && <p className="ds-notice">事件更新延迟，保留已加载证据。</p>}
    {event ? <><p className="ds-event-time">{now - event.time > 60000 ? '历史事件' : '近期事件'} · {stamp(event.time)}</p><div className="ds-evidence-title"><b className={`ds-grade ds-grade-${event.grade}`}>{event.grade}</b><h4>{event.label}</h4></div><p>{event.venue} · {event.window ? `${event.window}s 观察窗口` : '窗口待确认'}</p><div className="ds-evidence-delta"><span>事件净主动成交</span><strong className={event.delta < 0 ? 'ds-sell' : 'ds-buy'}>{signed(event.delta)}<small>{symbol}</small></strong></div><dl><div><dt>主动买入</dt><dd className="ds-buy">{reading(event.buy)} {symbol}</dd></div><div><dt>主动卖出</dt><dd className="ds-sell">{reading(event.sell)} {symbol}</dd></div><div><dt>事件触发价</dt><dd>{event.price === null ? '—' : `$${reading(event.price, 2)}`}</dd></div><div><dt>当时价格变化</dt><dd>{event.priceMove === null ? '—' : `${signed(event.priceMove, 2)}%`}</dd></div><div><dt>当时 OI 变化</dt><dd>{event.oi === null ? '—' : `${signed(event.oi, 2)}%`}</dd></div><div><dt>{event.qualityLabel}</dt><dd>{reading(event.quality, 0)} / 100</dd></div></dl><p className="ds-evidence-note">评级沿用后端结论；事件窗口与实时 60 秒快照独立计量。</p>{typeof onOpenEvent === 'function' && <button type="button" className="ds-detail" onClick={() => onOpenEvent(event.rawId)}>完整事件证据</button>}</> : <div className="ds-evidence-empty"><b>—</b><p>等待资金事件</p><small>有真实事件时展开当时成交、价格与持仓证据。</small></div>}
  </aside>;
}
