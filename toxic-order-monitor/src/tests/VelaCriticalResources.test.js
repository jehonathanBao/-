import { expect, it } from 'vitest';
import { chartCriticalResources } from '../../scripts/criticalChartResources.mjs';

it('preloads the actual route static graph and CSS while keeping secondary engines deferred', () => {
  const bundle = {
    'assets/chart.js': { type: 'chunk', facadeModuleId: '/app/src/pages/BinanceOrderflowRoute.jsx', imports: ['assets/react.js', 'assets/api.js'], dynamicImports: ['assets/echarts.js'], viteMetadata: { importedCss: new Set(['assets/chart.css']) } },
    'assets/react.js': { type: 'chunk', imports: [] },
    'assets/api.js': { type: 'chunk', imports: ['assets/react.js'] },
    'assets/echarts.js': { type: 'chunk', imports: [] },
  };
  const urls = chartCriticalResources(bundle);
  expect(new Set(urls)).toEqual(new Set(['/assets/chart.js', '/assets/react.js', '/assets/api.js', '/assets/chart.css']));
  expect(urls).toHaveLength(4);
});
it('fails the build when the chart route or a static chunk is missing', () => {
  expect(() => chartCriticalResources({})).toThrow(/route/);
  expect(() => chartCriticalResources({ 'assets/chart.js': { type: 'chunk', facadeModuleId: 'C:/app/src/pages/BinanceOrderflowRoute.jsx', imports: ['assets/missing.js'] } })).toThrow(/missing/);
});
it('rejects generated paths that could escape or break the HTML bootstrap', () => {
  expect(() => chartCriticalResources({ '../escape.js': { type: 'chunk', facadeModuleId: '/app/src/pages/BinanceOrderflowRoute.jsx' } })).toThrow(/path/);
});
