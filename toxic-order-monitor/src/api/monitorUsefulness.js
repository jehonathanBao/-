import axios from "axios";

function base(data) {
  if (!data || typeof data !== "object" || Array.isArray(data) || data.readOnly !== true || data.executionEnabled !== false) throw new Error("unavailable");
  return data;
}
function strings(value) { return Array.isArray(value) ? value.filter(x => typeof x === "string").slice(0, 8) : []; }
function number(value) { return typeof value === "number" && Number.isFinite(value) ? value : null; }
function count(value) { return Number.isSafeInteger(value) && value >= 0 ? value : null; }
function timestamp(value) { return Number.isSafeInteger(value) && value > 0 && Number.isFinite(new Date(value).getTime()) ? value : null; }
function nonnegative(value) { return number(value) !== null && value >= 0 ? value : null; }
const DIRECTIONS = new Set(["bullish", "bearish", "neutral", "unknown"]);
const STAGES = new Set(["observed", "observe", "waiting", "awaiting_confirmation", "confirmed", "strengthened", "reversed", "invalidated", "expired", "expired_unconfirmed", "no_trade"]);
const EXECUTION_VERSION = "cwm_execution_process_v2";
const RAW_EXECUTION_VERSION = "raw_execution_observer_v1";
const RAW_STATUSES = new Set(["observed", "warming_up", "no_raw_flow", "partial_raw_flow", "no_candidate", "stale", "unavailable"]);
const RAW_STAGES = new Set(["observed", "waiting", "confirmed", "strengthened", "invalidated", "expired"]);
const RAW_SIDES = new Set(["buy", "sell", "unknown"]);
const RAW_DIRECTIONS = new Set(["bullish", "bearish", "unknown"]);
const fraction = value => number(value) !== null && value >= 0 && value <= 1 ? value : null;
const HUNTER_STAGES = new Set(["observed", "waiting", "confirmed", "strengthened", "invalidated", "expired", "unknown"]);
const PRICE_STATUSES = new Set(["accepted", "observe", "unknown", "invalidated", "source_unconfirmed", "source_expired", "not_observed"]);
const object = value => value !== null && typeof value === "object" && !Array.isArray(value);
const identifier = value => typeof value === "string" && value.length > 0 && value.length <= 512;
const CONTINUITY_RESET_CODES = new Set([
  "continuity_reset:venue_connection_reset", "continuity_reset:late_beyond_reorder_watermark",
  "continuity_reset:joint_late_after_sealed_prefix", "continuity_reset:joint_reorder_buffer_overflow",
]);
const reasonCodes = value => Array.isArray(value) ? value.filter(code => typeof code === "string"
  && (CONTINUITY_RESET_CODES.has(code) || code.length > 0 && code.length <= 120 && !/[^a-z0-9_]/.test(code))).slice(0, 8) : [];
const exceedsConservedAmount = (value, upper) => value > upper + Math.max(0.01, Math.abs(upper) * 1e-9);

