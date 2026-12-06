import axios from "axios";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fetchAltAnomalyEvents, fetchAltAnomalySummary } from "../api/altAnomaly.js";
import { altEvent, altSummary } from "./altAnomalyFixtures.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
beforeEach(() => { axios.get.mockReset(); vi.stubEnv("VITE_API_BASE_URL", ""); });
afterEach(() => vi.unstubAllEnvs());

describe("alt anomaly read-only API", () => {
  it("preserves cumulative loss and current window diagnostics separately", async () => {
    axios.get.mockResolvedValue({ data: altSummary({ droppedMessages: 12, lossScope: "process_cumulative", lastDropAtMs: 1700000000000, backpressureState: "clear", inputFreshness: "fresh", windowCompleteness: "unknown" }) });
    const summary = await fetchAltAnomalySummary();
    expect(summary).toMatchObject({ droppedMessages: 12, lossScope: "process_cumulative", lastDropAtMs: 1700000000000, backpressureState: "clear", inputFreshness: "fresh", windowCompleteness: "unknown" });
  });
  it("honors the API prefix and cancellation without exposing extra payload fields", async () => {
    vi.stubEnv("VITE_API_BASE_URL", "/monitor/");
    const signal = new AbortController().signal;
    axios.get.mockResolvedValue({ data: { ...altSummary(), webhook: "secret" } });
    const summary = await fetchAltAnomalySummary({ signal });
    expect(axios.get).toHaveBeenCalledWith("/monitor/api/alt-anomaly/summary", expect.objectContaining({ signal, timeout: 8000 }));
    expect(summary).toMatchObject({ enabled: true, connectedSymbols: 280 });
    expect(summary).not.toHaveProperty("webhook");
  });

  it("bounds pagination and passes an opaque timestamp/id cursor unchanged", async () => {
    const cursor = "1800000000000:sol-1";
    axios.get.mockResolvedValue({ data: { items: [altEvent()], hasMore: true, nextCursor: "1799999999000:older" } });
    const result = await fetchAltAnomalyEvents({ limit: 10000, before: cursor });
    expect(axios.get).toHaveBeenCalledWith("/api/alt-anomaly/events", expect.objectContaining({ params: { limit: 100, before: cursor } }));
    expect(result).toMatchObject({ hasMore: true, nextCursor: "1799999999000:older" });
  });

  it("preserves missing measurements as unknown and rejects an ungraded event", async () => {
    axios.get.mockResolvedValueOnce({ data: { items: [altEvent({ oiChangePct: null, volumeMultiple: null })], hasMore: false, nextCursor: null } });
    const result = await fetchAltAnomalyEvents();
    expect(result.items[0]).toMatchObject({ oiChangePct: null, volumeMultiple: null });
    axios.get.mockResolvedValueOnce({ data: { items: [altEvent({ grade: "?" })], hasMore: false, nextCursor: null } });
    await expect(fetchAltAnomalyEvents()).rejects.toMatchObject({ code: "invalid_response" });
  });

  it.each([401, 403, 404, 500, 503])("keeps HTTP %s separate from a disabled monitor", async (status) => {
    axios.get.mockRejectedValue({ response: { status }, message: "private transport detail" });
    await expect(fetchAltAnomalySummary()).rejects.toMatchObject({ code: `http_${status}`, message: "监控接口暂时不可用" });
  });

  it.each([null, {}, "<html>fallback</html>", { enabled: "false" }, { ...altSummary(), resources: null }])("rejects malformed summary %j", async (data) => {
    axios.get.mockResolvedValue({ data });
    await expect(fetchAltAnomalySummary()).rejects.toMatchObject({ code: "invalid_response" });
  });

  it("rejects broken pagination and oversized responses without turning them into empty data", async () => {
    axios.get.mockResolvedValueOnce({ data: { items: [], hasMore: true, nextCursor: null } });
    await expect(fetchAltAnomalyEvents()).rejects.toMatchObject({ code: "invalid_response" });
    axios.get.mockResolvedValueOnce({ data: { items: Array.from({ length: 101 }, (_, i) => altEvent({ id: `event-${i}` })), hasMore: false } });
    await expect(fetchAltAnomalyEvents()).rejects.toMatchObject({ code: "invalid_response" });
  });
});
