import {fetchBtcDesk,fetchDeskInbox} from "../api/btcDesk.js";
import useObservedResource from "../hooks/useObservedResource.js";
import useTraderContext from "../hooks/useTraderContext.js";
import BehaviorEvidenceSummary from "./BehaviorEvidenceSummary.jsx";
import {TraderContextView} from "./TraderContextPanel.jsx";
import MonitorUsefulnessPanel from "./MonitorUsefulnessPanel.jsx";
import {activeObservation,deskReading,positionScenario,fundingSummary} from "./btcDeskModel.js";
import "../styles/btc-trading-desk.css";

const format=(v,d=2)=>Number.isFinite(v)?v.toLocaleString("zh-CN",{maximumFractionDigits:d}):"—";
const signed=v=>Number.isFinite(v)?`${v>0?"+":""}${format(v)}`:"—";
const stamp=t=>Number.isFinite(t)?new Date(t).toLocaleTimeString("zh-CN",{hour12:false,timeZone:"Asia/Shanghai"}):"—";
const age=(at,now)=>Number.isFinite(at)&&now>=at?`${format((now-at)/1000,1)} 秒前`:"时间未知";
const tone=v=>v>0?"buy":v<0?"sell":"neutral";
const reasons={data_quality_below_threshold:"数据质量未达门槛",confidence_below_threshold:"置信度未达门槛",score_below_threshold:"分数未达门槛",dry_run:"演练模式，未实际发送",auto_disabled:"自动通知未启用",webhook_missing:"通知通道未配置",authoritative_evidence_unavailable:"权威证据暂不可用",invalid_authoritative_evidence:"权威证据未通过校验",non_high_risk:"未达到高风险等级",passed:"后端资格通过，送达待核实",cooldown:"处于通知冷却期"};
const windowState=w=>w?.status==="warming_up"?`积累 ${format(w.observedDurationMs/1000,0)} / ${w.windowSec} 秒`:w?.status==="stale"?"成交数据过期":"窗口暂不可用";
const diagnosticReasons={channel_reset:"行情频道重新连接",malformed_source:"源报文无法解析",invalid_source:"源字段不合格",invalid_clock:"原始时间校验失败",id_gap:"聚合成交序号缺失",out_of_order:"成交序列乱序",conflicting_duplicate:"同序号成交内容冲突",numeric_overflow:"数值超出范围",receiver_lag:"消费端丢失事件",stream_closed:"数据通道关闭",service_stop:"监控已停止",pending_overflow:"原始时间等待队列已满"};
const inboxWarningLabels={symbol_not_active:"请求币种不在当前运行范围",flow_windows_empty:"暂无已填充的成交窗口",flow_window_no_activity:"窗口内尚未观测到主动成交",book_context_unavailable:"缺少盘口背景，当前仅有成交流",volume_baseline_limited:"成交量基线尚不足"};
function DeltaReading({data,seconds,now,failed}){
  const w=data?.windows.find(w=>w.windowSec===seconds);
  const timely=!failed&&data?.enabled&&data.asOfMs<=now&&now-data.asOfMs<=10000;
  const live=timely&&w?.status==="fresh",partial=timely&&w?.status==="warming_up"&&w.observedDurationMs>0;
  return <div><span>{seconds===60?"60 秒":seconds===300?"5 分钟":"60 分钟"}净主动{partial?"（部分）":""}</span>
    <strong className={`bd-${live?tone(w.all.netBtc):"neutral"}`}>{live||partial?signed(w.all.netBtc):"—"}<small> BTC</small></strong>
    <small>{live?"滚动窗口 · 完整秒":partial?`仅已观测 ${format(w.observedDurationMs/1000,0)} 秒，完整窗口仍在积累`:data?.enabled===false?"监控未启用":!timely&&data?"成交数据过期":windowState(w)}</small></div>;
}

