import { useEffect, useState } from "react";
import { fetchBehaviorProcesses, fetchTofOutcomes } from "../api/monitorUsefulness.js";
import HunterWatch from "./HunterWatch.jsx";
import "../styles/monitor-usefulness.css";

const BEHAVIORS = {
  persistent_buy_pressure: "持续主动买压", persistent_sell_pressure: "持续主动卖压", unclear_public_flow: "行为待辨识",
  active_buy_pressure: "持续主动买压", active_sell_pressure: "持续主动卖压",
  initiative_long_build: "新增多头风险候选", initiative_short_build: "新增空头风险候选",
  downside_absorption: "下方承接", upside_suppression: "上方压制", short_covering: "空头回补候选", long_unwind: "多头减仓候选",
  long_liquidation_cascade: "多头强平踩踏", short_squeeze: "空头挤压", unclear: "行为待辨识",
};
const STAGES = { observed: "观察中", observe: "观察中", waiting: "待确认", awaiting_confirmation: "待确认", confirmed: "已确认", strengthened: "增强", reversed: "反转", invalidated: "已失效", expired: "已到期", expired_unconfirmed: "到期未确认", no_trade: "证据不足" };
const DIRECTION = { bullish: "偏多", bearish: "偏空", neutral: "中性", unknown: "方向未确认" };
const GRADE_LABELS = { C: "行为证据不足", B: "行为候选", A: "行为已确认", S: "行为增强" };
const EVIDENCE = {
  independent_closed_source_windows: "已闭合且互不重叠的成交窗口",
  long_window_closed_minutes_confirmed: "长窗口内连续已闭合分钟得到确认",
  event_time_price_response: "事件时点价格已作出相应反应",
  event_aligned_spot_confirmation: "同一时段现货成交与合约方向一致",
  oi_context_available_not_actor_identity: "已有持仓变化背景，仍不能确认账户身份",
  matched_passive_execution_and_replenishment: "同价位成交后持续补量，承接或压制得到支持",
  direct_sampled_liquidation_flow_not_full_market_liquidations: "已观察到真实强平成交样本，覆盖范围有限",
  subsequent_event_vwap_crossed_original_execution_reference: "后续独立成交均价已穿越初始参考价",
  source_evidence_degraded: "采集证据质量下降",
  spot_contract_divergence: "现货与合约方向背离",
  aggregate_amount_overflow: "累计成交数据异常，暂停判定",
  new_independent_opposing_public_pressure_confirmed: "新的独立反向压力已确认，原方向不再作为当前提醒",
  fresh_process_observation: "缺少近期行为证据，等待更新",
  closed_persistent_flow_or_matched_passive_execution: "等待持续成交流或同价位成交补量证据",
  two_nonoverlapping_supported_windows: "等待两个互不重叠且证据充分的窗口",
  price_acceptance_or_matched_absorption: "等待价格接受或成交吸收得到确认",
  oi_unavailable_position_attribution_unknown: "缺少持仓变化，无法区分开仓与平仓",
  event_owned_execution_reference: "缺少当前事件的成交均价参考",
  original_execution_anchor_not_loaded: "首次窗口未加载，原始失效参考价未知",
  prior_structure_break_and_reentry_not_observed: "尚未观察到完整的突破与重回原区间过程",
  measured_signed_event_price_passes_declared_dynamic_threshold: "事件价格沿成交压力方向变化，超过预先声明的波动门槛",
  direct_sampled_forced_flow_not_full_market_liquidations: "同窗口真实强平样本与成交流匹配，不代表全市场强平总量",
  latest_source_price_and_confirmation_criteria: "最近窗口的价格或交叉证据尚未确认",
  two_nonoverlapping_supported_windows_or_15_closed_minutes: "等待两个不重叠窗口，或满足长窗口持续性条件",
  measured_signed_event_price_acceptance: "事件价格尚未接受成交压力方向",
  continuous_closed_15s_medians_two_sample_minimum: "连续观察已闭合价格槽，每槽至少两次采样并取中位数",
  prior_60s_range_frozen_before_execution: "行为前一分钟的采样区间已冻结，后续不会随价格移动",
  current_closed_price_accepts_observed_direction: "当前闭合价格支持观察到的压力方向",
  two_closed_samples_crossed_frozen_adverse_boundary: "连续两个闭合价格槽越过原方向失效边界",
  observed_boundary_break_then_two_closed_reentry_samples: "已观察到突破事前区间，并连续两槽收回",
  continuous_price_missing_invalid_future_unsorted_or_duplicate: "连续价格缺失或时序异常，暂停当前方向判断",
  continuous_price_stale_or_anchor_outside_two_hour_retention: "价格过期或原始范围不在保留窗口内",
  continuous_price_partial_closed_slot_path: "连续价格路径不完整，暂停方向确认",
  frozen_prior_price_range_unavailable: "缺少行为发生前的区间，不能补造失效边界",
  positive_declared_dynamic_follow_threshold: "缺少有效的预先声明价格门槛",
  directional_source_hypothesis: "原始行为方向未确定",
  current_closed_price_directional_acceptance: "当前价格尚未接受原始压力方向",
  latest_qualified_source_confirmation: "最近的原始成交流尚不满足确认要求",
};
const RULES = {
  one_source_window_with_at_least_15_closed_minutes_95pct_coverage_90pct_alignment_and_family_confirmation: "至少 15 个已闭合分钟持续一致，数据覆盖与价格响应达到确认条件。",
  two_disjoint_matched_execution_replenishment_windows_with_limited_price_response: "两个互不重叠的窗口均有同价位成交补量，且反向成交难以推动价格。",
  two_disjoint_direct_forced_flow_windows_with_price_and_spot_or_valid_oi_contraction: "两个独立窗口均有真实强平样本与价格响应，并有同期现货或持仓收缩支持。",
  two_disjoint_directional_flow_windows_with_event_time_price_and_spot_confirmation: "两个独立窗口持续同向，价格响应与同一时段现货成交共同确认。",
  after_confirmation_a_later_independent_event_vwap_crosses_original_execution_reference: "确认后，后续独立成交均价穿越初始成交参考价时失效；该参考价不是支撑阻力。",
  closed_source_persistence_signed_event_price_and_continuous_public_mid_acceptance_heuristic_not_probability: "成交持续性、事件价格响应与连续市场价格共同支持；这些是观察规则，尚不是预测概率。",
  two_closed_15s_medians_cross_frozen_boundary_with_dynamic_buffer_or_observed_break_and_reentry: "连续两个已闭合价格槽越过冻结边界及波动缓冲，或真实突破后连续收回，则原方向失效。",
};
function plainChinese(value, fallback) {
  return typeof value === "string" && /[\u3400-\u9fff]/.test(value) && !/https?:|webhook|token|secret|[A-Za-z]+_[A-Za-z_]+/i.test(value)
    ? value.slice(0, 160) : fallback;
}
const evidenceText = value => EVIDENCE[value] || plainChinese(value, "未识别证据，等待核实");
const evidenceList = values => [...new Set(values.map(evidenceText))].join("；");
const ruleText = value => RULES[value] || plainChinese(value, "等待后续独立证据确认");
const clock = value => Number.isFinite(value) ? new Date(value).toLocaleTimeString("zh-CN", { hour12: false, timeZone: "Asia/Shanghai" }) : "—";
const amount = value => Number.isFinite(value) ? value.toFixed(1) : "—";
const percent = value => Number.isFinite(value) ? `${(value * 100).toFixed(1)}%` : "未知";
const RAW_STATUS = { observed: "已观察到原始执行痕迹", warming_up: "原始流仍在预热", no_raw_flow: "本次闭合窗口没有原始成交流",
  partial_raw_flow: "当前闭合窗口原始流覆盖不足", no_candidate: "本次闭合窗口未形成候选", stale: "原始执行观察已陈旧" };
