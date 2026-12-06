import axios from "axios";

const FUNDING_REQUEST_TIMEOUT_MS = 8_000;
const EXCHANGES = new Set(["binance", "okx", "bybit"]);
const SOURCE_STATUSES = new Set(["healthy", "stale", "unavailable"]);
const RESPONSE_STATUSES = new Set(["healthy", "partial", "unavailable", "disabled"]);

export async function fetchAggregatedFunding({
  symbol = "BTCUSDT",
  interval = "1h",
  limit = 150,
  startTime,
  endTime,
  signal,
} = {}) {
  const params = { symbol, interval, limit };
  if (Number.isFinite(Number(startTime))) params.startTime = Number(startTime);
  if (Number.isFinite(Number(endTime))) params.endTime = Number(endTime);
  const response = await axios.get("/api/market/aggregated-funding", {
    params,
    signal,
    timeout: FUNDING_REQUEST_TIMEOUT_MS,
  });
  return normalizeAggregatedFunding(response.data);
}

export function normalizeAggregatedFunding(payload = {}) {
  if (payload.unit !== "ratio_per_8h") {
    throw new Error("资金费率响应单位无效");
  }
  if (typeof payload.symbol !== "string" || !payload.symbol.trim()
    || typeof payload.interval !== "string" || !payload.interval.trim()) {
    throw new Error("资金费率响应标识无效");
  }
  return {
    symbol: payload.symbol.trim().toUpperCase(),
    interval: payload.interval.trim(),
    unit: payload.unit,
    readOnly: payload.readOnly !== false,
    enabled: payload.enabled === true,
    asOfMs: nullableNumber(payload.asOfMs),
    sourceAsOfMs: nullableNumber(payload.sourceAsOfMs),
    collectionStartedAtMs: nullableNumber(payload.collectionStartedAtMs),
    expectedSources: 3,
    status: RESPONSE_STATUSES.has(payload.status) ? payload.status : "unavailable",
    latest: payload.latest ? normalizeFundingPoint(payload.latest) : null,
    change1h: nullableNumber(payload.change1h),
    change1hRateOnly: nullableNumber(payload.change1hRateOnly),
    change1hReason: nullableText(payload.change1hReason),
    points: Array.isArray(payload.points) ? payload.points.map(normalizeFundingPoint) : [],
  };
}

function normalizeFundingPoint(point = {}) {
  return {
    time: finiteNumber(point.time, 0),
    observedAtMs: finiteNumber(point.observedAtMs, finiteNumber(point.time, 0)),
    close: nullableNumber(point.close),
    high: nullableNumber(point.high),
    low: nullableNumber(point.low),
    sourceCount: Math.max(0, Math.min(3, Math.trunc(finiteNumber(point.sourceCount, 0)))),
    coverageKey: nullableText(point.coverageKey) || "",
    coverageChanged: point.coverageChanged === true,
    closed: point.closed === true,
    venues: Array.isArray(point.venues) ? point.venues.map(normalizeVenue).filter(Boolean) : [],
  };
}

function normalizeVenue(venue = {}) {
  const exchange = String(venue.exchange || "").toLowerCase();
  if (!EXCHANGES.has(exchange)) return null;
  return {
    exchange,
    rate: nullableNumber(venue.rate),
    rate8h: nullableNumber(venue.rate8h),
    intervalHours: nullableNumber(venue.intervalHours),
    oiNotionalUsd: nullableNumber(venue.oiNotionalUsd),
    weight: nullableNumber(venue.weight),
    sourceTimeMs: nullableNumber(venue.sourceTimeMs),
    oiTimeMs: nullableNumber(venue.oiTimeMs),
    nextFundingTimeMs: nullableNumber(venue.nextFundingTimeMs),
    status: SOURCE_STATUSES.has(venue.status) ? venue.status : "unavailable",
    reason: nullableText(venue.reason),
  };
}

function nullableNumber(value) {
  if (value === null || value === undefined || value === "") return null;
  const number = Number(value);
  return Number.isFinite(number) ? number : null;
}

function finiteNumber(value, fallback) {
  const number = Number(value);
  return Number.isFinite(number) ? number : fallback;
}

function nullableText(value) {
  return typeof value === "string" && value.trim() ? value.trim() : null;
}
