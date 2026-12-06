import { useContext } from "react";
import { RUNTIME_BOUNDARY_TTL_MS } from "../api/alertGate.js";
import useRuntimeBoundaryClock from "../hooks/useRuntimeBoundaryClock.js";
import { RuntimeBoundaryContext } from "../hooks/useRuntimeBoundary.js";

const RUNTIME_BOUNDARY_MAX_FUTURE_SKEW_MS = 5_000;

export default function RuntimeBoundaryBadge({ runtimeBoundary, showDetail = false }) {
  const shellBoundary = useContext(RuntimeBoundaryContext);
  const nowMs = useRuntimeBoundaryClock([runtimeBoundary, shellBoundary]);
  const signalDisplay = runtimeDisplay(runtimeBoundary, nowMs);
  const shellDisplay = runtimeDisplay(shellBoundary, nowMs);
  // Either source can reveal a conflict; diagnostics cannot renew signal authority.
  const display = [signalDisplay, shellDisplay].find((item) => item.label === "RUNTIME CONFLICT")
    ?? (runtimeBoundary?.phase === "confirmed" || !shellBoundary ? signalDisplay : shellDisplay);
  const manualRestricted = signalDisplay.label !== "READ ONLY";
  return (
    <div data-testid="runtime-boundary-status">
      <span className={display.className}>{display.label}</span>
      {showDetail ? <p className="mt-2 leading-4 text-slate-600">
        {display.detail}
        {display.label === "READ ONLY" && manualRestricted ? " · 页面手动推送受限" : ""}
        {" · 后台通知由服务端独立控制"}
      </p> : null}
    </div>
  );
}

export function runtimeDisplay(runtimeBoundary, now = Date.now()) {
  if (!runtimeBoundary || runtimeBoundary.phase !== "confirmed") {
    return {
      label: "RUNTIME UNKNOWN",
      detail: "页面状态未确认 · 页面手动推送受限",
      className: "inline-flex items-center gap-1.5 text-amber-300",
    };
  }
  const safe =
    runtimeBoundary.readOnly === true &&
    runtimeBoundary.monitoringStarted === true &&
    runtimeBoundary.executionEnabled === false &&
    runtimeBoundary.runtimeModified === false &&
    runtimeBoundary.analysisOnly === true;
  if (!safe) {
    return {
      label: "RUNTIME CONFLICT",
      detail: "运行边界冲突 · 页面手动推送受限",
      className: "inline-flex items-center gap-1.5 text-red-300",
    };
  }
  const checkedAtMs = numberOrNull(runtimeBoundary.checkedAtMs);
  const nowMs = numberOrNull(now);
  if (
    checkedAtMs === null ||
    checkedAtMs <= 0 ||
    nowMs === null ||
    checkedAtMs > nowMs + RUNTIME_BOUNDARY_MAX_FUTURE_SKEW_MS ||
    nowMs - checkedAtMs > RUNTIME_BOUNDARY_TTL_MS
  ) {
    return {
      label: "RUNTIME UNKNOWN",
      detail: "运行状态已过期 · 页面手动推送受限",
      className: "inline-flex items-center gap-1.5 text-amber-300",
    };
  }
  return {
    label: "READ ONLY",
    detail: "只读监控运行中 · 交易执行关闭",
    className: "inline-flex items-center gap-1.5 text-emerald-300",
  };
}

function numberOrNull(value) {
  if (value === null || value === undefined || value === "") {
    return null;
  }
  const number = Number(value);
  return Number.isFinite(number) ? number : null;
}
