import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import axios from "axios";
import MonitorUsefulnessPanel from "../components/MonitorUsefulnessPanel.jsx";
import { fetchBehaviorProcesses } from "../api/monitorUsefulness.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
afterEach(() => { cleanup(); vi.clearAllMocks(); vi.useRealTimers(); });
const transition = (now, overrides = {}) => ({ seq: 1, observedAtMs: now - 20_000, sourceAtMs: now - 60_000,
  sourceEventId: "public-source", fromStage: null, stage: "observed", direction: "unknown",
  priceValidationStatus: "unknown", previousResidenceMs: null, reasons: ["awaiting_confirmation"], ...overrides });
const hunterCase = (now = Date.now(), overrides = {}) => ({ caseId: "public-process", behaviorVersion: "cwm_execution_process_v2",
  behavior: "persistent_buy_pressure", firstSeenAtMs: now - 20_000, lastSeenAtMs: now - 1000,
  sourceAtMs: now - 60_000, sourceEventId: "public-source", stage: "confirmed", direction: "bullish",
  priceValidationStatus: "accepted", priceValidatedAtMs: now - 1000, priceValidUntilMs: now + 20_000,
  expiresAtMs: now + 60_000, reasons: ["current_closed_price_accepts_observed_direction"],
  transitions: [transition(now), transition(now, { seq: 2, observedAtMs: now - 1000, fromStage: "observed",
    stage: "confirmed", direction: "bullish", priceValidationStatus: "accepted", previousResidenceMs: 19_000 })], ...overrides });
const cases = (now = Date.now(), overrides = {}) => ({ version: "anonymous_behavior_hunter_v1", available: true,
  asOfMs: now, readOnly: true, analysisOnly: true, executionEnabled: false, forecastShadowOnly: true,
  items: [hunterCase(now)], ...overrides });
const passive = (now = Date.now(), overrides = {}) => ({ version: "binance_passive_side_v3", status: "supported",
  side: "buy", windowSec: 60, assessedAtMs: now - 1, coverage: 0.95,
  coverageSemantics: "activity_slot_coverage_not_feed_completeness", independentBins: 3,
  matchedNotionalUsd: 1_200_000, replenishedNotionalUsd: 360_000,
  reasons: ["side_specific_refill_not_global_taker_dominance", "visible_normal_quantity_transaction_clock"],
  discovery: { semantics: "side_specific_refill_not_global_taker_dominance", pairedSideNormalNotionalUsd: 2_000_000,
    pairedTotalNormalNotionalUsd: 4_000_000, takerSideShare: 0.5, coveredDurationMs: 57_000,
    firstIntervalStartMs: now - 60_000, lastIntervalEndMs: now - 1 }, ...overrides });
const discovery = (now = Date.now(), overrides = {}) => ({ version: "passive_discovery_observer_v1", available: true,
  observedAtMs: now, closedWindowEndMs: now, status: "fresh", items: [passive(now)], ...overrides });
const response = (extra = {}) => ({ readOnly: true, executionEnabled: false, symbol: "BTC", dataState: "fresh",
  serverTime: Date.now(), items: [], ...extra });
const ledger = () => ({ readOnly: true, executionEnabled: false, dataState: "fresh",
  summary: { delivered: 0, pending: 0, maturedEvaluable: 0, observedTargetHits: 0, observedTargetNotReached: 0, unknown: 0 }, recent: { items: [] } });
const respond = data => axios.get.mockImplementation(url => Promise.resolve({ data: url.includes("behavior-process") ? data : ledger() }));
const hunter = () => within(screen.getByRole("region", { name: "主力行为猎手" }));

