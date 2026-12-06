import "../styles/trader-context.css";

const format=(v,d=2)=>Number.isFinite(v)?v.toLocaleString("zh-CN",{maximumFractionDigits:d}):"未知";
const stamp=t=>new Date(t).toLocaleString("zh-CN",{hour12:false,timeZone:"Asia/Shanghai"});
const STAGES={observed:"观察中",waiting:"待确认",confirmed:"行为已确认",strengthened:"行为增强",invalidated:"已失效",reversed:"反向证据出现",expired:"已到期",expired_unconfirmed:"到期未确认"};
const SIDES={active_buy:"持续主动买压力",active_sell:"持续主动卖压力",passive_bid:"买方盘口可见配对补量",passive_ask:"卖方盘口可见配对补量",unknown:"行为侧未知"};
const STATES={established:"截点时已观察到",not_established:"截点时未成立",missing:"截点资料缺失",invalidated:"截点时已失效",expired:"截点时已到期"};
const AVAILABILITY={available:"源窗资料可用",gap:"资料有缺口，当前解释已撤回",stale:"资料已陈旧，当前解释已撤回",invalidated:"原观察已失效，当前解释已撤回",expired:"原观察已到期，当前解释已撤回"};
const BASIS={q:"聚合总成交量（含 RPI）",nq:"普通成交配对口径",unknown:"数量口径未知"};
const REASONS={
 sustained_active_pressure_observed:"已观察到持续主动压力",sustained_pressure_qualification_unavailable:"持续主动压力资格未具备",
 matched_passive_execution_and_replenishment:"已观察到普通成交配对及可见补量",
 paired_normal_execution_not_retained_or_qualified_at_cutoff:"缺普通成交配对，不能据此认定承接",
 raw_pair_replay_unavailable:"原始配对回放不可用",opposite_passive_side_not_observed_in_latest_source:"最新源窗未观测另一盘口侧",
 same_window_weak_or_opposing_response:"同窗价格响应弱或相反",same_venue_response_unavailable:"同场所实际成交价响应未知",
 same_venue_frozen_range_acceptance_unavailable:"同场所冻结区间接受未证实",protocol_continuity_unknown:"协议连续性未知",
 source_price_scope_mismatch:"源包含不同场所，价格响应口径不匹配",actor_position_and_causality_unknown:"主体、开平仓与因果关系未知",
 weak_response_without_passive_pairing:"弱价格响应缺少普通成交配对，不能认定承接",
 opposing_visible_replenishment_observed:"主动压力与对侧可见补量并存",
 aggressive_pressure_opposed_by_visible_refill:"主动压力受到对侧可见补量对抗",
 historical_source_pairing_detail_not_projected:"历史源窗配对细节未提供",source_not_admitted:"原源未获准入",source_not_fully_qualified:"原源完整资格未具备",
 independent_closed_source_windows:"原过程包含独立闭合源窗",long_window_closed_minutes_confirmed:"原长窗闭合分钟已确认",
 measured_signed_event_price_passes_declared_dynamic_threshold:"原源价格通过原动态门槛",
 matched_execution_with_limited_event_price_response:"配对成交的事件价格响应有限",current_closed_price_accepts_observed_direction:"综合中间价闭合样本支持原过程方向",
 two_closed_samples_crossed_frozen_adverse_boundary:"连续闭合样本穿越原不利边界",observed_boundary_break_then_two_closed_reentry_samples:"边界突破后出现两次闭合回穿",
 latest_qualified_source_confirmation:"最新合格源窗确认",fresh_process_observation:"原过程近期观测",original_execution_anchor_not_loaded:"原执行锚尚未加载",
 continuous_price_missing_invalid_future_unsorted_or_duplicate:"连续价格路径缺失或校验未通过",continuous_price_partial_closed_slot_path:"连续价格闭合槽路径不完整",
 continuous_price_stale_or_anchor_outside_two_hour_retention:"连续价格已陈旧或锚超保留期",frozen_prior_price_range_unavailable:"冻结先验价格区间不可用",
 latest_source_price_and_confirmation_criteria:"原源价格与确认条件",measured_signed_event_price_acceptance:"原源方向价格接受",
 current_closed_price_directional_acceptance:"综合中间价当前闭合方向接受",directional_source_hypothesis:"原源方向候选",
 confirmation_anchor_pending:"尚未确认，延迟与普通价差未知",confirmation_reference_basis_or_clock_unavailable:"同源确认参考价或时钟不可用"
};
const reasonText=code=>Object.hasOwn(REASONS,code)?REASONS[code]:"其他证据状态未知";
const explain=values=>[...new Set(values.map(reasonText))].join("；");
function HypothesisFact({h}){
 return <p><b>{h.id} · {SIDES[h.side]}</b>：{STATES[h.sourceState]} · {BASIS[h.quantityBasis]}
  {h.persistence&&` · 持续分段 ${h.persistence.observedBins}/${h.persistence.expectedBins}，同向占比 ${format(h.persistence.alignedBinFraction*100)}%`}
  {h.passive&&` · 配对 $${format(h.passive.matchedNormalNotionalUsd)}，补量 $${format(h.passive.replenishedNormalNotionalUsd)}`}</p>;
}
export default function BehaviorEvidenceSummary({c,now,candidate=false}){
 const e=c?.behaviorExplanation;if(!e)return null;
 const terminal=["invalidated","reversed","expired","expired_unconfirmed"].includes(c.behaviorStage)||c.currentPriceValidation==="invalidated";
 const current=c.structure?.currentPrice;
 const live=e.availability==="available"&&!terminal&&c.expiresAtMs>now&&now>=e.evidenceCutoffMs&&now-e.evidenceCutoffMs<=15000
  &&current?.status==="available"&&current.sourceAtMs<=now&&now-current.sourceAtMs<=10000;
 const status=live?AVAILABILITY.available:AVAILABILITY[e.availability==="available"?"stale":e.availability];
 const missing=[...e.conflicts,...e.missing,...e.hypotheses.flatMap(h=>[...h.conflicts,...h.missing,...h.alternatives])];
 const critical=e.hypotheses.flatMap(h=>h.conflicts);
 const noPair=e.hypotheses.find(h=>h.id==="H2")?.passive==null;
 const t=e.timing;
 return <section className={`tc-behavior-summary ${live?"":"is-withdrawn"}`} aria-label="本源行为证据摘要">
  <dl>
   <div><dt>证据截点与质量</dt><dd><time dateTime={new Date(e.evidenceCutoffMs).toISOString()}>{stamp(e.evidenceCutoffMs)} UTC+8</time> · 年龄 {now>=e.evidenceCutoffMs?`${format((now-e.evidenceCutoffMs)/1000,1)} 秒`:"未知"}<br/>源质量 {e.sourceQuality?"达标":"未达标"} · 准入 {e.sourceAdmitted?"通过":"未通过"} · 源价格 {e.sourcePriceAccepted?"通过原门槛":"未通过原门槛"} · 完整资格 {e.sourceQualified?"具备":"未具备"}</dd></div>
   <div><dt>原过程阶段</dt><dd>{candidate&&"候选源窗事实／方向未确认 · "}原过程：{STAGES[c.behaviorStage]||"状态未知"} · 原过程确认标记 {e.processConfirmed?"是":"否"}<br/>综合中间价过程观察，与本源行为资格分别记录。</dd></div>
   <div><dt>本源支持</dt><dd>{!live&&<strong>历史截点事实；当前解释已撤回。</strong>}{e.hypotheses.map(h=><HypothesisFact key={h.id} h={h}/>)}</dd></div>
   <div><dt>冲突与缺失</dt><dd>{critical.length>0&&<p>{explain(critical)}</p>}{noPair&&<p>缺普通成交配对，不能据此认定承接。</p>}<p>同场所冻结区间接受未证实；主体与开平仓未知。</p>{!noPair&&<p>原始配对回放与另一盘口侧仍缺失；活动覆盖不等于采集完整率。</p>}</dd></div>
   <div><dt>首见至确认</dt><dd>确认延迟 {t.confirmationDelayMs===null?"未知":`${format(t.confirmationDelayMs/1000,3)} 秒`} · 普通价差 {format(t.priceChangeUsd)} USD / {format(t.priceChangeBps)} bps<br/>综合中间价；未乘方向，不是收益。</dd></div>
   <div><dt>当前可用性</dt><dd><strong>{status}</strong> · 信息效果尚未验证；撤回不产生反向观点。</dd></div>
  </dl>
  <details className="tc-behavior-detail"><summary>本源证据口径与原因</summary>
   <p>最新冻结源窗：{stamp(e.windowStartMs)} 至 {stamp(e.windowEndMs)} UTC+8 · 已知于 {stamp(e.sourceKnownAtMs)}</p>
   {e.hypotheses.map(h=><div key={h.id}><h5>{h.id} · {BASIS[h.quantityBasis]}</h5><p>支持：{explain(h.support)||"本源支持未知"}</p><p>冲突、缺失与其他解释：{explain([...h.conflicts,...h.missing,...h.alternatives])||"未知"}</p>
    <p>Binance 永续实际成交价响应：{format(h.alignedResponseBps)} simple bps（已按该行为侧对齐） · {{same_direction:"同向",weak_or_opposing:"弱或相反",unknown:"未知"}[h.priceState]}；实际成交价响应不证明冻结区间接受。</p>
    {h.passive&&<p>普通配对侧名义量 {format(h.passive.pairedSideNormalNotionalUsd)} USD · 配对总名义量 {format(h.passive.pairedTotalNormalNotionalUsd)} USD · 已覆盖时长 {h.passive.coveredDurationMs===null?"未知":`${format(h.passive.coveredDurationMs/1000,3)} 秒`} · 独立分段 {h.passive.independentBins} · 活动覆盖 {format(h.passive.activityCoverage*100)}%</p>}
   </div>)}
   <p>原过程支持（综合中间价）：{explain(e.support)||"未知"}</p><p>汇总冲突与缺失：{explain(missing)||"未知"}</p>
   <p>确认参考：{explain(t.reasonCodes)||"同源参考价与时钟已提供"}。规则 {e.schemaVersion} · 信息效果 {e.validationStatus==="unvalidated"?"尚未验证":"未知"}</p>
  </details>
 </section>;
}
