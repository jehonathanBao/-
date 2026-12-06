import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import axios from 'axios';
import { fetchAggregatedFunding } from '../api/aggregatedFunding.js';
import useStreamContext from '../components/data-stream/useStreamContext.js';

vi.mock('axios', () => ({ default: { get: vi.fn() } }));
vi.mock('../api/aggregatedFunding.js', () => ({ fetchAggregatedFunding: vi.fn() }));
const inbox = { items: [] };
const funding = { symbol: 'BTCUSDT', unit: 'ratio_per_8h', enabled: false };
const settle = () => act(async () => { await Promise.resolve(); await Promise.resolve(); });
beforeEach(() => { vi.useFakeTimers(); axios.get.mockReset().mockResolvedValue({ data: inbox }); fetchAggregatedFunding.mockReset().mockResolvedValue(funding); });
afterEach(() => { cleanup(); vi.useRealTimers(); vi.restoreAllMocks(); });

describe('read-only stream context polling', () => {
  it('does not request anything in demo or disabled mode', async () => {
    renderHook(() => useStreamContext('BTC', false)); await settle();
    expect(axios.get).not.toHaveBeenCalled(); expect(fetchAggregatedFunding).not.toHaveBeenCalled();
  });
  it('loads independent sources with cancellation and bounds refresh rate', async () => {
    const { result, unmount } = renderHook(() => useStreamContext('BTC', true)); await settle();
    expect(result.current).toMatchObject({ inbox, funding, inboxFailed: false, fundingFailed: false });
    const options = axios.get.mock.calls[0][1];
    expect(options).toMatchObject({ params: { symbol: 'BTC-PERP' }, timeout: 6000 });
    expect(fetchAggregatedFunding).toHaveBeenCalledWith({ symbol: 'BTCUSDT', interval: '1m', limit: 2, signal: options.signal });
    await act(async () => vi.advanceTimersByTime(29999)); expect(axios.get).toHaveBeenCalledTimes(1);
    await act(async () => vi.advanceTimersByTime(1)); await settle(); expect(axios.get).toHaveBeenCalledTimes(2);
    unmount(); await act(async () => vi.advanceTimersByTime(60000)); expect(axios.get).toHaveBeenCalledTimes(2);
  });
  it('fails sources independently and cannot label retained failed evidence fresh', async () => {
    axios.get.mockRejectedValue(new Error('inbox unavailable'));
    const { result } = renderHook(() => useStreamContext('BTC', true)); await settle();
    expect(result.current).toMatchObject({ inboxFailed: true, funding, fundingFailed: false });
    axios.get.mockResolvedValue({ data: inbox }); fetchAggregatedFunding.mockRejectedValue(new Error('funding unavailable'));
    await act(async () => vi.advanceTimersByTime(30000)); await settle();
    expect(result.current).toMatchObject({ inbox, inboxFailed: false, funding, fundingFailed: true });
  });
  it('aborts hidden requests, ignores their late completion and refreshes on return', async () => {
    let complete;
    axios.get.mockImplementationOnce(() => new Promise(resolve => { complete = resolve; }));
    const { result } = renderHook(() => useStreamContext('BTC', true)); await settle();
    const signal = axios.get.mock.calls[0][1].signal;
    const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    act(() => document.dispatchEvent(new Event('visibilitychange')));
    expect(signal.aborted).toBe(true);
    await act(async () => { complete({ data: { items: ['late'] } }); });
    expect(result.current.inbox).toBeUndefined();
    await act(async () => vi.advanceTimersByTime(90000)); expect(axios.get).toHaveBeenCalledTimes(1);
    visibility.mockReturnValue('visible'); act(() => document.dispatchEvent(new Event('visibilitychange'))); await settle();
    expect(axios.get).toHaveBeenCalledTimes(2); expect(result.current.inbox).toEqual(inbox);
  });
});