// Optional public observation blocks are isolated from the established V1/V2 path.
function hunterCasesProjection(raw, serverTime) {
  if (!object(raw) || raw.version !== "anonymous_behavior_hunter_v1" || raw.available !== true
      || raw.readOnly !== true || raw.analysisOnly !== true || raw.executionEnabled !== false || raw.forecastShadowOnly !== true
      || !timestamp(raw.asOfMs) || raw.asOfMs > serverTime || !Array.isArray(raw.items)) return null;
  const items = [];
  for (const row of raw.items.slice(0, 6)) {
    if (!object(row) || !identifier(row.caseId) || !identifier(row.sourceEventId)
        || !["cwm_execution_process_v2", "cwm_behavior_process_v1"].includes(row.behaviorVersion)
        || typeof row.behavior !== "string" || !/^[a-z_]{1,80}$/.test(row.behavior)
        || !HUNTER_STAGES.has(row.stage) || !RAW_DIRECTIONS.has(row.direction) || !PRICE_STATUSES.has(row.priceValidationStatus)
        || !timestamp(row.firstSeenAtMs) || !timestamp(row.lastSeenAtMs) || !timestamp(row.sourceAtMs) || !timestamp(row.expiresAtMs)
        || row.firstSeenAtMs > row.lastSeenAtMs || row.lastSeenAtMs > raw.asOfMs || row.sourceAtMs > row.lastSeenAtMs
        || row.expiresAtMs <= row.firstSeenAtMs || !Array.isArray(row.transitions)) return null;
    const validatedAt = timestamp(row.priceValidatedAtMs), validUntil = timestamp(row.priceValidUntilMs);
    if ((row.priceValidatedAtMs !== null && validatedAt === null) || (row.priceValidUntilMs !== null && validUntil === null)
        || (validatedAt !== null && validatedAt > serverTime)) return null;
    const transitions = [];
    for (const step of row.transitions.slice(-8)) {
      const previous = transitions.at(-1);
      if (!object(step) || count(step.seq) === null || step.seq === 0 || !timestamp(step.observedAtMs) || !timestamp(step.sourceAtMs)
          || step.observedAtMs < row.firstSeenAtMs || step.observedAtMs > raw.asOfMs || step.sourceAtMs > step.observedAtMs
          || !identifier(step.sourceEventId) || (step.fromStage !== null && !HUNTER_STAGES.has(step.fromStage))
          || !HUNTER_STAGES.has(step.stage) || !RAW_DIRECTIONS.has(step.direction) || !PRICE_STATUSES.has(step.priceValidationStatus)
          || (step.previousResidenceMs !== null && nonnegative(step.previousResidenceMs) === null)
          || (previous && (step.seq <= previous.seq || step.observedAtMs < previous.observedAtMs || step.fromStage !== previous.stage))) return null;
      transitions.push({ seq: step.seq, observedAtMs: step.observedAtMs, sourceAtMs: step.sourceAtMs, sourceEventId: step.sourceEventId,
        fromStage: step.fromStage, stage: step.stage, direction: step.direction, priceValidationStatus: step.priceValidationStatus,
        previousResidenceMs: step.previousResidenceMs, reasons: reasonCodes(step.reasons) });
    }
    items.push({ caseId: row.caseId, behaviorVersion: row.behaviorVersion, behavior: row.behavior,
      firstSeenAtMs: row.firstSeenAtMs, lastSeenAtMs: row.lastSeenAtMs, sourceAtMs: row.sourceAtMs, sourceEventId: row.sourceEventId,
      stage: row.stage, direction: row.direction, priceValidationStatus: row.priceValidationStatus,
      priceValidatedAtMs: validatedAt, priceValidUntilMs: validUntil, expiresAtMs: row.expiresAtMs,
      reasons: reasonCodes(row.reasons), transitions });
  }
  return { version: raw.version, available: true, asOfMs: raw.asOfMs, items,
    readOnly: true, analysisOnly: true, executionEnabled: false, forecastShadowOnly: true };
}

