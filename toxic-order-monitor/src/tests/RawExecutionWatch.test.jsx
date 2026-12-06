import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import axios from "axios";
import MonitorUsefulnessPanel from "../components/MonitorUsefulnessPanel.jsx";
import { fetchBehaviorProcesses } from "../api/monitorUsefulness.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
afterEach(() => { cleanup(); vi.clearAllMocks(); vi.useRealTimers(); });

const source = (now = Date.now(), overrides = {}) => ({
  sourceEventId: "raw:btc:closed-minute", observedAtMs: now - 120_000, sourceAtMs: now - 20_000,
  windowSec: 60, totalVolumeBtc: 83.4, netVolumeBtc: -52.6, netParticipation: 0.631,
  alignedBinFraction: 0.94, anomalyPercentile: 0.98, coverage: 1, baselineBins: 180,
  pressureSide: "sell", priceMovePct: -0.002, sourceAdmitted: true, sourceQualified: false,
  priceAccepted: false, stage: "observed", validatedDirection: "unknown", expiresAtMs: now + 60_000,
  priceValidatedAtMs: null, priceValidUntilMs: null, reasons: ["measured_signed_event_price_acceptance"],
  passiveSide: "buy", passiveStatus: "insufficient_evidence", matchedNotionalUsd: null,
  replenishedNotionalUsd: null, passiveSourceBasis: "unavailable", ...overrides,
});
const observer = (now = Date.now(), overrides = {}) => ({ version: "raw_execution_observer_v1", available: true,
  lastScanAtMs: now - 1000, closedWindowEndMs: now - 20_000, status: "observed", inputBuckets: 60,
  sourceCount: 1, items: [source(now)], ...overrides });
const response = rawExecutionObserver => ({ readOnly: true, executionEnabled: false, symbol: "BTC",
  dataState: "fresh", serverTime: Date.now(), items: [], ...(rawExecutionObserver === undefined ? {} : { rawExecutionObserver }) });
const ledger = () => ({ readOnly: true, executionEnabled: false, dataState: "fresh",
  summary: { delivered: 0, pending: 0, maturedEvaluable: 0, observedTargetHits: 0, observedTargetNotReached: 0, unknown: 0 }, recent: { items: [] } });
const respond = data => axios.get.mockImplementation(url => Promise.resolve({ data: url.includes("behavior-process") ? data : ledger() }));
const region = () => screen.getByRole("region", { name: "原始执行痕迹" });

