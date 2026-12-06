import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import VelaPriceChart from "../components/VelaPriceChart.jsx";
import { fetchBinanceOrderflow } from "../api/binanceOrderflow.js";
vi.mock("../api/binanceOrderflow.js", () => ({ fetchBinanceOrderflow: vi.fn() }));

afterEach(cleanup);
describe("Vela window boundary", () => {
  it("reenables the history control after a failed read for explicit retry", async () => {
    fetchBinanceOrderflow.mockRejectedValueOnce(new Error("offline"));
    render(<VelaPriceChart symbol="BTCUSDT" interval="1h" payload={null} marks={[]} />);
    const frame = screen.getByTitle("Vela 永续 K 线");
    fireEvent(window, new MessageEvent("message", { source: frame.contentWindow, origin: window.location.origin, data: { type: "vela:history", id: "history-retry", symbol: "BTCUSDT", interval: "1h", endTime: 120000, limit: 500 } }));
    expect(screen.getByRole("button", { name: "加载更早" }).disabled).toBe(true);
    await waitFor(() => expect(screen.getByTestId("vela-history-status").textContent).toContain("请点击加载更早重试"));
    expect(screen.getByRole("button", { name: "加载更早" }).disabled).toBe(false);
  });
  it("loads bounded older history only from the expected chart window", async () => {
    const onHistoryData = vi.fn();
    fetchBinanceOrderflow.mockClear();
    fetchBinanceOrderflow.mockResolvedValueOnce({ symbol: "BTCUSDT", interval: "1h", candles: [{ time: 60000, open: 10, high: 12, low: 9, close: 11, volumeBase: 2 }] });
    render(<VelaPriceChart symbol="BTCUSDT" interval="1h" payload={null} marks={[]} onHistoryData={onHistoryData} />);
    const frame = screen.getByTitle("Vela 永续 K 线");
    const data = { type: "vela:history", id: "history-1", symbol: "BTCUSDT", interval: "1h", endTime: 120000, limit: 500 };
    const send = (data, origin = window.location.origin) => fireEvent(window, new MessageEvent("message", { source: frame.contentWindow, origin, data }));
    send(data, "https://untrusted.invalid"); send({ ...data, limit: 501 });
    expect(fetchBinanceOrderflow).not.toHaveBeenCalled();
    send(data);
    await waitFor(() => expect(onHistoryData).toHaveBeenCalledTimes(1));
    expect(fetchBinanceOrderflow).toHaveBeenCalledWith(expect.objectContaining({ symbol: "BTCUSDT", interval: "1h", endTime: 120000, limit: 500, signal: expect.any(AbortSignal) }));
  });
  it("ignores a late history response after changing markets", async () => {
    let finish;
    fetchBinanceOrderflow.mockReturnValueOnce(new Promise((resolve) => { finish = resolve; }));
    const props = { symbol: "BTCUSDT", interval: "1h", payload: null, marks: [], onHistoryData: vi.fn() };
    const view = render(<VelaPriceChart {...props} />);
    const frame = screen.getByTitle("Vela 永续 K 线");
    fireEvent(window, new MessageEvent("message", { source: frame.contentWindow, origin: window.location.origin, data: { type: "vela:history", id: "history-2", symbol: "BTCUSDT", interval: "1h", endTime: 120000, limit: 500 } }));
    view.rerender(<VelaPriceChart {...props} symbol="ETHUSDT" />);
    finish({ symbol: "BTCUSDT", interval: "1h", candles: [] });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(props.onHistoryData).not.toHaveBeenCalled();
  });
  it("accepts only the expected origin/window and current market", () => {
    const onMarketChange = vi.fn(), onRangeChange = vi.fn();
    render(<VelaPriceChart symbol="BTCUSDT" interval="1h" payload={null} marks={[]} onMarketChange={onMarketChange} onRangeChange={onRangeChange} />);
    const frame = screen.getByTitle("Vela 永续 K 线");
    const data = { type: "vela:range", symbol: "BTCUSDT", interval: "1h", range: { from: 60000, to: 120000 } };
    const send = (data, origin = window.location.origin, source = frame.contentWindow) => fireEvent(window, new MessageEvent("message", { data, origin, source }));
    send(data, "https://untrusted.invalid");
    send(data, window.location.origin, window);
    send({ ...data, symbol: "ETHUSDT" });
    send({ ...data, range: { from: 2, to: 1 } });
    expect(onRangeChange).not.toHaveBeenCalled();
    send(data);
    expect(onRangeChange).toHaveBeenCalledWith(data.range);
    send({ type: "vela:market", symbol: "DOGEUSDT", interval: "1h" });
    expect(onMarketChange).not.toHaveBeenCalled();
  });
  it("handshakes using the current selection and never reports an old market as loaded", () => {
    const props = { symbol: "BTCUSDT", interval: "1h", payload: null, marks: [], onMarketChange: vi.fn(), onRangeChange: vi.fn() };
    const view = render(<VelaPriceChart {...props} />);
    const frame = screen.getByTitle("Vela 永续 K 线");
    const post = vi.spyOn(frame.contentWindow, "postMessage");
    view.rerender(<VelaPriceChart {...props} symbol="ETHUSDT" interval="5m" />);
    fireEvent(window, new MessageEvent("message", { origin: window.location.origin, source: frame.contentWindow, data: { type: "vela:ready" } }));
    expect(post).toHaveBeenLastCalledWith(expect.objectContaining({ type: "monitor:data", symbol: "ETHUSDT", interval: "5m" }), window.location.origin);
    fireEvent(window, new MessageEvent("message", { origin: window.location.origin, source: frame.contentWindow, data: { type: "vela:loaded", symbol: "BTCUSDT", interval: "1h", bars: 150 } }));
    expect(screen.getAllByRole("status")[0].textContent).toContain("正在切换");
    post.mockRestore();
  });
});
