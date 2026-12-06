import "@testing-library/jest-dom/vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import FlowTerminal from "../components/flow-terminal/FlowTerminal.jsx";
import { demoCandles, demoEvents } from "../components/flow-terminal/demoData.js";
import { candleForEvent, clock, normalizeCandles, normalizeEvents, stamp } from "../components/flow-terminal/model.js";

afterEach(cleanup);
const start = 1_700_000_000_000;
const candles = [0, 1, 2].map(index => ({ time: start + index * 300_000, closeTime: start + (index + 1) * 300_000 - 1, open: 60000 + index * 100, high: 60200 + index * 100, low: 59900 + index * 100, close: 60100 + index * 100, buyBase: 700 + index, sellBase: 200 }));
const events = [
  { id: "first", symbol: "BTC", ts: start + 50_000, triggerPriceUsd: 60050, direction: "sell", displaySignalType: "主动卖压", buyVolumeBtc: 100, sellVolumeBtc: 800, oiChangePct: -1.25, impactLevel: "A", cohortImpactLevel: "S", dataQuality: 91, windowSec: 60 },
  { id: "second", symbol: "BTC", ts: start + 350_000, triggerPriceUsd: 60150, direction: "buy", displaySignalType: "主动买压", buyVolumeBtc: 900, sellVolumeBtc: 200, oiChangePct: 2.5, impactLevel: "B", dataQuality: 96, windowSec: 15 },
];

describe("linked price and event workspace", () => {
  it("follows the latest event's candle instead of showing unrelated latest flow", () => {
    render(<FlowTerminal candles={candles} events={events}/>);
    expect(screen.getByLabelText("当前观察读数")).toHaveTextContent(stamp(candles[1].time));
    expect(screen.getByLabelText("当前观察读数")).toHaveTextContent("60,200.00");
    expect(screen.getByRole("complementary", { name: "联动事件证据" })).toHaveTextContent("主动买压");
  });

  it("locks one event across its marker, corresponding candle and original evidence", async () => {
    const open = vi.fn(), user = userEvent.setup();
    render(<FlowTerminal candles={candles} events={events} onOpenEvent={open}/>);
    const pressureMeter = screen.getByLabelText("买方占比 81.8%");
    await user.click(screen.getByRole("button", { name: `定位 ${clock(events[0].ts)} 卖方事件`, exact: true }));
    const evidence = screen.getByRole("complementary", { name: "联动事件证据" });
    expect(evidence).toHaveTextContent("60,050.00");
    expect(evidence).toHaveTextContent("-700.0");
    expect(evidence).toHaveTextContent("-1.25%");
    expect(screen.getByLabelText("买方占比 11.1%")).toBe(pressureMeter);
    expect(within(evidence).getByText("A", { exact: true })).toBeInTheDocument();
    expect(within(evidence).queryByText("S", { exact: true })).not.toBeInTheDocument();
    expect(screen.getByLabelText("当前观察读数")).toHaveTextContent("60,100.00");
    await user.click(screen.getByRole("button", { name: "查看完整事件证据" }));
    expect(open).toHaveBeenCalledWith("first");
    await user.click(screen.getByRole("button", { name: "返回最新" }));
    expect(evidence).toHaveTextContent("主动买压");
  });

  it("inspects exact time windows with the keyboard, without inventing a nearby event", () => {
    render(<FlowTerminal candles={candles} events={events}/>);
    const graph = screen.getByRole("group", { name: /左右方向键/ });
    fireEvent.keyDown(graph, { key: "Home" });
    expect(screen.getByRole("complementary")).toHaveTextContent("主动卖压");
    fireEvent.keyDown(graph, { key: "End" });
    expect(screen.getByLabelText("当前观察读数")).toHaveTextContent("60,300.00");
    expect(screen.getByRole("complementary")).toHaveTextContent("等待资金事件");
    fireEvent.keyDown(graph, { key: "Escape" });
    expect(screen.getByRole("complementary")).toHaveTextContent("主动买压");
  });

  it("preserves a locked event when new data arrives, then can follow the newest event", async () => {
    const user = userEvent.setup();
    const view = render(<FlowTerminal candles={candles} events={events}/>);
    await user.click(screen.getByRole("button", { name: `定位 ${clock(events[0].ts)} 卖方事件`, exact: true }));
    view.rerender(<FlowTerminal candles={candles} events={[...events, { ...events[1], id: "third", ts: start + 650_000, triggerPriceUsd: 60300 }]}/>);
    expect(screen.getByRole("complementary")).toHaveTextContent("60,050.00");
    await user.click(screen.getByRole("button", { name: "返回最新" }));
    expect(screen.getByRole("complementary")).toHaveTextContent("60,300.00");
  });

  it("reports an event outside the price range instead of attaching it to the last candle", () => {
    render(<FlowTerminal candles={candles} events={[{ ...events[0], ts: start - 600_000 }]}/>);
    expect(screen.getByText("此事件在当前行情区间之外")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /定位图中/ })).not.toBeInTheDocument();
  });

  it("does not fabricate an OHLC candle from a single close-only sample", () => {
    const { container } = render(<FlowTerminal candles={[{ time: start, close: 60000 }]}/>);
    expect(container.querySelectorAll(".flow-candle")).toHaveLength(0);
    expect(container.querySelector(".flow-price-line")).toBeInTheDocument();
    expect(container.innerHTML).not.toMatch(/NaN|Infinity/);
  });

  it("keeps every in-range event marker inside the chart even beyond candle highs", () => {
    const { container } = render(<FlowTerminal candles={candles} events={[{ ...events[0], triggerPriceUsd: 61500 }]}/>);
    const y = Number(container.querySelector(".flow-event-ring").getAttribute("cy"));
    expect(y).toBeGreaterThan(10);
    expect(y).toBeLessThan(280);
  });

  it("shows unavailable flow and OI as missing, not as a reassuring zero", () => {
    render(<FlowTerminal candles={candles} flowAvailable={false} events={[{ ...events[0], buyVolumeBtc: 0, sellVolumeBtc: 0, oiAvailable: false, oiChangePct: 0 }]}/>);
    expect(screen.getByText("买卖量待接入 · 价格可独立观察")).toBeInTheDocument();
    expect(screen.getByLabelText("买卖占比缺失")).toBeInTheDocument();
    expect(screen.getByLabelText("当前观察读数")).not.toHaveTextContent("700.0");
    expect(screen.getByRole("complementary")).not.toHaveTextContent("0.00%");
  });

  it("keeps an empty workspace explicit and direction filters functional", async () => {
    const user = userEvent.setup();
    const view = render(<FlowTerminal/>);
    expect(screen.getByText("等待市场数据")).toBeInTheDocument();
    expect(screen.getByText("等待资金事件")).toBeInTheDocument();
    view.rerender(<FlowTerminal candles={candles} events={events}/>);
    await user.click(within(screen.getByLabelText("资金事件方向筛选")).getByRole("button", { name: "卖方" }));
    const tape = screen.getByRole("region", { name: "事件时间轴" });
    expect(within(tape).getByText("主动卖压")).toBeInTheDocument();
    expect(within(tape).queryByText("主动买压")).not.toBeInTheDocument();
  });
});

