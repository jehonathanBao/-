import { expect, it, vi } from 'vitest';
import { init } from '../charts/orderflowEcharts.js';
import { use } from 'echarts/core';
import { SVGRenderer } from 'echarts/renderers';
import { buildIndicatorOption } from '../components/BinanceOrderflowChart.jsx';

it('renders the real minimal secondary engine with linked funding, Delta, VPIN and missing observations', () => {
  use([SVGRenderer]);
  const errors = vi.spyOn(console, 'error').mockImplementation(() => {});
  const measure = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ measureText: (text) => ({ width: String(text).length * 6 }) });
  const node = document.createElement('div');
  const chart = init(node, null, { renderer: 'svg', width: 1000, height: 420 });
  try {
    const candles = Array.from({ length: 150 }, (_, i) => ({ time: (i + 1) * 3600000, open: 10, high: 12, low: 9, close: 11, buyBase: i === 3 ? null : 2, sellBase: i === 3 ? null : 1, deltaBase: i === 3 ? null : 1, vpin: i === 3 ? null : 0.4 }));
    const funding = { payload: { points: [{ time: 3600000, close: 0.0001, sourceCount: 3 }, { time: 7200000, close: 0.0002, sourceCount: 2, coverageChanged: true }] } };
    chart.setOption(buildIndicatorOption(candles, true, 'BTCUSDT', '1h', undefined, 'monitor', funding));
    chart.dispatchAction({ type: 'dataZoom', start: 5, end: 80 });
    expect(node.querySelectorAll('svg path').length).toBeGreaterThan(0);
    expect(chart.getOption().series.find((series) => series.name === 'Delta').data[3]).toBeNull();
    expect(errors.mock.calls.length).toBe(0);
  } finally { chart.dispose(); measure.mockRestore(); errors.mockRestore(); }
});
