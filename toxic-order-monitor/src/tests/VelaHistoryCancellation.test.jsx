import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import VelaPriceChart from '../components/VelaPriceChart.jsx';
import { fetchArchiveHistory } from '../api/binanceHistory.js';
import { fetchBinanceOrderflow } from '../api/binanceOrderflow.js';
vi.mock('../api/binanceHistory.js', () => ({ fetchArchiveHistory: vi.fn(), getHistoryManifest: vi.fn() }));
vi.mock('../api/binanceOrderflow.js', () => ({ fetchBinanceOrderflow: vi.fn() }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it('immediately releases old history slots on a market switch and never falls back after cancellation', async () => {
  let signal, rejectOld;
  fetchArchiveHistory.mockImplementation(({ signal: next }) => { signal = next; return new Promise((_resolve, reject) => { rejectOld = reject; }); });
  const props = { symbol: 'BTCUSDT', interval: '1h', payload: null, marks: [], onHistoryData: vi.fn() };
  const view = render(<VelaPriceChart {...props} />);
  const source = screen.getByTitle('Vela 永续 K 线').contentWindow;
  fireEvent(window, new MessageEvent('message', { source, origin: location.origin, data: { type: 'vela:history', id: 'old', symbol: 'BTCUSDT', interval: '1h', endTime: 3600000, limit: 500 } }));
  expect(screen.getByRole('button', { name: '加载更早' }).disabled).toBe(true);
  view.rerender(<VelaPriceChart {...props} interval="1m" />);
  expect(screen.getByRole('button', { name: '加载更早' }).disabled).toBe(false);
  expect(signal?.aborted).toBe(true);
  rejectOld(new Error('cancelled'));
  await waitFor(() => { expect(fetchBinanceOrderflow).not.toHaveBeenCalled(); });
});
