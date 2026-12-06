import axios from "axios";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  fetchAggregatedFunding,
  normalizeAggregatedFunding,
} from "../api/aggregatedFunding.js";

vi.mock("axios", () => ({
  default: {
    get: vi.fn(),
  },
}));

describe("aggregated funding API", () => {
  beforeEach(() => axios.get.mockReset());

  it("preserves missing rates and source fields as null instead of zero", () => {
    const payload = normalizeAggregatedFunding({
      symbol: "btcusdt",
      interval: "1h",
      unit: "ratio_per_8h",
      latest: {
        time: 1000,
        close: null,
        sourceCount: 1,
        venues: [{ exchange: "okx", rate: null, rate8h: null, weight: null }],
      },
      points: [{
        time: 1000,
        close: null,
        sourceCount: 1,
        venues: [{ exchange: "okx", rate: null, rate8h: null, weight: null }],
      }],
    });

    expect(payload.symbol).toBe("BTCUSDT");
    expect(payload.latest.close).toBeNull();
    expect(payload.latest.venues[0]).toMatchObject({ rate: null, rate8h: null, weight: null });
    expect(payload.points[0].close).toBeNull();
  });

  it.each([undefined, "percent_per_8h"])("rejects missing or unexpected funding unit %s", (unit) => {
    expect(() => normalizeAggregatedFunding({ symbol: "BTCUSDT", interval: "1h", unit, points: [] }))
      .toThrow("资金费率响应单位无效");
  });

  it.each([
    { interval: "1h", unit: "ratio_per_8h" },
    { symbol: "BTCUSDT", unit: "ratio_per_8h" },
  ])("rejects a response with missing symbol or interval identity", (payload) => {
    expect(() => normalizeAggregatedFunding(payload)).toThrow("资金费率响应标识无效");
  });

  it("sends candle-derived bounds, timeout and cancellation independently", async () => {
    axios.get.mockResolvedValueOnce({
      data: { symbol: "BTCUSDT", interval: "5m", unit: "ratio_per_8h", points: [] },
    });
    const controller = new AbortController();

    await fetchAggregatedFunding({
      symbol: "BTCUSDT",
      interval: "5m",
      limit: 150,
      startTime: 1000,
      endTime: 2000,
      signal: controller.signal,
    });

    expect(axios.get).toHaveBeenCalledWith("/api/market/aggregated-funding", {
      params: { symbol: "BTCUSDT", interval: "5m", limit: 150, startTime: 1000, endTime: 2000 },
      signal: controller.signal,
      timeout: expect.any(Number),
    });
  });
});
