import { describe, expect, it, vi } from "vitest";
import axios from "axios";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
import { mergeOrderflowHistory } from "../charts/velaProtocol.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
describe("bounded Binance history", () => {
  it("passes the historical cursor to the existing read-only endpoint", async () => {
    axios.get.mockResolvedValueOnce({ data: { symbol: "BTCUSDT", interval: "15m", candles: [] } });
    await fetchBinanceOrderflow({ symbol: "BTCUSDT", interval: "15m", endTime: 60000, limit: 500 });
    expect(axios.get).toHaveBeenCalledWith("/api/binance/orderflow", expect.objectContaining({ params: { symbol: "BTCUSDT", interval: "15m", endTime: 60000, limit: 500 }, signal: expect.any(AbortSignal) }));
  });
  it("prepends history without overwriting fresher candle values or losing history on a live poll", () => {
    const current = { symbol: "BTCUSDT", interval: "15m", asOfMs: 9000, candles: [{ time: 2000, close: 11 }, { time: 3000, close: 12 }] };
    const history = { ...current, asOfMs: 9999, candles: [{ time: 1000, close: 9, deltaBase: null }, { time: 2000, close: 10 }] };
    const next = mergeOrderflowHistory(current, history);
    expect(next.candles).toEqual([{ time: 1000, close: 9, deltaBase: null }, { time: 2000, close: 11 }, { time: 3000, close: 12 }]);
    expect(next.asOfMs).toBe(9000);
    expect(mergeOrderflowHistory(current, { ...history, symbol: "ETHUSDT" })).toBe(current);
    expect(mergeOrderflowHistory(current, history, 2).candles).toHaveLength(2);
  });
});