function passiveDiscoveryProjection(raw, serverTime) {
  if (!object(raw) || raw.version !== "passive_discovery_observer_v1" || raw.available !== true
      || !["fresh", "stale", "warming_up", "unavailable"].includes(raw.status) || !Array.isArray(raw.items)) return null;
  const observedAt = timestamp(raw.observedAtMs), closedAt = timestamp(raw.closedWindowEndMs);
  if ((raw.observedAtMs !== null && observedAt === null) || (raw.closedWindowEndMs !== null && closedAt === null)
      || (observedAt !== null && observedAt > serverTime) || (closedAt !== null && (observedAt === null || closedAt > observedAt))
      || ((observedAt === null || closedAt === null) && !["warming_up", "unavailable"].includes(raw.status))) return null;
  const items = [];
  for (const row of raw.items.slice(0, 4)) {
    if (!object(row) || row.version !== "binance_passive_side_v3" || !["supported", "insufficient_evidence"].includes(row.status)
        || !["buy", "sell"].includes(row.side) || ![60, 300].includes(row.windowSec) || !timestamp(row.assessedAtMs)
        || closedAt === null || row.assessedAtMs !== closedAt - 1 || fraction(row.coverage) === null
        || row.coverageSemantics !== "activity_slot_coverage_not_feed_completeness" || count(row.independentBins) === null
        || nonnegative(row.matchedNotionalUsd) === null || nonnegative(row.replenishedNotionalUsd) === null
        || exceedsConservedAmount(row.replenishedNotionalUsd, row.matchedNotionalUsd)) return null;
    const reasons = reasonCodes(row.reasons), d = row.discovery;
    let measuredBasis = false;
    if (d != null) {
      if (!object(d) || d.semantics !== "side_specific_refill_not_global_taker_dominance"
          || nonnegative(d.pairedSideNormalNotionalUsd) === null || nonnegative(d.pairedTotalNormalNotionalUsd) === null
          || exceedsConservedAmount(d.pairedSideNormalNotionalUsd, d.pairedTotalNormalNotionalUsd)
          || exceedsConservedAmount(row.matchedNotionalUsd, d.pairedSideNormalNotionalUsd)
          || fraction(d.takerSideShare) === null || count(d.coveredDurationMs) === null || d.coveredDurationMs > row.windowSec * 1000
          || count(d.firstIntervalStartMs) === null || count(d.lastIntervalEndMs) === null) return null;
      if (row.coverage > 0 && (!timestamp(d.firstIntervalStartMs) || !timestamp(d.lastIntervalEndMs)
          || d.firstIntervalStartMs < row.assessedAtMs - row.windowSec * 1000 || d.lastIntervalEndMs > row.assessedAtMs
          || d.lastIntervalEndMs <= d.firstIntervalStartMs || d.coveredDurationMs === 0
          || d.coveredDurationMs > d.lastIntervalEndMs - d.firstIntervalStartMs
          || Math.abs(d.coveredDurationMs / (row.windowSec * 1000) - row.coverage) > 1e-6)) return null;
      const observedShare = d.pairedTotalNormalNotionalUsd > 0 ? d.pairedSideNormalNotionalUsd / d.pairedTotalNormalNotionalUsd : 0;
      if (Math.abs(observedShare - d.takerSideShare) > 1e-6) return null;
      measuredBasis = row.coverage > 0
        && reasons.includes("visible_normal_quantity_transaction_clock") && reasons.includes("side_specific_refill_not_global_taker_dominance");
    }
    if (row.status === "supported" && (!measuredBasis || row.coverage < 0.9 || row.independentBins < 3
        || row.independentBins > row.windowSec / 10 + 1 || row.matchedNotionalUsd < 1_000_000
        || row.replenishedNotionalUsd < row.matchedNotionalUsd * 0.25
        || d.lastIntervalEndMs - d.firstIntervalStartMs < 20_000 || row.assessedAtMs - d.lastIntervalEndMs > 250)) return null;
    items.push({ version: row.version, status: row.status, side: row.side, windowSec: row.windowSec,
      assessedAtMs: row.assessedAtMs, coverage: row.coverage, coverageSemantics: row.coverageSemantics,
      independentBins: row.independentBins, matchedNotionalUsd: measuredBasis ? row.matchedNotionalUsd : null,
      replenishedNotionalUsd: measuredBasis ? row.replenishedNotionalUsd : null, measuredBasis,
      pairedSideNormalNotionalUsd: measuredBasis ? d.pairedSideNormalNotionalUsd : null,
      takerSideShare: measuredBasis ? d.takerSideShare : null, reasons });
  }
  return { version: raw.version, available: true, observedAtMs: observedAt, closedWindowEndMs: closedAt, status: raw.status, items };
}

