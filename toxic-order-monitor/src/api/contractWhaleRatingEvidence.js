// Saved assessment evidence is diagnostic only. Never derive canonical grades
// or substitute current configuration for missing historical inputs here.
const record = (value) => value && typeof value === "object" && !Array.isArray(value) ? value : null;
const finite = (value) => typeof value === "number" && Number.isFinite(value) ? value : null;
const bool = (value) => typeof value === "boolean" ? value : null;
const text = (value) => typeof value === "string" && value.trim() ? value : null;
const list = (value) => Array.isArray(value) ? value : [];
const strings = (value) => list(value).filter((entry) => typeof entry === "string");
const grade = (value) => ["B", "A", "S", "C"].includes(value) ? value : null;
const numericFields = (value, keys) => Object.fromEntries(keys.map((key) => [key, finite(value[key])]));

export const VOLUME_RATING_POLICY = "volume_timeframe_grade_v1";
const VOLUME_QUANTITY_BASIS = "observed_binance_perp_aggregate_base_not_proven_full_market_capture";
const VOLUME_TIMEFRAMES = { C: "1m-5m", B: "15m", A: "1h", S: "4h" };
const boundedText = (value, max = 128) => typeof value === "string" && value.trim() && value.length <= max ? value : null;
const nonnegative = (value) => finite(value) !== null && value >= 0 ? value : null;
const integer = (value) => Number.isSafeInteger(value) && value >= 0 ? value : null;
const windowSeconds = (value) => [300, 900].includes(value) ? value : null;
const reasonCodes = (value) => list(value).slice(0, 24).filter((entry) => typeof entry === "string" && /^[a-z0-9_:-]{1,100}$/.test(entry));

function normalizeVolumeWindow(value) {
  const item = record(value);
  if (!item || !windowSeconds(item.windowSec)) return null;
  return {
    windowSec: item.windowSec, startMs: integer(item.startMs), endMs: integer(item.endMs),
    buyBase: nonnegative(item.buyBase), sellBase: nonnegative(item.sellBase),
    totalBase: nonnegative(item.totalBase), netBase: finite(item.netBase),
    observedSeconds: integer(item.observedSeconds), expectedSeconds: integer(item.expectedSeconds),
    maxGapMs: integer(item.maxGapMs), grade: grade(item.grade),
    status: ["graded", "unavailable", "unrated"].includes(item.status) ? item.status : null,
    reasonCodes: reasonCodes(item.reasonCodes),
  };
}

export function normalizeVolumeRatingEvidence(value) {
  const item = record(value);
  if (!item || item.policyVersion !== VOLUME_RATING_POLICY) return null;
  // Reject an oversized/duplicated window envelope rather than silently selecting a
  // client-side winner. The server owns the selected window and the grade.
  const windows = list(item.windows);
  if (windows.length > 2 || new Set(windows.map((entry) => entry?.windowSec)).size !== windows.length) return null;
  const normalizedWindows = windows.map(normalizeVolumeWindow);
  if (normalizedWindows.some((window) => !window)) return null;
  return {
    policyVersion: item.policyVersion, sourceEventId: boundedText(item.sourceEventId, 256),
    symbol: ["BTC", "ETH"].includes(item.symbol) ? item.symbol : null,
    sourceCutoffMs: integer(item.sourceCutoffMs), assessedAtMs: integer(item.assessedAtMs),
    quantityBasis: item.quantityBasis === VOLUME_QUANTITY_BASIS ? item.quantityBasis : null,
    calibrationStatus: item.calibrationStatus === "rough_estimate" ? item.calibrationStatus : null,
    selectedWindowSec: windowSeconds(item.selectedWindowSec),
    referenceTimeframe: Object.values(VOLUME_TIMEFRAMES).includes(item.referenceTimeframe) ? item.referenceTimeframe : null,
    grade: grade(item.grade), isCandidate: bool(item.isCandidate),
    direction: ["buy", "sell", "neutral"].includes(item.direction) ? item.direction : null,
    totalVolumeBase: nonnegative(item.totalVolumeBase), netVolumeBase: finite(item.netVolumeBase),
    absNetVolumeBase: nonnegative(item.absNetVolumeBase),
    windows: normalizedWindows, reasonCodes: reasonCodes(item.reasonCodes),
    availabilitySemantics: item.availabilitySemantics === "read_at_assessment_not_historical_receive_time" ? item.availabilitySemantics : null,
  };
}

