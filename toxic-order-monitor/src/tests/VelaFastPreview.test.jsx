import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import VelaPriceChart from '../components/VelaPriceChart.jsx';

afterEach(() => { cleanup(); vi.restoreAllMocks(); });
const candles = Array.from({ length: 100 }, (_, i) => ({ time: (i + 1) * 3600000, open: 10, high: 12, low: 9, close: 11, volumeBase: 2, buyBase: 1001, sellBase: 0, deltaBase: 1001 }));
const payload = { symbol: 'BTCUSDT', interval: '1h', candles };
const props = { symbol: 'BTCUSDT', interval: '1h', payload, marks: [] };
function loaded(frame, overrides = {}) {
  fireEvent(window, new MessageEvent('message', { origin: location.origin, source: frame.contentWindow, data: { type: 'vela:loaded', symbol: 'BTCUSDT', interval: '1h', bars: 100, ...overrides } }));
}

it('shows one fixed workspace from loading through real candles, without an alternate chart UI', () => {
  render(<VelaPriceChart {...props} />);
  expect(screen.queryByTestId('vela-fast-preview')).toBeNull();
  expect(screen.queryByRole('img', { name: /真实币安永续K线/ })).toBeNull();
  const stage = screen.getByTestId('vela-workspace-stage');
  const frame = screen.getByTitle('Vela 永续 K 线');
  const stageStyle = stage.getAttribute('style');
  expect(stage.getAttribute('aria-busy')).toBe('true');
  expect(screen.getByTestId('vela-workspace-loading').textContent).toContain('BTCUSDT');
  loaded(frame);
  expect(screen.getByTitle('Vela 永续 K 线')).toBe(frame);
  expect(screen.getByTestId('vela-workspace-stage')).toBe(stage);
  expect(stage.getAttribute('style')).toBe(stageStyle);
  expect(stage.getAttribute('aria-busy')).toBe('false');
  expect(screen.queryByTestId('vela-workspace-loading')).toBeNull();
  expect(screen.queryByTestId('vela-fast-preview')).toBeNull();
});

it('keeps the same iframe on market changes and ignores an old-market loaded message', () => {
  const view = render(<VelaPriceChart {...props} />);
  const frame = screen.getByTitle('Vela 永续 K 线');
  loaded(frame);
  view.rerender(<VelaPriceChart {...props} symbol="ETHUSDT" interval="5m" />);
  loaded(frame);
  expect(screen.getByTitle('Vela 永续 K 线')).toBe(frame);
  expect(screen.getByTestId('vela-workspace-stage').getAttribute('aria-busy')).toBe('true');
  expect(screen.getByTestId('vela-workspace-loading').textContent).toContain('ETHUSDT');
  expect(screen.queryByTestId('vela-fast-preview')).toBeNull();
  loaded(frame, { symbol: 'ETHUSDT', interval: '5m' });
  expect(screen.getByTestId('vela-workspace-stage').getAttribute('aria-busy')).toBe('false');
});

it('queues early history reading until the single real workspace is ready', () => {
  render(<VelaPriceChart {...props} />);
  const frame = screen.getByTitle('Vela 永续 K 线'), post = vi.spyOn(frame.contentWindow, 'postMessage');
  fireEvent.click(screen.getByRole('button', { name: '加载更早' }));
  expect(post).not.toHaveBeenCalled();
  loaded(frame);
  expect(post).toHaveBeenCalledWith({ type: 'monitor:older', symbol: 'BTCUSDT', interval: '1h' }, location.origin);
});

it('continues to apply the historical focus to the real chart once it is ready', () => {
  const focusRange = { from: 20 * 3600000, to: 80 * 3600000 };
  render(<VelaPriceChart {...props} historical focusRange={focusRange} />);
  const frame = screen.getByTitle('Vela 永续 K 线'), post = vi.spyOn(frame.contentWindow, 'postMessage');
  loaded(frame);
  expect(post).toHaveBeenCalledWith({ type: 'monitor:range', symbol: 'BTCUSDT', interval: '1h', range: focusRange }, location.origin);
});

it('retains native range synchronization after loading', () => {
  const onRangeChange = vi.fn(), range = { from: 20 * 3600000, to: 80 * 3600000 };
  render(<VelaPriceChart {...props} onRangeChange={onRangeChange} />);
  const frame = screen.getByTitle('Vela 永续 K 线');
  loaded(frame);
  fireEvent(window, new MessageEvent('message', { origin: location.origin, source: frame.contentWindow, data: { type: 'vela:range', symbol: 'BTCUSDT', interval: '1h', range } }));
  expect(onRangeChange).toHaveBeenCalledWith(range);
});

it('does not reveal an empty chart and recovers in place when real data arrives', () => {
  render(<VelaPriceChart {...props} />);
  const frame = screen.getByTitle('Vela 永续 K 线');
  loaded(frame, { bars: 0 });
  expect(screen.getByTestId('vela-workspace-loading')).toBeTruthy();
  expect(frame.getAttribute('aria-hidden')).toBe('true');
  loaded(frame);
  expect(frame.getAttribute('aria-hidden')).toBe('false');
  expect(screen.getByTitle('Vela 永续 K 线')).toBe(frame);
});