// This optional observer must fail independently from existing behavior evidence.
function rawExecutionProjection(raw, serverTime) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw) || raw.version !== RAW_EXECUTION_VERSION
      || raw.available !== true || !RAW_STATUSES.has(raw.status) || raw.status === "unavailable"
      || count(raw.inputBuckets) === null || raw.inputBuckets > 60 || count(raw.sourceCount) === null || !Array.isArray(raw.items)) return null;
  if (raw.status === "partial_raw_flow" && (raw.inputBuckets < 1 || raw.inputBuckets >= 54)) return null;
  const scanAt = timestamp(raw.lastScanAtMs), closedAt = timestamp(raw.closedWindowEndMs);
  if ((raw.lastScanAtMs != null && scanAt === null) || (raw.closedWindowEndMs != null && closedAt === null)) return null;
  if ((scanAt === null || closedAt === null) && !["warming_up", "no_raw_flow"].includes(raw.status)) return null;
  if ((scanAt !== null && scanAt > serverTime + 5000) || (closedAt !== null && (scanAt === null || closedAt > scanAt))) return null;
  const items = [];
  for (const row of raw.items.slice(0, 6)) {
    if (!row || typeof row !== "object" || Array.isArray(row) || typeof row.sourceEventId !== "string"
        || !row.sourceEventId || row.sourceEventId.length > 512 || !timestamp(row.observedAtMs)
        || !timestamp(row.sourceAtMs) || !timestamp(row.expiresAtMs) || row.observedAtMs > serverTime + 5000
        || scanAt === null || row.sourceAtMs > scanAt || count(row.windowSec) === null || row.windowSec === 0
        || nonnegative(row.totalVolumeBtc) === null || number(row.netVolumeBtc) === null
        || Math.abs(row.netVolumeBtc) > row.totalVolumeBtc || fraction(row.netParticipation) === null
        || fraction(row.alignedBinFraction) === null || fraction(row.anomalyPercentile) === null
        || fraction(row.coverage) === null || count(row.baselineBins) === null
        || (row.priceMovePct !== null && number(row.priceMovePct) === null)
        || !RAW_SIDES.has(row.pressureSide) || !RAW_STAGES.has(row.stage) || !RAW_DIRECTIONS.has(row.validatedDirection)
        || typeof row.sourceAdmitted !== "boolean" || typeof row.sourceQualified !== "boolean" || typeof row.priceAccepted !== "boolean"
        || !RAW_SIDES.has(row.passiveSide) || !["supported", "insufficient_evidence"].includes(row.passiveStatus)
        || !["visible_normal_quantity_transaction_clock", "unavailable"].includes(row.passiveSourceBasis)) return null;
    const passiveAvailable = row.passiveSourceBasis === "visible_normal_quantity_transaction_clock";
    const matched = nonnegative(row.matchedNotionalUsd), replenished = nonnegative(row.replenishedNotionalUsd);
    if (row.passiveStatus === "supported" && (!passiveAvailable || matched === null || replenished === null || row.passiveSide === "unknown")) return null;
    const validatedAt = timestamp(row.priceValidatedAtMs), validUntil = timestamp(row.priceValidUntilMs);
    items.push({ sourceEventId: row.sourceEventId, observedAtMs: row.observedAtMs, sourceAtMs: row.sourceAtMs,
      windowSec: row.windowSec, totalVolumeBtc: row.totalVolumeBtc, netVolumeBtc: row.netVolumeBtc,
      netParticipation: row.netParticipation, alignedBinFraction: row.alignedBinFraction, anomalyPercentile: row.anomalyPercentile,
      coverage: row.coverage, baselineBins: row.baselineBins, pressureSide: row.pressureSide, priceMovePct: row.priceMovePct,
      sourceAdmitted: row.sourceAdmitted, sourceQualified: row.sourceQualified, priceAccepted: row.priceAccepted,
      stage: row.stage, validatedDirection: row.validatedDirection, expiresAtMs: row.expiresAtMs,
      priceValidatedAtMs: validatedAt !== null && validatedAt <= serverTime ? validatedAt : null,
      priceValidUntilMs: validUntil,
      reasons: Array.isArray(row.reasons) ? row.reasons.filter(code => typeof code === "string" && /^[a-z0-9_]{1,120}$/.test(code)).slice(0, 8) : [],
      passiveSide: row.passiveSide, passiveStatus: row.passiveStatus,
      matchedNotionalUsd: passiveAvailable ? matched : null, replenishedNotionalUsd: passiveAvailable ? replenished : null,
      passiveSourceBasis: row.passiveSourceBasis });
  }
  return { version: RAW_EXECUTION_VERSION, available: true, status: raw.status, lastScanAtMs: scanAt,
    closedWindowEndMs: closedAt, inputBuckets: raw.inputBuckets, sourceCount: raw.sourceCount, items };
}