export function isVolumeRatingSnapshot(version, evidence) {
  return (typeof version === "string" && version.includes("_volume_timeframe_")) || evidence?.volumeRating != null;
}

// This validates the saved DTO contract, never the volume-to-grade thresholds.
export function volumeRatingMatchesGrade(version, evidence, canonicalGrade, symbol, source) {
  const volume = evidence?.volumeRating;
  if (typeof version !== "string" || version.length > 160 || !version.endsWith("_volume_timeframe_v1")
    || !volume || volume.policyVersion !== VOLUME_RATING_POLICY || volume.grade !== canonicalGrade
    || volume.symbol !== symbol || !volume.sourceEventId || !volume.quantityBasis
    || volume.calibrationStatus !== "rough_estimate" || !volume.availabilitySemantics
    || volume.sourceCutoffMs === null || volume.assessedAtMs === null
    || volume.assessedAtMs < volume.sourceCutoffMs || !volume.direction
    || volume.referenceTimeframe !== VOLUME_TIMEFRAMES[canonicalGrade]
    || volume.isCandidate !== (canonicalGrade === "S")
    || volume.totalVolumeBase === null || volume.netVolumeBase === null || volume.absNetVolumeBase === null
    || volume.totalVolumeBase < volume.absNetVolumeBase
    || !sameQuantity(volume.absNetVolumeBase, Math.abs(volume.netVolumeBase))
    || !volumeRatingMatchesSource(volume, source)) return false;
  const closedEndMs = Math.floor(volume.sourceCutoffMs / 1_000) * 1_000;
  const selected = volume.windows.find((window) => window.windowSec === volume.selectedWindowSec);
  const windowsValid = volume.windows.every((window) => window.startMs !== null && window.endMs !== null
    && window.endMs === closedEndMs && window.startMs === closedEndMs - window.windowSec * 1_000
    && window.buyBase !== null && window.sellBase !== null
    && window.totalBase !== null && window.netBase !== null
    && sameQuantity(window.totalBase, window.buyBase + window.sellBase)
    && sameQuantity(window.netBase, window.buyBase - window.sellBase)
    && window.expectedSeconds === window.windowSec && window.observedSeconds !== null
    && window.observedSeconds <= window.expectedSeconds && window.maxGapMs !== null
    && window.maxGapMs <= window.windowSec * 1_000
    && window.status !== null && (window.status === "graded" ? window.grade !== null : window.grade === null)
    && (window.status === "unavailable" || window.observedSeconds * 100 >= window.expectedSeconds * 80
      && window.maxGapMs <= 15_000));
  return Boolean(windowsValid && selected && selected.status === "graded" && selected.grade === canonicalGrade
    && sameQuantity(selected.totalBase, volume.totalVolumeBase) && sameQuantity(selected.netBase, volume.netVolumeBase)
    && volume.direction === (volume.netVolumeBase > 0 ? "buy" : volume.netVolumeBase < 0 ? "sell" : "neutral"));
}

const sameQuantity = (left, right) => Number.isFinite(left) && Number.isFinite(right)
  && Math.abs(left - right) <= 1e-9 * Math.max(1, Math.abs(left), Math.abs(right));

