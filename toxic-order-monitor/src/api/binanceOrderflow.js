import axios from "axios";

// Allow a public-network response to finish while first-visit assets download.
const ORDERFLOW_REQUEST_TIMEOUT_MS = 8_000;
const PUBLIC_FALLBACK_TIMEOUT_MS = 3_000;
const EFFECTIVE_REQUEST_TIMEOUT_MS = import.meta.env?.MODE === "test" ? 50 : ORDERFLOW_REQUEST_TIMEOUT_MS;

export async function fetchBinanceOrderflow({ symbol = "BTCUSDT", interval = "1h", limit = 50, startTime, endTime, signal } = {}) {
  if (signal?.aborted) throw cancelledRequest();
  const controller = new AbortController();
  const abort = () => controller.abort();
  signal?.addEventListener('abort', abort, { once: true });
  const params = { symbol, interval, limit };
  if (Number.isFinite(startTime)) params.startTime = startTime;
  if (Number.isFinite(endTime)) params.endTime = endTime;
  const bootstrap = globalThis.window?.__velaInitialMarket;
  const initial = bootstrap && !bootstrap.done && bootstrap.symbol === symbol && bootstrap.interval === interval && bootstrap.limit === limit
    && startTime == null && endTime == null && Number.isFinite(bootstrap.startedAt) && Date.now() - bootstrap.startedAt >= 0
    && Date.now() - bootstrap.startedAt < 15000 && typeof bootstrap.promise?.then === 'function' ? bootstrap : null;
  try {
    const response = await withTimeout(
      initial ? initial.promise.then(data => ({ data })) : axios.get("/api/binance/orderflow", { params, signal: controller.signal, timeout: EFFECTIVE_REQUEST_TIMEOUT_MS }),
      EFFECTIVE_REQUEST_TIMEOUT_MS,
      controller,
    );
    if (initial) initial.done = true;
    return normalizeBinanceOrderflow(response.data);
  } catch (error) {
    if (signal?.aborted) throw cancelledRequest();
    // Keep the chart useful when the monitor database is locked, compacting,
    // or has no retained flow rows. The fallback intentionally contains no
    // buy/sell fields, so the UI keeps OHLC while hiding Delta metrics.
    return await fetchPublicBinanceKlines(params, error, signal);
  } finally {
    signal?.removeEventListener('abort', abort);
  }
}

async function fetchPublicBinanceKlines({ symbol, interval, limit, startTime, endTime }, originalError, signal) {
  if (signal?.aborted) throw cancelledRequest();
  // Tests must remain hermetic. The public fallback is a production-only
  // resilience path; a failed mocked API request must never reach Binance.
  if (import.meta.env?.MODE === "test") {
    throw originalError;
  }
  const controller = new AbortController();
  const abort = () => controller.abort();
  signal?.addEventListener('abort', abort, { once: true });
  const timer = window.setTimeout(() => controller.abort(), PUBLIC_FALLBACK_TIMEOUT_MS);
  try {
    const query = new URLSearchParams({ symbol, interval, limit: String(limit) });
    if (Number.isFinite(startTime)) query.set("startTime", String(startTime));
    if (Number.isFinite(endTime)) query.set("endTime", String(endTime));
    const response = await fetch(`https://fapi.binance.com/fapi/v1/klines?${query}`, {
      signal: controller.signal,
      headers: { Accept: "application/json" },
    });
    if (!response.ok) {
      throw new Error(`Binance K线接口返回 ${response.status}`);
    }
    const rows = await response.json();
    if (!Array.isArray(rows) || rows.length === 0) {
      throw new Error("Binance K线暂无数据");
    }
    return normalizeBinanceOrderflow({
      exchange: "binance",
      symbol,
      interval,
      source: "binance_futures_kline_public_fallback",
      monitorFlowCandles: 0,
      asOfMs: Date.now(),
      candles: rows.map((row) => ({
        time: row[0],
        closeTime: row[6],
        open: row[1],
        high: row[2],
        low: row[3],
        close: row[4],
        volumeBase: row[5],
        volumeQuote: row[7],
        tradeCount: row[8],
        closed: Number(row[6]) <= Date.now(),
      })),
    });
  } catch (fallbackError) {
    if (signal?.aborted) throw cancelledRequest();
    fallbackError.cause = originalError;
    throw fallbackError;
  } finally {
    window.clearTimeout(timer);
    signal?.removeEventListener('abort', abort);
  }
}

