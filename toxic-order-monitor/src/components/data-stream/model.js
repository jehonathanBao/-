import { number } from '../flow-terminal/model.js';

export const sourceFresh = (time, now, age = 120000) => number(time) !== null && time > 0 && time <= now + 5000 && now - time <= age;
const observed = (lineage, fresh) => lineage?.available === true && lineage.fresh === true
  && typeof lineage.source === 'string' && Boolean(lineage.source.trim()) && !['unknown', 'unavailable'].includes(lineage.source.trim().toLowerCase())
  && ['observed', 'calculated_from_observed'].includes(lineage.provenance) && fresh(lineage.observedAtMs);
const asset = value => String(value || '').toUpperCase().replace(/[-_/]?(USDT|USD|PERP)$/, '');
const score = value => number(value) !== null && value >= 0 && value <= 100 ? Number(value) : null;

// Read presentation evidence only. This does not classify or promote a signal.
export function readStreamContext(context = {}, symbol, now) {
  // A payload rejected on receipt can only expire; wall-clock ticks cannot
  // promote a future observation without a newly received payload.
  const receivedAt = number(context.receivedAtMs) ?? now;
  const fresh = time => sourceFresh(time, now) && time <= receivedAt + 5000;
  const candidates = context.inboxFailed ? [] : (Array.isArray(context.inbox?.items) ? context.inbox.items : []);
  const row = candidates.filter(item => item && typeof item === 'object' && asset(item.symbol) === symbol && item.marketType !== 'spot'
    && observed(item.tofMetrics?.lineage, fresh)).sort((a, b) => b.tofMetrics.lineage.observedAtMs - a.tofMetrics.lineage.observedAtMs)[0];
  const metrics = row?.tofMetrics;
  const vpinValid = observed(metrics?.metricLineage?.vpin, fresh);
  const depthValid = observed(metrics?.metricLineage?.depth, fresh);
  const funding = context.funding;
  const fundingValid = !context.fundingFailed && funding?.enabled === true && funding.symbol === `${symbol}USDT`
    && funding.unit === 'ratio_per_8h' && ['healthy', 'partial'].includes(funding.status)
    && fresh(funding.sourceAsOfMs) && fresh(funding.latest?.observedAtMs)
    && funding.latest?.sourceCount >= 2;
  const venues = fundingValid && Array.isArray(funding.latest.venues) ? funding.latest.venues.filter(venue => venue && venue.status === 'healthy'
    && fresh(venue.oiTimeMs) && number(venue.oiNotionalUsd) > 0) : [];
  const oi = venues.length >= 2 && venues.length === funding.latest.sourceCount
    ? venues.reduce((sum, venue) => sum + Number(venue.oiNotionalUsd), 0) : null;
  return {
    tof: metrics ? score(metrics.tofScore) : null,
    vpin: vpinValid ? score(metrics.vpinProxy) : null,
    bid: depthValid ? score(metrics.bidDepthWithdrawal) : null,
    ask: depthValid ? score(metrics.askDepthWithdrawal) : null,
    direction: metrics ? ({ bullish: '偏多', bearish: '偏空', neutral: '中性', mixed: '方向未确认' }[metrics.metricsDirection] || '方向未确认') : '等待方向证据',
    metricsAt: metrics?.lineage.observedAtMs ?? null,
    funding: fundingValid ? number(funding.latest.close) : null,
    oi: Number.isFinite(oi) ? oi : null,
    sourceCount: fundingValid ? funding.latest.sourceCount : null,
    fundingAt: fundingValid ? funding.latest.observedAtMs : null,
  };
}

export function streamGeometry(history = []) {
  const rows = history.slice(-24);
  const scale = Math.max(1, ...rows.flatMap(row => [row.buy, row.sell]));
  const path = field => rows.map((row, index) => {
    const x = 12 + (index / Math.max(1, rows.length - 1)) * 876;
    const y = 94 - Math.max(0, Math.min(1, row[field] / scale)) * 78;
    const move = index === 0 || row.time - rows[index - 1].time > 20000;
    return `${move ? 'M' : 'L'}${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(' ');
  return { buy: path('buy'), sell: path('sell'), scale };
}
