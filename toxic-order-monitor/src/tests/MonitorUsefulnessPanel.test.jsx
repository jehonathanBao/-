import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import axios from "axios";
import MonitorUsefulnessPanel from "../components/MonitorUsefulnessPanel.jsx";
import { fetchBehaviorProcesses, fetchTofOutcomes } from "../api/monitorUsefulness.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
afterEach(() => { cleanup(); vi.clearAllMocks(); vi.useRealTimers(); });
const behavior = (items = []) => ({ readOnly: true, executionEnabled: false, symbol: "BTC", dataState: "fresh", serverTime: Date.now(), items });
const ledger = () => ({ readOnly: true, executionEnabled: false, dataState: "fresh", summary: { delivered: 0, pending: 0, maturedEvaluable: 0, observedTargetHits: 0, observedTargetNotReached: 0, unknown: 0, predictionValidated: false }, recent: { items: [] } });
const respond = (a = behavior(), b = ledger()) => axios.get.mockImplementation(url => Promise.resolve({ data: url.includes("behavior-process") ? a : b }));
const process = (overrides = {}) => ({ processId: "p1", behavior: "persistent_sell_pressure", state: "confirmed", directionBias: "bearish", independentWindows: 2,
  lastObservedAtMs: Date.now(), expiresAtMs: Date.now() + 60_000, supportingEvidence: ["independent_closed_source_windows"],
  contradictingEvidence: [], missingEvidence: ["oi_unavailable_position_attribution_unknown"],
  confirmationRule: "two_disjoint_directional_flow_windows_with_event_time_price_and_spot_confirmation", ...overrides });
const execution = (overrides={}) => { const at=Date.now(); return process({behaviorVersion:"cwm_execution_process_v2",readOnly:true,analysisOnly:true,executionEnabled:false,forecastShadowOnly:true,
  marketValidation:{status:"accepted",currentDirection:"bearish",priceSource:"monitor_btc_composite_mid",coverageSemantics:"activity_slot_coverage_not_feed_completeness",
    validatedAtMs:at,latestPriceAtMs:at,validUntilMs:at+30000,
    pathCoverage:1,closedSamples:8,priorLowUsd:80000,priorHighUsd:80100,boundaryFrozenAtMs:at-60000,forecastSemantics:"shadow_unvalidated_no_calibrated_probability"},...overrides}); };

