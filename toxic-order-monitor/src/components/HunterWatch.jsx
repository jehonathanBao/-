const STAGES = { observed: "观察中", waiting: "待确认", confirmed: "已确认", strengthened: "增强", invalidated: "已失效", expired: "已到期", unknown: "阶段未知" };
const DIRECTIONS = { bullish: "偏多", bearish: "偏空", unknown: "未确认" };
const BEHAVIORS = { persistent_buy_pressure: "持续主动买压", persistent_sell_pressure: "持续主动卖压",
  active_buy_pressure: "持续主动买压", active_sell_pressure: "持续主动卖压", downside_absorption: "下方承接",
  upside_suppression: "上方压制", long_liquidation_cascade: "多头强平踩踏", short_squeeze: "空头挤压" };
const CONTINUITY_RESET_REASONS = {
  "continuity_reset:venue_connection_reset": "历史连续性重置：交易所连接中断或重建",
  "continuity_reset:late_beyond_reorder_watermark": "历史连续性重置：事件晚于重排水位",
  "continuity_reset:joint_late_after_sealed_prefix": "历史连续性重置：事件晚于已封闭的配对区间",
  "continuity_reset:joint_reorder_buffer_overflow": "历史连续性重置：共同时间重排缓冲区已满",
};
const REASONS = {
  ...CONTINUITY_RESET_REASONS,
  awaiting_confirmation: "等待后续独立确认", latest_qualified_source_confirmation: "最近来源尚不满足确认要求",
  current_closed_price_accepts_observed_direction: "当前闭合价格支持观察方向",
  current_closed_price_directional_acceptance: "等待当前闭合价格接受观察方向",
  continuous_closed_15s_medians_two_sample_minimum: "每个闭合价格槽至少两次采样",
  prior_60s_range_frozen_before_execution: "事前一分钟价格区间已冻结",
  two_closed_samples_crossed_frozen_adverse_boundary: "连续两槽越过原方向失效边界",
  continuous_price_stale_or_anchor_outside_two_hour_retention: "价格已陈旧或原始范围超出保留期",
  continuous_price_partial_closed_slot_path: "连续价格路径不完整",
  continuous_price_missing_invalid_future_unsorted_or_duplicate: "价格路径缺失或时序异常",
  frozen_prior_price_range_unavailable: "缺少事前价格区间",
  side_specific_refill_not_global_taker_dominance: "按买卖侧分别检查可见补量",
  visible_normal_quantity_transaction_clock: "采用普通盘口可见成交数量与交易时间",
  joint_trade_book_frontier_v1: "成交与盘口按共同交易时间进度配对",
  joint_frontier_waiting_for_trade: "等待成交交易时间进度，当前窗口配对尚未完成",
  joint_frontier_waiting_for_book: "等待盘口交易时间进度，当前窗口配对尚未完成",
  joint_frontier_awaiting_source_progress: "等待两路交易时间共同推进，当前窗口配对尚未完成",
  matched_passive_execution_and_replenishment: "可见成交与后续补量已配对",
  insufficient_coverage: "活动时间槽覆盖不足", insufficient_independent_bins: "独立补量区间不足",
  insufficient_matched_notional: "可见配对金额不足", insufficient_replenishment: "可见补量不足",
  no_visible_execution_intervals: "尚无可见成交配对区间",
  window_before_boot: "来源窗口尚在预热",
  anonymous_replenishment_not_account_identity: "匿名可见补量，不代表账户身份",
  no_admitted_book_intervals: "本次窗口暂无通过校验的盘口配对区间",
  window_outside_retained_books: "来源窗口不在已保留的盘口范围内",
  paired_intervals_stale: "最近盘口配对区间已陈旧",
  paired_activity_coverage_below_0_90: "活动时间槽覆盖不足 90%",
  independent_refill_bins_or_span_insufficient: "独立补量区间或持续跨度不足",
  side_matched_execution_below_1000000_usd: "该侧可见配对成交不足 100 万美元",
  side_refill_below_0_25_matched: "该侧补量不足配对成交的 25%",
  source_evidence_degraded: "来源证据质量下降", source_expired: "来源已到期",
  qualified_process_and_current_price_confirmed: "连续行为与当前价格均已通过确认",
  awaiting_process_confirmation: "等待连续行为确认",
  source_qualification_not_met: "来源证据尚未满足确认要求",
  current_price_validation_stale_or_missing: "当前价格验证已陈旧或缺失",
  process_not_observed_in_current_scan: "本次扫描未观察到该行为过程",
  case_session_changed_requires_new_process: "运行会话已变化，等待新的行为过程",
  case_observation_stale: "案例最近观察已陈旧",
  fresh_process_observation: "等待新的行为观察",
  opposing_process_requires_independent_case: "反向行为需要独立案例验证",
  temporally_adjacent_qualified_source_windows_or_15_closed_minutes: "等待时间相邻的合格窗口或完整持续分钟",
  two_nonoverlapping_supported_windows_or_15_closed_minutes: "等待两个不重叠窗口或完整持续分钟",
  latest_source_price_and_confirmation_criteria: "最近来源的价格或确认依据不足",
  spot_contract_divergence: "现货与合约方向背离",
  original_execution_anchor_not_loaded: "首次来源窗口未加载，原始参考未知",
  measured_signed_event_price_acceptance: "事件价格尚未接受原始压力方向",
  positive_declared_dynamic_follow_threshold: "缺少有效的预先声明价格门槛",
  directional_source_hypothesis: "来源行为方向尚未确定",
  observed_boundary_break_then_two_closed_reentry_samples: "已观察到突破事前区间并连续两槽收回",
  closed_persistent_flow_or_matched_passive_execution: "等待持续成交流或同价位成交补量证据",
};
const reasonText = values => [...new Set(values.map(code => Object.hasOwn(REASONS, code) ? REASONS[code] : "其他证据待核实"))].join("；") || "等待后续独立证据";
const clock = value => Number.isFinite(value) ? new Date(value).toLocaleTimeString("zh-CN", { hour12: false, timeZone: "Asia/Shanghai" }) : "未知";
const amount = value => Number.isFinite(value) ? `${value.toFixed(1)} USD` : "未知";

