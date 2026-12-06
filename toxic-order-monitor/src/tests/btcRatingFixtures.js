export function savedBtcRatingEvidence() {
  const zCheck = { code: "robust_z", passed: false, actual: 3.13, threshold: 4, unit: "Z", basis: null };
  return {
    flowAnomalyScore: 94,
    marketImpactScore: 41,
    liveLiquidationBtc: 0, liveLiquidationNotionalUsd: 0,
    uniqueTurnoverBtc: 6841, uniqueTurnoverNotionalUsd: 452_000_000,
    baselineSampleCount: 1305,
    baselineContext: { windowSec: 900, requiredSamples: 672 },
    assessmentInputs: {
      episodeStartMs: 1_700_000_000_000, episodeEndMs: 1_700_000_900_000,
      totalVolumeNative: 6841, netVolumeNative: 3100, totalNotionalUsd: 452_000_000,
      volumeBasis: "raw_deduplicated", nativeUnit: "BTC",
      directionalFlowScore: 94, directionalFlowScoreThreshold: 80, netDominanceRatio: 0.45, netDominanceThreshold: 0.3,
      eligibleSources: ["binance", "bitfinex"], confirmedSources: ["binance", "bitfinex"], requiredSourceCount: 2,
    },
    materialityPolicy: {
      policyVersion: "symbol_materiality_v1", symbol: "BTC", totalNotionalUsd: 452_000_000,
      bMinEventVolumeNative: 500, aMinEventVolumeNative: 2500,
      bMinEventNotionalUsd: 25_000_000, aMinEventNotionalUsd: 150_000_000,
      sMinLiveLiquidationNative: 4500, sMinUniqueTurnoverNative: 12500,
      sMinLiveLiquidationNotionalUsd: 250_000_000, sMinUniqueTurnoverNotionalUsd: 800_000_000, nativeBtcFallback: true,
    },
    gradeChecks: [{ grade: "A", eligible: false, checks: [
      zCheck,
      { code: "materiality_or", passed: true, actual: null, threshold: null, unit: "OR", basis: "native_btc+usd" },
      { code: "price_or_directional_flow", passed: true, actual: 0.09, threshold: 0.5, unit: "% OR flow", basis: "directional_flow" },
      { code: "event_volume_native", passed: true, actual: 6841, threshold: 2500, unit: "BTC", basis: "alternative_branch" },
      { code: "event_notional_usd", passed: true, actual: 452_000_000, threshold: 150_000_000, unit: "USD", basis: "alternative_branch" },
    ] }],
    nextTierMissing: { grade: "A", checks: [zCheck] },
    tailSupport: {
      baselineSampleCount: 1305, effectiveLookbackDays: 14, retainedDays: 14, windowSec: 900, maxWindowSamples: 1344,
      tiers: [{ grade: "A", targetTailSamples: 10000, reachable: false, reasonCode: "tail_target_exceeds_retained_window_capacity" }],
    },
    shadowAssessment: {
      version: "btc_window_a_shadow_v1", status: "evaluated", currentAMinRobustZ: 4,
      candidateAMinRobustZ: 2.71, quantileRobustZ: 2.71, aMinRobustPercentile: 99.5,
      sourceWindowSec: 900, sourceThresholdProfile: "binance_bitfinex", causalCutoffMs: 1_700_000_000_000,
      baselineSampleCount: 1305, requiredBaselineSamples: 672,
      candidateGrade: "A", candidateState: "provisional", candidateStatus: "assessment_pending",
      reasonCodes: ["window_calibrated_a_z", "tail_sample_support_insufficient"], promotionAllowed: false,
    },
  };
}
