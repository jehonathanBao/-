import axios from "axios";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { fetchContractEvents, normalizeContractEvent, normalizeContractWhaleSignal } from "../api/contractWhale.js";
import { normalizeSavedRatingEvidence, volumeRatingGradeText, volumeRatingLabel } from "../api/contractWhaleRatingEvidence.js";
import { savedVolumeRating, volumeRatedSignal } from "./volumeRatingFixtures.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));

describe("volume timeframe rating DTO", () => {
  beforeEach(() => { axios.get.mockReset(); vi.stubEnv("VITE_API_BASE_URL", ""); });

  it("labels S as a volume candidate without changing non-S letters", () => {
    expect(volumeRatingGradeText("S")).toBe("量能评级 S 候选");
    expect(volumeRatingGradeText("A")).toBe("量能评级 A");
    expect(volumeRatingLabel("S")).toContain("S 候选");
    expect(volumeRatingLabel("S")).toContain("4h 候选");
    expect(volumeRatingLabel("B")).toBe("量能评级 B · 15m · 粗估");
  });

  it.each(["C", "B", "A", "S"])("projects the saved %s grade through the network without upgrading from totals", async (grade) => {
    const item = volumeRatedSignal({ grade });
    // All four have identical quantities: the client must project the server decision.
    axios.get.mockResolvedValueOnce({ data: { items: [{ ...item, sourceSignal: volumeRatedSignal({ grade: "S" }) }] } });
    const response = await fetchContractEvents({ symbol: "BTC" });
    expect(response.error).toBeNull();
    expect(response.items).toHaveLength(1);
    const result = response.items[0];
    expect(result.impactGrade).toBe(grade);
    expect(result.finalEvent.impactGrade).toBe(grade);
    expect(result.sourceSignal.impactGrade).toBe(grade);
    expect(result.impactEvidence.volumeRating).toEqual(item.impactEvidence.volumeRating);
    expect(result.signalLabel).toContain("量能评级");
    expect(result.signalLabel).toContain("粗估");
  });

  it("retains nested-only canonical evidence when no top-level snapshot exists", () => {
    const result = normalizeContractEvent({ eventId: "nested-only", symbol: "BTC", sourceSignal: volumeRatedSignal({ grade: "A" }) });
    expect(result.impactGrade).toBe("A");
    expect(result.sourceSignal.impactGrade).toBe("A");
    expect(result.finalEvent.impactEvidence.volumeRating.grade).toBe("A");
  });

  it("uses an explicitly requested ETH symbol when a raw source omits its symbol", () => {
    const item = volumeRatedSignal({ symbol: "ETH", grade: "A" });
    delete item.symbol;
    expect(normalizeContractWhaleSignal(item, "ETH").impactGrade).toBe("A");
    expect(normalizeContractEvent(item, "ETH").impactGrade).toBe("A");
  });

  it("allows only explicit bounded volume evidence fields and at most two distinct windows", () => {
    const evidence = savedVolumeRating();
    evidence.privateMaterial = { token: "do-not-project" };
    evidence.windows[0].rawTrades = [{ token: "do-not-project" }];
    evidence.reasonCodes = ["x".repeat(200), "valid_reason", { token: "do-not-project" }];
    const result = normalizeSavedRatingEvidence({ volumeRating: evidence }).volumeRating;
    expect(result.privateMaterial).toBeUndefined();
    expect(result.windows[0].rawTrades).toBeUndefined();
    expect(result.reasonCodes).toEqual(["valid_reason"]);
    expect(JSON.stringify(result)).not.toContain("do-not-project");
    const tooMany = savedVolumeRating();
    tooMany.windows = Array.from({ length: 3 }, () => tooMany.windows[0]);
    expect(normalizeContractWhaleSignal({ ...volumeRatedSignal(), impactEvidence: { volumeRating: tooMany } }).impactGrade).toBe("UNRATED");
  });

  it.each([
    ["another source", (item) => { item.impactEvidence.volumeRating.sourceEventId = "another-source"; }],
    ["missing source identity", (item) => { delete item.id; delete item.sourceSignalId; }],
    ["future native cutoff", (item) => {
      const volume = item.impactEvidence.volumeRating;
      volume.sourceCutoffMs += 86_400_000; volume.assessedAtMs += 86_400_000;
      volume.windows.forEach((window) => { window.startMs += 86_400_000; window.endMs += 86_400_000; });
    }],
    ["earlier cutoff without merged source", (item) => { item.ts += 86_400_000; }],
    ["inconsistent buy/sell total", (item) => { Object.assign(item.impactEvidence.volumeRating.windows[0], { buyBase: 0, sellBase: 0 }); }],
    ["inconsistent buy/sell net", (item) => { Object.assign(item.impactEvidence.volumeRating.windows[0], { buyBase: 900, sellBase: 2100 }); }],
    ["zero observed seconds", (item) => { item.impactEvidence.volumeRating.windows[0].observedSeconds = 0; }],
    ["coverage just below minimum", (item) => { item.impactEvidence.volumeRating.windows[0].observedSeconds = 239; }],
    ["gap beyond maximum", (item) => { item.impactEvidence.volumeRating.windows[0].maxGapMs = 15_001; }],
    ["negative gap", (item) => { item.impactEvidence.volumeRating.windows[0].maxGapMs = -1; }],
    ["older closed window", (item) => { item.impactEvidence.volumeRating.windows[0].startMs -= 1000; item.impactEvidence.volumeRating.windows[0].endMs -= 1000; }],
    ["unclosed millisecond window", (item) => { item.impactEvidence.volumeRating.windows[0].startMs -= 1; item.impactEvidence.volumeRating.windows[0].endMs -= 1; }],
    ["window after cutoff", (item) => { item.impactEvidence.volumeRating.windows[0].startMs += 1000; item.impactEvidence.volumeRating.windows[0].endMs += 1000; }],
    ["source direction conflict", (item) => { item.direction = "sell"; }],
    ["evidence direction conflict", (item) => { item.impactEvidence.volumeRating.direction = "sell"; }],
  ])("rejects incoherent saved evidence: %s", (_label, mutate) => {
    const item = volumeRatedSignal();
    mutate(item);
    expect(normalizeContractWhaleSignal(item).impactGrade).toBe("UNRATED");
    expect(normalizeContractEvent(item).impactGrade).toBe("UNRATED");
  });

  it("rejects a top-level snapshot from another source in every event projection", () => {
    const item = volumeRatedSignal();
    item.sourceSignal = volumeRatedSignal({ grade: "A" });
    item.impactEvidence.volumeRating.sourceEventId = "unrelated-source";
    const result = normalizeContractEvent(item);
    expect(result.impactGrade).toBe("UNRATED");
    expect(result.finalEvent.impactGrade).toBe("UNRATED");
    expect(result.sourceSignal.impactGrade).toBe("UNRATED");
  });

  it("uses nested raw identity and timestamp instead of a lifecycle display id or time", () => {
    const source = volumeRatedSignal();
    const item = { ...source, id: "lifecycle-id", eventId: "lifecycle-id", ts: source.ts + 30_000,
      sourceSignal: source, sourceSignalId: source.id };
    expect(normalizeContractEvent(item).impactGrade).toBe("B");
    item.impactEvidence = { volumeRating: { ...source.impactEvidence.volumeRating, sourceCutoffMs: source.ts + 2 } };
    expect(normalizeContractEvent(item).impactGrade).toBe("UNRATED");
    item.impactEvidence = source.impactEvidence;
    item.sourceSignalId = "another-source";
    expect(normalizeContractEvent(item).impactGrade).toBe("UNRATED");
  });

  it("retains the nested raw identity when a lifecycle projection omits sourceSignalId", () => {
    const source = volumeRatedSignal();
    const item = { ...source, id: "lifecycle-id", eventId: "lifecycle-id", ts: source.ts + 30_000, sourceSignal: source };
    delete item.sourceSignalId;
    const result = normalizeContractEvent(item);
    expect(result.impactGrade).toBe("B");
    expect(result.sourceSignal.id).toBe("volume-source");
    expect(result.sourceSignalId).toBe("volume-source");
    expect(normalizeContractEvent(result).impactGrade).toBe("B");
  });

  it("rejects nested source symbol conflicts hidden by top-level display fields", () => {
    const item = volumeRatedSignal();
    item.sourceSignal = volumeRatedSignal({ symbol: "ETH" });
    expect(normalizeContractEvent(item).impactGrade).toBe("UNRATED");
  });

  it("accepts a native non-second-aligned cutoff with exactly closed second windows", () => {
    const item = volumeRatedSignal();
    item.ts += 567; item.impactEvidence.volumeRating.sourceCutoffMs += 567;
    expect(normalizeContractWhaleSignal(item).impactGrade).toBe("B");
  });

  it("accepts retained source decisions on coherent merged display snapshots", () => {
    const item = volumeRatedSignal();
    item.ts += 30_000; item.mergedFrom = ["later-source"];
    expect(normalizeContractWhaleSignal(item).impactGrade).toBe("B");
    const event = { ...item, id: "lifecycle-id", eventId: "lifecycle-id", sourceSignalId: "volume-source" };
    expect(normalizeContractEvent(event).impactGrade).toBe("B");
  });

  it("accepts the coverage and gap boundary with a legitimately unavailable secondary window", () => {
    const item = volumeRatedSignal();
    const selected = item.impactEvidence.volumeRating.windows[0];
    selected.observedSeconds = 240; selected.maxGapMs = 15_000;
    item.impactEvidence.volumeRating.windows.push({ ...selected, windowSec: 900,
      startMs: selected.endMs - 900_000, observedSeconds: 300, maxGapMs: 600_000,
      expectedSeconds: 900, grade: null, status: "unavailable",
      reasonCodes: ["volume_window_coverage_below_minimum", "volume_window_gap_exceeds_limit"] });
    expect(normalizeContractWhaleSignal(item).impactGrade).toBe("B");
  });

  it("allows floating-point aggregation tolerance without calculating a new grade", () => {
    const item = volumeRatedSignal({ grade: "C" });
    item.impactEvidence.volumeRating.windows[0].buyBase += 1e-10;
    expect(normalizeContractWhaleSignal(item).impactGrade).toBe("C");
  });

  it("removes arbitrary outer and nested new-policy keys while retaining known legacy diagnostics", () => {
    const item = volumeRatedSignal();
    Object.assign(item.impactEvidence, { rawSigner: "do-not-project", dataQuality: 90,
      peakWindowVolumeBtc: 3000, confidenceScore: 80,
      baselineContext: { windowSec: 300, requiredSamples: 10, policyVersion: "baseline_v1", rawSigner: "do-not-project" },
      materialityPolicy: { symbol: "BTC", policyVersion: "symbol_materiality_v1", bMinEventNotionalUsd: 100, rawSigner: "do-not-project" } });
    const evidence = normalizeContractWhaleSignal(item).impactEvidence;
    expect(evidence).toMatchObject({ dataQuality: 90, peakWindowVolumeBtc: 3000, confidenceScore: 80,
      baselineContext: { windowSec: 300, requiredSamples: 10 }, materialityPolicy: { symbol: "BTC", bMinEventNotionalUsd: 100 } });
    expect(JSON.stringify(evidence)).not.toContain("do-not-project");
    const missing = { ...item, impactEvidence: { rawSigner: "do-not-project" } };
    expect(JSON.stringify(normalizeContractWhaleSignal(missing).impactEvidence)).not.toContain("do-not-project");
    const legacy = normalizeSavedRatingEvidence({ legacyDiagnostic: "kept", baselineContext: { customLegacyField: 2 } });
    expect(legacy.legacyDiagnostic).toBe("kept");
    expect(legacy.baselineContext.customLegacyField).toBe(2);
  });

  it("keeps legacy flattened context behavior for nested sources", () => {
    const result = normalizeContractEvent({ id: "projection", eventId: "event", symbol: "BTC", direction: "buy",
      oiContext: "long_building", impactGradeVersion: "cwm_impact_v3_5", impactGrade: "B",
      impactGradeState: "confirmed", assessmentStatus: "graded",
      sourceSignal: { id: "raw", ts: 1_791_234_000_000, direction: "sell" } });
    expect(result.sourceSignal.direction).toBe("buy");
    expect(result.sourceSignal.oiContext).toBe("long_building");
  });

  it("fails closed for unknown volume evidence attached to a legacy grade version", () => {
    const item = volumeRatedSignal();
    item.impactGradeVersion = "cwm_impact_v3_5";
    item.impactEvidence.volumeRating.policyVersion = "unknown_volume_policy";
    expect(normalizeContractWhaleSignal(item).impactGrade).toBe("UNRATED");
  });

  it.each([
    ["unknown policy", (item) => { item.impactEvidence.volumeRating.policyVersion = "future_volume_policy"; }],
    ["unknown version", (item) => { item.impactGradeVersion = "cwm_impact_v3_5_volume_timeframe_v2"; }],
    ["missing evidence", (item) => { delete item.impactEvidence.volumeRating; }],
    ["nonfinite total", (item) => { item.impactEvidence.volumeRating.totalVolumeBase = Infinity; }],
    ["coerced amount", (item) => { item.impactEvidence.volumeRating.absNetVolumeBase = "1200"; }],
    ["wrong symbol", (item) => { item.impactEvidence.volumeRating.symbol = "ETH"; }],
    ["wrong window", (item) => { item.impactEvidence.volumeRating.selectedWindowSec = 5; }],
    ["wrong quantity basis", (item) => { item.impactEvidence.volumeRating.quantityBasis = "unknown_market_total"; }],
    ["unknown window status", (item) => { item.impactEvidence.volumeRating.windows[0].status = "assumed"; }],
    ["malformed secondary window", (item) => { item.impactEvidence.volumeRating.windows.push({ ...item.impactEvidence.volumeRating.windows[0], windowSec: 5 }); }],
    ["coerced window volume", (item) => { item.impactEvidence.volumeRating.windows[0].buyBase = true; }],
    ["wrong timeframe", (item) => { item.impactEvidence.volumeRating.referenceTimeframe = "4h"; }],
    ["inconsistent grade", (item) => { item.impactEvidence.volumeRating.grade = "S"; }],
    ["missing S candidate", (item) => { item.impactGrade = "S"; item.impactEvidence.volumeRating = savedVolumeRating({ grade: "S" }); item.impactEvidence.volumeRating.isCandidate = false; }],
    ["oversized source id", (item) => { item.impactEvidence.volumeRating.sourceEventId = "x".repeat(1_000); }],
  ])("fails closed for %s and preserves behavior diagnostics", (_label, mutate) => {
    const item = volumeRatedSignal();
    item.impactEvidence.behaviorRating = { policyVersion: "btc_behavior_grade_v1", behavior: "persistent_buy_pressure", marketImpactGrade: "S" };
    mutate(item);
    const result = normalizeContractWhaleSignal(item);
    expect(result.impactGrade).toBe("UNRATED");
    expect(result.signalLabel).toContain("量能未评级");
    expect(result.impactEvidence.behaviorRating.marketImpactGrade).toBe("S");
  });

  it("keeps UNRATED reasons, null quantities and valid zero windows distinct", () => {
    const item = volumeRatedSignal({ grade: null });
    Object.assign(item.impactEvidence.volumeRating.windows[0], { buyBase: 0, sellBase: 0, totalBase: 0, netBase: 0, observedSeconds: 0 });
    const result = normalizeContractWhaleSignal(item);
    expect(result.impactGrade).toBe("UNRATED");
    expect(result.impactEvidence.volumeRating.totalVolumeBase).toBeNull();
    expect(result.impactEvidence.volumeRating.windows[0].totalBase).toBe(0);
    expect(result.impactEvidence.volumeRating.reasonCodes).toEqual(["volume_below_minimum_reference_quantity"]);
  });
});
