import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import PressureField from "../components/pressure-field/PressureField.jsx";

const time = 1_788_840_000_000;
const trend = (buy = 80, sell = 20, offset = 0) => ({ symbol: "BTC", buyVolumeBtc: buy, sellVolumeBtc: sell, updatedAtMs: time + offset });
const events = [{ id: "old-event", symbol: "BTC", ts: time - 3_600_000, buyVolumeBtc: 100, sellVolumeBtc: 800,
  triggerPriceUsd: 78000, impactLevel: "A", cohortImpactLevel: "S", windowSec: 60, displaySignalType: "主动卖压", oiChangePct: -1.2 }];
afterEach(() => { cleanup(); vi.useRealTimers(); document.documentElement.removeAttribute("data-motion"); });
const mount = (props = {}) => render(<PressureField symbol="BTC" trend={trend()} events={events} now={time} {...props}/>);

describe("data-shaped pressure workspace", () => {
  it("shows real buy/sell volumes as the primary graphic without a K-line", () => {
    mount();
    expect(screen.getByRole("heading", { name: "资金压力场" })).toBeInTheDocument();
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("80.0");
    expect(screen.getByLabelText("实时主动卖量")).toHaveTextContent("20.0");
    expect(screen.getByLabelText("实时买方占比")).toHaveTextContent("80.0%");
    expect(screen.queryByRole("button", { name: "K 线" })).not.toBeInTheDocument();
  });
  it("updates ribbon geometry only when a newer real snapshot arrives", () => {
    const view = mount();
    const path = screen.getByTestId("pressure-buy-ribbon");
    const before = path.getAttribute("d");
    view.rerender(<PressureField symbol="BTC" trend={trend(30, 90, 5000)} events={events} now={time + 5000}/>);
    expect(screen.getByTestId("pressure-buy-ribbon")).toBe(path);
    expect(path.getAttribute("d")).not.toBe(before);
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("30.0");
    expect(screen.getByLabelText("本页快照记录")).toHaveTextContent("2 个快照");
    const after = path.getAttribute("d");
    view.rerender(<PressureField symbol="BTC" trend={trend(30, 90, 5000)} events={events} now={time + 6000}/>);
    expect(path.getAttribute("d")).toBe(after);
    expect(screen.getByLabelText("本页快照记录")).toHaveTextContent("2 个快照");
  });
  it("keeps historic event evidence separate from live flow and preserves canonical grading", () => {
    const open = vi.fn(); mount({ onOpenEvent: open });
    fireEvent.click(screen.getByRole("button", { name: /查看事件 .*主动卖压/ }));
    const evidence = screen.getByRole("complementary", { name: "事件证据" });
    expect(evidence).toHaveTextContent("历史事件");
    expect(evidence).toHaveTextContent("-700.0");
    expect(within(evidence).getByText("A", { exact: true })).toBeInTheDocument();
    expect(within(evidence).queryByText("S", { exact: true })).not.toBeInTheDocument();
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("80.0");
    fireEvent.click(within(evidence).getByRole("button", { name: "完整事件证据" }));
    expect(open).toHaveBeenCalledWith("old-event");
  });
  it("shows missing flow as missing, but renders true zero as no active volume", () => {
    const view = mount({ trend: null });
    expect(screen.getByText("等待真实成交流")).toBeInTheDocument();
    expect(screen.queryByTestId("pressure-buy-ribbon")).not.toBeInTheDocument();
    view.rerender(<PressureField symbol="BTC" trend={trend(0, 0)} now={time}/>);
    expect(screen.getByText("当前窗口无主动成交")).toBeInTheDocument();
    expect(screen.getByTestId("pressure-buy-ribbon")).toHaveAttribute("data-thickness", "0");
  });
  it("does not silently display a previous asset when the symbol changes", () => {
    const view = mount();
    view.rerender(<PressureField symbol="ETH" trend={trend()} events={events} now={time}/>);
    expect(screen.getByText("等待真实成交流")).toBeInTheDocument();
    expect(screen.queryByText("主动卖压")).not.toBeInTheDocument();
  });
  it("freezes stale data and labels an independent event error", () => {
    mount({ now: time + 25000, eventsStale: true });
    expect(screen.getByRole("region", { name: "资金压力场工作台" })).toHaveAttribute("data-motion", "off");
    expect(screen.getByText("数据已延迟")).toBeInTheDocument();
    expect(screen.getByText(/事件更新延迟/)).toBeInTheDocument();
  });
  it("freezes the displayed snapshot on pause and resumes with actual latest data", () => {
    const view = mount();
    fireEvent.click(screen.getByRole("button", { name: "暂停画面" }));
    view.rerender(<PressureField symbol="BTC" trend={trend(200, 20, 5000)} now={time + 5000}/>);
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("80.0");
    expect(screen.getByText("画面已暂停")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "继续画面" }));
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("200.0");
  });
  it("respects the global motion switch without stopping data updates", async () => {
    mount();
    await act(async () => document.documentElement.setAttribute("data-motion", "off"));
    expect(screen.getByRole("region", { name: "资金压力场工作台" })).toHaveAttribute("data-motion", "off");
  });
  it("does not create a detail action without a real callback", () => {
    mount();
    expect(screen.queryByRole("button", { name: "完整事件证据" })).not.toBeInTheDocument();
  });
  it("rejects a future initial snapshot and recovers on a valid source update", () => {
    const future = trend(999, 20, 60000);
    const view = mount({ trend: future });
    expect(screen.queryByTestId("pressure-buy-ribbon")).not.toBeInTheDocument();
    view.rerender(<PressureField trend={future} now={time + 55000}/>);
    expect(screen.queryByTestId("pressure-buy-ribbon")).not.toBeInTheDocument();
    view.rerender(<PressureField trend={trend(30, 20, 55000)} now={time + 55000}/>);
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("30.0");
  });
  it("retains a selected event snapshot when polling drops it from the loaded list", () => {
    const view = mount();
    fireEvent.click(screen.getByRole("button", { name: /查看事件 .*主动卖压/ }));
    view.rerender(<PressureField trend={trend()} events={[{ ...events[0], id: "new-event", displaySignalType: "新买压", buyVolumeBtc: 900, sellVolumeBtc: 50 }]} now={time}/>);
    expect(screen.getByRole("complementary", { name: "事件证据" })).toHaveTextContent("-700.0");
    fireEvent.click(screen.getByRole("button", { name: "跟随最新" }));
    expect(screen.getByRole("complementary", { name: "事件证据" })).toHaveTextContent("新买压");
  });
  it("does not paint missing event volumes as seller dominance", () => {
    mount({ events: [{ ...events[0], buyVolumeBtc: null, sellVolumeBtc: null }] });
    expect(screen.queryByLabelText("事件买卖比例")).not.toBeInTheDocument();
    expect(screen.getByText("事件双边成交量缺失")).toBeInTheDocument();
  });
  it("stops background updates and applies only the latest snapshot on return", () => {
    const view = mount();
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    fireEvent(document, new Event("visibilitychange"));
    view.rerender(<PressureField trend={trend(170, 25, 5000)} now={time + 5000}/>);
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("80.0");
    expect(screen.getByRole("region", { name: "资金压力场工作台" })).toHaveAttribute("data-motion", "off");
    visibility.mockReturnValue("visible");
    fireEvent(document, new Event("visibilitychange"));
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("170.0");
    visibility.mockRestore();
  });
});
