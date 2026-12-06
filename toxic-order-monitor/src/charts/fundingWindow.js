const DURATIONS = { '1m': 60000, '5m': 300000, '15m': 900000, '30m': 1800000, '1h': 3600000, '4h': 14400000, '1d': 86400000 };

export function fundingRefreshStart(startTime, endTime, interval) {
  const duration = DURATIONS[interval];
  return duration ? Math.max(startTime, Math.floor(endTime / duration) * duration - 2 * duration) : startTime;
}

// The returned window is authoritative, including missing points and explicit nulls.
export function mergeFundingRefresh(current, next, startTime, endTime) {
  if (current?.symbol !== next.symbol || current?.interval !== next.interval) return next;
  const retained = (current.points || []).filter(point => point.time < startTime || point.time > endTime);
  return { ...next, points: [...retained, ...(next.points || [])].sort((a, b) => a.time - b.time) };
}
