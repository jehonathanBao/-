import axios from "axios";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fetchBtcOrderbookWall, normalizeBtcOrderbookWall } from "../api/btcOrderbookWall.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));

const time = 1_789_730_000_000;
const wall = {
  wallId: "wall-1", side: "ask", price: 101000, quantityBtc: 1200,
  distancePct: 1, notionalUsd: 121200000, firstSeenMs: time - 1000,
  lastSeenMs: time, status: "active", origin: "first_observed",
};
const event = {
  eventId: "event-1", wallId: "wall-1", eventType: "first_observed", side: "ask",
  price: 101000, quantityBtc: 1200, previousQuantityBtc: null, addedQuantityBtc: null,
  distancePct: 1, notionalUsd: 121200000, observedAtMs: time, firstSeenMs: time - 1000,
  quality: "first_observed", deliveryStatus: "not_queued", attempts: 0, messageId: null,
};
const payload = (overrides = {}) => ({
  symbol: "BTCUSDT", exchange: "binance", market: "usd_m_perpetual",
  enabled: true, readOnly: true, executionEnabled: false, thresholdBtc: 1000, bandPct: 2,
  status: "live_partial", sourceStatus: "live", asOfMs: time, sourceAsOfMs: time,
  midPrice: 100000, coverage: { bidPct: 0.17, askPct: 0.18, fullBandCovered: false },
  notification: { status: "dry_run" }, walls: [wall], recentEvents: [event], errorCode: null,
  ...overrides,
});

describe("BTC-only orderbook wall API", () => {
  it("preserves verified transient end evidence and rejects malformed coalescing metadata", () => {
    const data = payload({ recentEvents: [{ ...event, transient: true, endedAtMs: time + 100 }] });
    expect(normalizeBtcOrderbookWall(data).recentEvents[0]).toMatchObject({ transient: true, endedAtMs: time + 100 });
    for (const extras of [{ transient: "true", endedAtMs: time + 100 }, { transient: true }, { transient: true, endedAtMs: time - 1 }]) {
      expect(() => normalizeBtcOrderbookWall(payload({ recentEvents: [{ ...event, ...extras }] }))).toThrow("BTC 盘口响应格式无效");
    }
  });
  beforeEach(() => { axios.get.mockReset(); });

  it("preserves the frozen flat DTO and strips fields outside its allowlist", () => {
    const expected = payload();
    const result = normalizeBtcOrderbookWall({
      ...expected, webhook: "DO_NOT_EXPOSE", token: "DO_NOT_EXPOSE",
      coverage: { ...expected.coverage, secret: "DO_NOT_EXPOSE" },
      notification: { status: "dry_run", webhook: "DO_NOT_EXPOSE" },
      walls: [{ ...wall, secret: "DO_NOT_EXPOSE" }],
      recentEvents: [{ ...event, rawError: "DO_NOT_EXPOSE" }],
    });
    expect(result).toEqual(expected);
    expect(JSON.stringify(result)).not.toContain("DO_NOT_EXPOSE");
  });

  it("never coerces missing values to zero, but keeps observed zero quantities", () => {
    const result = normalizeBtcOrderbookWall(payload({
      midPrice: null, sourceAsOfMs: null, asOfMs: undefined,
      coverage: { bidPct: null, fullBandCovered: false },
      walls: [{ ...wall, quantityBtc: undefined, lastSeenMs: null }],
      recentEvents: [{ ...event, eventType: "disappeared", quantityBtc: 0,
        previousQuantityBtc: undefined, addedQuantityBtc: null }],
    }));
    expect(result).toMatchObject({ midPrice: null, asOfMs: null, sourceAsOfMs: null,
      coverage: { bidPct: null, askPct: null } });
    expect(result.walls[0]).toMatchObject({ quantityBtc: null, lastSeenMs: null });
    expect(result.recentEvents[0]).toMatchObject({ quantityBtc: 0, previousQuantityBtc: null, addedQuantityBtc: null });
  });

  it.each([
    null, [], {}, payload({ symbol: "ETHUSDT" }), payload({ exchange: "okx" }),
    payload({ market: "spot" }), payload({ readOnly: false }), payload({ executionEnabled: true }),
    payload({ thresholdBtc: 1001 }), payload({ bandPct: 3 }), payload({ enabled: "true" }),
    payload({ status: "healthy" }), payload({ sourceStatus: "healthy" }),
    payload({ notification: { status: "sent" } }), payload({ walls: null }),
    payload({ recentEvents: {} }), payload({ walls: [null] }),
    payload({ walls: [{ ...wall, side: "buy" }] }),
    payload({ walls: [{ ...wall, quantityBtc: "1200" }] }),
    payload({ walls: [{ ...wall, quantityBtc: Infinity }] }),
    payload({ coverage: { bidPct: -1, askPct: 0.18, fullBandCovered: false } }),
    payload({ coverage: { bidPct: 0.17, askPct: 0.18, fullBandCovered: true } }),
    payload({ recentEvents: [{ ...event, eventType: "guaranteed_support" }] }),
  ])("rejects malformed or mismatched responses with a fixed safe error", (data) => {
    expect(() => normalizeBtcOrderbookWall(data)).toThrow("BTC 盘口响应格式无效");
  });

  it("uses only the same-origin GET with default limit, timeout and AbortSignal", async () => {
    axios.get.mockResolvedValue({ data: payload() });
    const controller = new AbortController();
    await expect(fetchBtcOrderbookWall({ signal: controller.signal, symbol: "ETHUSDT", timeout: 99999 }))
      .resolves.toEqual(payload());
    expect(axios.get).toHaveBeenCalledExactlyOnceWith("/api/btc-orderbook-wall", {
      params: { limit: 30 }, signal: controller.signal, timeout: 5000,
    });
  });

  it.each([1, 30, 100])("accepts bounded integer limit %s", async (limit) => {
    axios.get.mockResolvedValue({ data: payload() });
    await fetchBtcOrderbookWall({ limit });
    expect(axios.get.mock.calls[0][1].params).toEqual({ limit });
  });

  it.each([0, 101, -1, 1.5, NaN, Infinity, "30", null])("rejects invalid limit %s before a request", async (limit) => {
    await expect(fetchBtcOrderbookWall({ limit })).rejects.toThrow("盘口记录条数必须为 1～100 的整数");
    expect(axios.get).not.toHaveBeenCalled();
  });

  it("bounds both lists even if the upstream ignores the requested limit", async () => {
    axios.get.mockResolvedValue({ data: payload({
      walls: Array.from({ length: 150 }, (_, i) => ({ ...wall, wallId: `wall-${i}` })),
      recentEvents: Array.from({ length: 150 }, (_, i) => ({ ...event, eventId: `event-${i}` })),
    }) });
    const result = await fetchBtcOrderbookWall({ limit: 30 });
    expect(result.walls).toHaveLength(30);
    expect(result.recentEvents).toHaveLength(30);
  });

  it.each(["ERR_CANCELED", "ECONNABORTED", "ERR_NETWORK"])("retains transport failure %s without an empty-success fallback", async (code) => {
    const error = Object.assign(new Error("private transport detail"), { code });
    axios.get.mockRejectedValue(error);
    await expect(fetchBtcOrderbookWall()).rejects.toBe(error);
  });

  it.each([401, 403, 404, 500, 503])("does not treat HTTP %s as an empty live book", async (status) => {
    axios.get.mockRejectedValue({ response: { status, data: payload({ status: "storage_unavailable" }) } });
    await expect(fetchBtcOrderbookWall()).rejects.toMatchObject({ response: { status } });
  });
});