describe("anonymous behavior hunter", () => {
  it("shows a current case only after fresh accepted price evidence and labels earlier knowledge as history", async () => {
    respond(response({ hunterCases: cases(), passiveDiscovery: discovery() })); render(<MonitorUsefulnessPanel />);
    await screen.findByRole("heading", { name: "主力行为猎手" });
    expect(hunter().getByText("匿名行为 · 观察验证")).toBeInTheDocument();
    expect(await screen.findByText("当前价格确认方向：偏多")).toBeInTheDocument();
    const history = hunter().getByRole("list", { name: "案例阶段历史" });
    expect(within(history).getAllByRole("listitem")).toHaveLength(2);
    expect(history).toHaveTextContent("当时已知方向：偏多");
    expect(hunter().queryByRole("button")).not.toBeInTheDocument();
  });

  it("retains A to B to A transitions in chronological order rather than merging repeated stages", async () => {
    const now = Date.now();
    const transitions = [transition(now, { observedAtMs: now - 20_000, stage: "confirmed", direction: "bullish", priceValidationStatus: "accepted" }),
      transition(now, { seq: 2, observedAtMs: now - 10_000, fromStage: "confirmed", stage: "invalidated", previousResidenceMs: 10_000 }),
      transition(now, { seq: 3, observedAtMs: now - 1000, fromStage: "invalidated", stage: "confirmed", direction: "bullish", priceValidationStatus: "accepted", previousResidenceMs: 9000 })];
    respond(response({ hunterCases: cases(now, { items: [hunterCase(now, { transitions })] }) })); render(<MonitorUsefulnessPanel />);
    const list = await screen.findByRole("list", { name: "案例阶段历史" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.map(row => row.textContent)).toEqual([expect.stringContaining("已确认"), expect.stringContaining("已失效"), expect.stringContaining("已确认")]);
    expect(rows[1]).toHaveTextContent("前阶段停留 10.0 秒");
    expect(rows[2]).toHaveTextContent("前阶段停留 9.0 秒");
    expect(list).not.toHaveTextContent("当前价格确认方向");
  });

  it.each(["accepted", "observe", "unknown", "invalidated", "source_unconfirmed", "source_expired", "not_observed"])
  ("retains real backend price status %s without erasing case history", async priceValidationStatus => {
    const now = Date.now(), stage = priceValidationStatus === "accepted" ? "confirmed" : "unknown";
    respond(response({ hunterCases: cases(now, { items: [hunterCase(now, { stage, priceValidationStatus,
      direction: priceValidationStatus === "accepted" ? "bullish" : "unknown",
      transitions: [transition(now, { priceValidationStatus })] })] }) }));
    const value = await fetchBehaviorProcesses();
    expect(value.hunterCases).not.toBeNull();
    expect(value.hunterCases.items[0].priceValidationStatus).toBe(priceValidationStatus);
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByRole("list", { name: "案例阶段历史" })).toBeInTheDocument();
    if (priceValidationStatus !== "accepted") expect(hunter().queryByText("当前价格确认方向：偏多")).not.toBeInTheDocument();
  });

  it("retains a real missing-scan transition occurring after the last actual case observation", async () => {
    const now = Date.now(); respond(response({ hunterCases: cases(now, { items: [hunterCase(now, {
      stage: "unknown", direction: "unknown", priceValidationStatus: "not_observed",
      transitions: [transition(now), transition(now, { seq: 2, observedAtMs: now, fromStage: "observed",
        stage: "unknown", priceValidationStatus: "not_observed", previousResidenceMs: 20_000 })] })] }) }));
    const value = await fetchBehaviorProcesses(); expect(value.hunterCases).not.toBeNull();
    expect(value.hunterCases.items[0].lastSeenAtMs).toBe(now - 1000);
    expect(value.hunterCases.items[0].transitions.at(-1).observedAtMs).toBe(now);
  });

  it("keeps bilateral passive diagnostics visible when there are no cases or raw candidates", async () => {
    const now = Date.now(); respond(response({ hunterCases: cases(now, { items: [] }), passiveDiscovery: discovery(now, {
      items: [passive(now), passive(now, { side: "sell", matchedNotionalUsd: 1_100_000, replenishedNotionalUsd: 330_000 })] }) }));
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("暂无在线行为案例；扫描诊断独立保留")).toBeInTheDocument();
    const bid = within(hunter().getByRole("article", { name: "买方承接扫描 · 60 秒" }));
    const ask = within(hunter().getByRole("article", { name: "卖方压制扫描 · 60 秒" }));
    expect(bid.getByText("可见补量候选")).toBeInTheDocument();
    expect(ask.getByText("可见补量候选")).toBeInTheDocument();
    expect(bid.getByText(/可见配对成交/)).toHaveTextContent("1200000.0 USD");
    expect(ask.getByText(/可见配对成交/)).toHaveTextContent("1100000.0 USD");
    expect(hunter().getByText(/普通盘口可见配对/)).toBeInTheDocument();
    expect(hunter().getByText(/活动时间槽覆盖不代表逐笔完整率/)).toBeInTheDocument();
    expect(hunter().queryByText(/胜方|同一主力|冰山单已确认|行为评级 [ABCS]/)).not.toBeInTheDocument();
  });

  it("keeps the combined narrative unresolved when both passive sides have fresh support", async () => {
    const now = Date.now(); respond(response({ hunterCases: cases(now), passiveDiscovery: discovery(now, {
      items: [passive(now), passive(now, { side: "sell" })] }) })); render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("双边博弈 · 方向未确认")).toBeInTheDocument();
    expect(hunter().getAllByText("可见补量候选")).toHaveLength(2);
    expect(hunter().getByText("持续主动买压")).toBeInTheDocument();
  });

  it.each([undefined, null, [], { version: "foreign" }])("keeps optional malformed blocks independent from old evidence: %j", async invalid => {
    const now = Date.now();
    respond(response({ hunterCases: invalid, passiveDiscovery: discovery(now) }));
    let value = await fetchBehaviorProcesses();
    expect(value.items).toEqual([]); expect(value.hunterCases).toBeNull(); expect(value.passiveDiscovery).not.toBeNull();
    respond(response({ hunterCases: cases(now), passiveDiscovery: invalid }));
    value = await fetchBehaviorProcesses();
    expect(value.items).toEqual([]); expect(value.hunterCases).not.toBeNull(); expect(value.passiveDiscovery).toBeNull();
  });

  it("shows missing optional blocks as unavailable while preserving the old behavior and outcome states", async () => {
    respond(response()); render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("行为案例暂不可用")).toBeInTheDocument();
    expect(hunter().getByText("被动扫描暂不可用")).toBeInTheDocument();
    expect(screen.getByText("暂无符合当前时效的行为过程")).toBeInTheDocument();
    expect(await screen.findByText(/尚无成熟可评价的真实提醒/)).toBeInTheDocument();
    expect(hunter().queryByText(/无成交流|正常|0 个/)).not.toBeInTheDocument();
  });

  it.each([401, 403, 404, 500])("keeps transport status %i unavailable without rendering error details", async status => {
    axios.get.mockImplementation(url => url.includes("behavior-process")
      ? Promise.reject({ response: { status, data: { error: "never-render-secret" } } }) : Promise.resolve({ data: ledger() }));
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("行为案例暂不可用")).toBeInTheDocument();
    expect(hunter().getByText("被动扫描暂不可用")).toBeInTheDocument();
    expect(hunter().queryByText(/never-render-secret|正常|0 个/)).not.toBeInTheDocument();
  });

  it.each(["price", "source", "snapshot", "lastSeen"])("withdraws cached direction at the %s deadline while refresh is hung", async boundary => {
    vi.useFakeTimers(); const now = Date.now(); let reads = 0;
    const row = hunterCase(now, { priceValidatedAtMs: now, priceValidUntilMs: now + (boundary === "price" ? 2000 : 60_000),
      expiresAtMs: now + (boundary === "source" ? 2000 : 60_000),
      lastSeenAtMs: boundary === "lastSeen" ? now - 29_000 : now });
    if (boundary === "lastSeen") { row.firstSeenAtMs = now - 40_000; row.transitions = []; }
    const data = response({ serverTime: now, hunterCases: cases(now, { asOfMs: boundary === "snapshot" ? now - 29_000 : now,
      items: [boundary === "snapshot" ? hunterCase(now, { firstSeenAtMs: now - 40_000, lastSeenAtMs: now - 29_000, transitions: [], priceValidatedAtMs: now - 29_000 }) : row] }) });
    axios.get.mockImplementation(url => url.includes("behavior-process")
      ? (++reads === 1 ? Promise.resolve({ data }) : new Promise(() => {})) : Promise.resolve({ data: ledger() }));
    await act(async () => { render(<MonitorUsefulnessPanel />); });
    expect(hunter().getByText("当前价格确认方向：偏多")).toBeInTheDocument();
    await act(async () => { vi.advanceTimersByTime(3000); });
    expect(hunter().queryByText("当前价格确认方向：偏多")).not.toBeInTheDocument();
    expect(hunter().getByText("当前价格确认方向：已撤销，等待新证据")).toBeInTheDocument();
  });

  it.each([{ stage: "waiting" }, { stage: "invalidated" }, { stage: "expired" }, { priceValidationStatus: "unknown" },
    { priceValidatedAtMs: null }, { priceValidUntilMs: null }, { priceValidatedAtMs: Date.now() - 31_000 },
    { priceValidUntilMs: Date.now() - 1 }, { sourceAtMs: Date.now() - 181_000 }])("does not expose unsupported current case direction: %j", async override => {
    const now = Date.now(); respond(response({ hunterCases: cases(now, { items: [hunterCase(now, { ...override, transitions: [] })] }) }));
    render(<MonitorUsefulnessPanel />); await screen.findByText("持续主动买压", { selector: "h3" });
    expect(hunter().queryByText("当前价格确认方向：偏多")).not.toBeInTheDocument();
  });

  it("uses server time for freshness even when the browser clock is behind", async () => {
    const serverNow = Date.now() + 600_000;
    respond(response({ serverTime: serverNow, hunterCases: cases(serverNow, { items: [hunterCase(serverNow, {
      priceValidatedAtMs: serverNow - 31_000, transitions: [] })] }) })); render(<MonitorUsefulnessPanel />);
    await screen.findByText("持续主动买压", { selector: "h3" });
    expect(hunter().queryByText("当前价格确认方向：偏多")).not.toBeInTheDocument();
  });

  it.each([{ executionEnabled: true }, { forecastShadowOnly: false }, { asOfMs: Date.now() + 60_000 },
    { items: [null] }, { items: [hunterCase(Date.now(), { firstSeenAtMs: Date.now() + 60_000 })] },
    { items: [hunterCase(Date.now(), { transitions: [transition(Date.now(), { seq: 2 }), transition(Date.now(), { seq: 1 })] })] }])
  ("rejects unsafe or malformed case projections without dropping the passive block: %j", async override => {
    respond(response({ hunterCases: cases(Date.now(), override), passiveDiscovery: discovery() }));
    const value = await fetchBehaviorProcesses(); expect(value.hunterCases).toBeNull(); expect(value.passiveDiscovery).not.toBeNull();
  });

  it.each([{ coverage: 0 }, { discovery: undefined }, { discovery: null }, { reasons: [] }])
  ("keeps zero coverage or absent measured basis unknown: %j", async override => {
    const now = Date.now(); respond(response({ passiveDiscovery: discovery(now, { items: [passive(now, { status: "insufficient_evidence", ...override })] }) }));
    render(<MonitorUsefulnessPanel />);
    const block = within(await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" }));
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("未知");
    expect(block.getByText(/已观察补量/)).toHaveTextContent("未知");
    expect(block.queryByText("可见补量候选")).not.toBeInTheDocument();
  });

  it("shows actual observed zero quantities when admitted intervals have coverage but that side has no fills", async () => {
    const now = Date.now(), row = passive(now, { status: "insufficient_evidence", matchedNotionalUsd: 0, replenishedNotionalUsd: 0 });
    row.discovery = { ...row.discovery, pairedSideNormalNotionalUsd: 0, pairedTotalNormalNotionalUsd: 0, takerSideShare: 0 };
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) })); render(<MonitorUsefulnessPanel />);
    const block = within(await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" }));
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("可见配对成交 0.0 USD · 已观察补量 0.0 USD");
    expect(block.getByText(/同侧可见成交/)).toHaveTextContent("0.0 USD");
    expect(block.queryByText(/数量保持未知/)).not.toBeInTheDocument();
  });

  it.each([
    ["continuity_reset:venue_connection_reset", "历史连续性重置：交易所连接中断或重建"],
    ["continuity_reset:late_beyond_reorder_watermark", "历史连续性重置：事件晚于重排水位"],
    ["continuity_reset:joint_late_after_sealed_prefix", "历史连续性重置：事件晚于已封闭的配对区间"],
    ["continuity_reset:joint_reorder_buffer_overflow", "历史连续性重置：共同时间重排缓冲区已满"],
  ])("preserves the known reset %s while keeping missing current pairs unknown", async (reason, label) => {
    const now = Date.now(), row = passive(now, { status: "insufficient_evidence", coverage: 0, independentBins: 0,
      matchedNotionalUsd: 0, replenishedNotionalUsd: 0, discovery: undefined,
      reasons: [reason, "no_admitted_book_intervals"] });
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) }));
    const value = await fetchBehaviorProcesses();
    expect(value.passiveDiscovery.items[0].reasons).toEqual([reason, "no_admitted_book_intervals"]);
    render(<MonitorUsefulnessPanel />);
    const block = within(await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" }));
    expect(block.getByText(/依据与缺项/)).toHaveTextContent(label);
    expect(block.getByText(/依据与缺项/)).toHaveTextContent("本次窗口暂无通过校验的盘口配对区间");
    expect(block.getByText(/重置原因属于历史诊断/)).toHaveTextContent("不能据此判断主力行为不存在");
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("可见配对成交 未知 · 已观察补量 未知");
    expect(block.queryByText("可见补量候选")).not.toBeInTheDocument();
    expect(block.queryByText(/continuity_reset|no_admitted|venue_connection|late_beyond/)).not.toBeInTheDocument();
  });

  it("keeps a historical reset distinct from currently measured supported pairs", async () => {
    const now = Date.now(), row = passive(now);
    row.reasons.push("continuity_reset:venue_connection_reset");
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) })); render(<MonitorUsefulnessPanel />);
    const block = within(await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" }));
    expect(block.getByText("可见补量候选")).toBeInTheDocument();
    expect(block.getByText(/依据与缺项/)).toHaveTextContent("历史连续性重置：交易所连接中断或重建");
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("1200000.0 USD");
    expect(block.getByText(/重置原因属于历史诊断/)).toBeInTheDocument();
    expect(block.queryByText(/本次窗口暂无通过校验的盘口配对区间/)).not.toBeInTheDocument();
  });

  it("translates the declared joint trade and book frontier policy only when it is present", async () => {
    const now = Date.now(), row = passive(now);
    row.reasons.push("joint_trade_book_frontier_v1");
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) })); render(<MonitorUsefulnessPanel />);
    const block = within(await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" }));
    expect(block.getByText(/依据与缺项/)).toHaveTextContent("成交与盘口按共同交易时间进度配对");
    expect(block.queryByText(/joint_trade_book_frontier_v1|其他证据待核实/)).not.toBeInTheDocument();
    expect(block.queryByText(/重置原因属于历史诊断/)).not.toBeInTheDocument();
  });

  it.each([
    ["joint_frontier_waiting_for_trade", "等待成交交易时间进度，当前窗口配对尚未完成"],
    ["joint_frontier_waiting_for_book", "等待盘口交易时间进度，当前窗口配对尚未完成"],
    ["joint_frontier_awaiting_source_progress", "等待两路交易时间共同推进，当前窗口配对尚未完成"],
  ])("keeps current joint frontier wait %s distinct from a historical reset", async (reason, label) => {
    const now = Date.now(), row = passive(now, { status: "insufficient_evidence", coverage: 0, independentBins: 0,
      matchedNotionalUsd: 0, replenishedNotionalUsd: 0, discovery: undefined,
      reasons: ["joint_trade_book_frontier_v1", reason] });
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) }));
    const value = await fetchBehaviorProcesses();
    expect(value.passiveDiscovery.items[0].reasons).toEqual(["joint_trade_book_frontier_v1", reason]);
    render(<MonitorUsefulnessPanel />);
    const block = within(await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" }));
    expect(block.getByText(/依据与缺项/)).toHaveTextContent(label);
    expect(block.getByText(/可见配对成交/)).toHaveTextContent("未知");
    expect(block.queryByText(/历史连续性重置|重置原因属于历史诊断|其他证据待核实/)).not.toBeInTheDocument();
    expect(block.queryByText("可见补量候选")).not.toBeInTheDocument();
  });

  it("discards arbitrary colon, URL and control strings while retaining only recognized reset causes", async () => {
    const now = Date.now(), reasons = [
      "continuity_reset:private_token", "continuity_reset:venue_connection_reset:private_token",
      "continuity_reset:venue_connection_reset\n", "continuity_reset:venue_connection_reset\u0000",
      "https://private.example/webhook", "continuity_reset:https://private.example",
      "\u001b[31mcontinuity_reset:venue_connection_reset", "awaiting_confirmation\n",
      "continuity_reset:venue_connection_reset", "no_admitted_book_intervals",
    ];
    respond(response({ passiveDiscovery: discovery(now, { items: [passive(now, { status: "insufficient_evidence",
      coverage: 0, independentBins: 0, matchedNotionalUsd: 0, replenishedNotionalUsd: 0, discovery: undefined, reasons })] }) }));
    const value = await fetchBehaviorProcesses();
    expect(value.passiveDiscovery.items[0].reasons).toEqual([
      "continuity_reset:venue_connection_reset", "no_admitted_book_intervals",
    ]);
    render(<MonitorUsefulnessPanel />);
    const block = await screen.findByRole("article", { name: "买方承接扫描 · 60 秒" });
    expect(block).toHaveTextContent("历史连续性重置：交易所连接中断或重建");
    expect(block).not.toHaveTextContent(/private_token|private.example|webhook|continuity_reset|其他证据待核实/);
  });

  it.each([{ coveredDurationMs: 1000 }, { coveredDurationMs: 59_500 }, { takerSideShare: 0.9 },
    { firstIntervalStartMs: Date.now() + 1000 }, { pairedSideNormalNotionalUsd: 1 }, { pairedTotalNormalNotionalUsd: -1 }])
  ("rejects contradictory measured passive basis while keeping cases intact: %j", async override => {
    const now = Date.now(), row = passive(now); row.discovery = { ...row.discovery, ...override };
    respond(response({ hunterCases: cases(now), passiveDiscovery: discovery(now, { items: [row] }) }));
    const value = await fetchBehaviorProcesses(); expect(value.passiveDiscovery).toBeNull(); expect(value.hunterCases).not.toBeNull();
  });

  it.each([{ coverage: 0.8 }, { independentBins: 2 }, { independentBins: 100 },
    { matchedNotionalUsd: 900_000 }, { replenishedNotionalUsd: 100_000 }])
  ("rejects a supported badge that contradicts the source contract: %j", async override => {
    const now = Date.now(), row = passive(now, override);
    row.discovery = { ...row.discovery, coveredDurationMs: row.coverage * 60_000 };
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) }));
    expect((await fetchBehaviorProcesses()).passiveDiscovery).toBeNull();
  });

  it.each(["matched", "refill"])("preserves supported %s quantities within backend roundoff tolerance", async field => {
    const now = Date.now(), row = passive(now);
    if (field === "matched") {
      row.matchedNotionalUsd = row.discovery.pairedSideNormalNotionalUsd + 1e-8;
      row.replenishedNotionalUsd = row.matchedNotionalUsd * 0.3;
    } else row.replenishedNotionalUsd = row.matchedNotionalUsd + 1e-8;
    respond(response({ passiveDiscovery: discovery(now, { items: [row] }) }));
    const value = await fetchBehaviorProcesses(); expect(value.passiveDiscovery).not.toBeNull();
    expect(value.passiveDiscovery.items[0].matchedNotionalUsd).toBe(row.matchedNotionalUsd);
    expect(value.passiveDiscovery.items[0].replenishedNotionalUsd).toBe(row.replenishedNotionalUsd);
  });

  it("rejects an old supported assessment repackaged under a newer scan window", async () => {
    const now = Date.now(); respond(response({ passiveDiscovery: discovery(now, { items: [passive(now - 60_000)] }) }));
    expect((await fetchBehaviorProcesses()).passiveDiscovery).toBeNull();
  });

  it("keeps stale passive amounts historical and expires scan freshness without a new request", async () => {
    vi.useFakeTimers(); const now = Date.now(); let reads = 0;
    const data = response({ serverTime: now, passiveDiscovery: discovery(now, { observedAtMs: now - 89_000,
      closedWindowEndMs: now - 89_000, items: [passive(now - 89_000)] }) });
    axios.get.mockImplementation(url => url.includes("behavior-process")
      ? (++reads === 1 ? Promise.resolve({ data }) : new Promise(() => {})) : Promise.resolve({ data: ledger() }));
    await act(async () => { render(<MonitorUsefulnessPanel />); });
    expect(hunter().getByText("可见补量候选")).toBeInTheDocument();
    await act(async () => { vi.advanceTimersByTime(3000); });
    expect(hunter().getByText(/^被动扫描已陈旧，仅供历史复核/)).toBeInTheDocument();
    expect(hunter().queryByText("可见补量候选")).not.toBeInTheDocument();
  });

  it("bounds data and never renders unrecognized transport fields or inherited dictionary names", async () => {
    const now = Date.now(); const row = hunterCase(now, { reasons: ["constructor", "__proto__", "unknown_code"], privateToken: "never-render-secret" });
    respond(response({ hunterCases: cases(now, { items: Array.from({ length: 20 }, (_, i) => ({ ...row, caseId: `p${i}` })) }),
      passiveDiscovery: discovery(now, { items: Array.from({ length: 20 }, () => passive(now)) }) }));
    const value = await fetchBehaviorProcesses();
    expect(value.hunterCases.items).toHaveLength(6); expect(value.passiveDiscovery.items).toHaveLength(4);
    expect(JSON.stringify(value)).not.toContain("never-render-secret");
    render(<MonitorUsefulnessPanel />); await screen.findAllByText("持续主动买压", { selector: "h3" });
    expect(hunter().getAllByText(/其他证据待核实/)).toHaveLength(6);
    expect(hunter().queryByText(/never-render-secret|constructor|__proto__|unknown_code|native code|object Object/)).not.toBeInTheDocument();
  });
});
