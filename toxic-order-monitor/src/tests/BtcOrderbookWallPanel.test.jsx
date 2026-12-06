import "@testing-library/jest-dom/vitest";
import axios from "axios";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import BtcOrderbookWallPanel from "../components/BtcOrderbookWallPanel.jsx";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
const time = 1_789_730_000_000;
const wall = (overrides = {}) => ({
  wallId: "ask-wall", side: "ask", price: 101000, quantityBtc: 1200,
  distancePct: 1, notionalUsd: 121200000, firstSeenMs: time - 1000,
  lastSeenMs: time, status: "active", origin: "first_observed", ...overrides,
});
const event = (overrides = {}) => ({
  eventId: "event-1", wallId: "ask-wall", eventType: "first_observed", side: "ask",
  price: 101000, quantityBtc: 1200, previousQuantityBtc: null, addedQuantityBtc: null,
  distancePct: 1, notionalUsd: 121200000, observedAtMs: time, firstSeenMs: time - 1000,
  quality: "first_observed", deliveryStatus: "not_queued", attempts: 0, messageId: null,
  ...overrides,
});
const payload = (overrides = {}) => ({
  symbol: "BTCUSDT", exchange: "binance", market: "usd_m_perpetual", enabled: true,
  readOnly: true, executionEnabled: false, thresholdBtc: 1000, bandPct: 2,
  status: "live_partial", sourceStatus: "live", asOfMs: time, sourceAsOfMs: time,
  midPrice: 100000, coverage: { bidPct: 0.17, askPct: 0.18, fullBandCovered: false },
  notification: { status: "dry_run" }, walls: [], recentEvents: [], errorCode: null,
  ...overrides,
});
const respond = (data) => axios.get.mockResolvedValue({ data });
const mount = async (data = payload()) => {
  respond(data);
  let view;
  await act(async () => { view = render(<BtcOrderbookWallPanel />); });
  return view;
};
const advance = async (ms) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
const panel = () => screen.getByRole("region", { name: "BTC 盘口大单" });