function evaluationSummary(value) {
  if (value == null) return null;
  base(value);
  if (!["cwm_observation_path_v1","cwm_observation_path_v2"].includes(value.evaluationVersion) || value.referenceSource !== "monitor_btc_composite_mid"
      || count(value.anchors) === null || !Array.isArray(value.groups)) throw new Error("unavailable");
  return { evaluationVersion:value.evaluationVersion, anchors: value.anchors, groups: value.groups.slice(0, 48).map(row => {
    const keys = ["total", "complete", "pending", "unknown", "directionalEvaluable", "observed500"];
    if (!row || !["detected", "confirmed", "delivered", "control"].includes(row.phase)
        || ![60, 300, 900].includes(row.horizonSec) || typeof row.behaviorVersion !== "string"
        || keys.some(k => count(row[k]) === null) || row.total !== row.complete + row.pending + row.unknown
        || row.directionalEvaluable > row.complete || row.observed500 > row.complete) throw new Error("unavailable");
    return Object.fromEntries(["behaviorVersion", "phase", "horizonSec", ...keys].map(k => [k, row[k]]));
  }) };
}

function behaviorRow(row, serverTime) {
  if (!row || typeof row !== "object" || Array.isArray(row) || row.executionEnabled === true
      || typeof row.processId !== "string" || !row.processId || row.processId.length > 512
      || !timestamp(row.lastObservedAtMs) || !timestamp(row.expiresAtMs)
      || row.expiresAtMs <= row.lastObservedAtMs || row.lastObservedAtMs > serverTime + 5000) throw new Error("unavailable");
  return {
    processId: row.processId, behavior: typeof row.behavior === "string" ? row.behavior : "unclear_public_flow",
    state: STAGES.has(row.state) ? row.state : "unknown", directionBias: DIRECTIONS.has(row.directionBias) ? row.directionBias : "unknown",
    independentWindows: count(row.independentWindows), lastObservedAtMs: row.lastObservedAtMs, expiresAtMs: row.expiresAtMs,
    supportingEvidence: strings(row.supportingEvidence), contradictingEvidence: strings(row.contradictingEvidence), missingEvidence: strings(row.missingEvidence),
    confirmationRule: typeof row.confirmationRule === "string" ? row.confirmationRule.slice(0, 240) : "",
    invalidationRule: typeof row.invalidationRule === "string" ? row.invalidationRule.slice(0, 240) : "",
    invalidationReferencePriceUsd: nonnegative(row.invalidationReferencePriceUsd),
    behaviorGrade: row.behaviorRating?.policyVersion === "btc_behavior_grade_v1"
      && typeof row.behaviorGradeVersion === "string" && row.behaviorGradeVersion.endsWith("_btc_behavior_v1")
      && ["C", "B", "A", "S"].includes(row.behaviorGrade) ? row.behaviorGrade : null,
  };
}

