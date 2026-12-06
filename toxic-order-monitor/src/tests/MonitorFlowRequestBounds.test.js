import { beforeEach, describe, expect, it, vi } from "vitest";
import axios from "axios";
import { fetchSpotWhaleLatest } from "../api/spotWhale.js";
import { fetchScanLogs } from "../api/scanLogs.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));

describe("overview HTTP request bounds", () => {
  beforeEach(() => vi.resetAllMocks());

  it("passes the requested timeout to the actual spot HTTP request and permits recovery after its timeout fallback", async () => {
    axios.get.mockRejectedValueOnce(Object.assign(new Error("request timeout"), { code: "ECONNABORTED" }))
      .mockResolvedValueOnce({ data: { summary: { symbol: "ETH", enabled: true }, items: [] } });
    const failed = await fetchSpotWhaleLatest(12, "ETH", { timeout: 12_000 });
    expect(axios.get).toHaveBeenNthCalledWith(1, "/api/spot-whale/latest?limit=12&symbol=ETH", { timeout: 12_000 });
    expect(failed.error).toBe("latest_unavailable");
    const recovered = await fetchSpotWhaleLatest(12, "ETH", { timeout: 12_000 });
    expect(recovered.error).toBeNull();
    expect(recovered.summary.symbol).toBe("ETH");
  });

  it("distinguishes scan-log timeout from a successful empty response only for status-aware callers", async () => {
    axios.get.mockRejectedValueOnce(new Error("request timeout"))
      .mockResolvedValueOnce({ data: { items: [] } })
      .mockRejectedValueOnce(new Error("legacy failure"));
    const failed = await fetchScanLogs(36, { timeout: 4_000, withStatus: true });
    expect(axios.get).toHaveBeenNthCalledWith(1, "/api/runtime/scan-log/recent", { params: { limit: 36 }, timeout: 4_000 });
    expect(failed).toEqual({ items: [], error: "scan_logs_unavailable" });
    expect(await fetchScanLogs(36, { timeout: 4_000, withStatus: true })).toEqual({ items: [], error: null });
    expect(await fetchScanLogs(36)).toEqual([]);
    expect(axios.get).toHaveBeenNthCalledWith(3, "/api/runtime/scan-log/recent", { params: { limit: 36 } });
  });
});
