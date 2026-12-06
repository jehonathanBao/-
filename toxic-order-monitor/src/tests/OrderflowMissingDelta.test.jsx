import { describe, it, expect } from 'vitest';
import { normalizeBinanceOrderflow } from '../api/binanceOrderflow.js';
import { buildChartOption, mergeBinanceOrderflowPayload } from '../components/BinanceOrderflowChart.jsx';

const raw = {time:60000,closeTime:119999,open:10,high:12,low:9,close:11,volumeBase:10,volumeQuote:100,tradeCount:10,closed:false};
const payload = (candles,asOfMs=100) => normalizeBinanceOrderflow({symbol:'BTCUSDT',interval:'1m',asOfMs,candles});
const good = {...raw,buyBase:7,sellBase:3,buyQuote:70,sellQuote:30,deltaBase:4,deltaQuote:40,deltaPct:40};

describe('missing orderflow data',()=>{
 it('keeps unavailable Delta distinct from a genuine zero',()=>{
  expect(payload([raw]).candles[0].deltaBase).toBeNull();
  expect(payload([{...good,buyBase:5,sellBase:5,deltaBase:0}]).candles[0].deltaBase).toBe(0);
 });
 it('retains previous same-candle values, flags staleness, and accepts recovery',()=>{
  const previous=payload([good]);
  const missing=payload([{...raw,close:12},{...raw,time:120000,closeTime:179999}],200);
  const merged=mergeBinanceOrderflowPayload(previous,missing);
  expect(merged.candles[0]).toMatchObject({close:12,buyBase:7,sellBase:3,deltaBase:4,deltaStale:true});
  expect(merged.candles[1].deltaBase).toBeNull();
  const recovered=mergeBinanceOrderflowPayload(merged,payload([{...good,deltaBase:0,buyBase:5,sellBase:5}],300));
  expect(recovered.candles[0]).toMatchObject({deltaBase:0,deltaStale:false});
 });
 it('renders a gap and unavailable tooltip for one missing candle among valid history',()=>{
  const candles=payload([good,{...raw,time:120000}]).candles;
  const chart=buildChartOption(candles,true);
  expect(chart.series.find(s=>s.name==='Delta').data[1]).toBeNull();
  const tip=chart.tooltip.formatter([{dataIndex:1,data:{candle:candles[1]}}]);
  expect(tip).toContain('暂无');
  expect(tip).not.toContain('Delta +0');
 });
 it('does not carry retained values across symbols or intervals',()=>{
  const current=payload([good]);
  expect(mergeBinanceOrderflowPayload(current,{...payload([raw],200),symbol:'ETHUSDT'}).candles[0].deltaBase).toBeNull();
  expect(mergeBinanceOrderflowPayload(current,{...payload([raw],200),interval:'1h'}).candles[0].deltaBase).toBeNull();
 });
 it('labels retained data and never creates a fresh large marker from it',()=>{
  const retained=mergeBinanceOrderflowPayload(payload([{...good,deltaBase:2000}]),payload([raw],200));
  const option=buildChartOption(retained.candles,true);
  const tip=option.tooltip.formatter([{dataIndex:0,data:{candle:retained.candles[0]}}]);
  expect(tip).toContain('上次有效值');
  expect(option.series[0].markPoint?.data || []).toHaveLength(0);
 });
});
