import BehaviorEvidenceSummary from "./BehaviorEvidenceSummary.jsx";
import useTraderContext from "../hooks/useTraderContext.js";
import "../styles/trader-context.css";

const BEHAVIORS={persistent_buy_pressure:"持续主动买压",persistent_sell_pressure:"持续主动卖压",initiative_long_build:"持续主动买入候选",initiative_short_build:"持续主动卖出候选",downside_absorption:"下方承接证据",upside_suppression:"上方压制证据",short_covering:"空头回补候选",long_unwind:"多头减仓候选",long_liquidation_cascade:"多头强平样本主导",short_squeeze:"空头挤压候选"};
const STAGES={observed:"观察中",waiting:"待确认",confirmed:"行为已确认",strengthened:"行为增强",invalidated:"已失效",reversed:"反向证据出现",expired:"已到期",expired_unconfirmed:"到期未确认",unknown:"状态未知"};
const OPPORTUNITIES={insufficient_evidence:"证据不足",invalidated:"原观察已失效",awaiting_confirmation:"等待共同确认",already_extended:"价格已明显延伸",space_limited:"当前结构空间有限",context_available:"观察条件齐备"};
const GRADE={B:"行为候选",A:"行为已确认",S:"行为增强",C:"证据不足"};
const EVIDENCE={aligned_spot_flow_missing:"现货同窗证据不足",aligned_perp_flow_missing:"合约同窗证据不足",same_window_observed_sources_have_opposing_pressure:"同窗来源存在相反成交压力",same_window_spot_perp_pressure_agrees_not_causal_leadership:"同窗现货与合约压力一致，先后关系未知",oi_does_not_identify_actor_or_open_long_short:"持仓量不能识别账户或区分谁在开多开空",received_liquidation_sample_not_full_market_total:"仅已收到的强平样本，并非全市场总量",source_clock_offset_and_network_latency_not_estimated:"来源时差与网络延迟未校准，先后关系未知",source_network_receipt_unknown_first_context_observation_used:"来源原始接收时刻未知，使用本信息层实际首见时间",canonical_grade_not_observed_for_same_source:"尚无该来源的可验证评级",canonical_grade_metadata_unavailable:"该来源评级记录暂不可用",first_observation_not_yet_within_evidence_cutoff:"首次观测尚未进入证据截点，等待下一轮",research_intake_overflow:"研究容量已到限，覆盖不完整",volume_profile_unavailable_without_price_level_quantity:"缺少真实分价成交量，成交密集区不可用"};
const evidenceText=x=>EVIDENCE[x]||"该项证据暂不完整，详见数据来源";
const clock=t=>Number.isFinite(t)?new Date(t).toLocaleString("zh-CN",{hour12:false,timeZone:"Asia/Shanghai"}):"未知";
const value=m=>m?.status==="available"&&Number.isFinite(m.value)?m.value:null;
function amount(m,{percent=false,decimals=2}={}) { const v=value(m);return v===null?"未知":percent?`${(v*100).toFixed(decimals)}%`:v.toLocaleString("zh-CN",{maximumFractionDigits:decimals}); }
const age=(at,now)=>Number.isFinite(at)&&now>=at?`${((now-at)/1000).toFixed(1)} 秒`:"未知";
function MetricRow({name,metric,now,percent=false}) {return <div className="tc-metric"><dt>{name}</dt><dd><b>{amount(metric,{percent})}</b> <span>{metric?.unit||""}</span><small>来源：{metric?.source||"未知"} · 数据年龄 {age(metric?.sourceAtMs,now)}<br/>源时间 {clock(metric?.sourceAtMs)} · 已知时间 {clock(metric?.receivedAtMs)}</small></dd></div>;}
function VenuePricePath({path}) {
 if(!path)return <small>该来源成交价路径未知，不能用综合价格代替。</small>;
 return <div className="tc-source"><p>成交价路径覆盖 {(path.nativeSlotCoverage*100).toFixed(1)}% · 槽位 {path.observedNativeSlots} / {path.expectedNativeSlots} · 最大间隔 {(path.maxNativeGapMs/1000).toFixed(1)} 秒</p><p>实际成交端点 {path.start.price.toLocaleString("zh-CN")} → {path.end.price.toLocaleString("zh-CN")}</p>{[["起点",path.start],["终点",path.end]].map(([label,p])=><small key={label}>{label}：成交 {clock(p.transactionAtMs)} · 事件 {clock(p.eventAtMs)} · 接收 {clock(p.receivedAtMs)} · 观测 {clock(p.observedAtMs)}<br/>提交见证 {clock(p.sampleCommitWitnessAtMs)} · 可用于判断 {clock(p.activationFenceMs)} · 距边界 {p.boundaryDistanceMs} 毫秒<br/></small>)}<small>每 2.5 秒接收槽首笔真实成交；覆盖按成交时间槽统计。成交价不等于中间价，单一交易所不代表全市场。</small></div>;
}
function CaseDetails({c,now}) {
 const p=c.pressure,o=c.opportunity,f=c.confluence;
 return <details className="tc-details"><summary>六类证据、来源与时间线</summary><div className="tc-detail-grid">
  <section><h4>成交是否推动价格</h4><dl>{[["主动买入",p?.aggressiveBuyBtc],["主动卖出",p?.aggressiveSellBtc],["净主动名义量",p?.netNotionalUsd],["净差占比",p?.imbalance,true],["同窗价格响应",p?.priceMoveBps],["顺压力响应",p?.alignedResponseBps],["每百万净量响应",p?.responsePerMillionNet],["事前基准分位",p?.baselinePercentile],["基准中位响应",p?.baselineMedianResponse]].map(([name,m,percent])=><MetricRow key={name} name={name} metric={m} percent={percent} now={now}/>)}</dl><p>窗口 {p?.windowSec??"未知"} 秒 · 同口径事前基准 {p?.baselineSamples??"未知"} 个独立窗口。样本不足 200 时不作分位判断。</p></section>
  <section><h4>位置、空间与失效</h4><dl>{[["当前综合中间价",c.structure?.currentPrice],["真实执行累计 VWAP",c.structure?.vwap],["首见时冻结的对侧区",o?.firstFrozenTarget],["当前仍在前方的对侧区",o?.currentOpposingTarget],["首见后顺向位移",o?.movedSinceFirstSeen],["距当前对侧区",o?.distanceToOpposingZone],["距失效参考",o?.distanceToInvalidation],["结构距离比",o?.structuralRatio],["已走冻结距离比例",o?.progressToFrozenZone,true],["成本后距离",o?.costAdjustedDistance]].map(([name,m,percent])=><MetricRow key={name} name={name} metric={m} percent={percent} now={now}/>)}</dl><p>距离比是观察几何。费用、点差与可执行价未知，不能据此估算可兑现利润。</p><p>成交密集区：不可用，缺少真实分价成交量。</p>{c.structure?.zones.length>0&&<ul>{c.structure.zones.map((z,i)=><li key={i}>已冻结 {z.windowSec} 秒结构：${z.lowerUsd.toLocaleString()} – ${z.upperUsd.toLocaleString()} · 冻结于 {clock(z.frozenAtMs)} · {z.source} · {z.sampling ? "采样槽覆盖 " + (z.sampling.coverage * 100).toFixed(1) + "% · 样本 " + z.sampling.observedSamples + " · 最大价间隔 " + z.sampling.maxGapMs / 1000 + " 秒" : "采样覆盖未知"}</li>)}</ul>}</section>
  <section><h4>跨市场、持仓与费率</h4><p>{f?.sources.length??0} 个实际观测来源；不代表全市场覆盖率。领先与滞后关系：未知。</p>{f?.sources.map((s,i)=><div className="tc-source" key={`${s.venue}-${s.market}-${i}`}><b>{s.venue} · {s.market==="spot"?"现货":"合约"}</b><p>{clock(s.windowStartAtMs)} 至 {clock(s.windowEndAtMs)} · 净主动名义量 {s.netNotionalUsd===null?"未知":`$${s.netNotionalUsd.toLocaleString()}`} · 活动槽覆盖 {s.activityCoverage===null?"未知":`${(s.activityCoverage*100).toFixed(1)}%`}</p><dl><MetricRow name="该来源价格响应" metric={s.priceResponseBps} now={now}/></dl><VenuePricePath path={s.pricePath}/><small>活动槽覆盖不等于逐笔完整率。</small></div>)}<dl>{f?.oiSources.map((m,i)=><MetricRow key={i} name="同合约持仓数量变化" metric={m} now={now}/>)}</dl>{!f?.oiSources.length&&<p>持仓变化：未知；不据此推断账户建仓。</p>}{f?.fundingDetails.map((d,i)=><div className="tc-source" key={i}><b>{d.venue} · 当前观测，结算状态未核实</b><p>费率 {amount(d.rate,{percent:true,decimals:4})} / 实际 {amount(d.intervalHours)} 小时 · 下次计划时间 {clock(d.nextFundingTimeMs)}</p><small>来源年龄 {age(d.rate.sourceAtMs,now)} · 本地已知于 {clock(d.rate.receivedAtMs)}</small></div>)}{!f?.fundingDetails.length&&<p>费率类型与周期：未知；不把旧的未分类费率当作结算值。</p>}<dl><MetricRow name="实际收到的强平样本" metric={f?.liquidationSampleBtc} now={now}/></dl></section>
  <section><h4>过程与真实送达后评价</h4><p>本信息层首见 {clock(c.firstSeenAtMs)} · 参考价 {amount(c.firstSeenPrice)}</p><p>本信息层确认 {clock(c.behaviorConfirmedAtMs)} · 参考价 {amount(c.confirmationPrice)}</p><p>真实送达确认 {clock(c.deliveryAckAtMs)} · 参考价 {amount(c.deliveryReferencePrice)}</p><p>页面打开或刷新不等于真实送达。</p><p>原消息更新：{{applied:"已标注失效",update_unknown:"结果未确认，不自动重试或新发",not_requested:"尚未发起失效更新",unavailable:"不可用，缺少可验证回执、权限或更新证据"}[c.messageUpdate?.status]||"状态未知"}</p>{c.timeline.length?<ol>{c.timeline.map((t,i)=><li key={i}>{clock(t.observedAtMs)} · {STAGES[t.stage]||"未知"}</li>)}</ol>:<p>尚无本信息层持久时间线。</p>}{c.evaluationSummary?<p>去重案例 {c.evaluationSummary.caseCount??"未知"} · 消息 {c.evaluationSummary.messageCount??"未知"} · 已完成窗口 {c.evaluationSummary.complete??"未知"} · 待评窗口 {c.evaluationSummary.pending??"未知"} · 未知 {c.evaluationSummary.unknown??"未知"}</p>:<p>尚无可用的真实送达后统计，信息效果尚未验证。</p>}{c.receiptOutcomes?.length>0&&<ul aria-label="真实送达后窗口结果">{c.receiptOutcomes.map((r,i)=><li key={i}><b>{r.horizonSec/60} 分钟 · {{complete:"已完成",pending:"待评价",unknown:"无法评价"}[r.status]}</b><p>送达 {clock(r.deliveryAckAtMs)} · 冻结参考价 {amount(r.referencePrice)} USD</p><p>顺向空间 {r.mfeUsd===null?"未知":r.mfeUsd.toLocaleString()} USD · 不利波动 {r.maeUsd===null?"未知":r.maeUsd.toLocaleString()} USD · 末次观测价差 {r.endChangeUsd===null?"未知":r.endChangeUsd.toLocaleString()} USD</p><small>末次观测 {clock(r.lastObservedSourceAtMs)} · 计划槽覆盖 {r.coverage===null?"未知":`${(r.coverage*100).toFixed(1)}%`} · 最大间隔 {r.maxGapMs===null?"未知":`${(r.maxGapMs/1000).toFixed(1)}秒`} · 观测首次顺序 {{favorable:"顺向500先触及",adverse:"逆向500先触及",none:"均未触及",ambiguous:"无法排序",unknown:"未知"}[r.firstTouch]}</small></li>)}</ul>}<small>案例 {c.caseId}<br/>原来源 {c.sourceEventId}<br/>评级过程 {c.gradeProcessId||"未关联"}<br/>执行过程 {c.executionProcessId}</small></section>
 </div></details>;
}
function CaseCard({c,now}) {
 const o=c.opportunity,f=c.confluence;
 const liveDirection=c.direction==="bullish"?"偏多 · 当前价格支持":c.direction==="bearish"?"偏空 · 当前价格支持":"方向未确认";
 const priceText=c.currentPriceValidation==="invalidated"?"价格已否定原观察":c.currentPriceValidation==="stale"?"价格证据已过期":c.currentPriceValidation==="accepted"?"连续闭合价格支持当前压力":"等待价格支持";
 const contradiction=(f?.contradictingEvidence||[]).map(evidenceText);
 if (value(c.pressure?.alignedResponseBps)!==null&&value(c.pressure.alignedResponseBps)<=0) contradiction.unshift("主动成交未推动同向价格，推进偏弱");
 const missing=[...(f?.missingReasons||[]),...c.missingReasons].map(evidenceText);
 return <article className={`tc-case tc-${c.direction}`} aria-label="BTC 交易观察案例">
  <div className="tc-case-title"><div><h3>{BEHAVIORS[c.behavior]||"匿名执行行为待辨识"}</h3><p className="tc-direction">{liveDirection}</p></div><div className="tc-stage"><span>{STAGES[c.behaviorStage]||"状态未知"}</span><small>{c.canonicalGrade?`原事件评级 ${c.canonicalGrade} · ${GRADE[c.canonicalGrade]}`:"原事件未评级"}</small></div></div>
  <div className="tc-reading"><div><span>价格是否支持</span><strong>{priceText}</strong><p>当前参考价 {amount(c.structure?.currentPrice)} USD · 数据年龄 {age(c.structure?.currentPrice?.sourceAtMs,now)}</p></div><div><span>位置与时机</span><strong>{OPPORTUNITIES[o?.state]||"证据不足"}</strong><p>至当前对侧区 {amount(o?.distanceToOpposingZone)} USD · 已走冻结距离 {amount(o?.progressToFrozenZone,{percent:true})}</p></div><div><span>观察失效参考</span><strong>{amount(c.invalidation?.boundary)} USD</strong><p>沿用既有连续两根闭合 15 秒中位价与实际缓冲判定。</p></div></div>
  <BehaviorEvidenceSummary c={c} now={now}/>
  <div className="tc-evidence"><div><b>跨市场与 OI 背景支持</b><p>{f?.supportingEvidence.length?f.supportingEvidence.map(evidenceText).join("；"):"尚无独立跨市场支持证据"}</p></div><div><b>背景反证与缺失</b><p>{[...new Set([...contradiction,...missing])].slice(0,3).join("；")||"当前未记录额外反证，仍需后续验证"}</p></div></div>
  <CaseDetails c={c} now={now}/>
 </article>;
}
export function TraderContextView({context}) {
 const {snapshot,failed,now}=context;
 const state=snapshot?.dataState;
 const cases=snapshot?.cases||[];
 const terminal=c=>["expired","expired_unconfirmed","invalidated","reversed"].includes(c.behaviorStage)||c.expiresAtMs<=now||c.currentPriceValidation==="invalidated";
 const activeCases=cases.filter(c=>!terminal(c));
 const history=cases.filter(terminal);
 return <section className="tc-panel" aria-label="BTC 交易员上下文">
  <header><div><small>BTC · 只读交易观察</small><h2>行为、价格与当前位置</h2></div><span className="tc-state">{failed?"连接暂不可用":state==="stale"?"数据已陈旧":state==="fresh"?"持续观测":state==="disabled"?"监控未启用":snapshot?"数据不足":"等待首次观测"}</span></header>
  <p className="tc-note">匿名成交流与价格的观察信息 · 信息效果尚未验证 · 不改变原事件评级</p>
  <p className="tc-clock" data-evidence-at={snapshot?.asOfMs??""}>证据截点 {clock(snapshot?.asOfMs)} UTC+8 · 已过 {age(snapshot?.asOfMs,now)} · 规则 trader_context_v1</p>
  {failed&&<p role="status">连接暂不可用，保留原时间戳；当前方向与空间判断已撤销。</p>}
  {history.some(c=>c.currentPriceValidation==="invalidated"||c.behaviorStage==="invalidated"||c.behaviorStage==="reversed")&&<p className="tc-critical">最近观察已出现失效或反向证据，原方向不再有效。</p>}
  {activeCases.slice(0,3).map(c=><CaseCard key={c.caseId} c={c} now={now}/>)}
  {!activeCases.length&&<p className="tc-empty">{state==="disabled"?"当前未启用合约监控。":history.length?"当前没有仍有效的案例，历史观察已折叠。":"尚无具备完整来源关联的案例；等待实际观测，不补造行为或方向。"}</p>}
  {activeCases.length>3&&<details className="tc-more"><summary>其余 {activeCases.length-3} 个案例</summary>{activeCases.slice(3).map(c=><CaseCard key={c.caseId} c={c} now={now}/>)}</details>}
  {history.length>0&&<details className="tc-more"><summary>历史与已失效案例（{history.length}）</summary>{history.map(c=><CaseCard key={c.caseId} c={c} now={now}/>)}</details>}
 </section>;
}
function BtcTraderContextPanel(){return <TraderContextView context={useTraderContext()}/>;}
export default function TraderContextPanel({symbol="BTC"}) {return symbol==="BTC"?<BtcTraderContextPanel/>:null;}