const RAW_REASONS = { source_admission_failed: "来源未通过行为门槛", source_or_price_evidence_incomplete: "来源或价格证据不足",
  latest_qualified_source_confirmation: "原始成交流尚未满足确认门槛", awaiting_confirmation: "等待后续独立确认",
  source_not_qualified: "来源证据尚未满足确认门槛", source_not_admitted: "来源未通过行为门槛",
  price_not_accepted: "事件价格尚未接受成交压力方向", passive_execution_unavailable: "可见成交配对证据不足" };

function RawExecutionWatch({ observer, serverNow, unavailable, loading }) {
  // Raw input is scanned by closed minute; price confirmation has its own shorter TTL.
  const stale = observer && (observer.status === "stale" || unavailable || observer.lastScanAtMs === null
    || serverNow >= observer.lastScanAtMs + 90_000);
  return <details className="mu-outcomes" open><summary>原始执行痕迹</summary><section aria-label="原始执行痕迹">
    <p>先记录闭合窗口的主动买卖压力假设，再等待独立价格确认；不能恢复账户身份或母单，也不代表后续趋势已经成立。</p>
    {!observer ? <p aria-live="polite">{loading ? "正在读取原始执行观察…" : "原始执行观察暂不可用"}</p> : <>
      <p>{stale && !["warming_up", "no_raw_flow"].includes(observer.status) ? RAW_STATUS.stale : RAW_STATUS[observer.status]}</p>
      <p>最近扫描 {clock(observer.lastScanAtMs)} · 闭合窗口截止 {clock(observer.closedWindowEndMs)} · 当前 60 秒原始流覆盖 {observer.inputBuckets}/60 秒 · 本次候选 {observer.sourceCount} 个</p>
      {observer.status === "partial_raw_flow" && <p className="mu-note">BTC 永续主来源在当前闭合窗口覆盖不足 90%；缺口保持未知，不能据此判断无成交或无候选。</p>}
      <div className="mu-process-grid">{observer.items.map((row, index) => {
        const expired = serverNow >= row.expiresAtMs || ["invalidated", "expired"].includes(row.stage);
        const priceExpired = row.priceValidUntilMs !== null && serverNow >= row.priceValidUntilMs
          || row.priceValidatedAtMs !== null && serverNow >= row.priceValidatedAtMs + 30_000;
        const withdrawn = stale || expired || priceExpired;
        const accepted = !withdrawn && row.sourceAdmitted && row.sourceQualified && row.priceAccepted
          && ["confirmed", "strengthened"].includes(row.stage) && ["bullish", "bearish"].includes(row.validatedDirection)
          && row.priceValidatedAtMs !== null && row.priceValidatedAtMs <= serverNow
          && row.priceValidUntilMs !== null && row.priceValidUntilMs > row.priceValidatedAtMs;
        const reasons = [...new Set(row.reasons.map(code => Object.hasOwn(EVIDENCE, code) ? EVIDENCE[code]
          : Object.hasOwn(RAW_REASONS, code) ? RAW_REASONS[code] : "其他证据待核实"))];
        return <article className={`mu-process mu-${accepted ? row.validatedDirection : "inactive"}`} aria-label="原始执行观察记录" key={`${row.sourceEventId}:${index}`}>
          <div className="mu-process-title"><h3>{row.pressureSide === "buy" ? "主动买压假设" : row.pressureSide === "sell" ? "主动卖压假设" : "主动压力方向未知"}</h3><strong>{expired ? row.stage === "invalidated" ? "已失效" : "已到期" : stale ? "快照待更新" : STAGES[row.stage]}</strong></div>
          <p>价格确认方向：{accepted ? DIRECTION[row.validatedDirection] : withdrawn ? "已撤销，等待新证据" : "未确认"}</p>
          <p>首次观察 {clock(row.observedAtMs)} · 来源窗口结束 {clock(row.sourceAtMs)} · 窗口 {row.windowSec} 秒 · 到期 {clock(row.expiresAtMs)}</p>
          <p>原始成交 {amount(row.totalVolumeBtc)} BTC · 净成交 {amount(row.netVolumeBtc)} BTC · 净参与 {percent(row.netParticipation)}</p>
          <p>持续同向 {percent(row.alignedBinFraction)} · 历史分位 {percent(row.anomalyPercentile)} · 活动时间槽覆盖 {percent(row.coverage)} · 基线 {row.baselineBins} 槽</p>
          <p>原始价格响应 {row.priceMovePct === null ? "—" : `${row.priceMovePct.toFixed(3)}%`} · 来源门槛：{row.sourceAdmitted ? "已纳入观察" : "尚未通过"} / {row.sourceQualified ? "符合确认要求" : "确认依据不足"}</p>
          <p><b>依据与缺项</b> {reasons.join("；") || "等待后续独立证据"}</p>
          <p>{row.passiveStatus === "supported" ? `被动${row.passiveSide === "buy" ? "买" : "卖"}方配对得到支持` : "被动配对证据不足"} · 可见配对成交 {row.matchedNotionalUsd === null ? "未知" : `${amount(row.matchedNotionalUsd)} USD`} · 已观察补量 {row.replenishedNotionalUsd === null ? "未知" : `${amount(row.replenishedNotionalUsd)} USD`}</p>
          <p className="mu-note">{row.passiveSourceBasis === "visible_normal_quantity_transaction_clock" ? "按正常可见成交数量与交易时间配对；未展示数量保持未知。" : "缺少正常可见成交数量或交易时间，配对保持未知。"}活动时间槽覆盖不代表逐笔完整率；历史分位不是预测概率。</p>
        </article>;
      })}</div>
    </>}
  </section></details>;
}