function executionRow(row, serverTime) {
  if (row?.behaviorVersion !== EXECUTION_VERSION || row.readOnly !== true || row.analysisOnly !== true
      || row.executionEnabled !== false || row.forecastShadowOnly !== true) throw new Error("unavailable");
  const value = behaviorRow(row, serverTime);
  const v = row.marketValidation;
  if (!v || v.priceSource !== "monitor_btc_composite_mid" || v.coverageSemantics !== "activity_slot_coverage_not_feed_completeness"
      || v.forecastSemantics !== "shadow_unvalidated_no_calibrated_probability" || number(v.pathCoverage) === null
      || v.pathCoverage < 0 || v.pathCoverage > 1 || count(v.closedSamples) === null) throw new Error("unavailable");
  const validatedAt=timestamp(v.validatedAtMs),priceAt=timestamp(v.latestPriceAtMs),validUntil=timestamp(v.validUntilMs);
  const accepted = v.status === "accepted" && DIRECTIONS.has(v.currentDirection) && v.currentDirection === row.directionBias
    && validatedAt !== null && priceAt !== null && validUntil !== null && validatedAt<=serverTime
    && priceAt<=validatedAt && validatedAt-priceAt<=30000 && validUntil>serverTime;
  return {...value, isExecution: true, behaviorGrade: null, directionBias: accepted ? v.currentDirection : "unknown",
    validationStatus: accepted ? "accepted" : v.status === "invalidated" ? "invalidated" : "unknown",
    priorLowUsd: nonnegative(v.priorLowUsd), priorHighUsd: nonnegative(v.priorHighUsd),
    boundaryFrozenAtMs: timestamp(v.boundaryFrozenAtMs), pathCoverage: v.pathCoverage,
    validationExpiresAtMs:accepted ? Math.min(validUntil,priceAt+30000,validatedAt+30000) : null,
  };
}

function diagnosticProjection(data) {
  const raw=data.diagnostics?.available === true ? data.diagnostics : null;
  const quality=raw?.priceQualityLast15m || {};
  const safeCounts=value => Object.fromEntries(Object.entries(value || {}).filter(([k,v]) => /^[a-z_]{1,80}$/.test(k) && count(v)!==null));
  const codes=value => Array.isArray(value) ? value.filter(v=>typeof v==="string" && /^[a-z0-9_]{1,120}$/.test(v)).slice(0,20) : [];
  const decisions=new Set(["candidate","rejected","suppressed","confirmed","invalidated","expired"]);
  return {diagnostics:raw ? {available:true,candidates:count(raw.candidates),decisions:count(raw.decisions),
    decisionCounts:safeCounts(raw.decisionCounts),reasonCounts:safeCounts(raw.reasonCounts),
    priceQualityLast15m:{sampleCount:count(quality.sampleCount),coverage:number(quality.coverage)!==null && quality.coverage>=0 && quality.coverage<=1 ? quality.coverage : null,
      maxGapMs:nonnegative(quality.maxGapMs),complete:quality.complete===true}} : null,
    candidateAudit:(Array.isArray(data.candidateAudit)?data.candidateAudit:[]).slice(0,20).map(row=>({
      asOfMs:timestamp(row.asOfMs),behavior:typeof row.behavior==="string" && /^[a-z_]{1,80}$/.test(row.behavior)?row.behavior:"unclear_public_flow",
      direction:DIRECTIONS.has(row.direction)?row.direction:"unknown",decision:decisions.has(row.decision)?row.decision:"suppressed",reasons:codes(row.reasons)})),
    sampling:data.sampling ? Object.fromEntries(Object.entries({pending:"pendingObservations",droppedOverflow:"droppedOverflowObservations",writeTimeouts:"writeTimeouts",missing:"missingSnapshotSlots",rejectedInvalid:"rejectedInvalidObservations"}).map(([key,source])=>[key,count(data.sampling[source] ?? data.sampling[key])])) : null};
}

