export default function ToxicDeliveryNotice({ delivery, wsStatus }) {
  const current = wsStatus === "open" ? delivery : null;
  if (current?.mode === "legacy" && current.status === "not_active") return null;
  if (current?.mode === "guarded" && current.status === "ready" && current.quarantinedUncertainCount === 0) return null;
  let message = "有毒事件交付状态未知，不代表没有风险。";
  if (current?.mode === "guarded") {
    const count = current.quarantinedUncertainCount;
    const prior = count === null ? "历史待确认数量未知" : `历史待确认 ${count} 条`;
    message = current.status === "blocked"
      ? `有毒事件交付受阻；${prior}，请勿把空信号箱视为无风险。`
      : current.status === "initializing"
        ? `有毒事件交付正在恢复；${prior}。`
        : `有毒事件交付已恢复；${prior}，历史记录结果仍未确认。`;
  }
  return <div className="mb-5 rounded-xl border border-amber-400/40 bg-amber-500/10 px-4 py-3 text-sm text-amber-100" role="status">{message}</div>;
}
