import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import React from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fetchMonitorFlowSnapshot } from "../api/monitorFlow.js";
import MonitorFlowDashboard, { buildMonitorFlowEvents } from "../components/MonitorFlowDashboard.jsx";

vi.mock("../api/monitorFlow.js", () => ({
  fetchMonitorFlowSnapshot: vi.fn(),
}));

describe("MonitorFlowDashboard", () => {
  beforeEach(() => {
    vi.resetAllMocks();
    fetchMonitorFlowSnapshot.mockResolvedValue(mockSnapshot());
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    vi.clearAllMocks();
  });

  it("counts loaded candidates before the display cap and keeps them reachable", async () => {
    const snapshot=mockSnapshot(),template=snapshot.contract.events[0];
    snapshot.contract.events=Array.from({length:90},(_,i)=>({...template,eventId:`many-${i}`,id:`many-${i}`,ts:Date.now()-i}));
    fetchMonitorFlowSnapshot.mockResolvedValue(snapshot);
    renderDashboard();
    const candidate=await screen.findByRole("button",{name:/异常候选\s*1/});
    fireEvent.click(candidate);
    expect(within(screen.getByTestId("monitor-flow-event-list")).getByText("盘口撤单异常")).toBeInTheDocument();
  });

  it("labels consumer lag as cumulative without inventing recent counts or zeros", () => {
    const snapshot = mockSnapshot();
    const q = snapshot.system.marketDataQuality;
    q.recentLaggedEvents = 99;
    q.historicalLaggedEvents = 320;
    let health = buildMonitorFlowEvents(snapshot).find(event => event.channelLabel === "HEALTH");
    expect(health.secondary).toContain("消费者累计跳过计数 320");
    expect(health.secondary).toContain("不代表成交完整");
    expect(health.secondary).not.toContain("99");
    expect(health.secondary).not.toContain("recent lag");
    q.historicalLaggedEvents = 0;
    health = buildMonitorFlowEvents(snapshot).find(event => event.channelLabel === "HEALTH");
    expect(health.secondary).toContain("消费者累计跳过计数 0");
    expect(health.secondary).toContain("不代表成交完整");
    for (const invalid of [null, undefined, -1, 1.5, Number.MAX_SAFE_INTEGER + 1, "42", false]) {
      q.historicalLaggedEvents = invalid;
      health = buildMonitorFlowEvents(snapshot).find(event => event.channelLabel === "HEALTH");
      expect(health.secondary).toContain("累计跳过计数不可用");
      expect(health.secondary).not.toContain("计数 0");
    }
  });

  it("labels the candle-hour delta separately from rolling desk windows",async()=>{
    renderDashboard();await screen.findByText("BTC 当前脉冲");
    await waitFor(()=>expect(screen.getByText("1H DELTA").parentElement).toHaveTextContent("自然小时 · 形成中"));
  });

  it("renders one unified stream without duplicating the contract trading desk", async () => {
    renderDashboard();

    expect(await screen.findByText("全市场实时监控流")).toBeInTheDocument();
    expect(screen.getByText("实时监控事件流")).toBeInTheDocument();
    expect(screen.getByText("BTC 当前脉冲")).toBeInTheDocument();
    expect(screen.getByText("监控链路")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "资金压力场" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "事件透镜" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("426"));
    expect(screen.queryByText("价格 × 资金流")).not.toBeInTheDocument();
    expect(screen.queryByTestId("ai-neural-field")).not.toBeInTheDocument();
    expect(screen.queryByText("MARKET CONSENSUS")).not.toBeInTheDocument();
    expect(screen.queryByText("合约市场事件")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: /BTC 永续合约/ })).toHaveAttribute("href", "/contract-whale/btc");
    expect(screen.getByRole('region', { name: '主力观察工作台' })).toBeInTheDocument();
    expect(screen.getByRole('region', { name: '资金事件轨迹' })).toBeInTheDocument();
  });

  it("filters the tape and can pause automatic refresh", async () => {
    const user = userEvent.setup();
    renderDashboard();

    expect(await screen.findByText(/现货主动买入/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /合约/ }));

    expect(within(screen.getByTestId("monitor-flow-event-list")).getByText("主动买压")).toBeInTheDocument();
    expect(screen.queryByText(/现货主动买入/)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "暂停流" }));
    expect(screen.getByText("PAUSED")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "继续流" })).toHaveAttribute("aria-pressed", "true");
  });

  it("normalizes contract, spot, Delta, VPIN/TOF, risk and system events by time", () => {
    const events = buildMonitorFlowEvents(mockSnapshot(), [mockRiskSignal()]);

    expect(events.map(event => event.channel)).toEqual(
      expect.arrayContaining(["contract", "spot", "micro", "signal", "system"]),
    );
    expect(events).toEqual([...events].sort((left, right) => right.ts - left.ts));
    expect(events.length).toBeLessThan(20);
  });

  it("keeps the newest successful snapshot when a refresh fails", async () => {
    fetchMonitorFlowSnapshot
      .mockResolvedValueOnce(mockSnapshot())
      .mockRejectedValueOnce(new Error("temporary network failure"));
    const user = userEvent.setup();
    renderDashboard();

    expect(await within(screen.getByTestId("monitor-flow-event-list")).findByText("主动买压")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "立即同步" }));

    await waitFor(() => expect(screen.getByText(/部分数据源暂时不可用，页面保留最近一次成功快照/)).toBeInTheDocument());
    expect(within(screen.getByTestId("monitor-flow-event-list")).getByText("主动买压")).toBeInTheDocument();
  });

  it("does not present missing trade-flow data as zero flow or a normal TOF reading", async () => {
    fetchMonitorFlowSnapshot.mockResolvedValue({
      fetchedAtMs: Date.now(), contract: { BTC: { summary: { enabled: false, trend60s: { netVolumeBtc: 0 } }, error: "summary_unavailable" }, events: [] },
      spot: { BTC: { summary: { enabled: false, trend60s: { netVolumeBase: 0, dominance: 0 } }, error: "latest_unavailable" } },
      orderflow: { source: "binance_futures_kline_public_fallback", monitorFlowCandles: 0, candles: [{ time: Date.now(), close: 60_000, buyBase: 0, sellBase: 0, deltaBase: 0, vpin: null, tofVolumeBtc: null }] },
    });
    renderDashboard();
    expect(await screen.findByText("WAITING")).toBeInTheDocument();
    expect(screen.getAllByText("等待数据").length).toBeGreaterThanOrEqual(4);
    expect(screen.queryByText("NORMAL")).not.toBeInTheDocument();
    expect(screen.queryByText("0 BTC")).not.toBeInTheDocument();
  });
  it("retains BTC evidence when only the BTC event request fails", async () => {
    const next = mockSnapshot();
    next.contract.events = [];
    next.contract.eventErrors = { BTC: "contract_events_unavailable", ETH: null };
    next.contract.error = null;
    fetchMonitorFlowSnapshot.mockResolvedValueOnce(mockSnapshot()).mockResolvedValueOnce(next);
    const user = userEvent.setup();
    renderDashboard();
    const evidence = screen.getByRole("complementary", { name: "事件证据" });
    await waitFor(() => expect(evidence).toHaveTextContent("主动买压"));
    await user.click(screen.getByRole("button", { name: "立即同步" }));
    await waitFor(() => expect(evidence).toHaveTextContent("事件更新延迟"));
    expect(evidence).toHaveTextContent("主动买压");
  });

  it("shows actual PressureField data before the slow history and orderflow batch completes", async () => {
    const batch = deferred();
    fetchMonitorFlowSnapshot.mockImplementationOnce(options => {
      options?.onPartial?.(pendingSnapshot(snapshotWithPressure(120), ["contractBtc"]));
      return batch.promise;
    });
    renderDashboard();
    await waitFor(() => expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("120"));
    expect(screen.getByRole("heading", { name: "资金压力场" })).toBeInTheDocument();
    expect(screen.getByTestId("monitor-flow-pending")).toHaveTextContent("订单流");
    expect(screen.queryByText(/部分数据源暂时不可用/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "同步中" })).toBeDisabled();
    await act(async () => batch.resolve(mockSnapshot()));
  });

  it("does not overlap poll batches while one slow request remains unresolved", async () => {
    vi.useFakeTimers();
    const batch = deferred();
    fetchMonitorFlowSnapshot.mockReturnValueOnce(batch.promise);
    renderDashboard();
    await act(async () => { vi.advanceTimersByTime(24_000); });
    fireEvent.click(screen.getByRole("button", { name: "同步中" }));
    expect(fetchMonitorFlowSnapshot).toHaveBeenCalledTimes(1);
    await act(async () => batch.resolve(mockSnapshot()));
    expect(screen.getByRole("button", { name: "立即同步" })).toBeEnabled();
  });

  it("replaces only the ready event partition and retains pending ETH history as pending", async () => {
    const old = snapshotWithPressure(120);
    old.contract.events.push({ ...old.contract.events[0], id: "eth-old", eventId: "eth-old", symbol: "ETH", displaySignalType: "ETH 旧历史" });
    const batch = deferred();
    fetchMonitorFlowSnapshot.mockResolvedValueOnce(old).mockImplementationOnce(options => {
      const partial = pendingSnapshot(snapshotWithPressure(140), ["contractBtc", "contractEventsBtc"]);
      partial.contract.events = [];
      partial.contract.eventsBySymbol = { BTC: [], ETH: null };
      options?.onPartial?.(partial);
      return batch.promise;
    });
    renderDashboard();
    await waitFor(() => expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("120"));
    fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
    await waitFor(() => expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("140"));
    const tape = within(screen.getByTestId("monitor-flow-event-list"));
    expect(tape.getByText("ETH 旧历史").closest("a")).toHaveTextContent("同步中 / 上次快照");
    expect(tape.queryByText("主动买压")).not.toBeInTheDocument();
    expect(screen.queryByText(/部分数据源暂时不可用/)).not.toBeInTheDocument();
    await act(async () => batch.resolve(mockSnapshot()));
  });

  it("ignores late partial and final data from a disposed StrictMode batch", async () => {
    const batch = deferred();
    let oldPartial;
    fetchMonitorFlowSnapshot.mockImplementationOnce(options => { oldPartial = options?.onPartial; return batch.promise; })
      .mockResolvedValueOnce(snapshotWithPressure(140));
    render(<React.StrictMode><MemoryRouter><MonitorFlowDashboard rawInboxSignals={[]} /></MemoryRouter></React.StrictMode>);
    await waitFor(() => expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("140"));
    await act(async () => {
      oldPartial?.(pendingSnapshot(snapshotWithPressure(900), ["contractBtc"]));
      batch.resolve(snapshotWithPressure(900));
    });
    expect(screen.getByLabelText("实时主动买量")).toHaveTextContent("140");
  });

  it("does not let the old StrictMode finally release the current request guard", async () => {
    vi.useFakeTimers();
    const oldBatch = deferred();
    const currentBatch = deferred();
    fetchMonitorFlowSnapshot.mockReturnValueOnce(oldBatch.promise).mockReturnValueOnce(currentBatch.promise);
    render(<React.StrictMode><MemoryRouter><MonitorFlowDashboard rawInboxSignals={[]} /></MemoryRouter></React.StrictMode>);
    await act(async () => oldBatch.resolve(mockSnapshot()));
    await act(async () => { vi.advanceTimersByTime(16_000); });
    expect(fetchMonitorFlowSnapshot).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: "同步中" })).toBeDisabled();
    await act(async () => currentBatch.resolve(mockSnapshot()));
  });

  it("retains failed source events as stale and permits a manual recovery batch", async () => {
    const old = mockSnapshot();
    const failed = pendingSnapshot(old, ["contractBtc", "contractEth", "contractEventsEth", "spotBtc", "spotEth", "orderflow", "system"]);
    failed.modules.contractEventsBtc.status = "error";
    failed.modules.scanLogs.status = "error";
    failed.contract = { ...failed.contract, eventErrors: { BTC: "unavailable", ETH: null }, eventsBySymbol: { BTC: [], ETH: [] }, events: [] };
    failed.scanLogs = [];
    fetchMonitorFlowSnapshot.mockResolvedValueOnce(old).mockResolvedValueOnce(failed)
      .mockResolvedValueOnce({ ...old, contract: { ...old.contract, events: [] } });
    renderDashboard();
    const tape = within(screen.getByTestId("monitor-flow-event-list"));
    await tape.findByText("主动买压");
    fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
    await waitFor(() => expect(tape.getByText("主动买压").closest("a")).toHaveTextContent("已过期 / 上次快照"));
    expect(screen.getByRole("complementary", { name: "事件证据" })).toHaveTextContent("事件更新延迟");
    fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
    await waitFor(() => expect(tape.queryByText("主动买压")).not.toBeInTheDocument());
  });

  it("does not animate unchanged evidence when only its source enters pending", async () => {
    vi.useFakeTimers();
    const old = mockSnapshot();
    const batch = deferred();
    fetchMonitorFlowSnapshot.mockResolvedValueOnce(old).mockImplementationOnce(options => {
      options?.onPartial?.(pendingSnapshot(old, []));
      return batch.promise;
    });
    renderDashboard();
    await act(async () => {});
    await act(async () => { vi.advanceTimersByTime(2_200); });
    const row = within(screen.getByTestId("monitor-flow-event-list")).getByText("主动买压").closest("a");
    expect(row).not.toHaveClass("is-active");
    fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
    await act(async () => {});
    expect(row).toHaveTextContent("同步中 / 上次快照");
    expect(row).not.toHaveClass("is-active");
    await act(async () => batch.resolve(old));
  });

  it("keeps a real new-event pulse for its full duration across unrelated partials", async () => {
    vi.useFakeTimers();
    const old = mockSnapshot();
    const batch = deferred();
    let publish;
    fetchMonitorFlowSnapshot.mockResolvedValueOnce(old).mockImplementationOnce(options => { publish = options?.onPartial; return batch.promise; });
    renderDashboard();
    await act(async () => {});
    await act(async () => { vi.advanceTimersByTime(2_200); });
    fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
    const fresh = pendingSnapshot(old, ["contractBtc", "contractEventsBtc"]);
    const event = { ...old.contract.events[0], id: "c-new", eventId: "c-new", displaySignalType: "新成交证据" };
    fresh.contract.eventsBySymbol = { BTC: [event], ETH: null };
    fresh.contract.events = [event];
    await act(async () => publish?.(fresh));
    const row = within(screen.getByTestId("monitor-flow-event-list")).getByText("新成交证据").closest("a");
    expect(row).toHaveClass("is-active");
    await act(async () => { vi.advanceTimersByTime(1_000); publish?.({ ...fresh, modules: { ...fresh.modules, scanLogs: { status: "ready" } } }); });
    expect(row).toHaveClass("is-active");
    await act(async () => { vi.advanceTimersByTime(1_199); });
    expect(row).toHaveClass("is-active");
    await act(async () => { vi.advanceTimersByTime(1); });
    expect(row).not.toHaveClass("is-active");
    await act(async () => batch.resolve({ ...old, contract: { ...old.contract, events: [event] } }));
  });

  it("settles without a render loop when rawInboxSignals is omitted", async () => {
    let commits = 0;
    class RenderLimitBoundary extends React.Component {
      state = { failed: false };
      static getDerivedStateFromError() { return { failed: true }; }
      render() { return this.state.failed ? <div role="alert">Unbounded overview renders</div> : this.props.children; }
    }
    const errorLog = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      render(<RenderLimitBoundary><React.Profiler id="overview" onRender={() => {
        if (++commits > 30) throw new Error("Bounded render-loop regression probe");
      }}><MemoryRouter><MonitorFlowDashboard /></MemoryRouter></React.Profiler></RenderLimitBoundary>);
      await act(async () => {});
      expect(screen.queryByText("Unbounded overview renders")).not.toBeInTheDocument();
      expect(screen.getByRole("heading", { name: "资金压力场" })).toBeInTheDocument();
      expect(commits).toBeLessThan(10);
    } finally {
      errorLog.mockRestore();
    }
  });

  it("clears row pulses when reduced motion is enabled while preserving PressureField", async () => {
    vi.useFakeTimers();
    const originalMedia = window.matchMedia;
    const listeners = new Set();
    const media = { matches: false, addEventListener: (_name, callback) => listeners.add(callback), removeEventListener: (_name, callback) => listeners.delete(callback) };
    window.matchMedia = () => media;
    try {
      renderDashboard();
      await act(async () => {});
      const row = within(screen.getByTestId("monitor-flow-event-list")).getByText("主动买压").closest("a");
      expect(row).toHaveClass("is-active");
      await act(async () => { media.matches = true; listeners.forEach(callback => callback()); });
      expect(row).not.toHaveClass("is-active");
      expect(screen.getByRole("region", { name: "资金压力场工作台" })).toHaveAttribute("data-motion", "off");
      const changed = mockSnapshot();
      changed.contract.events[0].netVolumeBtc += 10;
      fetchMonitorFlowSnapshot.mockResolvedValueOnce(changed);
      fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
      await act(async () => {});
      expect(row).not.toHaveClass("is-active");
    } finally {
      window.matchMedia = originalMedia;
    }
  });

  it("cleans up PressureField, event-pulse and polling timers on unmount", async () => {
    vi.useFakeTimers();
    const view = renderDashboard();
    await act(async () => {});
    expect(within(screen.getByTestId("monitor-flow-event-list")).getByText("主动买压").closest("a")).toHaveClass("is-active");
    expect(vi.getTimerCount()).toBeGreaterThan(0);
    view.unmount();
    expect(vi.getTimerCount()).toBe(0);
  });

  it.each(["pending", "error"].flatMap(status => ["contractBtc", "spotBtc", "orderflow", "system"].map(source => [source, status])))(
    "labels retained %s readings as last snapshots with neutral status while their request is %s", async (source, status) => {
      const old = mockSnapshot();
      Object.assign(old.orderflow.candles[0], { vpin: 0.2, vpinHigh: false, vpinExtreme: false, vpinSpike: false, tofVolumeBtc: 0, tofAlert: false });
      const next = pendingSnapshot(mockSnapshot(), ["contractBtc", "contractEth", "contractEventsBtc", "contractEventsEth", "spotBtc", "spotEth", "orderflow", "scanLogs", "system"]);
      next.modules[source].status = status;
      if (status === "error" && ["contractBtc", "spotBtc"].includes(source)) {
        next[source === "contractBtc" ? "contract" : "spot"].BTC = { summary: { enabled: false }, items: [], error: "source_unavailable" };
      }
      fetchMonitorFlowSnapshot.mockResolvedValueOnce(old).mockResolvedValueOnce(next);
      renderDashboard();
      const cell = label => screen.getByText(label, { selector: ".monitor-flow-pulse-cell > span" }).parentElement;
      const hud = label => screen.getByText(label, { selector: ".monitor-flow-hud-cell > span" }).parentElement;
      await waitFor(() => expect(cell("TOF")).toHaveTextContent("NORMAL"));
      const labels = { contractBtc: ["合约净流 60S", "综合质量"], spotBtc: ["现货净流 60S"], orderflow: ["1H DELTA", "VPIN", "TOF"], system: [] }[source];
      const values = Object.fromEntries(labels.map(label => [label, cell(label).querySelector("strong").textContent]));
      fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
      const note = status === "pending" ? "同步中 / 上次快照" : "已过期 / 上次快照";
      if (source === "system") {
        await waitFor(() => expect(hud("最新数据延迟")).toHaveTextContent(note));
        expect(hud("最新数据延迟")).toHaveTextContent("HEALTHY");
        expect(hud("最新数据延迟")).toHaveClass("tone-neutral");
        expect(screen.getByText("冷热存储").parentElement).toHaveTextContent(note);
      } else {
        for (const label of labels) {
          await waitFor(() => expect(cell(label)).toHaveTextContent(note));
          expect(cell(label).querySelector("strong")).toHaveTextContent(values[label]);
          expect(cell(label)).toHaveClass("tone-neutral");
          expect(cell(label)).not.toHaveClass("tone-ok");
        }
      }
      if (["system", "spotBtc"].includes(source)) {
        expect(hud("采集链路")).toHaveTextContent(note);
        expect(hud("采集链路")).toHaveClass("tone-neutral");
      }
    },
  );

  it("clears retained pulse and health readings after an actual successful empty response", async () => {
    const old = mockSnapshot();
    const empty = pendingSnapshot(mockSnapshot(), ["contractBtc", "contractEth", "contractEventsBtc", "contractEventsEth", "spotBtc", "spotEth", "orderflow", "scanLogs", "system"]);
    empty.contract = { BTC: { summary: null, error: null }, ETH: { summary: null, error: null }, eventsBySymbol: { BTC: [], ETH: [] }, events: [] };
    empty.spot = { BTC: { summary: null, items: [], error: null }, ETH: { summary: null, items: [], error: null } };
    empty.orderflow = { candles: [], monitorFlowCandles: 0 };
    empty.system = { venues: {}, marketDataQuality: null, storage: null };
    fetchMonitorFlowSnapshot.mockResolvedValueOnce(old).mockResolvedValueOnce(empty);
    renderDashboard();
    const cell = label => screen.getByText(label, { selector: ".monitor-flow-pulse-cell > span" }).parentElement;
    await waitFor(() => expect(cell("合约净流 60S")).toHaveTextContent("345"));
    fireEvent.click(screen.getByRole("button", { name: "立即同步" }));
    await waitFor(() => expect(cell("合约净流 60S")).toHaveTextContent("等待数据"));
    ["现货净流 60S", "1H DELTA", "TOF"].forEach(label => expect(cell(label)).toHaveTextContent("等待数据"));
    expect(cell("VPIN")).toHaveTextContent("等待基线");
    expect(screen.getByText("最新数据延迟", { selector: ".monitor-flow-hud-cell > span" }).parentElement).toHaveTextContent("质量待确认");
    expect(screen.getByText("冷热存储").parentElement).toHaveTextContent("CHECK");
    expect(screen.queryByText(/上次快照/)).not.toBeInTheDocument();
  });
});

