import axios from "axios";

const PAGE_LIMIT = 100;
const object = (value) => value !== null && typeof value === "object" && !Array.isArray(value);
const numeric = (value) => typeof value === "number" && Number.isFinite(value) ? value : null;
const positive = (value) => numeric(value) !== null && value >= 0 ? value : null;
const text = (value, limit = 240) => typeof value === "string"
  ? value.replace(/https?:\/\/\S+/gi, "[链接已隐藏]").replace(/(?:bearer|webhook|token|secret)\s*[:=]\s*\S+/gi, "[敏感值已隐藏]").slice(0, limit) : "";
const messages = (value) => Array.isArray(value) ? value.slice(0, 24).filter((item) => typeof item === "string").map((item) => text(item)) : [];
const invalid = () => Object.assign(new Error("监控接口返回格式异常"), { code: "invalid_response" });

async function read(path, { signal, params } = {}) {
  const base = (import.meta.env.VITE_API_BASE_URL || "").replace(/\/$/, "");
  try {
    return (await axios.get(`${base}/api/alt-anomaly/${path}`, { timeout: 8_000, signal, ...(params ? { params } : {}) })).data;
  } catch (error) {
    if (signal?.aborted || error?.code === "ERR_CANCELED") {
      throw Object.assign(new Error("请求已取消"), { code: "canceled" });
    }
    const status = error?.response?.status;
    throw Object.assign(new Error("监控接口暂时不可用"), {
      code: Number.isInteger(status) ? `http_${status}` : "network_error",
    });
  }
}

export async function fetchAltAnomalySummary({ signal } = {}) {
  const value = await read("summary", { signal });
  if (!object(value) || typeof value.enabled !== "boolean" || typeof value.readOnly !== "boolean"
    || typeof value.executionEnabled !== "boolean" || typeof value.status !== "string" || !object(value.resources)) throw invalid();
  const resources = value.resources;
  return {
    enabled: value.enabled, readOnly: value.readOnly, executionEnabled: value.executionEnabled,
    status: text(value.status, 64), policyVersion: text(value.policyVersion, 64),
    universeCount: positive(value.universeCount), connectedSymbols: positive(value.connectedSymbols),
    baselineReadySymbols: positive(value.baselineReadySymbols), lastDataAtMs: positive(value.lastDataAtMs),
    droppedMessages: positive(value.droppedMessages), queueDepth: positive(value.queueDepth),
    lossScope: text(value.lossScope, 32),
    lastDropAtMs: positive(value.lastDropAtMs),
    backpressureState: text(value.backpressureState, 32),
    inputFreshness: text(value.inputFreshness, 32),
    windowCompleteness: text(value.windowCompleteness, 32),
    wsErrors: positive(value.wsErrors), lastWsError: text(value.lastWsError, 64),
    notificationMode: text(value.notificationMode, 64),
    quotaEnforced: value.quotaEnforced === true, memoryHardLimitVerified: value.memoryHardLimitVerified === true,
    resources: {
      diskUsedBytes: positive(resources.diskUsedBytes), diskLimitBytes: positive(resources.diskLimitBytes),
      diskReservedBytes: positive(resources.diskReservedBytes),
      filesystemFreeBytes: positive(resources.filesystemFreeBytes), memoryRssBytes: positive(resources.memoryRssBytes),
      memoryLimitBytes: positive(resources.memoryLimitBytes), pressure: text(resources.pressure, 64),
      backfillPaused: typeof resources.backfillPaused === "boolean" ? resources.backfillPaused : null,
      writesPaused: typeof resources.writesPaused === "boolean" ? resources.writesPaused : null,
      reclaimedBytes: positive(resources.reclaimedBytes), lastCleanupMs: positive(resources.lastCleanupMs),
    },
  };
}

function normalizeEvent(value) {
  if (!object(value) || typeof value.id !== "string" || !value.id || value.id.length > 160
    || !/^[A-Z0-9]{1,32}$/.test(value.symbol) || !["C", "B", "A", "S"].includes(value.grade)
    || !["C", "B", "A", "S"].includes(value.peakGrade) || typeof value.closed !== "boolean"
    || positive(value.updatedAtMs) === null || positive(value.openedAtMs) === null) throw invalid();
  return {
    id: value.id, symbol: value.symbol, grade: value.grade, peakGrade: value.peakGrade, closed: value.closed,
    openedAtMs: value.openedAtMs, updatedAtMs: value.updatedAtMs, timestampMs: positive(value.timestampMs),
    windowSec: positive(value.windowSec), kind: text(value.kind, 48), direction: text(value.direction, 32),
    notionalUsd: positive(value.notionalUsd), referenceVolume24h: positive(value.referenceVolume24h),
    volumeMultiple: positive(value.volumeMultiple), priceChangePct: numeric(value.priceChangePct),
    netTakerRatio: numeric(value.netTakerRatio) !== null && Math.abs(value.netTakerRatio) <= 1 ? value.netTakerRatio : null,
    oiChangePct: numeric(value.oiChangePct), oiSpanSec: positive(value.oiSpanSec), fundingRate8h: numeric(value.fundingRate8h),
    baselineSamples: positive(value.baselineSamples), baselineRequired: positive(value.baselineRequired),
    baselineState: text(value.baselineState, 48), evidence: messages(value.evidence), missing: messages(value.missing),
    marketWide: value.marketWide === true, notificationEligible: value.notificationEligible === true,
    qualificationReason: text(value.qualificationReason), notificationState: text(value.notificationState, 48),
    notificationReason: text(value.notificationReason), policyVersion: text(value.policyVersion, 64),
  };
}

export async function fetchAltAnomalyEvents({ limit = PAGE_LIMIT, before, signal } = {}) {
  const boundedLimit = Math.max(1, Math.min(PAGE_LIMIT, Math.floor(Number(limit)) || PAGE_LIMIT));
  const params = { limit: boundedLimit };
  if (before !== undefined && before !== null && before !== "") {
    if (!["string", "number"].includes(typeof before) || String(before).length > 256) throw invalid();
    params.before = before;
  }
  const value = await read("events", { signal, params });
  if (!object(value) || !Array.isArray(value.items) || value.items.length > boundedLimit || typeof value.hasMore !== "boolean") throw invalid();
  const cursor = value.nextCursor;
  if (value.hasMore && (!value.items.length || !["string", "number"].includes(typeof cursor) || !String(cursor) || String(cursor).length > 256 || cursor === before)) throw invalid();
  return { items: value.items.map(normalizeEvent), hasMore: value.hasMore, nextCursor: value.hasMore ? cursor : null };
}
