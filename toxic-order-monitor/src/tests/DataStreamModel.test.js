import { describe, expect, it } from 'vitest';
import { readStreamContext, streamGeometry } from '../components/data-stream/model.js';

const now = 1_791_360_000_000;
const lineage = { available: true, fresh: true, source: 'observed_tof_formula_v1', provenance: 'calculated_from_observed', observedAtMs: now };
const item = { symbol: 'BTC-PERP', createdAtMs: now - 3600000, signalFamily: 'tof_anomaly', tofMetrics: {
  tofScore: 54.8, vpinProxy: 37, bidDepthWithdrawal: 65.7, askDepthWithdrawal: 48.4,
  metricsDirection: 'mixed', lineage, metricLineage: { vpin: lineage, depth: lineage },
} };
const funding = { enabled: true, symbol: 'BTCUSDT', unit: 'ratio_per_8h', status: 'healthy', sourceAsOfMs: now,
  latest: { close: -.0001, observedAtMs: now, sourceCount: 3, venues: [
    { status: 'healthy', oiNotionalUsd: 1000000, oiTimeMs: now },
    { status: 'healthy', oiNotionalUsd: 2000000, oiTimeMs: now },
    { status: 'healthy', oiNotionalUsd: 3000000, oiTimeMs: now },
  ] } };

describe('stream evidence is actual observation, not an inferred trade', () => {
  it('uses source time instead of the historical candidate time', () => {
    expect(readStreamContext({ inbox: { items: [item] }, funding }, 'BTC', now)).toMatchObject({
      tof: 54.8, vpin: 37, bid: 65.7, ask: 48.4, direction: '方向未确认', metricsAt: now,
      funding: -.0001, oi: 6000000, sourceCount: 3,
    });
  });
  it('does not accept stale, inferred, future, wrong-asset or spot metrics', () => {
    for (const changed of [
      { ...item, symbol: 'ETH-PERP' }, { ...item, marketType: 'spot' },
      { ...item, tofMetrics: { ...item.tofMetrics, lineage: { ...lineage, provenance: 'inferred' } } },
      { ...item, tofMetrics: { ...item.tofMetrics, lineage: { ...lineage, observedAtMs: now + 60000 } } },
    ]) expect(readStreamContext({ inbox: { items: [changed] } }, 'BTC', now).tof).toBeNull();
    expect(readStreamContext({ inbox: { items: [item] }, funding }, 'BTC', now + 130000).tof).toBeNull();
  });
  it('rejects failed funding, wrong units, cross-symbol and stale venue OI', () => {
    expect(readStreamContext({ funding, fundingFailed: true }, 'BTC', now).funding).toBeNull();
    expect(readStreamContext({ funding: { ...funding, unit: 'percent' } }, 'BTC', now).funding).toBeNull();
    expect(readStreamContext({ funding }, 'ETH', now).funding).toBeNull();
    expect(readStreamContext({ funding: { ...funding, latest: { ...funding.latest, venues: funding.latest.venues.map(v => ({ ...v, oiTimeMs: now - 130000 })) } } }, 'BTC', now).oi).toBeNull();
  });
  it('does not convert missing fields to measured zero, but retains true zero', () => {
    const changed = { ...item, tofMetrics: { ...item.tofMetrics, vpinProxy: null, tofScore: 0 } };
    expect(readStreamContext({ inbox: { items: [changed] } }, 'BTC', now)).toMatchObject({ tof: 0, vpin: null });
  });
  it('rejects malformed evidence without breaking the primary flow view', () => {
    expect(readStreamContext({ inbox: { items: [null, false, {}, item] } }, 'BTC', now).tof).toBe(54.8);
    expect(readStreamContext({ funding: { ...funding, latest: { ...funding.latest, venues: {} } } }, 'BTC', now).oi).toBeNull();
    expect(readStreamContext({ funding: { ...funding, latest: { ...funding.latest, venues: [null, ...funding.latest.venues] } } }, 'BTC', now).oi).toBe(6000000);
  });
  it('requires an identified source and never ages a rejected future payload into live evidence', () => {
    for (const source of [undefined, '', 'unknown', 'unavailable']) {
      const changed = { ...item, tofMetrics: { ...item.tofMetrics, lineage: { ...lineage, source } } };
      expect(readStreamContext({ inbox: { items: [changed] } }, 'BTC', now).tof).toBeNull();
    }
    const future = { ...lineage, observedAtMs: now + 60000 };
    const context = { receivedAtMs: now, inbox: { items: [{ ...item, tofMetrics: { ...item.tofMetrics, lineage: future } }] },
      funding: { ...funding, sourceAsOfMs: now + 60000, latest: { ...funding.latest, observedAtMs: now + 60000 } } };
    expect(readStreamContext(context, 'BTC', now + 60000)).toMatchObject({ tof: null, funding: null });
  });
  it('keeps line gaps across missing observation periods and clamps numeric geometry', () => {
    const rows = [{ time: now, buy: 80, sell: 20 }, { time: now + 5000, buy: 60, sell: 50 }, { time: now + 40000, buy: 20, sell: 80 }];
    const geometry = streamGeometry(rows);
    expect(geometry.buy.match(/M/g)).toHaveLength(2);
    expect(geometry.buy).not.toMatch(/NaN|Infinity/);
    expect(streamGeometry([])).toMatchObject({ buy: '', sell: '' });
  });
});
