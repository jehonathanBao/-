import axios from "axios";
import { fetchBinanceOrderflow } from "./binanceOrderflow.js";
import {
  fetchContractEvents,
  fetchContractWhaleSummary,
} from "./contractWhale.js";
import { fetchScanLogs } from "./scanLogs.js";
import { fetchSpotWhaleLatest } from "./spotWhale.js";

const EMPTY_SYSTEM_STATUS = {
  alerts: null,
  marketDataQuality: null,
  runtimeControl: null,
  storage: null,
  venues: {},
  vpin: null,
};

export async function fetchMonitorFlowSnapshot({ onPartial } = {}) {
  const requests = {
    contractBtc: () => fetchContractWhaleSummary("BTC"),
    contractEth: () => fetchContractWhaleSummary("ETH"),
    contractEventsBtc: () => fetchContractEvents({ symbol: "BTC", range: "7d", limit: 24, min_notional_usd: 0 }),
    contractEventsEth: () => fetchContractEvents({ symbol: "ETH", range: "7d", limit: 16, min_notional_usd: 0 }),
    spotBtc: () => fetchSpotWhaleLatest(20, "BTC", { timeout: 12_000 }),
    spotEth: () => fetchSpotWhaleLatest(12, "ETH", { timeout: 12_000 }),
    orderflow: () => fetchBinanceOrderflow({ symbol: "BTCUSDT", interval: "1h", limit: 24 }),
    scanLogs: () => fetchScanLogs(36, { timeout: 4_000, withStatus: true }),
    system: () => fetchSystemStatus(),
  };
  const results = {};
  const modules = Object.fromEntries(Object.keys(requests).map(key => [key, { status: "pending" }]));
  const publish = () => onPartial?.(monitorSnapshot(results, modules));
  publish();
  await Promise.all(Object.entries(requests).map(async ([key, request]) => {
    try {
      results[key] = await request();
      modules[key] = { status: results[key]?.error || (key === "system" && results[key] === EMPTY_SYSTEM_STATUS) ? "error" : "ready" };
    } catch {
      results[key] = null;
      modules[key] = { status: "error" };
    }
    publish();
  }));
  return monitorSnapshot(results, modules, Date.now());
}

function monitorSnapshot(results, modules, fetchedAtMs = null) {
  const { contractBtc, contractEth, contractEventsBtc, contractEventsEth, spotBtc, spotEth, orderflow, scanLogs, system } = results;
  const fallback = (key, value) => modules[key].status === "pending" ? null : value;
  const eventsBySymbol = {
    BTC: fallback("contractEventsBtc", contractEventsBtc?.items || []),
    ETH: fallback("contractEventsEth", contractEventsEth?.items || []),
  };
  const eventErrors = {
    BTC: modules.contractEventsBtc.status === "error" ? contractEventsBtc?.error || "contract_events_unavailable" : null,
    ETH: modules.contractEventsEth.status === "error" ? contractEventsEth?.error || "contract_events_unavailable" : null,
  };

  return {
    fetchedAtMs,
    modules: { ...modules },
    contract: {
      BTC: contractBtc || fallback("contractBtc", { summary: null, error: "summary_unavailable" }),
      ETH: contractEth || fallback("contractEth", { summary: null, error: "summary_unavailable" }),
      eventsBySymbol,
      events: [...(eventsBySymbol.BTC || []), ...(eventsBySymbol.ETH || [])],
      eventErrors,
      error: eventErrors.BTC && eventErrors.ETH ? "contract_events_unavailable" : null,
    },
    spot: {
      BTC: spotBtc || fallback("spotBtc", { summary: null, items: [], error: "latest_unavailable" }),
      ETH: spotEth || fallback("spotEth", { summary: null, items: [], error: "latest_unavailable" }),
      error: modules.spotBtc.status === "error" && modules.spotEth.status === "error" ? "spot_events_unavailable" : null,
    },
    orderflow: orderflow || null,
    scanLogs: Array.isArray(scanLogs) ? scanLogs : Array.isArray(scanLogs?.items) ? scanLogs.items : [],
    system: system || EMPTY_SYSTEM_STATUS,
  };
}

export async function fetchSystemStatus() {
  const baseURL = (import.meta.env.VITE_API_BASE_URL || "").replace(/\/$/, "");
  try {
    const response = await axios.get(`${baseURL}/api/status`, { timeout: 4_000 });
    const payload = response.data && typeof response.data === "object" ? response.data : {};
    return {
      alerts: payload.alerts || null,
      marketDataQuality: payload.marketDataQuality || null,
      runtimeControl: payload.runtimeControl || null,
      storage: payload.storage || null,
      venues: payload.venues && typeof payload.venues === "object" ? payload.venues : {},
      vpin: payload.vpin || null,
    };
  } catch {
    return EMPTY_SYSTEM_STATUS;
  }
}