function volumeRatingMatchesSource(volume, value) {
  const item = record(value);
  if (!item) return false;
  const nested = record(item.sourceSignal);
  const source = nested || item;
  const sourceSymbols = [source.symbol, source.quantityUnit, source.baseAsset].filter((entry) => entry != null && entry !== "");
  if (sourceSymbols.some((entry) => entry !== volume.symbol)) return false;
  // These identities come from the envelope/raw source, never the rating itself.
  const nestedId = nested ? boundedText(nested.id, 256) : null;
  const projectedId = boundedText(item.sourceSignalId ?? item.source_signal_id, 256);
  if (nested && !nestedId || nestedId && projectedId && nestedId !== projectedId) return false;
  const sourceId = nestedId || projectedId || boundedText(item.id, 256);
  const sourceTs = integer(source.ts);
  const displayTs = integer(item.endTime ?? item.ts);
  if (!sourceId || volume.sourceEventId !== sourceId || sourceTs === null || sourceTs <= 0
    || volume.sourceCutoffMs <= 0 || volume.sourceCutoffMs > sourceTs + 1
    || displayTs !== null && volume.sourceCutoffMs > displayTs + 1) return false;
  // Lifecycle/merge projections can retain an earlier decision for the same raw
  // source. A supplied original nested timestamp remains the native authority.
  const merged = list(source.mergedFrom).length > 0 || list(source.merged_from).length > 0
    || integer(source.eventLifecycle?.updateCount) > 1
    || !nested && (list(item.sourceSignalIds).length > 1
      || projectedId && boundedText(item.eventId, 256) && item.id !== projectedId);
  if (!merged && volume.sourceCutoffMs !== sourceTs + 1) return false;
  const direction = source.direction;
  return !["buy", "sell"].includes(direction) || direction === volume.direction;
}

export function volumeRatingTimeframe(value) {
  return value === "C" ? "1–5m" : value === "S" ? "4h 候选" : VOLUME_TIMEFRAMES[value] || "周期未匹配";
}

/** Event-tape badge letter text. S stays visibly "候选" (uncalibrated 4h). */
export function volumeRatingGradeText(value) {
  if (value === "S") return "量能评级 S 候选";
  return grade(value) ? `量能评级 ${value}` : "量能未评级";
}

export function volumeRatingLabel(value) {
  return grade(value) ? `${volumeRatingGradeText(value)} · ${volumeRatingTimeframe(value)} · 粗估` : "量能未评级 · 粗估";
}

function normalizeCheck(value) {
  const item = record(value);
  if (!item || !text(item.code)) return null;
  return {
    code: item.code, passed: bool(item.passed), actual: finite(item.actual), threshold: finite(item.threshold),
    unit: text(item.unit) || "", basis: text(item.basis),
  };
}

function checks(value) {
  return list(value).map(normalizeCheck).filter(Boolean);
}

