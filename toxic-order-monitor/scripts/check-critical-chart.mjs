import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { gzipSync } from 'node:zlib';
import assert from 'node:assert/strict';

const html = readFileSync(new URL('../dist/index.html', import.meta.url), 'utf8');
const code = html.match(/<script data-vela-critical(?:="")?>([\s\S]*?)<\/script>/)?.[1];
assert.ok(code, 'Missing chart bootstrap');
const run = (pathname) => {
  const requests = [], links = [], context = { location: { pathname }, window: {}, AbortController, Date,
    setTimeout: () => 1, clearTimeout() {},
    fetch: (url) => { requests.push(url); return Promise.resolve({ ok: true, json: async () => ({}) }); },
    document: { createElement: () => ({}), head: { appendChild: value => links.push(value) } },
  };
  runInNewContext(code, context, { timeout: 1000 });
  return { requests, links };
};
const outside = run('/dashboard');
assert.equal(outside.requests.length, 0); assert.equal(outside.links.length, 0);
const chart = run('/binance-orderflow');
assert.deepEqual(chart.requests, ['/api/binance/orderflow?symbol=BTCUSDT&interval=1h&limit=150']);
assert.ok(chart.links.some(link => link.fetchPriority === 'high' && /BinanceOrderflowRoute-.*\.js$/.test(link.href)));
assert.equal(chart.links.filter(link => link.href.startsWith('/vela/') && link.href.endsWith('.js')).length, 21);
assert.ok(chart.links.every(link => !/orderflowEcharts|installCanvasRenderer|\/dist-/.test(link.href)), 'Deferred engine was preloaded');
const high = chart.links.filter(link => link.fetchPriority === 'high');
let gzipBytes = 0;
for (const link of high) {
  assert.match(link.href, /^\/assets\/[A-Za-z0-9_.-]+\.(js|css)$/);
  gzipBytes += gzipSync(readFileSync(new URL('../dist' + link.href, import.meta.url)), { level: 9 }).length;
}
assert.ok(gzipBytes <= 180000, 'Initial monitor graph exceeds budget');
console.log(JSON.stringify({ primaryResources: high.length, primaryGzipBytes: gzipBytes, nativeModules: 21, eagerSecondaryEngines: 0, otherRoutesUntouched: true }));