export async function fetchBehaviorProcesses(signal) {
  const requestedAtMs = Date.now();
  const data = base((await axios.get("/api/contract-whale/behavior-process", { params: { symbol: "BTC" }, signal, timeout: 8000 })).data);
  if (data.symbol !== "BTC" || !Array.isArray(data.items) || data.dataState !== "fresh" || !timestamp(data.serverTime)) throw new Error("unavailable");
  const hasExecution = Object.hasOwn(data, "executionProcesses");
  if (hasExecution && (data.executionVersion !== EXECUTION_VERSION || !Array.isArray(data.executionProcesses))) throw new Error("unavailable");
  const items = hasExecution ? data.executionProcesses.map(row => executionRow(row, data.serverTime)) : data.items.map(row => behaviorRow(row, data.serverTime));
  const historicalSummary=Object.hasOwn(data,"historicalSummaryState") ? {
    state:["fresh","warming_up","stale","unavailable"].includes(data.historicalSummaryState) ? data.historicalSummaryState : "unavailable",
    asOfMs:timestamp(data.historicalSummaryAsOfMs),expiresAtMs:timestamp(data.historicalSummaryExpiresAtMs),
  } : null;
  const historyUsable=!historicalSummary || (historicalSummary.state==="fresh" && historicalSummary.asOfMs && historicalSummary.asOfMs<=data.serverTime && historicalSummary.expiresAtMs>data.serverTime);
  if (historicalSummary?.state==="fresh" && !historyUsable) historicalSummary.state="unavailable";
  return { serverTime: data.serverTime, requestedAtMs, receivedAtMs: Date.now(), isExecution: hasExecution,
    historicalSummary,evaluation: historyUsable ? evaluationSummary(data.evaluationSummary) : null,
    items: items.slice(0, 6), ...diagnosticProjection(historyUsable ? data : {...data,diagnostics:null}),
    rawExecutionObserver: rawExecutionProjection(data.rawExecutionObserver, data.serverTime),
    hunterCases: hunterCasesProjection(data.hunterCases, data.serverTime),
    passiveDiscovery: passiveDiscoveryProjection(data.passiveDiscovery, data.serverTime) };
}

export async function fetchTofOutcomes(signal) {
  const data = base((await axios.get("/api/toxicity/tof-outcomes", { params: { limit: 6, offset: 0 }, signal, timeout: 8000 })).data);
  if (data.dataState !== "fresh" || !data.summary || !Array.isArray(data.recent?.items)) throw new Error("unavailable");
  const summary = Object.fromEntries(["delivered", "pending", "maturedEvaluable", "observedTargetHits", "observedTargetNotReached", "unknown"].map(k => [k, count(data.summary[k])]));
  if (Object.values(summary).some(v => v === null)
      || summary.maturedEvaluable !== summary.observedTargetHits + summary.observedTargetNotReached
      || summary.delivered !== summary.pending + summary.maturedEvaluable + summary.unknown) throw new Error("unavailable");
  return { summary, items: data.recent.items.slice(0, 6).map(row => {
    if (!row || typeof row !== "object" || Array.isArray(row) || !timestamp(row.ackAtMs)) throw new Error("unavailable");
    const status = ["pending", "hit", "not_observed", "unknown"].includes(row.status) ? row.status : "unknown";
    if ((status === "hit" && row.oneSided500 !== true) || (status === "not_observed" && row.oneSided500 !== false)) throw new Error("unavailable");
    const evaluated = status === "hit" || status === "not_observed";
    return { ackAtMs: timestamp(row.ackAtMs), status,
      oneSided500: evaluated && typeof row.oneSided500 === "boolean" ? row.oneSided500 : null,
      upwardExcursion: evaluated ? nonnegative(row.upwardExcursion) : null,
      downwardExcursion: evaluated ? nonnegative(row.downwardExcursion) : null, pathRange: evaluated ? nonnegative(row.pathRange) : null,
    };
  }) };
}