describe("BTC orderbook wall read-only panel", () => {
  it.each(["expired", "syncing", "failed"])("never claims current full coverage after %s", async (kind) => {
    await mount(payload({ coverage: { bidPct: 2, askPct: 2, fullBandCovered: true }, walls: [wall()],
      ...(kind === "expired" ? { sourceAsOfMs: time - 4000 } : {}),
      ...(kind === "syncing" ? { status: "syncing", sourceStatus: "syncing" } : {}) }));
    if (kind === "failed") { axios.get.mockRejectedValue(new Error("network")); await advance(2000); }
    expect(panel()).not.toHaveTextContent("当前已覆盖目标区间");
    expect(panel()).toHaveTextContent("当前覆盖未确认");
    expect(screen.getByRole("table", { name: "已观察挂单" })).toHaveTextContent("状态未确认");
    expect(screen.getByTestId("btc-wall-unknown-bid")).toHaveStyle({ width: "50%" });
    expect(screen.getByRole("table", { name: "已观察挂单" })).toHaveTextContent("1,200");
  });
  it("labels coalesced ended observations and never calls historical quantity current", async () => {
    await mount(payload({ recentEvents: [event({ transient: true, endedAtMs: time + 100 })] }));
    const history = screen.getByRole("table", { name: "最近盘口事件" });
    expect(history).toHaveTextContent("短暂大挂单（已结束）");
    expect(history).toHaveTextContent("消失时间");
    expect(within(history).getByRole("columnheader", { name: "观察时 / BTC" })).toBeInTheDocument();
    expect(within(history).queryByRole("columnheader", { name: "当前 / BTC" })).not.toBeInTheDocument();
  });
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(time);
    axios.get.mockReset();
    vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
    vi.stubGlobal("matchMedia", vi.fn(() => ({ matches: false,
      addEventListener: vi.fn(), removeEventListener: vi.fn() })));
  });
  afterEach(() => {
    cleanup();
    vi.clearAllTimers();
    vi.useRealTimers();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
    document.documentElement.removeAttribute("data-motion");
  });

  it("explains disabled monitoring, read-only execution and the strict single-level rule", async () => {
    await mount(payload({ enabled: false, status: "disabled", sourceStatus: "syncing",
      asOfMs: null, sourceAsOfMs: null, midPrice: null,
      coverage: { bidPct: null, askPct: null, fullBandCovered: false }, notification: { status: "disabled" } }));
    expect(panel()).toHaveTextContent("监测未启用");
    expect(panel()).toHaveTextContent("只读观察 · 交易执行关闭");
    expect(panel()).toHaveTextContent("单一价位挂单量 > 1,000 BTC");
    expect(panel()).toHaveTextContent("不是已成交量");
    expect(screen.getByLabelText("盘口中间价")).toHaveTextContent("未知");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("labels partial empty coverage without claiming a complete absence of walls", async () => {
    await mount();
    expect(panel()).toHaveTextContent("连续更新中，但存量覆盖不完整");
    expect(panel()).toHaveTextContent("未发现已观察到的大单");
    expect(panel()).not.toHaveTextContent("全范围无大单");
    expect(panel()).toHaveTextContent("未覆盖区域的存量挂单未知");
    expect(panel()).toHaveTextContent("买方 0.17%");
    expect(panel()).toHaveTextContent("卖方 0.18%");
    expect(screen.getByTestId("btc-wall-unknown-bid")).toHaveStyle({ width: "45.75%" });
    expect(screen.getByTestId("btc-wall-unknown-ask")).toHaveStyle({ width: "45.5%" });
  });

  it("plots signed distance and a shared linear BTC quantity scale using only actual walls", async () => {
    await mount(payload({ walls: [wall(), wall({ wallId: "bid-wall", side: "bid", price: 98000,
      distancePct: 2, quantityBtc: 2400 })] }));
    const ask = screen.getByTestId("btc-wall-ask-wall");
    const bid = screen.getByTestId("btc-wall-bid-wall");
    expect(ask).toHaveStyle({ left: "75%", height: "40px" });
    expect(bid).toHaveStyle({ left: "0%", height: "80px" });
    expect(ask).toHaveAttribute("data-side", "ask");
    expect(bid).toHaveAttribute("data-side", "bid");
    expect(panel()).toHaveTextContent("−2%");
    expect(panel()).toHaveTextContent("+2%");
    expect(panel()).toHaveTextContent("柱高共用线性刻度");
    expect(panel()).toHaveAttribute("data-motion", "on");
    const before = ask.getAttribute("style");
    await advance(1000);
    expect(ask.getAttribute("style")).toBe(before);
    respond(payload({ asOfMs: time + 2000, sourceAsOfMs: time + 2000,
      walls: [wall({ quantityBtc: 1800 }), wall({ wallId: "bid-wall", side: "bid", price: 98000,
        distancePct: 2, quantityBtc: 2400 })] }));
    await advance(1000);
    expect(screen.getByTestId("btc-wall-ask-wall")).toBe(ask);
    expect(ask).toHaveStyle({ height: "60px" });
  });

  it("renders null prior and added quantities as unknown, first observation without a new-wall claim", async () => {
    await mount(payload({ walls: [wall({ quantityBtc: null })], recentEvents: [event()] }));
    const table = screen.getByRole("table", { name: "最近盘口事件" });
    expect(table).toHaveTextContent("首次观察，新增量未知");
    expect(table).not.toHaveTextContent("已确认新增越线");
    expect(within(table).getAllByText("未知")).toHaveLength(2);
    expect(table).toHaveTextContent("未入队");
    expect(table.querySelector("time")).toHaveAttribute("dateTime", new Date(time).toISOString());
    expect(screen.getByRole("table", { name: "已观察挂单" })).toHaveTextContent("未知");
    expect(screen.queryByTestId("btc-wall-ask-wall")).not.toBeInTheDocument();
  });

  it("keeps removed, unknown and out-of-range walls in the table but off the current plot", async () => {
    await mount(payload({ walls: [wall({ status: "removed", quantityBtc: 0 }),
      wall({ wallId: "unknown", status: "unknown" }),
      wall({ wallId: "outside", status: "out_of_range", distancePct: 2.1 })] }));
    expect(screen.queryAllByTestId(/^btc-wall-(ask-wall|unknown|outside)$/)).toHaveLength(0);
    const table = screen.getByRole("table", { name: "已观察挂单" });
    expect(table).toHaveTextContent("已消失");
    expect(table).toHaveTextContent("状态未确认");
    expect(table).toHaveTextContent("范围外");
  });

  it.each(["enabled", "dry_run", "unconfigured", "disabled"])("explains notification status %s without an action", async (status) => {
    await mount(payload({ notification: { status } }));
    expect(screen.getByLabelText("通知状态")).toHaveTextContent({ enabled: "通知已启用",
      dry_run: "演练模式，不发送通知", unconfigured: "通知未配置", disabled: "通知已关闭" }[status]);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows an old source as stale even when response assembly time is fresh", async () => {
    await mount(payload({ sourceAsOfMs: time - 3001, walls: [wall()] }));
    expect(panel()).toHaveTextContent("数据过期");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it.each([-60000, 60000])("does not confuse client clock offset %s with source age", async (offset) => {
    vi.setSystemTime(time + offset);
    await mount(payload());
    expect(panel()).toHaveTextContent("连续更新中");
    axios.get.mockImplementation(() => new Promise(() => {}));
    await advance(3001);
    expect(panel()).toHaveTextContent("数据过期");
  });

  it("does not renew freshness when polling returns the identical old snapshot", async () => {
    await mount(payload());
    await advance(3001);
    expect(panel()).toHaveTextContent("数据过期");
  });

  it("counts request latency against the freshness budget", async () => {
    let resolve;
    axios.get.mockImplementationOnce(() => new Promise(done => { resolve = done; }));
    render(<BtcOrderbookWallPanel />);
    await advance(3001);
    await act(async () => resolve({ data: payload() }));
    expect(panel()).toHaveTextContent("数据过期");
  });

  it.each([null, time + 60000])("treats missing or future source time %s as unconfirmed", async (sourceAsOfMs) => {
    await mount(payload({ sourceAsOfMs }));
    expect(panel()).toHaveTextContent("数据过期");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("expires at source age >3 seconds even while a poll hangs, with no overlapping polls", async () => {
    await mount(payload({ walls: [wall()] }));
    axios.get.mockImplementation(() => new Promise(() => {}));
    await advance(3000);
    expect(panel()).not.toHaveTextContent("数据过期");
    await advance(1);
    expect(panel()).toHaveTextContent("数据过期");
    expect(panel()).toHaveAttribute("data-motion", "off");
    await advance(6999);
    expect(axios.get).toHaveBeenCalledTimes(2);
  });

  it.each([new Error("PRIVATE_WEBHOOK_TOKEN"), { response: { status: 503 } }])("freezes the last observation and hides transport error details", async (error) => {
    await mount(payload({ walls: [wall()] }));
    axios.get.mockRejectedValue(error);
    await advance(2000);
    expect(panel()).toHaveTextContent("数据过期 · 接口读取失败");
    expect(panel()).toHaveTextContent("1,200");
    expect(panel()).not.toHaveTextContent("PRIVATE_WEBHOOK_TOKEN");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("marks malformed responses stale instead of silently empty or live", async () => {
    await mount({ symbol: "BTCUSDT", walls: "bad data" });
    expect(panel()).toHaveTextContent("数据过期 · 接口读取失败");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("labels initial synchronization without inventing source age", async () => {
    await mount(payload({ status: "syncing", sourceStatus: "syncing", sourceAsOfMs: null, midPrice: null }));
    expect(panel()).toHaveTextContent("同步中 · 状态未确认");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("explicitly labels expired observations stale during resynchronization", async () => {
    await mount(payload({ status: "syncing", sourceStatus: "syncing", sourceAsOfMs: time - 4000, walls: [wall()] }));
    expect(panel()).toHaveTextContent("数据过期");
    expect(panel()).toHaveTextContent("同步中");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("cannot animate live walls without a known midpoint", async () => {
    await mount(payload({ midPrice: null, walls: [wall()] }));
    expect(panel()).toHaveTextContent("数据过期");
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("keeps eight-decimal BTC precision visible at the threshold", async () => {
    await mount(payload({ walls: [wall({ quantityBtc: 1000.00000001 })] }));
    expect(screen.getByRole("table", { name: "已观察挂单" })).toHaveTextContent("1,000.00000001");
  });

  it("recovers only on a fresh successful observation after a failed request", async () => {
    await mount(payload({ walls: [wall()] }));
    axios.get.mockRejectedValue(new Error("test network error"));
    await advance(2000);
    expect(panel()).toHaveAttribute("data-motion", "off");
    respond(payload({ sourceAsOfMs: time + 4000, asOfMs: time + 4000,
      walls: [wall({ quantityBtc: 1900, lastSeenMs: time + 4000 })] }));
    await advance(2000);
    expect(panel()).toHaveAttribute("data-motion", "on");
    expect(panel()).not.toHaveTextContent("接口读取失败");
    expect(screen.getByRole("table", { name: "已观察挂单" })).toHaveTextContent("1,900");
  });

  it("shows bounded delivery facts, not raw server status strings", async () => {
    await mount(payload({ recentEvents: [
      event({ eventId: "sent", deliveryStatus: "sent", messageId: "receipt-1" }),
      event({ eventId: "retry", deliveryStatus: "retry" }),
      event({ eventId: "failed", deliveryStatus: "failed" }),
      event({ eventId: "unexpected", deliveryStatus: "PRIVATE_TRANSPORT_DETAIL" }),
    ] }));
    const table = screen.getByRole("table", { name: "最近盘口事件" });
    expect(table).toHaveTextContent("已送达");
    expect(table).toHaveTextContent("等待重试");
    expect(table).toHaveTextContent("发送失败");
    expect(table).toHaveTextContent("送达状态未知");
    expect(table).not.toHaveTextContent("PRIVATE_TRANSPORT_DETAIL");
  });

  it("aborts on hide, discards late results, and resumes without overlapping a pending request", async () => {
    let resolve;
    axios.get.mockImplementationOnce(() => new Promise((done) => { resolve = done; }));
    const view = render(<BtcOrderbookWallPanel />);
    const firstSignal = axios.get.mock.calls[0][1].signal;
    const visibility = vi.spyOn(document, "visibilityState", "get");
    visibility.mockReturnValue("hidden");
    await act(async () => fireEvent(document, new Event("visibilitychange")));
    expect(firstSignal.aborted).toBe(true);
    await advance(5000);
    expect(axios.get).toHaveBeenCalledTimes(1);
    visibility.mockReturnValue("visible");
    await act(async () => fireEvent(document, new Event("visibilitychange")));
    expect(axios.get).toHaveBeenCalledTimes(1);
    respond(payload({ sourceAsOfMs: time + 5000, asOfMs: time + 5000 }));
    await act(async () => resolve({ data: payload({ walls: [wall()] }) }));
    expect(axios.get).toHaveBeenCalledTimes(2);
    expect(screen.queryByTestId("btc-wall-ask-wall")).not.toBeInTheDocument();
    view.unmount();
    await advance(4000);
    expect(axios.get).toHaveBeenCalledTimes(2);
  });

  it("does not fetch while initially hidden and aborts an unmounted request", async () => {
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    axios.get.mockImplementation(() => new Promise(() => {}));
    const view = render(<BtcOrderbookWallPanel />);
    await advance(4000);
    expect(axios.get).not.toHaveBeenCalled();
    visibility.mockReturnValue("visible");
    await act(async () => fireEvent(document, new Event("visibilitychange")));
    const signal = axios.get.mock.calls[0][1].signal;
    view.unmount();
    expect(signal.aborted).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("respects global and system motion settings while continuing to poll", async () => {
    await mount(payload({ walls: [wall()] }));
    await act(async () => document.documentElement.setAttribute("data-motion", "off"));
    expect(panel()).toHaveAttribute("data-motion", "off");
    await advance(2000);
    expect(axios.get).toHaveBeenCalledTimes(2);
    await act(async () => document.documentElement.setAttribute("data-motion", "on"));
    expect(panel()).toHaveAttribute("data-motion", "on");
  });

  it("respects reduced motion from the first rendered observation", async () => {
    window.matchMedia.mockReturnValue({ matches: true, addEventListener: vi.fn(), removeEventListener: vi.fn() });
    await mount(payload({ walls: [wall()] }));
    expect(panel()).toHaveAttribute("data-motion", "off");
  });

  it("bounds visible tables and treats untrusted strings without injecting HTML", async () => {
    const view = await mount(payload({
      walls: Array.from({ length: 110 }, (_, i) => wall({ wallId: `wall-${i}`, origin: "<img src=x onerror=alert(1)>" })),
      recentEvents: Array.from({ length: 110 }, (_, i) => event({ eventId: `event-${i}` })),
    }));
    expect(within(screen.getByRole("table", { name: "已观察挂单" })).getAllByRole("row")).toHaveLength(31);
    expect(within(screen.getByRole("table", { name: "最近盘口事件" })).getAllByRole("row")).toHaveLength(31);
    expect(view.container.querySelector("img,script,form,button,a")).toBeNull();
  });
});
