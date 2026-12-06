import axios from "axios";

const RESPONSE_STATUSES = ["disabled", "syncing", "live_partial", "live", "stale", "storage_unavailable"];
const SOURCE_STATUSES = ["syncing", "live", "stale"];
const EVENT_TYPES = ["threshold_crossed", "first_observed", "increased", "reduced", "disappeared"];

export async function fetchBtcOrderbookWall({ limit = 30, signal } = {}) {
  validateLimit(limit);
  const response = await axios.get("/api/btc-orderbook-wall", {
    params: { limit }, signal, timeout: 5000,
  });
  return normalizeBtcOrderbookWall(response.data, limit);
}

// Explicit field selection prevents transport/configuration details leaking into the view.
export function normalizeBtcOrderbookWall(payload, limit = 30) {
  validateLimit(limit);
  object(payload);
  if (payload.symbol !== "BTCUSDT" || payload.exchange !== "binance"
    || payload.market !== "usd_m_perpetual" || payload.readOnly !== true
    || payload.executionEnabled !== false || typeof payload.enabled !== "boolean"
    || payload.thresholdBtc !== 1000 || payload.bandPct !== 2) invalid();
  object(payload.coverage);
  object(payload.notification);
  const coverage = {
    bidPct: number(payload.coverage.bidPct),
    askPct: number(payload.coverage.askPct),
    fullBandCovered: payload.coverage.fullBandCovered,
  };
  if (typeof coverage.fullBandCovered !== "boolean"
    || (coverage.fullBandCovered && !(coverage.bidPct >= 2 && coverage.askPct >= 2))) invalid();
  if (!Array.isArray(payload.walls) || !Array.isArray(payload.recentEvents)) invalid();
  return {
    symbol: payload.symbol, exchange: payload.exchange, market: payload.market,
    enabled: payload.enabled, readOnly: payload.readOnly, executionEnabled: payload.executionEnabled,
    thresholdBtc: payload.thresholdBtc, bandPct: payload.bandPct,
    status: choice(payload.status, RESPONSE_STATUSES),
    sourceStatus: choice(payload.sourceStatus, SOURCE_STATUSES),
    asOfMs: timestamp(payload.asOfMs), sourceAsOfMs: timestamp(payload.sourceAsOfMs),
    midPrice: number(payload.midPrice, true), coverage,
    notification: { status: choice(payload.notification.status, ["enabled", "dry_run", "unconfigured", "disabled"]) },
    walls: payload.walls.slice(0, limit).map(normalizeWall),
    recentEvents: payload.recentEvents.slice(0, limit).map(normalizeEvent),
    errorCode: text(payload.errorCode, true),
  };
}

function normalizeWall(row) {
  object(row);
  return {
    wallId: text(row.wallId), side: choice(row.side, ["bid", "ask"]),
    price: number(row.price, true), quantityBtc: number(row.quantityBtc),
    distancePct: number(row.distancePct), notionalUsd: number(row.notionalUsd),
    firstSeenMs: timestamp(row.firstSeenMs), lastSeenMs: timestamp(row.lastSeenMs),
    status: choice(row.status, ["active", "out_of_range", "unknown", "removed"]),
    origin: text(row.origin, true),
  };
}

function normalizeEvent(row) {
  object(row);
  const addedQuantityBtc = row.addedQuantityBtc ?? null;
  if (addedQuantityBtc !== null && (typeof addedQuantityBtc !== "number" || !Number.isFinite(addedQuantityBtc))) invalid();
  const attempts = number(row.attempts);
  if (attempts !== null && !Number.isSafeInteger(attempts)) invalid();
  const transient = row.transient;
  const endedAtMs = timestamp(row.endedAtMs);
  if (transient != null && typeof transient !== "boolean") invalid();
  if (transient === true && (endedAtMs == null || row.observedAtMs == null || endedAtMs < row.observedAtMs)) invalid();
  return {
    eventId: text(row.eventId), wallId: text(row.wallId), eventType: choice(row.eventType, EVENT_TYPES),
    side: choice(row.side, ["bid", "ask"]), price: number(row.price, true),
    quantityBtc: number(row.quantityBtc), previousQuantityBtc: number(row.previousQuantityBtc),
    addedQuantityBtc, distancePct: number(row.distancePct), notionalUsd: number(row.notionalUsd),
    observedAtMs: timestamp(row.observedAtMs), firstSeenMs: timestamp(row.firstSeenMs),
    quality: choice(row.quality, ["known_previous", "first_observed"]),
    deliveryStatus: text(row.deliveryStatus, true), attempts, messageId: text(row.messageId, true),
    ...(transient != null ? { transient } : {}),
    ...(row.endedAtMs != null ? { endedAtMs } : {}),
  };
}

function invalid() { throw new Error("BTC 盘口响应格式无效"); }
function object(value) { if (!value || typeof value !== "object" || Array.isArray(value)) invalid(); }
function choice(value, allowed) { if (!allowed.includes(value)) invalid(); return value; }
function text(value, nullable = false) {
  if (nullable && value == null) return null;
  if (typeof value !== "string" || !value.trim() || value.length > 512) invalid();
  return value;
}
function number(value, positive = false) {
  if (value == null) return null;
  if (typeof value !== "number" || !Number.isFinite(value) || value < 0 || (positive && value === 0)) invalid();
  return value;
}
function timestamp(value) {
  const result = number(value);
  if (result !== null && (!Number.isSafeInteger(result) || result > 8.64e15)) invalid();
  return result;
}
function validateLimit(limit) {
  if (!Number.isInteger(limit) || limit < 1 || limit > 100) {
    throw new Error("盘口记录条数必须为 1～100 的整数");
  }
}