function CvdChart({cvd,live}){
  const p=cvd?.points||[];
  if(p.length<2)return <p className="bd-empty">等待同源累计路径；不会用净流快照拼接 CVD。</p>;
  const values=p.flatMap(p=>[p.allBtc,p.largeBtc]),lo=Math.min(0,...values),hi=Math.max(0,...values),span=hi-lo||1;
  const x=t=>12+(t-p[0].atMs)/(p.at(-1).atMs-p[0].atMs||1)*576,y=v=>108-(v-lo)/span*96;
  return <><svg className={`bd-cvd ${live?"":"is-stale"}`} role="img" aria-label="同源全部与大额聚合成交 CVD，单位 BTC" viewBox="0 0 600 124"><line x1="12" x2="588" y1={y(0)} y2={y(0)} className="bd-zero"/>{[["allBtc","bd-cvd-all"],["largeBtc","bd-cvd-large"]].map(([key,cls])=><polyline key={key} className={cls} points={p.map(a=>`${x(a.atMs)},${y(a[key])}`).join(" ")}/>)}<text x="12" y="121">{stamp(p[0].atMs)}</text><text x="588" y="121" textAnchor="end">{stamp(p.at(-1).atMs)}</text></svg><p className="bd-legend"><span>全部 {signed(p.at(-1).allBtc)}</span><span>大额 {signed(p.at(-1).largeBtc)}</span><small>BTC · {live?"同源累计":"历史路径"}</small></p></>;
}
function LargeFlow({data,live,now}){
  const w=data?.windows[0],tape=data?.tape||[],large=w?.buckets.find(b=>b.key==="large");
  const divergent=live&&Math.sign(large?.netBtc)!==Math.sign(w?.all.netBtc)&&large?.netBtc!==0&&w?.all.netBtc!==0;
  return <section className="bd-flow" aria-label="大额聚合成交观察"><header><h3>大额成交与整体压力</h3><span>{divergent?"大小额净流方向分歧":live?"同源比较":"覆盖尚未就绪"}</span></header>
    <p className="bd-muted">大额 ≥ $150,000／条聚合成交 · 不能据金额识别账户</p>
    <div className="bd-buckets" role="table" aria-label="60 秒成交金额分桶"><div role="row"><span role="columnheader">60 秒／BTC</span><span role="columnheader">主动买</span><span role="columnheader">主动卖</span><span role="columnheader">净主动</span></div>{w?.buckets.map(b=><div key={b.key} role="row"><span role="rowheader">{{small:"小额 < $25k",medium:"中额 $25k–150k",large:"大额 ≥ $150k"}[b.key]}</span><span role="cell">{live?format(b.buyBtc):"—"}</span><span role="cell">{live?format(b.sellBtc):"—"}</span><strong role="cell" className={`bd-${live?tone(b.netBtc):"neutral"}`}>{live?signed(b.netBtc):"—"}</strong></div>)}</div>
    {!live&&<p className="bd-muted">{windowState(w)}；部分样本不代表完整窗口。</p>}
    <CvdChart cvd={data?.cvd} live={live&&data?.cvd.status!=="stale"}/>
    <p className="bd-muted">累计起点 {stamp(data?.cvd.startAtMs)} · 最多保留本次连续观测的 60 分钟；重连重置。</p>
    <div className="bd-tape"><h4>最近大额聚合成交 <small>{tape.length} 条／最多 64 条</small></h4><div className="bd-tape-scroll">{tape.length?<table><thead><tr><th>成交／UTC+8</th><th>主动侧</th><th>BTC</th><th>成交价</th><th>年龄</th></tr></thead><tbody>{tape.slice(0,12).map(t=><tr key={t.id}><td>{stamp(t.eventAtMs)}</td><td className={`bd-${t.side}`}>{t.side==="buy"?"买入":"卖出"}</td><td>{format(t.quantityBtc)}</td><td>${format(t.price)}</td><td>{age(t.eventAtMs,now)}</td></tr>)}</tbody></table>:<p className="bd-empty">{live?"完整窗口内无大额聚合成交":"正在积累完整窗口；暂不能判断是否没有大额成交"}</p>}</div>{tape.length>12&&<p className="bd-muted">首屏显示最近 12 条，已加载 {tape.length} 条；分桶与累计路径独立计算。</p>}</div>
  </section>;
}
function Intent({context,now}){
  const snapshot=context.snapshot,c=activeObservation(snapshot,now),scenario=positionScenario(c,now);
  // This candidate is display-only; never substitute it for c or the original scenario.
  const evidenceCase=c??(!context.failed&&snapshot?.dataState==="fresh"?snapshot.cases.find(item=>
    item.behaviorExplanation?.availability==="available"&&item.expiresAtMs>now
    &&!["invalidated","reversed","expired","expired_unconfirmed"].includes(item.behaviorStage)
    &&!["stale","invalidated"].includes(item.currentPriceValidation)):null);
  const invalidated=snapshot?.cases.some(c=>["invalidated","reversed"].includes(c.behaviorStage)||c.currentPriceValidation==="invalidated");
  const boundary=c?.invalidation?.status==="active"&&c.invalidation.boundary?.status==="available"?c.invalidation.boundary.value:null;
  const funding=fundingSummary(c,now);
  return <section className="bd-intent" aria-label="行为情景与失效条件"><header><h3>行为与位置</h3><span>{context.failed?"行为信息暂不可用":snapshot?.dataState==="disabled"?"行为监控未启用":snapshot?.dataState==="fresh"?"行为快照独立计时":snapshot?.dataState==="stale"?"行为快照已过期":"等待行为观测"}</span></header>
    <p className="bd-intent-label">{c?({persistent_buy_pressure:"持续主动买压",persistent_sell_pressure:"持续主动卖压",downside_absorption:"下方承接观察",upside_suppression:"上方压制观察"}[c.behavior]||"已确认行为观察"):invalidated?"原观察已失效":"当前行为方向尚未确认"}</p>
    {invalidated&&<p className="bd-critical">已出现失效或反向证据；原方向不再有效。</p>}
    {c?.confluence?.contradictingEvidence?.length>0&&<p className="bd-critical">存在跨来源反证，需结合来源详情核对。</p>}
    <BehaviorEvidenceSummary c={evidenceCase} now={now} candidate={!!evidenceCase&&!c}/>
    {!evidenceCase&&snapshot?.cases.some(item=>item.behaviorExplanation)&&<p className="bd-muted">本源资料当前不可用，当前解释已撤回；截点事实见历史。</p>}
    <h4>开平仓情景</h4><strong className="bd-scenario">{scenario.label}</strong><p>{scenario.reason}</p>
    <dl className="bd-scenario-values"><div><dt>同窗价格响应</dt><dd>{signed(scenario.priceBps)} bps</dd></div><div><dt>同窗主动净量</dt><dd>${signed(scenario.flowUsd)}</dd></div><div><dt>同合约 OI 变化</dt><dd>{signed(scenario.oiBtc)} BTC</dd></div></dl>
    <div className="bd-invalidation"><h4>观察失效参考</h4><strong>{boundary!==null?`$${format(boundary)}`:"暂未形成有效失效锚"}</strong><p>{boundary!==null?"沿用后端冻结边界与缓冲；连续两根闭合 15 秒中位价及回穿规则判定。":"需要仍有效的行为、价格与结构；不会用最后报价补造失效价。"}</p></div>
    <p className="bd-muted">资金费率 {funding.length?funding.map(f=>`${f.venue} ${format(f.rate.value*100,4)}% / ${format(f.intervalHours.value,0)}h`).join("；"):"缺少近期有效观测"} · 现货同窗来源 {c?.confluence?.sources.filter(s=>s.market==="spot"&&s.status==="available").length||0} 个</p>
    <p className="bd-muted">情景解释尚未验证交易效果，置信不代表胜率。</p>
  </section>;
}
export default function BtcTradingDesk(){
  const resource=useObservedResource(fetchBtcDesk),inbox=useObservedResource(fetchDeskInbox),context=useTraderContext();
  const {data,failed}=resource,now=Math.max(resource.now,context.now),reading=deskReading(data,context.snapshot,now,failed);
  const signal=inbox.data?.items.find(s=>s.score!==null),riskGate=signal?.gate??data?.toxicGate,threshold=riskGate?.minScore;
  const inboxTimely=inbox.data?.asOfMs<=inbox.now&&inbox.now-inbox.data.asOfMs<=10000;
  const signalLive=!inbox.failed&&inboxTimely&&inbox.data?.monitoringStarted!==false&&signal?.createdAtMs<=now&&signal?.expiresAtMs>now;
  const riskText=inbox.failed?"风险候选读取失败；无法确认当前风险":inbox.data&&!inboxTimely?"风险候选响应已过期；无法确认当前风险":inbox.data?.monitoringStarted===false?"风险监控未启动":!signal?
    inbox.data?.items.length?"候选缺少有效毒性评分":inbox.data?.status==="empty_signal_inbox"?"当前融合候选为空；不代表风险为零":"暂无可用毒性候选；评分未观测":
    !signalLive?"历史读数，时效未核实或已过期":signal.gate?.eligible?"后端资格通过":signal.gate?reasons[signal.gate.reason]||"后端暂未允许通知":"毒性发送资格尚未核实";
  return <section className="btc-desk" aria-label="BTCUSDT 日内观察台">
    <header className="bd-strip"><div className="bd-title"><h2>BTCUSDT <span>永续</span></h2><p>Binance USD-M · 公开匿名成交</p></div><div className="bd-quote"><strong aria-label="BTCUSDT 最新公开中间价">{data?.quote.mid?`$${format(data.quote.mid)}`:"等待报价"}</strong><span>{reading.quoteLive?"报价实时":data?.quote.mid?"报价过期":"报价待接入"} · {age(data?.quote.sourceAtMs,now)}</span></div><div className="bd-flow-state"><strong>{reading.flowLive?"60 秒窗口完整":data?.enabled===false?"监控未启用":failed?"成交流连接暂不可用":windowState(data?.windows[0])}</strong><span>{data?.diagnostics?`成交缺口 ${data.diagnostics.tradeGapCount} 次 · 报价异常 ${data.diagnostics.quoteInvalidCount} 次`:data?.gapCount?`本次记录 ${data.gapCount} 次缺口`:`数据截点 ${stamp(data?.asOfMs)}`}</span></div></header>
    <div className="bd-readings">{[60,300,3600].map(seconds=><DeltaReading key={seconds} data={data} seconds={seconds} now={now} failed={failed}/>)}<div className="bd-risk"><span>候选毒性／后端有效门槛</span><strong aria-label="有毒流分数与有效门槛">{format(signal?.score,0)} / {format(threshold,0)}</strong><small>{signalLive?"当前候选":signal?"近期记录":"评分未观测"} · {inbox.data?.items.length??"—"} 个已加载候选</small></div></div>
    <div className="bd-verdict"><strong>{reading.label}</strong><span>只读观察 · 不识别账户</span></div>
    <div className="bd-layout"><LargeFlow data={data} live={reading.flowLive} now={now}/><Intent context={context} now={now}/></div>
    <section className="bd-alerts" aria-label="毒性与通知状态"><h3>风险提醒</h3><strong>{riskText}</strong><span>{signal?`候选 ${age(signal.createdAtMs,now)}`:"数据缺失保留为空"}</span><span>风险来源 {inbox.data?.selectedSymbol||"待确认"} · 融合候选收件箱</span>{riskGate&&<span>置信度 ≥ {format(riskGate.minConfidence,0)} · 数据质量 ≥ {format(riskGate.minDataQuality,0)}</span>}{signal&&<span>{signal.sent?`历史已送达 · ${stamp(Date.parse(signal.sentAt))}`:"尚无此毒性提醒的送达回执"}</span>}{!signal&&!inbox.failed&&inboxTimely&&inbox.data?.monitoringStarted!==false&&inbox.data?.warnings.length>0&&<span>来源说明：{inbox.data.warnings.map(code=>inboxWarningLabels[code]).filter(Boolean).join("；")}</span>}<p>此处分数仅来自已产生的候选，没有连续毒性评分时保留为空。分数过线、符合发送条件与实际送达分别记录；大额展示阈值不改变 Discord 资格。</p></section>
    <details className="bd-evidence"><summary>行为证据与历史记录</summary><TraderContextView context={context}/><MonitorUsefulnessPanel symbol="BTC"/></details>
    <details className="bd-source"><summary>数据口径与连续性</summary>{data?.diagnostics&&<><p>最近成交覆盖重置：{diagnosticReasons[data.diagnostics.lastTradeGapReason]||"本次未记录"}；最近报价异常：{diagnosticReasons[data.diagnostics.lastQuoteInvalidReason]||"本次未记录"}。成交覆盖与报价独立恢复。</p>{(data.diagnostics.clockLeadDeferredCount!==undefined||data.diagnostics.pendingCount!==undefined)&&<p>源时间领先接收的延后计数 {format(data.diagnostics.clockLeadDeferredCount,0)} 次 · 当前等待 {format(data.diagnostics.pendingCount,0)} 条（最多 2,048 条）。等待原始时间到达后再发布。</p>}{data.diagnostics.lastInvalidClock&&<p>最近时间异常：{data.diagnostics.lastInvalidClock.channel==="trades"?"成交":"报价"} · 接收至消费 {format(data.diagnostics.lastInvalidClock.receiveAgeMs,0)} ms · 源事件领先接收 {format(data.diagnostics.lastInvalidClock.eventLeadMs,0)} ms。原始时间保留，不用轮询续期。</p>}</>}<p>BTCUSDT／Binance USD-M。全部与大额均使用聚合总成交量 q（含 RPI），不同于被动配对的 nq。金额分桶不是账户分类。60 秒、5 分钟、60 分钟均为完整秒的滚动窗口，不与自然小时 K 线混用。</p><p>金额门槛：小额 &lt; $25,000；中额 &lt; $150,000；大额 ≥ $150,000。固定展示版本 {data?.thresholdVersion||"等待后端口径"}。重连、缺号、丢包后重新积累覆盖，缺失不补成零。公开盘口中间价与行为验证价格独立。</p></details>
  </section>;
}