function cancelledRequest() {
  return Object.assign(new Error('Market request cancelled'), { code: 'ERR_CANCELED' });
}

function withTimeout(promise, timeoutMs, controller) {
  let timer;
  let onAbort;
  const timeout = new Promise((_, reject) => {
    onAbort = () => reject(cancelledRequest());
    controller.signal.addEventListener('abort', onAbort, { once: true });
    if (controller.signal.aborted) onAbort();
    timer = window.setTimeout(() => {
      const error = new Error(`订单流接口超过 ${timeoutMs}ms 未响应`);
      error.code = "ERR_ORDERFLOW_TIMEOUT";
      reject(error);
      controller.abort();
    }, timeoutMs);
  });
  return Promise.race([promise, timeout]).finally(() => {
    window.clearTimeout(timer);
    controller.signal.removeEventListener('abort', onAbort);
  });
}

export function normalizeBinanceOrderflow(payload = {}) {
  return {
    exchange: String(payload.exchange || "binance").toLowerCase(),
    symbol: String(payload.symbol || "BTCUSDT").toUpperCase(),
    market: payload.market || "usdt_perpetual",
    interval: payload.interval || "1h",
    source: payload.source || "binance_futures_kline",
    monitorFlowCandles: Number(payload.monitorFlowCandles || 0),
    asOfMs: Number(payload.asOfMs || Date.now()),
    readOnly: payload.readOnly !== false,
    candles: Array.isArray(payload.candles) ? payload.candles.map(normalizeBinanceCandle) : [],
  };
}

function normalizeBinanceCandle(candle = {}) {
  return {
    time: Number(candle.time || 0),
    closeTime: Number(candle.closeTime || 0),
    open: Number(candle.open || 0),
    high: Number(candle.high || 0),
    low: Number(candle.low || 0),
    close: Number(candle.close || 0),
    volumeBase: Number(candle.volumeBase || 0),
    volumeQuote: Number(candle.volumeQuote || 0),
    buyBase: optionalNumber(candle.buyBase),
    sellBase: optionalNumber(candle.sellBase),
    buyQuote: optionalNumber(candle.buyQuote),
    sellQuote: optionalNumber(candle.sellQuote),
    deltaBase: optionalNumber(candle.deltaBase),
    deltaQuote: optionalNumber(candle.deltaQuote),
    deltaPct: optionalNumber(candle.deltaPct),
    tradeCount: Number(candle.tradeCount || 0),
    closed: candle.closed !== false,
    deltaStale: candle.deltaStale === true,
    vpin: optionalNumber(candle.vpin),
    vpinZscore: optionalNumber(candle.vpinZscore),
    vpinPercentile: optionalNumber(candle.vpinPercentile),
    vpinSpike: candle.vpinSpike === true,
    vpinHigh: candle.vpinHigh === true,
    vpinExtreme: candle.vpinExtreme === true,
    tofVolumeBtc: optionalNumber(candle.tofVolumeBtc),
    tofSeverity: candle.tofSeverity || null,
    tofAlert: candle.tofAlert === true,
    tofReasons: Array.isArray(candle.tofReasons) ? candle.tofReasons : [],
  };
}

function optionalNumber(value) {
  return value == null || value === "" || typeof value === "boolean" || !Number.isFinite(Number(value)) ? null : Number(value);
}