describe("raw execution watch", () => {
  it("shows pressure before price confirmation with actual discovery and source timestamps", async () => {
    const raw = observer(); respond(response(raw)); render(<MonitorUsefulnessPanel />);
    await screen.findByText("主动卖压假设");
    const block = within(region());
    expect(block.getByText("价格确认方向：未确认")).toBeInTheDocument();
    expect(block.getByText(/首次观察/)).toHaveTextContent(new Date(raw.items[0].observedAtMs).toLocaleTimeString("zh-CN", { hour12: false, timeZone: "Asia/Shanghai" }));
    expect(block.getByText(/来源窗口结束/)).toHaveTextContent(new Date(raw.items[0].sourceAtMs).toLocaleTimeString("zh-CN", { hour12: false, timeZone: "Asia/Shanghai" }));
    expect(block.getByText(/^首次观察/)).toHaveTextContent("窗口 60 秒");
    expect(block.getByText(/净参与/)).toHaveTextContent("63.1%");
    expect(block.getByText(/持续同向/)).toHaveTextContent("94.0%");
    expect(block.getByText(/^持续同向/)).toHaveTextContent("历史分位 98.0%");
    expect(block.getByText(/原始价格响应/)).toHaveTextContent("-0.002%");
    expect(block.getByText(/事件价格尚未接受成交压力方向/)).toBeInTheDocument();
    expect(block.queryByText(/偏空/)).not.toBeInTheDocument();
    expect(block.queryByRole("button")).not.toBeInTheDocument();
  });

  it("keeps old behavior and outcome results when the optional observer is missing or malformed", async () => {
    const now = Date.now();
    for (const raw of [undefined, null, [], { ...observer(now), version: "foreign" },
      { ...observer(now), status: "no_source" }, { ...observer(now), inputBuckets: -1 },
      { ...observer(now), closedWindowEndMs: now + 1 }, { ...observer(now), items: [null] },
      observer(now, { items: [source(now, { netParticipation: NaN })] }),
      observer(now, { items: [source(now, { stage: "private-token-must-not-render" })] })]) {
      respond(response(raw));
      const value = await fetchBehaviorProcesses();
      expect(value.items).toEqual([]);
      expect(value.rawExecutionObserver).toBeNull();
    }
    respond(response({ ...observer(), items: [null] })); render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("原始执行观察暂不可用")).toBeInTheDocument();
    expect(screen.getByText("暂无符合当前时效的行为过程")).toBeInTheDocument();
    expect(await screen.findByText(/尚无成熟可评价的真实提醒/)).toBeInTheDocument();
    expect(screen.queryByText("行为数据暂不可用")).not.toBeInTheDocument();
    expect(within(region()).queryByText(/0 个|正常/)).not.toBeInTheDocument();
  });

  it.each([
    ["warming_up", "原始流仍在预热"], ["no_raw_flow", "本次闭合窗口没有原始成交流"],
    ["no_candidate", "本次闭合窗口未形成候选"], ["stale", "原始执行观察已陈旧"],
  ])("keeps %s distinct from unavailable and from a confirmed direction", async (status, text) => {
    const raw = observer(Date.now(), { status, items: [], sourceCount: 0 });
    if (["warming_up", "no_raw_flow"].includes(status)) { raw.lastScanAtMs = null; raw.closedWindowEndMs = null; }
    respond(response(raw)); render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(within(region()).queryByText(/价格确认方向：偏/)).not.toBeInTheDocument();
    expect(screen.queryByText("原始执行观察暂不可用")).not.toBeInTheDocument();
  });

  it.each([1, 53])("shows %i seconds of partial raw flow as incomplete evidence instead of no candidate", async inputBuckets => {
    respond(response(observer(Date.now(), { status: "partial_raw_flow", inputBuckets, items: [], sourceCount: 0 })));
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("当前闭合窗口原始流覆盖不足")).toBeInTheDocument();
    const block = within(region());
    expect(block.getByText(/当前 60 秒原始流覆盖/)).toHaveTextContent(`${inputBuckets}/60 秒`);
    expect(block.getByText(/覆盖不足 90%/)).toHaveTextContent("缺口保持未知，不能据此判断无成交或无候选");
    expect(block.queryByText("本次闭合窗口未形成候选")).not.toBeInTheDocument();
    expect(block.queryByText("本次闭合窗口没有原始成交流")).not.toBeInTheDocument();
    expect(block.queryByText(/价格确认方向：偏/)).not.toBeInTheDocument();
    expect(screen.queryByText("原始执行观察暂不可用")).not.toBeInTheDocument();
  });

  it.each([0, 54, 61])("keeps contradictory partial coverage %i unavailable instead of inventing a flow state", async inputBuckets => {
    respond(response(observer(Date.now(), { status: "partial_raw_flow", inputBuckets, items: [], sourceCount: 0 })));
    expect((await fetchBehaviorProcesses()).rawExecutionObserver).toBeNull();
  });

  it("limits the independent block and strips unknown transport data", async () => {
    const now = Date.now();
    const items = Array.from({ length: 40 }, (_, i) => source(now, { sourceEventId: `source-${i}`, privateToken: "never-render-secret" }));
    respond(response(observer(now, { items, sourceCount: 2, privateConfig: "never-render-secret" })));
    const value = await fetchBehaviorProcesses();
    expect(value.rawExecutionObserver.items).toHaveLength(6);
    expect(value.rawExecutionObserver.sourceCount).toBe(2);
    expect(JSON.stringify(value)).not.toContain("never-render-secret");
  });

  it("uses only its own bounded reason dictionary even for inherited object property names", async () => {
    respond(response(observer(Date.now(), { items: [source(Date.now(), { reasons: ["constructor", "__proto__", "unknown_code"] })] })));
    render(<MonitorUsefulnessPanel />); await screen.findByText("主动卖压假设");
    expect(within(region()).getByText(/其他证据待核实/)).toBeInTheDocument();
    expect(region()).not.toHaveTextContent(/function Object|native code|object Object|constructor|__proto__|unknown_code/);
  });

  it("rejects malformed scan timestamps even during warm-up instead of normalizing them to absent", async () => {
    const now = Date.now();
    for (const invalid of [-1, "private-token", 0.5]) {
      respond(response(observer(now, { status: "warming_up", lastScanAtMs: invalid, closedWindowEndMs: null, items: [] })));
      expect((await fetchBehaviorProcesses()).rawExecutionObserver).toBeNull();
    }
  });

  it.each([401, 403, 404, 500])("keeps transport status %i unavailable without exposing server details", async status => {
    axios.get.mockImplementation(url => url.includes("behavior-process")
      ? Promise.reject({ response: { status, data: { error: "never-render-secret" } } }) : Promise.resolve({ data: ledger() }));
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("原始执行观察暂不可用")).toBeInTheDocument();
    expect(screen.getByText(/尚无成熟可评价的真实提醒/)).toBeInTheDocument();
    expect(region()).not.toHaveTextContent(/never-render-secret|正常|0 个/);
  });

  it("shows matched visible quantity and replenishment without inventing account identity", async () => {
    const now = Date.now(); respond(response(observer(now, { items: [source(now, {
      passiveStatus: "supported", passiveSourceBasis: "visible_normal_quantity_transaction_clock",
      matchedNotionalUsd: 120_000, replenishedNotionalUsd: 85_000,
      reasons: ["matched_passive_execution_and_replenishment", "private_token", "https://private.example"],
      privateAccount: "never-render-secret",
    })] })));
    render(<MonitorUsefulnessPanel />); await screen.findByText("主动卖压假设");
    const block = within(region());
    expect(block.getByText(/被动买方配对得到支持/)).toBeInTheDocument();
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("120000.0 USD");
    expect(block.getByText(/已观察补量/)).toHaveTextContent("85000.0 USD");
    expect(block.getByText(/正常可见成交数量与交易时间配对/)).toBeInTheDocument();
    expect(block.getByText(/不能恢复账户身份或母单/)).toBeInTheDocument();
    expect(block.queryByText(/private|secret|webhook|matched_passive|visible_normal/)).not.toBeInTheDocument();
    expect(block.queryByText(/同一主力|冰山单已确认/)).not.toBeInTheDocument();
  });

  it("keeps unavailable passive matching unknown instead of rendering successful zero totals", async () => {
    respond(response(observer())); render(<MonitorUsefulnessPanel />); await screen.findByText("主动卖压假设");
    const block = within(region());
    expect(block.getByText(/被动配对证据不足/)).toBeInTheDocument();
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("未知");
    expect(block.getByText(/已观察补量/)).toHaveTextContent("未知");
  });

  it("retains source pressure when original price response is unknown", async () => {
    const now = Date.now(); respond(response(observer(now, { items: [source(now, { priceMovePct: null })] })));
    render(<MonitorUsefulnessPanel />); await screen.findByText("主动卖压假设");
    expect(within(region()).getByText(/原始价格响应/)).toHaveTextContent("原始价格响应 —");
    expect(within(region()).getByText("价格确认方向：未确认")).toBeInTheDocument();
    expect(screen.queryByText("原始执行观察暂不可用")).not.toBeInTheDocument();
  });

  it.each([
    { priceAccepted: false }, { sourceQualified: false }, { sourceAdmitted: false },
    { stage: "waiting" }, { stage: "invalidated" }, { stage: "expired" },
    { priceValidatedAtMs: null }, { priceValidUntilMs: null },
  ])("requires complete accepted current price evidence before exposing a direction: %j", async override => {
    const now = Date.now(); respond(response(observer(now, { items: [source(now, {
      sourceQualified: true, priceAccepted: true, stage: "confirmed", validatedDirection: "bearish",
      priceValidatedAtMs: now - 1000, priceValidUntilMs: now + 20_000, ...override,
    })] })));
    render(<MonitorUsefulnessPanel />); await screen.findByText("主动卖压假设");
    expect(within(region()).queryByText("价格确认方向：偏空")).not.toBeInTheDocument();
  });

  it.each(["price", "source", "scan"])("withdraws cached direction when the %s deadline passes despite a hung refresh", async deadline => {
    vi.useFakeTimers(); const now = Date.now(); let reads = 0;
    const row = source(now, { sourceQualified: true, priceAccepted: true, stage: "confirmed", validatedDirection: "bearish",
      priceValidatedAtMs: now, priceValidUntilMs: now + (deadline === "price" ? 2000 : 60_000),
      expiresAtMs: now + (deadline === "source" ? 2000 : 60_000) });
    if (deadline === "scan") row.sourceAtMs = now - 91_000;
    const raw = observer(now, { lastScanAtMs: deadline === "scan" ? now - 89_000 : now,
      closedWindowEndMs: deadline === "scan" ? now - 91_000 : now - 20_000, items: [row] });
    const data = response(raw); data.serverTime = now;
    axios.get.mockImplementation(url => url.includes("behavior-process")
      ? (++reads === 1 ? Promise.resolve({ data }) : new Promise(() => {})) : Promise.resolve({ data: ledger() }));
    await act(async () => { render(<MonitorUsefulnessPanel />); });
    expect(within(region()).getByText("价格确认方向：偏空")).toBeInTheDocument();
    await act(async () => { vi.advanceTimersByTime(3000); });
    expect(within(region()).queryByText("价格确认方向：偏空")).not.toBeInTheDocument();
    expect(within(region()).getByText(/价格确认方向：已撤销/)).toBeInTheDocument();
  });

  it("uses server time rather than a skewed browser clock to reject stale confirmations", async () => {
    const now = Date.now(), serverNow = now + 600_000;
    const raw = observer(serverNow, { items: [source(serverNow, { priceAccepted: true, sourceQualified: true,
      stage: "confirmed", validatedDirection: "bearish", priceValidatedAtMs: serverNow - 25_000, priceValidUntilMs: serverNow - 1000 })] });
    respond({ ...response(raw), serverTime: serverNow }); render(<MonitorUsefulnessPanel />);
    await screen.findByText("主动卖压假设");
    expect(within(region()).queryByText("价格确认方向：偏空")).not.toBeInTheDocument();
    expect(within(region()).getByText(/价格确认方向：已撤销/)).toBeInTheDocument();
  });
});
