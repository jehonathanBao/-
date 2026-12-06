import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import AltAnomalyMonitor from "../components/AltAnomalyMonitor.jsx";
import { fetchAltAnomalyEvents, fetchAltAnomalySummary } from "../api/altAnomaly.js";
import { altEvent, altSummary } from "./altAnomalyFixtures.js";

vi.mock("../api/altAnomaly.js", () => ({ fetchAltAnomalyEvents: vi.fn(), fetchAltAnomalySummary: vi.fn() }));
beforeEach(() => {
  vi.clearAllMocks();
  Object.defineProperty(document, "visibilityState", { configurable: true, value: "visible" });
  fetchAltAnomalySummary.mockResolvedValue(altSummary());
  fetchAltAnomalyEvents.mockResolvedValue({ items: [altEvent()], hasMore: false, nextCursor: null });
});
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });

describe("AltAnomalyMonitor", () => {
  it("labels historical loss separately from current transport and unknown window integrity", async () => {
    fetchAltAnomalySummary.mockResolvedValue(altSummary({ status: "degraded", droppedMessages: 8, lossScope: "process_cumulative", lastDropAtMs: Date.now() - 120_000, backpressureState: "clear", inputFreshness: "fresh", windowCompleteness: "unknown" }));
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("降级运行", { exact: true })).toBeInTheDocument();
    expect(screen.getByText(/曾发生进程内丢弃；分析窗口完整性尚未核验/)).toBeInTheDocument();
    expect(await screen.findByText("进程累计丢弃消息")).toBeInTheDocument();
    expect(screen.getByText(/当前背压：未观测到/)).toBeInTheDocument();
    expect(screen.getByText(/分析窗口完整性：未知/)).toBeInTheDocument();
  });
  it("recognizes the runtime live status as online", async () => {
    fetchAltAnomalySummary.mockResolvedValue(altSummary({ status: "live" }));
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("在线", { exact: true })).toBeInTheDocument();
    expect(screen.queryByText("状态待确认", { exact: true })).not.toBeInTheDocument();
  });

  it("prioritizes explicit reconnecting over the missing first live timestamp", async () => {
    fetchAltAnomalySummary.mockResolvedValue(altSummary({ status: "reconnecting", connectedSymbols: 0, baselineReadySymbols: 300, lastDataAtMs: null, lastWsError: "connect_timeout" }));
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("正在重连", { exact: true })).toBeInTheDocument();
    expect(screen.getByText(/行情连接超时/)).toBeInTheDocument();
    expect(screen.queryByText("起步基线", { exact: true })).not.toBeInTheDocument();
  });
  it("explains grades, net taker ratio, missing OI and decimal disk vs binary memory", async () => {
    render(<AltAnomalyMonitor />);
    const row = await screen.findByRole("article", { name: "SOLUSDT B 级异常" });
    expect(within(row).getByText("放量上冲")).toBeInTheDocument();
    expect(within(row).getByText("+35.0%")).toBeInTheDocument();
    expect(within(row).getByText(/主动买入占比 67.5%/)).toBeInTheDocument();
    expect(within(row).getByText("OI 未取得")).toBeInTheDocument();
    expect(screen.getByText("120.00 / 150.00 GB")).toBeInTheDocument();
    expect(screen.getByText("外部日志及运维预留 1.00 GB（计入总预算，非已用量）")).toBeInTheDocument();
    expect(screen.getByText("900 / 1,536 MiB")).toBeInTheDocument();
    expect(screen.getByRole("progressbar", { name: "数据磁盘用量" })).toHaveAttribute("aria-valuenow", "80");
    expect(screen.queryByRole("button", { name: /交易|删除|启动|推送|部署/ })).not.toBeInTheDocument();
  });

  it("filters early, strong and closed events while preserving current and peak grades", async () => {
    fetchAltAnomalyEvents.mockResolvedValue({ items: [altEvent(), altEvent({ id: "doge", symbol: "DOGEUSDT", grade: "A", peakGrade: "S" }), altEvent({ id: "bnb", symbol: "BNBUSDT", closed: true })], hasMore: false, nextCursor: null });
    render(<AltAnomalyMonitor />);
    await screen.findByText("SOLUSDT");
    expect(screen.queryByText("DOGEUSDT")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /强异常 A\/S/ }));
    const strong = screen.getByRole("article", { name: "DOGEUSDT A 级异常" });
    expect(within(strong).getByText("峰值 S")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /已结束/ }));
    expect(screen.getByText("BNBUSDT")).toBeInTheDocument();
    expect(screen.queryByText("SOLUSDT")).not.toBeInTheDocument();
  });

  it.each([
    [altSummary({ enabled: false, status: "disabled", lastDataAtMs: null }), "未启用", "当前未采集行情"],
    [altSummary({ status: "warming", lastDataAtMs: null }), "起步基线", "等待真实样本"],
    [altSummary({ lastDataAtMs: Date.now() - 180_000 }), "数据过期", "不能代表当前行情"],
  ])("distinguishes non-live state %# from an empty market", async (summary, status, detail) => {
    fetchAltAnomalySummary.mockResolvedValue(summary);
    fetchAltAnomalyEvents.mockResolvedValue({ items: [], hasMore: false, nextCursor: null });
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText(status, { exact: true })).toBeInTheDocument();
    expect(screen.getByText(new RegExp(detail))).toBeInTheDocument();
    expect(screen.queryByText("当前筛选暂无异常")).not.toBeInTheDocument();
  });

  it("distinguishes a successful empty list and an unreachable service", async () => {
    fetchAltAnomalyEvents.mockResolvedValue({ items: [], hasMore: false, nextCursor: null });
    const view = render(<AltAnomalyMonitor />);
    expect(await screen.findByText("当前筛选暂无异常")).toBeInTheDocument();
    view.unmount();
    fetchAltAnomalySummary.mockRejectedValue({ code: "http_503" });
    fetchAltAnomalyEvents.mockRejectedValue({ code: "http_503" });
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("连接失败")).toBeInTheDocument();
    expect(screen.getByText(/服务暂不可达/)).toBeInTheDocument();
    expect(screen.queryByText("未启用", { exact: true })).not.toBeInTheDocument();
  });

  it("explains pressure and pauses without claiming configured quota was verified", async () => {
    const summary = altSummary();
    summary.resources = { ...summary.resources, pressure: "memory_pressure", backfillPaused: true, writesPaused: true };
    fetchAltAnomalySummary.mockResolvedValue(summary);
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("历史补齐已暂停")).toBeInTheDocument();
    expect(screen.getByText("普通写入已暂停")).toBeInTheDocument();
    expect(screen.getByText(/内存压力/)).toBeInTheDocument();
    expect(screen.getByText(/上限由服务报告，不代表本页面已验证硬配额/)).toBeInTheDocument();
  });

  it("passes the cursor, deduplicates pages and guards double clicks", async () => {
    fetchAltAnomalyEvents.mockResolvedValueOnce({ items: [altEvent()], hasMore: true, nextCursor: "123:sol-1" });
    let resolvePage;
    fetchAltAnomalyEvents.mockImplementationOnce(() => new Promise((resolve) => { resolvePage = resolve; }));
    render(<AltAnomalyMonitor />);
    const more = await screen.findByRole("button", { name: "加载更早事件" });
    fireEvent.click(more); fireEvent.click(more);
    expect(fetchAltAnomalyEvents).toHaveBeenCalledTimes(2);
    expect(fetchAltAnomalyEvents).toHaveBeenLastCalledWith(expect.objectContaining({ before: "123:sol-1", limit: 100 }));
    await act(async () => resolvePage({ items: [altEvent(), altEvent({ id: "older", symbol: "BNBUSDT" })], hasMore: false, nextCursor: null }));
    expect(screen.getAllByText("SOLUSDT")).toHaveLength(1);
    expect(screen.getByText("BNBUSDT")).toBeInTheDocument();
  });

  it("does not overlap refreshes and aborts hidden or unmounted requests", async () => {
    vi.useFakeTimers();
    fetchAltAnomalySummary.mockImplementation(() => new Promise(() => {}));
    fetchAltAnomalyEvents.mockImplementation(() => new Promise(() => {}));
    const view = render(<AltAnomalyMonitor />);
    const signal = fetchAltAnomalySummary.mock.calls[0][0].signal;
    await act(async () => vi.advanceTimersByTime(60_000));
    expect(fetchAltAnomalySummary).toHaveBeenCalledTimes(1);
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
    fireEvent(document, new Event("visibilitychange"));
    expect(signal.aborted).toBe(true);
    await act(async () => vi.advanceTimersByTime(60_000));
    expect(fetchAltAnomalySummary).toHaveBeenCalledTimes(1);
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "visible" });
    fireEvent(document, new Event("visibilitychange"));
    expect(fetchAltAnomalySummary).toHaveBeenCalledTimes(2);
    const resumed = fetchAltAnomalySummary.mock.calls[1][0].signal;
    view.unmount();
    expect(resumed.aborted).toBe(true);
  });

  it("retains the last successful events with an expiry explanation after failure", async () => {
    vi.useFakeTimers();
    render(<AltAnomalyMonitor />);
    await act(async () => {});
    expect(screen.getByText("SOLUSDT")).toBeInTheDocument();
    fetchAltAnomalySummary.mockRejectedValue({ code: "network_error" });
    fetchAltAnomalyEvents.mockRejectedValue({ code: "network_error" });
    await act(async () => vi.advanceTimersByTime(10_000));
    expect(screen.getByText("连接失败")).toBeInTheDocument();
    expect(screen.getByText(/保留上次结果，数据可能过期/)).toBeInTheDocument();
    expect(screen.getByText("SOLUSDT")).toBeInTheDocument();
  });

  it("explains the detector's exact early-event notification reason", async () => {
    fetchAltAnomalyEvents.mockResolvedValue({ items: [altEvent({ notificationReason: "grade_c_b_display_only" })], hasMore: false, nextCursor: null });
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("C/B 只作观察，不发送即时通知")).toBeInTheDocument();
  });

  it("explains the storage's host-space pressure without hiding the cause", async () => {
    const summary = altSummary();
    summary.resources = { ...summary.resources, pressure: "host_space_low", writesPaused: true };
    fetchAltAnomalySummary.mockResolvedValue(summary);
    render(<AltAnomalyMonitor />);
    expect(await screen.findByText("宿主磁盘可用空间不足")).toBeInTheDocument();
  });

  it("limits retained history to 500 events and stops further pagination", async () => {
    let page = 0;
    fetchAltAnomalyEvents.mockImplementation(async () => {
      const currentPage = page++;
      return { items: Array.from({ length: 100 }, (_, index) => altEvent({ id: `page-${currentPage}-${index}`, grade: "A", peakGrade: "A" })), hasMore: true, nextCursor: `123:page-${currentPage}-99` };
    });
    render(<AltAnomalyMonitor />);
    await screen.findByRole("button", { name: "加载更早事件" });
    for (let index = 0; index < 4; index++) {
      fireEvent.click(screen.getByRole("button", { name: "加载更早事件" }));
      await waitFor(() => expect(screen.getByRole("button", { name: /强异常 A\/S/ })).toHaveTextContent(`强异常 A/S${(index + 2) * 100}`));
    }
    expect(screen.getByText("已达到页面 500 条展示上限")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "加载更早事件" })).not.toBeInTheDocument();
    expect(fetchAltAnomalyEvents).toHaveBeenCalledTimes(5);
  });

  it("ignores a late response canceled when the tab became hidden", async () => {
    let finishOldSummary;
    let finishOldEvents;
    fetchAltAnomalySummary.mockImplementationOnce(() => new Promise((resolve) => { finishOldSummary = resolve; }));
    fetchAltAnomalyEvents.mockImplementationOnce(() => new Promise((resolve) => { finishOldEvents = resolve; }));
    render(<AltAnomalyMonitor />);
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
    fireEvent(document, new Event("visibilitychange"));
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "visible" });
    fireEvent(document, new Event("visibilitychange"));
    await screen.findByText("SOLUSDT");
    await act(async () => {
      finishOldSummary(altSummary({ enabled: false, status: "disabled" }));
      finishOldEvents({ items: [altEvent({ id: "obsolete", symbol: "OLDUSDT" })], hasMore: false, nextCursor: null });
    });
    expect(screen.getByText("在线", { exact: true })).toBeInTheDocument();
    expect(screen.queryByText("OLDUSDT")).not.toBeInTheDocument();
  });

  it("makes no initial request while the page is hidden", () => {
    Object.defineProperty(document, "visibilityState", { configurable: true, value: "hidden" });
    render(<AltAnomalyMonitor />);
    expect(fetchAltAnomalySummary).not.toHaveBeenCalled();
    expect(fetchAltAnomalyEvents).not.toHaveBeenCalled();
    expect(screen.getByText(/页面在后台，已暂停刷新/)).toBeInTheDocument();
  });
});
