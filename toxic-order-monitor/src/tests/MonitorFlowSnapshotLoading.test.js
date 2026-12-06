import { beforeEach, describe, expect, it, vi } from "vitest";
import axios from "axios";
import { fetchContractEvents, fetchContractWhaleSummary } from "../api/contractWhale.js";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
import { fetchScanLogs } from "../api/scanLogs.js";
import { fetchSpotWhaleLatest } from "../api/spotWhale.js";
import { fetchMonitorFlowSnapshot } from "../api/monitorFlow.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
vi.mock("../api/contractWhale.js", () => ({ fetchContractEvents: vi.fn(), fetchContractWhaleSummary: vi.fn() }));
vi.mock("../api/binanceOrderflow.js", () => ({ fetchBinanceOrderflow: vi.fn() }));
vi.mock("../api/scanLogs.js", () => ({ fetchScanLogs: vi.fn() }));
vi.mock("../api/spotWhale.js", () => ({ fetchSpotWhaleLatest: vi.fn() }));

describe("monitor overview independent snapshot loading", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    axios.get.mockResolvedValue({ data: { marketDataQuality: { status: "healthy" } } });
    fetchContractWhaleSummary.mockImplementation(symbol => Promise.resolve({ summary: { symbol, enabled: true }, error: null }));
    fetchContractEvents.mockResolvedValue({ items: [], error: null });
    fetchSpotWhaleLatest.mockImplementation((limit, symbol) => Promise.resolve({ summary: { symbol }, items: [], error: null }));
    fetchBinanceOrderflow.mockResolvedValue({ symbol: "BTCUSDT", candles: [] });
    fetchScanLogs.mockResolvedValue([]);
  });

  it("publishes actual summaries before slow history and orderflow without pretending pending modules have failed", async () => {
    const history = deferred();
    const flow = deferred();
    fetchContractEvents.mockImplementation(({ symbol }) => symbol === "BTC" ? history.promise : Promise.resolve({ items: [], error: null }));
    fetchBinanceOrderflow.mockReturnValue(flow.promise);
    const partials = [];
    let completed = false;
    const final = fetchMonitorFlowSnapshot({ onPartial: value => partials.push(value) }).then(value => { completed = true; return value; });
    await flush();

    expect(completed).toBe(false);
    expect(partials.length).toBeGreaterThan(0);
    const early = partials.at(-1);
    expect(early.contract.BTC.summary.symbol).toBe("BTC");
    expect(early.modules.contractBtc.status).toBe("ready");
    expect(early.modules.contractEventsBtc.status).toBe("pending");
    expect(early.modules.orderflow.status).toBe("pending");
    expect(early.contract.error).toBeNull();
    expect(early.orderflow).toBeNull();
    expect(early.fetchedAtMs).toBeNull();

    history.resolve({ items: [{ id: "btc-history", symbol: "BTC" }], error: null });
    flow.resolve({ symbol: "BTCUSDT", candles: [] });
    const snapshot = await final;
    expect(snapshot.contract.events).toEqual([{ id: "btc-history", symbol: "BTC" }]);
    expect(Object.values(snapshot.modules).every(module => module.status !== "pending")).toBe(true);
    expect(snapshot.fetchedAtMs).toEqual(expect.any(Number));
  });

  it("keeps event result partitions separate even when ETH history finishes first", async () => {
    const btcHistory = deferred();
    fetchContractEvents.mockImplementation(({ symbol }) => symbol === "BTC" ? btcHistory.promise : Promise.resolve({ items: [{ id: "eth-history", symbol: "ETH" }], error: null }));
    const partials = [];
    const final = fetchMonitorFlowSnapshot({ onPartial: value => partials.push(value) });
    await flush();
    expect(partials.at(-1).contract.eventsBySymbol.ETH).toEqual([{ id: "eth-history", symbol: "ETH" }]);
    expect(partials.at(-1).contract.eventsBySymbol.BTC).toBeNull();
    btcHistory.resolve({ items: [{ id: "btc-history", symbol: "BTC" }], error: null });
    expect((await final).contract.events.map(item => item.id)).toEqual(["btc-history", "eth-history"]);
  });

  it("still returns the final snapshot without a callback and records rejected and fallback failures", async () => {
    fetchContractWhaleSummary.mockRejectedValueOnce(new Error("summary network failure"));
    fetchContractEvents.mockResolvedValue({ items: [], error: "contract_events_unavailable" });
    fetchSpotWhaleLatest.mockResolvedValue({ summary: null, items: [], error: "latest_unavailable" });
    const snapshot = await fetchMonitorFlowSnapshot();
    expect(snapshot.contract.BTC.error).toBe("summary_unavailable");
    expect(snapshot.contract.error).toBe("contract_events_unavailable");
    expect(snapshot.spot.error).toBe("spot_events_unavailable");
    expect(snapshot.modules.contractBtc.status).toBe("error");
    expect(snapshot.modules.contractEventsBtc.status).toBe("error");
    expect(snapshot.modules.spotEth.status).toBe("error");
  });

  it("uses bounded overview requests and distinguishes unknown status from healthy data", async () => {
    fetchScanLogs.mockResolvedValue({ items: [], error: "scan_logs_unavailable" });
    axios.get.mockRejectedValue(new Error("status request timeout"));
    const snapshot = await fetchMonitorFlowSnapshot();
    expect(fetchSpotWhaleLatest).toHaveBeenCalledWith(20, "BTC", { timeout: 12_000 });
    expect(fetchSpotWhaleLatest).toHaveBeenCalledWith(12, "ETH", { timeout: 12_000 });
    expect(fetchScanLogs).toHaveBeenCalledWith(36, { timeout: 4_000, withStatus: true });
    expect(snapshot.modules.scanLogs.status).toBe("error");
    expect(snapshot.modules.system.status).toBe("error");
    expect(snapshot.system.marketDataQuality).toBeNull();
    expect(snapshot.scanLogs).toEqual([]);
  });
});

function deferred() {
  let resolve;
  const promise = new Promise(complete => { resolve = complete; });
  return { promise, resolve };
}

async function flush() {
  for (let index = 0; index < 12; index++) await Promise.resolve();
}
