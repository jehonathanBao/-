export const VOLUME_GRADE_VERSION = "cwm_impact_v3_5_volume_timeframe_v1";

export function savedVolumeRating({ grade = "B", symbol = "BTC", windowSec = 300 } = {}) {
  const endMs = 1_791_234_000_000;
  const totalBase = symbol === "ETH" ? 80_000 : 3_000;
  const netBase = symbol === "ETH" ? 25_000 : 1_200;
  return {
    policyVersion: "volume_timeframe_grade_v1", sourceEventId: "volume-source", symbol,
    sourceCutoffMs: endMs, assessedAtMs: endMs + 1_000,
    quantityBasis: "observed_binance_perp_aggregate_base_not_proven_full_market_capture", calibrationStatus: "rough_estimate",
    selectedWindowSec: grade ? windowSec : null,
    referenceTimeframe: { C: "1m-5m", B: "15m", A: "1h", S: "4h" }[grade] || null,
    grade, isCandidate: grade === "S", direction: "buy",
    totalVolumeBase: grade ? totalBase : null, netVolumeBase: grade ? netBase : null,
    absNetVolumeBase: grade ? netBase : null,
    windows: [{ windowSec, startMs: endMs - windowSec * 1_000, endMs,
      buyBase: (totalBase + netBase) / 2, sellBase: (totalBase - netBase) / 2,
      totalBase, netBase, observedSeconds: windowSec, expectedSeconds: windowSec, maxGapMs: 1_000,
      grade, status: grade ? "graded" : "unrated", reasonCodes: grade ? [] : ["volume_below_minimum_reference_quantity"] }],
    reasonCodes: grade ? [] : ["volume_below_minimum_reference_quantity"],
    availabilitySemantics: "read_at_assessment_not_historical_receive_time",
  };
}

export function volumeRatedSignal(options = {}) {
  const volumeRating = savedVolumeRating(options);
  return {
    id: "volume-source", eventId: "volume-event", sourceSignalId: "volume-source",
    symbol: volumeRating.symbol, baseAsset: volumeRating.symbol, quantityUnit: volumeRating.symbol,
    ts: volumeRating.sourceCutoffMs - 1, direction: "buy", windowSec: 15,
    totalVolumeBtc: 10_000, volumeBtc: 10_000, netVolumeBtc: 8_000,
    impactGradeVersion: VOLUME_GRADE_VERSION,
    impactGrade: options.grade === null ? "UNRATED" : volumeRating.grade,
    impactLevel: options.grade === null ? "UNRATED" : volumeRating.grade,
    impactGradeState: options.grade === null ? "evidence_insufficient" : "confirmed",
    assessmentStatus: options.grade === null ? "evidence_missing" : "graded",
    impactReasonCodes: volumeRating.reasonCodes,
    impactEvidence: { volumeRating },
  };
}
