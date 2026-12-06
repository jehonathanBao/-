import { beforeEach, describe, expect, it, vi } from "vitest";
import { fetchMonitorFlowSnapshot } from "../api/monitorFlow.js";
import { fetchContractEvents } from "../api/contractWhale.js";
vi.mock("axios", () => ({ default: { get: vi.fn().mockResolvedValue({ data: {} }) } }));
vi.mock("../api/contractWhale.js", () => ({ fetchContractWhaleSummary: vi.fn().mockResolvedValue({ summary: null }), fetchContractEvents: vi.fn() }));
vi.mock("../api/binanceOrderflow.js", () => ({ fetchBinanceOrderflow: vi.fn().mockResolvedValue(null) }));
vi.mock("../api/spotWhale.js", () => ({ fetchSpotWhaleLatest: vi.fn().mockResolvedValue(null) }));
vi.mock("../api/scanLogs.js", () => ({ fetchScanLogs: vi.fn().mockResolvedValue([]) }));
beforeEach(() => { fetchContractEvents.mockReset(); });
describe("per-asset event freshness", () => {
  it("reports a BTC event failure independently from a successful ETH response", async () => {
    fetchContractEvents.mockImplementation(({ symbol }) => Promise.resolve(symbol === "BTC" ? { items: [], error: "unavailable" } : { items: [{ id: "eth-1", symbol: "ETH" }], error: null }));
    const { contract } = await fetchMonitorFlowSnapshot();
    expect(contract.eventErrors).toEqual({ BTC: "unavailable", ETH: null });
    expect(contract.events).toHaveLength(1);
  });
  it("treats rejected requests as per-symbol errors", async () => {
    fetchContractEvents.mockRejectedValue(new Error("network"));
    const { contract } = await fetchMonitorFlowSnapshot();
    expect(contract.eventErrors.BTC).toBeTruthy();
    expect(contract.eventErrors.ETH).toBeTruthy();
    expect(contract.error).toBe("contract_events_unavailable");
  });
});