function deferred() {
  let resolve;
  const promise = new Promise(complete => { resolve = complete; });
  return { promise, resolve };
}

function snapshotWithPressure(buy) {
  const value = mockSnapshot();
  value.contract.BTC.summary.trend60s = { symbol: "BTC", flowAvailable: true, buyVolumeBtc: buy, sellVolumeBtc: 80, updatedAtMs: Date.now() };
  return value;
}

function pendingSnapshot(value, ready) {
  return { ...value, fetchedAtMs: null, modules: Object.fromEntries([
    "contractBtc", "contractEth", "contractEventsBtc", "contractEventsEth", "spotBtc", "spotEth", "orderflow", "scanLogs", "system",
  ].map(key => [key, { status: ready.includes(key) ? "ready" : "pending" }])) };
}

function renderDashboard() {
  return render(
    <MemoryRouter>
      <MonitorFlowDashboard
        discordConnected
        rawInboxSignals={[mockRiskSignal()]}
        runtimeBoundary={{ phase: "confirmed", readOnly: true, monitoringStarted: true }}
        wsStatus="open"
      />
    </MemoryRouter>,
  );
}

function mockSnapshot() {
  const now = Date.now();
  return {
    fetchedAtMs: now,
    contract: {
      BTC: {
        summary: {
          activeExchangeCount: 2,
          latestDirection: "buy",
          overallDataQuality: 91,
          trend60s: { symbol: "BTC", buyVolumeBtc: 426, sellVolumeBtc: 81, netVolumeBtc: 345, updatedAtMs: now },
        },
      },
      ETH: { summary: null },
      events: [{
        id: "c-1",
        eventId: "c-1",
        ts: now - 2_000,
        symbol: "BTC",
        signalType: "active_buy_pressure",
        displaySignalType: "主动买压",
        direction: "buy",
        netVolumeBtc: 345,
        totalVolumeBtc: 507,
        displayVolumeBtc: 507,
        totalNotionalUsd: 40_000_000,
        mainExchange: "binance",
        impactGrade: "A",
        severity: "high",
        discordEligible: true,
        discordSent: false,
        windowSec: 60,
      }],
    },
    spot: {
      BTC: {
        summary: {
          enabled: true,
          latestDirection: "buy",
          trend60s: { netVolumeBase: 230, dominance: 0.68 },
          exchanges: {
            binance: { connected: true },
            coinbase: { connected: true },
            bitfinex: { connected: true },
          },
        },
        items: [{
          id: "s-1",
          ts: now - 1_000,
          symbol: "BTC",
          signalType: "spot_aggressive_buy",
          finalResult: "现货主动买入达到净方向阈值",
          direction: "buy",
          netVolumeBase: 230,
          totalNotionalUsd: 18_000_000,
          mainExchange: "binance",
          dominance: 0.68,
          dataQuality: 96,
          severity: "high",
          discordEligible: true,
          windowSec: 60,
        }],
      },
      ETH: { summary: null, items: [] },
    },
    orderflow: {
      interval: "1h",
      candles: [{
        time: now - 3_600_000,
        closeTime: now - 500,
        volumeBase: 4_000,
        buyBase: 2_600,
        sellBase: 1_400,
        deltaBase: 1_200,
        deltaPct: 30,
        tradeCount: 80_000,
        closed: false,
        vpin: 0.81,
        vpinZscore: 2.3,
        vpinPercentile: 0.97,
        vpinSpike: true,
        vpinHigh: true,
        vpinExtreme: false,
        tofVolumeBtc: 520,
        tofSeverity: "high",
        tofAlert: true,
        tofReasons: ["VPIN 高位", "订单流毒性放大"],
      }],
    },
    scanLogs: [{
      id: "log-1",
      tsMs: now - 100,
      level: "warn",
      kind: "discord_auto_push_skipped",
      message: "Discord auto push skipped: rating unavailable",
      symbol: "BTC-PERP",
      candidateId: "candidate-1",
    }],
    system: {
      storage: { enabled: true, status: "healthy", lastWriteTs: now - 1_000, lastError: null },
      marketDataQuality: { status: "healthy", latestTradeTs: now - 50, lastMessageTs: now - 20, recentLaggedEvents: 0 },
      venues: {
        binance: { enabled: true, status: "connected", tradeActive: true, lastMessageTs: now - 20 },
        bitfinex: { enabled: true, status: "connected", tradeActive: true, lastMessageTs: now - 80 },
      },
    },
  };
}

function mockRiskSignal() {
  return {
    id: "risk-1",
    ts: Date.now() - 3_000,
    symbol: "BTCUSDT",
    type: "SpoofingCandidate",
    side: "Ask/Sell",
    reason: "盘口撤单异常",
    level: "S",
    risk: "high",
    score: 92,
    confidence: 88,
    dataQuality: 91,
  };
}