describe("BTC behavior and TOF outcome usefulness", () => {
  it("prefers V2 continuous execution evidence without reusing a legacy grade", async () => {
    respond({...behavior([process({behavior:"persistent_buy_pressure"})]),executionVersion:"cwm_execution_process_v2",
      executionProcesses:[execution({behaviorGrade:"A"})],serverTime:Date.now()});
    render(<MonitorUsefulnessPanel/>);
    expect(await screen.findByText("连续价格验证：已接受当前压力方向")).toBeInTheDocument();
    expect(screen.queryByText("持续主动买压")).not.toBeInTheDocument();
    expect(screen.getByText("执行行为观察 · 效果尚未验证")).toBeInTheDocument();
    expect(screen.queryByText(/行为评级 A/)).not.toBeInTheDocument();
    expect(screen.getByText(/活动时间槽覆盖，不代表逐笔成交完整率/)).toBeInTheDocument();
  });
  it("does not revive legacy directions when V2 is empty or unsupported", async () => {
    respond({...behavior([process()]),executionVersion:"cwm_execution_process_v2",executionProcesses:[]});
    expect((await fetchBehaviorProcesses()).items).toEqual([]);
    respond({...behavior([process()]),executionVersion:"unrecognized",executionProcesses:[execution()]});
    await expect(fetchBehaviorProcesses()).rejects.toThrow();
  });
  it("suppresses current direction when continuous price validation is unknown", async () => {
    const value=execution();value.marketValidation.status="unknown";
    respond({...behavior(),executionVersion:"cwm_execution_process_v2",executionProcesses:[value]});
    render(<MonitorUsefulnessPanel/>);
    expect(await screen.findByText(/^方向未确认 ·/)).toBeInTheDocument();
    expect(screen.queryByText(/^偏空 ·/)).not.toBeInTheDocument();
  });
  it("shows phase outcome counts by version and retains unknown and pending", async () => {
    respond({...behavior(),executionVersion:"cwm_execution_process_v2",executionProcesses:[],evaluationSummary:{readOnly:true,executionEnabled:false,
      anchors:3,evaluationVersion:"cwm_observation_path_v1",referenceSource:"monitor_btc_composite_mid",calibrationStatus:"unvalidated",
      groups:[{behaviorVersion:"cwm_execution_process_v2",phase:"confirmed",horizonSec:900,total:3,complete:1,pending:1,unknown:1,directionalEvaluable:1,observed500:0}]}});
    render(<MonitorUsefulnessPanel/>);
    expect(await screen.findByRole("table",{name:"执行行为分阶段结果"})).toBeInTheDocument();
    expect(screen.getByText("新执行链 / 确认")).toBeInTheDocument();
    expect(screen.getByText(/没有时间留出与匹配对照结果，不能宣称预测有效/)).toBeInTheDocument();
  });
  it("expires cached accepted direction when its actual validating price becomes stale", async () => {
    vi.useFakeTimers();let reads=0;const value=execution();value.marketValidation.validUntilMs=Date.now()+2000;
    axios.get.mockImplementation(url=>url.includes("behavior-process")
      ? (++reads===1 ? Promise.resolve({data:{...behavior(),executionVersion:"cwm_execution_process_v2",executionProcesses:[value]}}) : new Promise(()=>{}))
      : Promise.resolve({data:ledger()}));
    await act(async()=>{render(<MonitorUsefulnessPanel/>);});
    expect(screen.getByText(/^偏空 ·/)).toBeInTheDocument();
    await act(async()=>{vi.advanceTimersByTime(3000);});
    expect(screen.getByText("价格验证已过期")).toBeInTheDocument();
    expect(screen.queryByText(/^偏空 ·/)).not.toBeInTheDocument();
  });
  it("shows saved behavior grade with candidate semantics and never derives it from size", async () => {
    respond(behavior([process({state:"waiting",behaviorGrade:"B",behaviorGradeVersion:"cwm_impact_v3_5_btc_behavior_v1",
      behaviorRating:{policyVersion:"btc_behavior_grade_v1",qualifiedIndependentWindows:1},totalVolumeBtc:50_000})]));
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("行为评级 B · 行为候选")).toBeInTheDocument();
    expect(screen.queryByText(/主力确认|账户身份已确认/)).not.toBeInTheDocument();
  });
  it("keeps expired source grade historical and does not substitute an unknown policy", async () => {
    respond(behavior([process({processId:"expired",state:"expired",lastObservedAtMs:Date.now()-200_000,expiresAtMs:Date.now()-20_000,
      behaviorGrade:"A",behaviorGradeVersion:"cwm_impact_v3_5_btc_behavior_v1",behaviorRating:{policyVersion:"btc_behavior_grade_v1"}}),
      process({processId:"unsupported",behaviorGrade:"S",behaviorGradeVersion:"foreign",behaviorRating:{policyVersion:"unknown"}})]));
    render(<MonitorUsefulnessPanel />);
    expect(await screen.findByText("历史行为评级 A · 当时已确认")).toBeInTheDocument();
    expect(screen.getByText("行为评级未记录")).toBeInTheDocument();
    expect(screen.queryByText("行为评级 S · 行为增强")).not.toBeInTheDocument();
  });
  it("shows truthful empty observation and unvalidated 15m target without invented probability", async () => {
    respond(); render(<MonitorUsefulnessPanel />);
    await screen.findByText("暂无符合当前时效的行为过程");
    expect(screen.getByText("15 分钟 / 单边 500")).toBeInTheDocument();
    expect(screen.getByText(/尚无成熟可评价的真实提醒/)).toBeInTheDocument();
    expect(screen.queryByText(/胜率|100%|0%/)).not.toBeInTheDocument();
    expect(axios.get.mock.calls.every(([, options]) => options.timeout === 8000)).toBe(true);
  });
  it("leads with stage, evidence, counter-evidence and expiry instead of a large-trade grade", async () => {
    respond(behavior([{ processId: "p1", behavior: "active_sell_pressure", state: "waiting", directionBias: "bearish", independentWindows: 2,
      lastObservedAtMs: Date.now(), expiresAtMs: Date.now() + 60_000, supportingEvidence: ["连续独立卖压"], missingEvidence: ["等待价格接受"], contradictingEvidence: ["现货未跟随"], confirmationRule: "后续独立窗口确认", totalVolumeBtc: 800, netVolumeBtc: -320 }]));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("持续主动卖压");
    expect(screen.getByText("待确认")).toBeInTheDocument();
    expect(screen.getByText(/连续独立卖压/)).toBeInTheDocument();
    expect(screen.getByText(/现货未跟随/)).toBeInTheDocument();
    expect(screen.getByText(/等待价格接受/)).toBeInTheDocument();
    expect(screen.queryByText(/同一主力|账户身份已确认|预测概率/)).not.toBeInTheDocument();
  });
  it("shows unavailable sources as unavailable instead of normal zero or no events", async () => {
    axios.get.mockRejectedValue(new Error("private-debug-token-must-not-render"));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("行为数据暂不可用");
    expect(screen.getByText("提醒效果暂不可用")).toBeInTheDocument();
    expect(screen.queryByText("暂无符合当前时效的行为过程")).not.toBeInTheDocument();
    expect(screen.queryByText(/private-debug-token/)).not.toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.getByText("行为数据暂不可用")).toHaveAttribute("aria-live", "polite");
  });
  it("does not request BTC evidence when mounted for ETH", async () => {
    render(<MonitorUsefulnessPanel symbol="ETH" />);
    await waitFor(() => expect(axios.get).not.toHaveBeenCalled());
  });
  it("rejects execution-enabled or malformed response and ignores unknown transport fields", async () => {
    respond({ ...behavior(), executionEnabled: true, webhook: "never-display" });
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("行为数据暂不可用");
    expect(screen.queryByText(/never-display/)).not.toBeInTheDocument();
  });
  it("translates actual backend behavior and evidence codes without exposing implementation tags", async () => {
    respond(behavior([process({ contradictingEvidence: ["spot_contract_divergence"] })]));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("持续主动卖压");
    expect(screen.getByText(/已闭合且互不重叠的成交窗口/)).toBeInTheDocument();
    expect(screen.getByText(/现货与合约方向背离/)).toBeInTheDocument();
    expect(screen.getByText(/缺少持仓变化，无法区分开仓与平仓/)).toBeInTheDocument();
    expect(screen.queryByText(/independent_closed|oi_unavailable|two_disjoint|persistent_sell/)).not.toBeInTheDocument();
  });
  it("expires current behavior on its own clock while the next API read is hung", async () => {
    vi.useFakeTimers();
    const now = Date.now(); let behaviorReads = 0;
    axios.get.mockImplementation(url => url.includes("behavior-process")
      ? (++behaviorReads === 1 ? Promise.resolve({ data: behavior([process({ expiresAtMs: now + 16_000 })]) }) : new Promise(() => {}))
      : Promise.resolve({ data: ledger() }));
    await act(async () => { render(<MonitorUsefulnessPanel />); });
    expect(screen.getByText("已确认")).toBeInTheDocument();
    await act(async () => { vi.advanceTimersByTime(17_000); });
    expect(behaviorReads).toBe(2);
    expect(screen.getByText("已到期")).toBeInTheDocument();
    expect(screen.getByText(/历史方向：偏空/)).toBeInTheDocument();
    expect(screen.queryByText(/^偏空 ·/)).not.toBeInTheDocument();
  });
  it("makes a missing original process anchor explicit without inventing a reference price", async () => {
    respond(behavior([process({ missingEvidence: ["original_execution_anchor_not_loaded"], invalidationReferencePriceUsd: null })]));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText(/首次窗口未加载，原始失效参考价未知/);
    expect(screen.queryByText(/original_execution_anchor_not_loaded/)).not.toBeInTheDocument();
  });
  it("never presents an invalidated process as a current directional signal", async () => {
    respond(behavior([process({ state: "invalidated", contradictingEvidence: ["subsequent_event_vwap_crossed_original_execution_reference"] })]));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("已失效");
    expect(screen.getByText(/历史方向：偏空/)).toBeInTheDocument();
    expect(screen.getByText(/后续独立成交均价已穿越初始参考价/)).toBeInTheDocument();
  });
  it("keeps the original direction historical after reversal while showing the confirmed opponent", async () => {
    respond(behavior([
      process({ processId: "old-buy", behavior: "persistent_buy_pressure", directionBias: "bullish", state: "reversed", contradictingEvidence: ["new_independent_opposing_public_pressure_confirmed"] }),
      process({ processId: "new-sell", state: "confirmed" }),
    ]));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("原方向已反转");
    expect(screen.getByText(/历史方向：偏多/)).toBeInTheDocument();
    expect(screen.queryByText(/^偏多 ·/)).not.toBeInTheDocument();
    expect(screen.getByText(/^偏空 ·/)).toBeInTheDocument();
    expect(screen.getByText(/新的独立反向压力已确认/)).toBeInTheDocument();
  });
  it("refreshes the outcome source independently when behavior requests remain pending", async () => {
    vi.useFakeTimers();
    axios.get.mockImplementation(url => url.includes("behavior-process") ? new Promise(() => {}) : Promise.resolve({ data: ledger() }));
    await act(async () => { render(<MonitorUsefulnessPanel />); });
    await act(async () => { vi.advanceTimersByTime(15_000); });
    expect(axios.get.mock.calls.filter(([url]) => url.includes("tof-outcomes"))).toHaveLength(2);
    expect(axios.get.mock.calls.filter(([url]) => url.includes("behavior-process"))).toHaveLength(1);
    expect(screen.getByText(/尚无成熟可评价/)).toBeInTheDocument();
  });
  it("keeps a successful outcome source visible when behavior fails", async () => {
    axios.get.mockImplementation(url => url.includes("behavior-process") ? Promise.reject(new Error("unavailable")) : Promise.resolve({ data: ledger() }));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("行为数据暂不可用");
    expect(await screen.findByText(/尚无成熟可评价/)).toBeInTheDocument();
    expect(screen.queryByText("提醒效果暂不可用")).not.toBeInTheDocument();
  });
  it("does not expose unknown evidence text or credentials from malformed rows", async () => {
    respond(behavior([process({ supportingEvidence: ["secret-token-https://private.example/webhook"], confirmationRule: "private-internal-rule" })]));
    render(<MonitorUsefulnessPanel />);
    await screen.findByText("持续主动卖压");
    expect(screen.queryByText(/secret-token|private.example|private-internal/)).not.toBeInTheDocument();
  });
  it("rejects malformed behavior rows and missing server clock rather than inventing current state", async () => {
    for (const data of [behavior([null]), behavior([{ ...process(), expiresAtMs: null }]), { ...behavior(), serverTime: null }, { ...behavior(), serverTime: Number.MAX_SAFE_INTEGER }]) {
      axios.get.mockResolvedValue({ data });
      await expect(fetchBehaviorProcesses()).rejects.toThrow();
    }
  });
  it("rejects missing fractional negative or inconsistent result counts rather than zero filling", async () => {
    for (const unknown of [undefined, -1, 0.5]) {
      const data = ledger(); data.summary.unknown = unknown;
      axios.get.mockResolvedValue({ data });
      await expect(fetchTofOutcomes()).rejects.toThrow();
    }
    const data = ledger(); data.summary.delivered = 1;
    axios.get.mockResolvedValue({ data });
    await expect(fetchTofOutcomes()).rejects.toThrow();
  });
  it("rejects malformed outcome rows without turning them into a successful observation", async () => {
    for (const row of [null, { ackAtMs: null, status: "hit", oneSided500: true }, { ackAtMs: Date.now(), status: "hit", oneSided500: false }]) {
      const data = ledger(); data.recent.items = [row];
      axios.get.mockResolvedValue({ data });
      await expect(fetchTofOutcomes()).rejects.toThrow();
    }
  });
  it("treats unfamiliar outcome status as unknown and never trusts fresh as prediction validation", async () => {
    const data = ledger(); data.summary.predictionValidated = true; data.forecastProbability = 100;
    data.recent.items = [{ ackAtMs: Date.now(), status: "forecast_confirmed", oneSided500: true, upwardExcursion: 700 }];
    respond(behavior(), data); render(<MonitorUsefulnessPanel />);
    await screen.findByText("未知");
    expect(screen.queryByText("已观察")).not.toBeInTheDocument();
    expect(screen.queryByText("已观察到")).not.toBeInTheDocument();
    expect(screen.queryByText(/100%|预测已验证|胜率/)).not.toBeInTheDocument();
    expect(screen.getByText(/确认表示规则证据成立，不代表预测已经验证/)).toBeInTheDocument();
  });
});