export default function HunterWatch({ cases, discovery, serverNow, unavailable, loading }) {
  const casesStale = unavailable || cases && serverNow >= cases.asOfMs + 30_000;
  const scanStale = unavailable || discovery && (discovery.status === "stale"
    || discovery.observedAtMs !== null && serverNow >= discovery.observedAtMs + 90_000);
  const supportedSides = new Set(!scanStale && discovery?.status === "fresh"
    ? discovery.items.filter(row => row.status === "supported").map(row => row.side) : []);
  const bilateral = supportedSides.has("buy") && supportedSides.has("sell");
  return <section className="mu-outcomes" aria-label="主力行为猎手">
    <div className="mu-process-title"><h2>主力行为猎手</h2><strong>匿名行为 · 观察验证</strong></div>
    <p className="mu-note">记录公开成交与可见补量形成的匿名行为假设；不能恢复账户身份或母单。观察规则尚未经预测效果验证。</p>
    {bilateral && <p><strong>双边博弈 · 方向未确认</strong></p>}
    {!cases ? <p aria-live="polite">{loading ? "正在读取行为案例…" : "行为案例暂不可用"}</p> : <>
      <p>{casesStale ? "行为案例快照已陈旧，仅供历史复核" : "在线行为案例"} · 更新 {clock(cases.asOfMs)}</p>
      {!cases.items.length && <p>暂无在线行为案例；扫描诊断独立保留</p>}
      <div className="mu-process-grid">{cases.items.map((row, index) => {
        const expired = serverNow >= Math.min(row.expiresAtMs, row.sourceAtMs + 180_000) || row.stage === "expired";
        const withdrawn = casesStale || expired || row.stage === "invalidated" || serverNow >= row.lastSeenAtMs + 30_000
          || row.priceValidatedAtMs !== null && serverNow >= row.priceValidatedAtMs + 30_000
          || row.priceValidUntilMs !== null && serverNow >= row.priceValidUntilMs;
        const accepted = !withdrawn && ["confirmed", "strengthened"].includes(row.stage) && row.priceValidationStatus === "accepted"
          && ["bullish", "bearish"].includes(row.direction) && row.priceValidatedAtMs !== null && row.priceValidatedAtMs <= serverNow
          && row.priceValidUntilMs !== null && row.priceValidUntilMs > serverNow;
        return <article className={`mu-process mu-${accepted ? row.direction : "inactive"}`} aria-label="匿名行为案例" key={`${row.caseId}:${index}`}>
          <div className="mu-process-title"><h3>{Object.hasOwn(BEHAVIORS, row.behavior) ? BEHAVIORS[row.behavior] : "匿名行为待辨识"}</h3><strong>{expired ? "已到期" : casesStale ? "快照待更新" : STAGES[row.stage]}</strong></div>
          <p>当前价格确认方向：{accepted ? DIRECTIONS[row.direction] : withdrawn ? "已撤销，等待新证据" : "未确认"}</p>
          <p>首次获知 {clock(row.firstSeenAtMs)} · 最近观察 {clock(row.lastSeenAtMs)} · 来源窗口截止 {clock(row.sourceAtMs)} · 到期 {clock(row.expiresAtMs)}</p>
          <p>依据与缺项：{reasonText(row.reasons)}</p>
          <details><summary>阶段转换历史 · 当时已知</summary>
            {!row.transitions.length ? <p>阶段转换尚未记录</p> : <ol aria-label="案例阶段历史">{row.transitions.map(step => <li key={step.seq}>
              <p>获知 {clock(step.observedAtMs)} · {step.fromStage === null ? "首次记录" : STAGES[step.fromStage]} → {STAGES[step.stage]} · 当时已知方向：{DIRECTIONS[step.direction]}</p>
              <p>来源窗口截止 {clock(step.sourceAtMs)} · {step.previousResidenceMs === null ? "前阶段停留未知" : `前阶段停留 ${(step.previousResidenceMs / 1000).toFixed(1)} 秒`} · {reasonText(step.reasons)}</p>
            </li>)}</ol>}
            <p className="mu-note">历史转换仅表示当时已知证据，不作当前方向提醒；重复阶段按实际顺序保留。</p>
          </details>
        </article>;
      })}</div>
    </>}
    <h3>双侧可见补量扫描</h3>
    <p className="mu-note">普通盘口可见配对，买方承接与卖方压制分别记录。活动时间槽覆盖不代表逐笔完整率；双侧同时存在时保持并列观察。</p>
    {!discovery || discovery.status === "unavailable" ? <p aria-live="polite">{loading ? "正在读取被动扫描…" : "被动扫描暂不可用"}</p> : <>
      <p>{scanStale ? "被动扫描已陈旧，仅供历史复核" : discovery.status === "warming_up" ? "被动扫描仍在预热" : "被动扫描已更新"} · 扫描 {clock(discovery.observedAtMs)} · 闭合窗口截止 {clock(discovery.closedWindowEndMs)}</p>
      {!discovery.items.length && <p>尚无可展示的闭合扫描诊断，不能据此判断没有成交流</p>}
      <div className="mu-process-grid">{discovery.items.map((row, index) => <article className="mu-process mu-inactive" aria-label={`${row.side === "buy" ? "买方承接" : "卖方压制"}扫描 · ${row.windowSec} 秒`} key={`${row.side}:${row.windowSec}:${index}`}>
        <div className="mu-process-title"><h3>{row.side === "buy" ? "买方承接" : "卖方压制"} · {row.windowSec} 秒</h3><strong>{scanStale ? "历史扫描证据" : row.status === "supported" ? "可见补量候选" : "补量证据不足"}</strong></div>
        <p>评估截止 {clock(row.assessedAtMs)} · 活动时间槽覆盖 {(row.coverage * 100).toFixed(1)}% · 独立区间 {row.independentBins}</p>
        <p>可见配对成交 {amount(row.matchedNotionalUsd)} · 已观察补量 {amount(row.replenishedNotionalUsd)}</p>
        <p>同侧可见成交 {amount(row.pairedSideNormalNotionalUsd)} · 同侧成交占比 {row.takerSideShare === null ? "未知" : `${(row.takerSideShare * 100).toFixed(1)}%`}</p>
        <p>依据与缺项：{reasonText(row.reasons)}</p>
        {row.reasons.some(code => Object.hasOwn(CONTINUITY_RESET_REASONS, code)) && <p className="mu-note">重置原因属于历史诊断；本次覆盖与配对证据需单独检查，不能据此判断主力行为不存在。</p>}
        {!row.measuredBasis && <p className="mu-note">缺少可核对的实际配对依据，数量保持未知。</p>}
      </article>)}</div>
    </>}
  </section>;
}