export function normalizeSavedRatingEvidence(value, volumePolicy = false) {
  const item = record(value);
  if (!item) return null;
  const inputs = record(item.assessmentInputs);
  const next = record(item.nextTierMissing);
  const tail = record(item.tailSupport);
  const shadow = record(item.shadowAssessment);
  const behavior = record(item.behaviorRating);
  const newPolicy = volumePolicy || item.volumeRating != null;
  return {
    ...(newPolicy ? normalizeVolumeDiagnostics(item) : item),
    volumeRating: normalizeVolumeRatingEvidence(item.volumeRating),
    behaviorRating: behavior?.policyVersion === "btc_behavior_grade_v1" ? {
      policyVersion: behavior.policyVersion, behavior: text(behavior.behavior), processState: text(behavior.processState),
      qualifiedIndependentWindows: finite(behavior.qualifiedIndependentWindows), closedMinuteBins: finite(behavior.closedMinuteBins),
      causalCutoffMs: finite(behavior.causalCutoffMs), marketImpactGrade: grade(behavior.marketImpactGrade),
      contextTruncated: bool(behavior.contextTruncated),
    } : null,
    flowAnomalyScore: finite(item.flowAnomalyScore),
    marketImpactScore: finite(item.marketImpactScore),
    assessmentInputs: inputs ? {
      ...numericFields(inputs, ["episodeStartMs", "episodeEndMs", "totalVolumeNative", "totalNotionalUsd", "netVolumeNative", "requiredSourceCount", "directionalFlowScore", "directionalFlowScoreThreshold", "netDominanceRatio", "netDominanceThreshold"]),
      volumeBasis: ["raw_deduplicated", "peak_fallback"].includes(inputs.volumeBasis) ? inputs.volumeBasis : null,
      nativeUnit: text(inputs.nativeUnit),
      eligibleSources: Array.isArray(inputs.eligibleSources) ? strings(inputs.eligibleSources) : null,
      confirmedSources: Array.isArray(inputs.confirmedSources) ? strings(inputs.confirmedSources) : null,
    } : null,
    gradeChecks: list(item.gradeChecks).filter((entry) => record(entry) && grade(entry.grade)).map((entry) => ({
      grade: entry.grade, eligible: bool(entry.eligible), checks: checks(entry.checks),
    })),
    nextTierMissing: next && grade(next.grade) ? { grade: next.grade, checks: checks(next.checks) } : null,
    tailSupport: tail ? {
      ...numericFields(tail, ["baselineSampleCount", "effectiveLookbackDays", "retainedDays", "windowSec", "maxWindowSamples"]),
      tiers: list(tail.tiers).filter((entry) => record(entry) && grade(entry.grade)).map((entry) => ({
        grade: entry.grade, targetTailSamples: finite(entry.targetTailSamples), reachable: bool(entry.reachable), reasonCode: text(entry.reasonCode),
      })),
    } : null,
    shadowAssessment: shadow ? {
      version: text(shadow.version),
      status: ["evaluated", "blocked", "not_applicable"].includes(shadow.status) ? shadow.status : "unavailable",
      ...numericFields(shadow, ["currentAMinRobustZ", "candidateAMinRobustZ", "quantileRobustZ", "aMinRobustPercentile", "sourceWindowSec", "causalCutoffMs", "baselineSampleCount", "requiredBaselineSamples"]),
      sourceThresholdProfile: text(shadow.sourceThresholdProfile), candidateGrade: grade(shadow.candidateGrade),
      candidateState: text(shadow.candidateState), candidateStatus: text(shadow.candidateStatus),
      reasonCodes: strings(shadow.reasonCodes), promotionAllowed: bool(shadow.promotionAllowed),
    } : null,
  };
}

// The old evidence envelope remains compatible. New volume-policy envelopes
// explicitly retain known historical diagnostics without forwarding raw JSON.
function normalizeVolumeDiagnostics(item) {
  const baseline = record(item.baselineContext);
  const materiality = record(item.materialityPolicy);
  return {
    ...numericFields(item, ["dataQuality", "peakWindowVolumeBtc", "robustPercentile", "robustZ", "absPriceMovePct",
      "oiChangePct", "liveLiquidationBtc", "liveLiquidationNotionalUsd", "uniqueTurnoverBtc", "uniqueTurnoverNotionalUsd",
      "confirmedSourceCount", "baselineSampleCount", "tailRequiredSamples", "confidenceScore"]),
    baselineContext: baseline ? {
      ...numericFields(baseline, ["windowSec", "requiredSamples", "lookbackFromMs", "lookbackToMs"]),
      thresholdProfile: boundedText(baseline.thresholdProfile), policyVersion: boundedText(baseline.policyVersion),
    } : null,
    materialityPolicy: materiality ? {
      ...numericFields(materiality, ["bMinEventNotionalUsd", "aMinEventNotionalUsd", "sMinLiveLiquidationNotionalUsd",
        "sMinUniqueTurnoverNotionalUsd", "totalNotionalUsd", "bMinEventVolumeNative", "aMinEventVolumeNative",
        "sMinLiveLiquidationNative", "sMinUniqueTurnoverNative"]),
      policyVersion: boundedText(materiality.policyVersion), symbol: boundedText(materiality.symbol, 16),
      nativeBtcFallback: bool(materiality.nativeBtcFallback),
    } : null,
  };
}