describe("display normalization boundaries", () => {
  it("keeps the disclosed replay internally consistent with its containing market interval", () => {
    for (const event of demoEvents) {
      const candle = demoCandles.find(row => event.ts >= row.time && event.ts <= row.closeTime);
      expect(event.buyVolumeBtc).toBeLessThanOrEqual(candle.buyBase);
      expect(event.sellVolumeBtc).toBeLessThanOrEqual(candle.sellBase);
      expect(event.triggerPriceUsd).toBeGreaterThanOrEqual(candle.low);
      expect(event.triggerPriceUsd).toBeLessThanOrEqual(candle.high);
    }
  });

  it("uses measured net flow for buy/sell filtering, independent of absorption or intent labels", () => {
    const [event] = normalizeEvents([{ ...events[0], direction: "absorption" }], "BTC");
    expect(event.direction).toBe("sell");
  });

  it("distinguishes event quality from collector quality and preserves volume semantics", () => {
    const [event] = normalizeEvents([{ ...events[0], dataQuality: 0, eventQuality: { qualityScore: .91 }, displayVolumeLabel: "事件真实换手" }], "BTC");
    expect(event).toMatchObject({ quality: 91, qualityLabel: "事件质量", flowLabel: "事件真实换手" });
  });

  it("rejects invalid prices and other assets, deduplicates and sorts the newest revision", () => {
    const result = normalizeCandles([{ time: start, close: 0 }, { time: start, close: 60000 }, { time: start, close: 60020 }, { time: start + 1, symbol: "ETHUSDT", close: 3000 }, { time: null, close: 60000 }], "BTC");
    expect(result).toHaveLength(1);
    expect(result[0]).toMatchObject({ close: 60020, ohlc: false, buy: null, sell: null });
    expect(normalizeEvents([...events, { ...events[0], symbol: "ETH", id: "other" }], "BTC")).toHaveLength(2);
  });

  it("derives event buys and sells only from consistent total and net evidence", () => {
    const [event] = normalizeEvents([{ id: 1, symbol: "BTCUSDT", ts: start, totalVolumeBtc: 1000, netVolumeBtc: 400, impactLevel: "A", cohortImpactLevel: "S" }], "BTC");
    expect(event).toMatchObject({ buy: 700, sell: 300, delta: 400, grade: "A", price: null });
  });

  it("does not bridge missing candle intervals when linking an event", () => {
    const rows = normalizeCandles([{ time: start, close: 60000 }, { time: start + 900_000, close: 61000 }], "BTC");
    expect(candleForEvent(rows, { time: start + 600_000 }, 300_000)).toBeNull();
  });
});
