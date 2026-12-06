import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
import useMarketCandles from "../components/flow-terminal/useMarketCandles.js";

vi.mock("../api/binanceOrderflow.js", () => ({ fetchBinanceOrderflow: vi.fn() }));
beforeEach(() => { vi.useFakeTimers(); fetchBinanceOrderflow.mockReset(); });
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });

describe("bounded read-only market sampling", () => {
  it("preserves the last snapshot on failure and clears polling on unmount", async () => {
    fetchBinanceOrderflow.mockResolvedValueOnce({ candles: [{ close: 60000 }], source: "test" }).mockRejectedValue(new Error("offline"));
    const hook = renderHook(() => useMarketCandles("BTC"));
    await act(async () => {});
    expect(fetchBinanceOrderflow).toHaveBeenCalledWith({ symbol: "BTCUSDT", interval: "5m", limit: 72 });
    await act(async () => { await vi.advanceTimersByTimeAsync(15000); });
    expect(hook.result.current).toMatchObject({ candles: [{ close: 60000 }], stale: true, loading: false });
    hook.unmount();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("cannot apply a late BTC response to the ETH workspace", async () => {
    let finishBtc;
    fetchBinanceOrderflow.mockImplementationOnce(() => new Promise(resolve => { finishBtc = resolve; })).mockResolvedValueOnce({ candles: [{ close: 3000 }], source: "ETH" });
    const hook = renderHook(({ symbol }) => useMarketCandles(symbol), { initialProps: { symbol: "BTC" } });
    hook.rerender({ symbol: "ETH" });
    await act(async () => {});
    await act(async () => { finishBtc({ candles: [{ close: 60000 }], source: "BTC" }); });
    expect(hook.result.current).toMatchObject({ symbol: "ETH", candles: [{ close: 3000 }] });
  });

  it("avoids overlapping requests and does not poll in a hidden page", async () => {
    let resolveRequest;
    fetchBinanceOrderflow.mockImplementation(() => new Promise(resolve => { resolveRequest = resolve; }));
    renderHook(() => useMarketCandles("BTC"));
    await act(async () => { await vi.advanceTimersByTimeAsync(45000); });
    expect(fetchBinanceOrderflow).toHaveBeenCalledTimes(1);
    await act(async () => { resolveRequest({ candles: [], source: "test" }); });
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    await act(async () => { await vi.advanceTimersByTimeAsync(45000); });
    expect(fetchBinanceOrderflow).toHaveBeenCalledTimes(1);
  });
});
