export function altSummary(overrides = {}) {
  return {
    enabled: true, readOnly: true, executionEnabled: false, status: "online",
    policyVersion: "bacm-anomaly-v1", universeCount: 300, connectedSymbols: 280,
    baselineReadySymbols: 200, lastDataAtMs: Date.now(), droppedMessages: 0,
    queueDepth: 2, notificationMode: "dry_run",
    resources: { diskUsedBytes: 120_000_000_000, diskLimitBytes: 150_000_000_000,
      diskReservedBytes: 1_000_000_000,
      filesystemFreeBytes: 30_000_000_000, memoryRssBytes: 900 * 1024 ** 2,
      memoryLimitBytes: 1536 * 1024 ** 2, pressure: "normal", backfillPaused: false,
      writesPaused: false, reclaimedBytes: 2_000_000_000, lastCleanupMs: null },
    ...overrides,
  };
}

export function altEvent(overrides = {}) {
  return {
    id: "sol-1", symbol: "SOLUSDT", openedAtMs: Date.now() - 60_000,
    updatedAtMs: Date.now(), timestampMs: Date.now(), windowSec: 60,
    grade: "B", peakGrade: "B", kind: "volume", direction: "up",
    notionalUsd: 450_000, volumeMultiple: 3.5, priceChangePct: 0.65,
    netTakerRatio: 0.35, oiChangePct: null, oiSpanSec: null, fundingRate8h: null,
    baselineSamples: 120, baselineRequired: 60, baselineState: "ready",
    evidence: ["volume_expansion"], missing: ["oi"], marketWide: false,
    notificationEligible: false, qualificationReason: "observation_only",
    notificationState: "suppressed", notificationReason: "observation_only",
    closed: false, policyVersion: "bacm-anomaly-v1", messageId: null, ...overrides,
  };
}