export default function MonitorUsefulnessPanel({ symbol = "BTC" }) {
  const [behavior, setBehavior] = useState(null);
  const [outcomes, setOutcomes] = useState(null);
  const [errors, setErrors] = useState({});
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (symbol !== "BTC") return undefined;
    const timer = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [symbol]);
  useEffect(() => {
    if (symbol !== "BTC") return undefined;
    let disposed = false;
    const sources = { behavior: { fetch: fetchBehaviorProcesses, set: setBehavior }, outcomes: { fetch: fetchTofOutcomes, set: setOutcomes } };
    async function refreshSource(key) {
      const source = sources[key];
      if (source.busy || document.hidden) return;
      source.busy = true; source.controller = new AbortController();
      try {
        const value = await source.fetch(source.controller.signal);
        if (!disposed) { source.set(value); setErrors(previous => ({ ...previous, [key]: false })); }
      } catch {
        if (!disposed) setErrors(previous => ({ ...previous, [key]: true }));
      } finally { source.busy = false; }
    }
    function refresh() { Object.keys(sources).forEach(refreshSource); }
    refresh(); const timer = window.setInterval(refresh, 15_000);
    document.addEventListener("visibilitychange", refresh);
    return () => { disposed = true; Object.values(sources).forEach(source => source.controller?.abort()); window.clearInterval(timer); document.removeEventListener("visibilitychange", refresh); };
  }, [symbol]);
  if (symbol !== "BTC") return null;
  // Include time spent in the request so a slow read cannot extend evidence life.
  const serverNow = behavior ? behavior.serverTime + Math.max(0, now - behavior.requestedAtMs) : now;
  const historyUsable = !behavior?.historicalSummary || (behavior.historicalSummary.state === "fresh" && behavior.historicalSummary.asOfMs > 0 && behavior.historicalSummary.asOfMs <= serverNow && behavior.historicalSummary.expiresAtMs > serverNow);
  const historicalDiagnostics = historyUsable ? behavior?.diagnostics : null;
  const historicalEvaluation = historyUsable ? behavior?.evaluation : null;
  return <section className="mu-panel" aria-label="BTC 行为与提醒效果">
    <header><div><small>BEHAVIOR / OBSERVED OUTCOMES</small><h2>BTC 当前行为过程</h2></div><span>匿名行为假设 · 只读监控</span></header>
    <p className="mu-note">先看持续行为、价格响应与失效；下方成交事件保留作证据。确认表示规则证据成立，不代表预测已经验证。</p>
    <p className="mu-note">{behavior?.isExecution ? "新执行链独立观察持续压力、成交补量与强平样本；当前方向由连续价格验证。身份与开平仓意图未知，观察成立不等于后续趋势成立。" : "BTC 主评级按行为证据：C 记录、B 候选、A 独立窗口确认、S 行为增强且具备强市场影响证据。金额本身不能晋级。"}</p>
    {errors.behavior ? <p aria-live="polite">行为数据暂不可用{behavior ? "，保留旧快照，仅供历史参考" : ""}</p> : !behavior ? <p aria-live="polite">正在读取行为证据…</p> : null}
    {behavior && <div className="mu-process-grid" aria-label={errors.behavior ? "历史行为快照" : "当前行为快照"}>
      {!behavior.items.length && !errors.behavior ? <p>暂无符合当前时效的行为过程</p> : behavior.items.map(row => {
        const priceExpired = row.isExecution && row.validationExpiresAtMs !== null && serverNow >= row.validationExpiresAtMs;
        const expired = serverNow >= Math.min(row.expiresAtMs, row.lastObservedAtMs + 180_000);
        const inactive = priceExpired || expired || errors.behavior || ["reversed", "invalidated", "expired", "expired_unconfirmed", "unknown", "no_trade"].includes(row.state);
        const stage = row.state === "reversed" ? "原方向已反转" : ["invalidated", "expired_unconfirmed"].includes(row.state) ? STAGES[row.state]
          : expired || row.state === "expired" ? "已到期" : priceExpired ? "价格验证已过期" : errors.behavior ? "快照待更新" : STAGES[row.state] || "阶段未确认";
        const direction = DIRECTION[row.directionBias] || "方向未确认";
        return <article className={`mu-process mu-${inactive ? "inactive" : row.directionBias}`} aria-label={inactive ? "历史行为证据" : "当前行为证据"} key={row.processId}>
          <div className="mu-process-title"><h3>{BEHAVIORS[row.behavior] || "行为候选"}</h3><strong>{stage}</strong></div>
          <p>{row.isExecution ? "执行行为观察 · 效果尚未验证" : row.behaviorGrade ? inactive
            ? `历史行为评级 ${row.behaviorGrade} · ${row.behaviorGrade === "A" ? "当时已确认" : GRADE_LABELS[row.behaviorGrade]}`
            : `行为评级 ${row.behaviorGrade} · ${GRADE_LABELS[row.behaviorGrade]}` : "行为评级未记录"}</p>
          <p>{inactive ? `历史方向：${direction}，不作当前方向提醒` : direction} · {row.independentWindows ?? "—"} 个不重叠窗口 · 观测 {clock(row.lastObservedAtMs)}</p>
          {row.isExecution && <p>连续价格验证：{inactive ? "当前方向已撤销" : row.validationStatus === "accepted" ? "已接受当前压力方向" : "证据不足，方向未确认"}</p>}
          <p><b>依据</b> {evidenceList(row.supportingEvidence) || "等待连续证据"}</p>
          <p><b>反证</b> {evidenceList(row.contradictingEvidence) || "暂未记录独立反证，不等于方向必然成立"}</p>
          <p><b>缺项</b> {evidenceList(row.missingEvidence) || "当前规则要求已覆盖"}</p>
          <details><summary>确认与失效条件</summary><p>{ruleText(row.confirmationRule)}</p>{row.invalidationRule && <p>{ruleText(row.invalidationRule)}</p>}
            {row.isExecution ? <><p>事前冻结区间 {amount(row.priorLowUsd)} – {amount(row.priorHighUsd)}；冻结时间 {clock(row.boundaryFrozenAtMs)}；到期 {clock(row.expiresAtMs)}。</p><p>活动时间槽覆盖，不代表逐笔成交完整率；价格采用监控复合中价，不等于可成交价格。</p></>
              : <p>到期 {clock(row.expiresAtMs)}；初始事件成交均价参考 {amount(row.invalidationReferencePriceUsd)}，不冒充真实支撑阻力。</p>}
          </details>
        </article>;
      })}
    </div>}
    <HunterWatch cases={behavior?.hunterCases} discovery={behavior?.passiveDiscovery} serverNow={serverNow} unavailable={errors.behavior} loading={!behavior && !errors.behavior}/>
    <RawExecutionWatch observer={behavior?.rawExecutionObserver} serverNow={serverNow} unavailable={errors.behavior} loading={!behavior && !errors.behavior}/>
    {behavior?.isExecution && <details className="mu-outcomes"><summary>执行行为分阶段效果 · 1 / 5 / 15 分钟</summary>
      {behavior.historicalSummary && <p>阶段历史汇总时间：{clock(behavior.historicalSummary.asOfMs)} · 当前行为独立更新。</p>}
      <p>发现、确认和实际送达分别冻结首次可知时间与当时价格；新旧版本分开统计。没有时间留出与匹配对照结果，不能宣称预测有效。</p>
      {!historicalEvaluation ? <p>阶段账本尚不可用，等待自然样本采集。</p> : <><p>已记录 {historicalEvaluation.anchors} 个阶段起点；包含被抑制候选与简单规则对照。结果覆盖采样路径，不代表交易收益。</p>
        <div className="mu-table-scroll"><table aria-label="执行行为分阶段结果"><thead><tr><th>版本 / 起点</th><th>窗口</th><th>全部</th><th>价格齐全</th><th>待成熟</th><th>缺数据</th><th>方向可评</th><th>单边 500</th></tr></thead><tbody>
          {historicalEvaluation.groups.map(row => <tr key={`${row.behaviorVersion}:${row.phase}:${row.horizonSec}`}><td>{row.behaviorVersion === "cwm_execution_process_v2" ? "新执行链" : row.behaviorVersion === "cwm_behavior_process_v1" ? "原行为链" : "其他版本"} / {{detected:"发现",confirmed:"确认",delivered:"真实送达",control:"规则对照"}[row.phase]}</td><td>{row.horizonSec / 60} 分钟</td>{["total","complete","pending","unknown","directionalEvaluable","observed500"].map(k => <td key={k}>{row[k]}</td>)}</tr>)}
        </tbody></table></div></>}
    </details>}
    {behavior && (historicalDiagnostics || behavior.candidateAudit.length > 0 || behavior.sampling || behavior.historicalSummary) && <details className="mu-outcomes"><summary>采样健康与候选拒绝复核</summary>
      {errors.behavior && <p>以下为历史诊断快照，等待更新。</p>}
      {behavior.historicalSummary && <p>{historyUsable ? <>历史汇总截至 {clock(behavior.historicalSummary.asOfMs)}；汇总内的近 15 分钟窗口以该时刻为准，当前行为独立更新。</> : "历史汇总暂不可用或已过期；当前候选与采样独立更新。"}</p>}
      {historicalDiagnostics ? <div className="mu-outcome-counts">
        <span>近 15 分钟价格槽覆盖 <b>{historicalDiagnostics.priceQualityLast15m.coverage===null ? "未知" : `${(historicalDiagnostics.priceQualityLast15m.coverage*100).toFixed(1)}%`}</b></span>
        <span>最大价格间隔 <b>{historicalDiagnostics.priceQualityLast15m.maxGapMs===null ? "未知" : `${(historicalDiagnostics.priceQualityLast15m.maxGapMs/1000).toFixed(1)} 秒`}</b></span>
        <span>候选来源 <b>{historicalDiagnostics.candidates ?? "未知"}</b></span>
      </div> : <p>历史统计尚不可用，不能当成没有候选或没有价格缺口。</p>}
      {behavior.sampling && <div className="mu-outcome-counts">
        <span>待写价格 <b>{behavior.sampling?.pending ?? "未知"}</b></span>
        <span>缓冲溢出 <b>{behavior.sampling?.droppedOverflow ?? "未知"}</b></span>
      </div>}
      <p>覆盖为采样时间槽覆盖，不代表完整逐笔路径；真实缺口保持未知。候选记录不能作为已确认方向或实际提醒。</p>
      {!!behavior.candidateAudit.length && <div className="mu-table-scroll"><table aria-label="最近候选拒绝复核"><thead><tr><th>首次观察</th><th>行为假设</th><th>方向</th><th>判定</th><th>原因</th></tr></thead><tbody>
        {behavior.candidateAudit.map((row,index)=><tr key={`${row.asOfMs}-${index}`}><td>{clock(row.asOfMs)}</td><td>{BEHAVIORS[row.behavior] || "行为待辨识"}</td><td>{DIRECTION[row.direction] || "方向未确认"}</td><td>{{candidate:"候选",rejected:"未通过",suppressed:"暂不确认",confirmed:"已确认",invalidated:"已失效",expired:"已到期"}[row.decision]}</td><td>{row.reasons.length ? row.reasons.map(reason=>EVIDENCE[reason] || ({source_admission_failed:"来源未通过行为门槛",spot_confirmation_missing_or_misaligned:"现货交叉证据不足",no_process_from_loaded_source:"未形成持续行为过程",contradictory_evidence:"证据冲突",source_or_price_evidence_incomplete:"来源或价格证据不足",awaiting_confirmation:"等待后续确认"}[reason]) || "其他诊断原因").join("；") : "未记录"}</td></tr>)}
      </tbody></table></div>}
    </details>}
    <details className="mu-outcomes"><summary>TOF 实际提醒效果 <strong>15 分钟 / 单边 500</strong></summary>
      <p>从 Discord 成功回执时刻开始，观察监控 BTC 复合中价；报价含 USD / USDT 来源。采样触达不等于完整逐笔路径或可交易收益。</p>
      {errors.outcomes ? <p aria-live="polite">提醒效果暂不可用{outcomes ? "，下方为上次成功读取结果" : ""}</p> : !outcomes ? <p aria-live="polite">正在读取送达记录…</p> : null}
      {outcomes && <><div className="mu-outcome-counts"><span>已送达 <b>{outcomes.summary.delivered}</b></span><span>待满 15 分钟 <b>{outcomes.summary.pending}</b></span><span>成熟可评价 <b>{outcomes.summary.maturedEvaluable}</b></span><span>采样观察到目标 <b>{outcomes.summary.observedTargetHits}</b></span><span>数据不足 <b>{outcomes.summary.unknown}</b></span></div>
        {!outcomes.summary.maturedEvaluable ? <p>尚无成熟可评价的真实提醒，不能推断提醒有效性。</p> : <p>以上为已记录提醒的观察结果；尚未完成独立行情对照验证。</p>}
        {!!outcomes.items.length && <div className="mu-table-scroll"><table aria-label="最近 TOF 实际提醒结果"><thead><tr><th>回执时间</th><th>状态</th><th>单边 500</th><th>向上 / 向下幅度</th><th>总振幅</th></tr></thead><tbody>{outcomes.items.map((row, index) => <tr key={`${row.ackAtMs}-${index}`}><td>{clock(row.ackAtMs)}</td><td>{row.status === "pending" ? "等待观察完成" : row.status === "unknown" ? "数据不足" : "已观察"}</td><td>{row.oneSided500 === true ? "已观察到" : row.oneSided500 === false ? "采样未观察到" : "未知"}</td><td>{amount(row.upwardExcursion)} / {amount(row.downwardExcursion)}</td><td>{amount(row.pathRange)}</td></tr>)}</tbody></table></div>}
      </>}
    </details>
  </section>;
}
