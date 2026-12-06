import { expect, it } from 'vitest';
import { timelineRangeToZoom, timelineZoomToRange, panTimelineZoom } from '../charts/timeline.js';
const candles = [60000, 120000, 240000].map((time) => ({ time }));
it('links a real missing minute by actual bar positions without inventing a candle', () => {
  const zoom = timelineRangeToZoom(candles, { from: 120000, to: 240000 }, '1m');
  expect(zoom.start).toBeCloseTo(100 / 3);
  expect(zoom.end).toBeCloseTo(200 / 3);
  expect(timelineZoomToRange(candles, zoom, '1m')).toEqual({ from: 120000, to: 240000 });
  expect(candles.map((c) => c.time)).toEqual([60000, 120000, 240000]);
});
it('keeps the future gutter on the selected interval even when the first two bars have a gap', () => {
  expect(timelineZoomToRange([{ time: 60000 }, { time: 180000 }, { time: 240000 }], { start: 0, end: 100 }, '1m')).toEqual({ from: 60000, to: 300000 });
});
it('pans by screen distance relative to the visible span and clamps at the available boundary', () => {
  expect(panTimelineZoom({ start: 40, end: 60 }, 100, 1000)).toEqual({ start: 38, end: 58 });
  expect(panTimelineZoom({ start: 1, end: 21 }, 500, 1000)).toEqual({ start: 0, end: 20 });
});
