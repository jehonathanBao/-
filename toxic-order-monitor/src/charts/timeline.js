const STEPS = { '1m': 60000, '5m': 300000, '15m': 900000, '30m': 1800000, '1h': 3600000, '4h': 14400000, '1d': 86400000 };
const slots = (candles) => candles.length + Math.min(60, Math.floor(candles.length * 0.4)) - 1;
function logicalTime(candles, index, step) {
  const last = candles.length - 1;
  if (index <= 0) return candles[0].time + index * step;
  if (index >= last) return candles[last].time + (index - last) * step;
  const lower = Math.floor(index);
  return candles[lower].time + (index - lower) * (candles[lower + 1].time - candles[lower].time);
}
function timeIndex(candles, time, step) {
  const last = candles.length - 1;
  if (time <= candles[0].time) return (time - candles[0].time) / step;
  if (time >= candles[last].time) return last + (time - candles[last].time) / step;
  let lo = 0, hi = last;
  while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (candles[mid].time <= time) lo = mid; else hi = mid; }
  return lo + (time - candles[lo].time) / (candles[hi].time - candles[lo].time);
}
export function timelineZoomToRange(candles, zoom, interval) {
  const count = slots(candles), step = STEPS[interval];
  if (candles.length < 2 || !step) return null;
  return { from: Math.round(logicalTime(candles, count * zoom.start / 100, step)), to: Math.round(logicalTime(candles, count * zoom.end / 100, step)) };
}
export function timelineRangeToZoom(candles, range, interval) {
  const count = slots(candles), step = STEPS[interval];
  if (candles.length < 2 || !step) return null;
  const start = Math.max(0, Math.min(100, timeIndex(candles, range.from, step) / count * 100));
  return { start, end: Math.max(start, Math.min(100, timeIndex(candles, range.to, step) / count * 100)) };
}
export function panTimelineZoom(zoom, deltaX, width) {
  const span = Math.max(0.1, zoom.end - zoom.start);
  const start = Math.max(0, Math.min(100 - span, zoom.start - deltaX / Math.max(1, width) * span));
  return { start, end: start + span };
}
