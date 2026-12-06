import '@testing-library/jest-dom/vitest';
import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import DataStreamWorkspace from '../components/data-stream/DataStreamWorkspace.jsx';
import { createStreamRenderer } from '../components/data-stream/renderer.js';

vi.mock('../components/data-stream/renderer.js', () => ({ createStreamRenderer: vi.fn(() => ({ update: vi.fn(), setView: vi.fn(), resetView: vi.fn(), dispose: vi.fn() })) }));
const now = 1_791_360_000_000;
const trend = (buy = 80, sell = 20, offset = 0) => ({ symbol: 'BTC', buyVolumeBtc: buy, sellVolumeBtc: sell, updatedAtMs: now + offset });
const events = [{ id: 'old-event', symbol: 'BTC', ts: now - 3600000, buyVolumeBtc: 100, sellVolumeBtc: 800,
  triggerPriceUsd: 78000, impactLevel: 'A', cohortImpactLevel: 'S', windowSec: 60, displaySignalType: '主动卖压', oiChangePct: -1.2 }];
const mount = (props = {}) => render(<DataStreamWorkspace trend={trend()} events={events} symbol="BTC" now={now} context={{}} {...props}/>);
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.clearAllMocks(); document.documentElement.removeAttribute('data-motion'); });

describe('three-dimensional contract observation workspace', () => {
  it('shows actual quantities, share and bounded source history', () => {
    mount();
    expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('80.0');
    expect(screen.getByLabelText('实时主动卖量')).toHaveTextContent('20.0');
    expect(screen.getByLabelText('实时买方占比')).toHaveTextContent('80.0%');
    expect(screen.getByText(/非逐笔成交/)).toBeInTheDocument();
    expect(screen.getByLabelText('本页快照记录')).toHaveTextContent('1 个快照');
    expect(screen.getByLabelText('环形网络证据节点')).toHaveTextContent('主动卖压');
    expect(screen.getByLabelText('环形网络证据节点')).toHaveTextContent('历史');
    expect(screen.getByLabelText('窗口净主动成交')).toHaveTextContent('+60.0');
  });
  it('freezes stale and true-zero flow, without treating missing flow as zero', () => {
    const view = mount({ now: now + 25000 });
    expect(screen.getByRole('region', { name: '三维数据流工作台' })).toHaveAttribute('data-motion', 'off');
    expect(screen.getByText('数据已延迟')).toBeInTheDocument();
    view.rerender(<DataStreamWorkspace trend={trend(0, 0, 30000)} now={now + 30000} context={{}}/>);
    expect(screen.getByText('当前窗口无主动成交')).toBeInTheDocument();
    view.rerender(<DataStreamWorkspace trend={null} now={now + 35000} context={{}}/>);
    expect(screen.getByRole('region', { name: '三维数据流工作台' })).toHaveAttribute('data-motion', 'off');
  });
  it('rejects future and wrong-symbol source snapshots', () => {
    mount({ trend: trend(999, 20, 60000) });
    expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('—');
  });
  it('locks historical evidence without replacing live quantities or inventing a grade', () => {
    const open = vi.fn(); mount({ onOpenEvent: open });
    fireEvent.click(screen.getByRole('button', { name: /查看事件 .*主动卖压/ }));
    const evidence = screen.getByRole('complementary', { name: '事件证据' });
    expect(evidence).toHaveTextContent('历史事件');
    expect(within(evidence).getByText('A', { exact: true })).toBeInTheDocument();
    expect(evidence).toHaveTextContent('-700.0');
    expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('80.0');
    fireEvent.click(within(evidence).getByRole('button', { name: '完整事件证据' }));
    expect(open).toHaveBeenCalledWith('old-event');
  });
  it('pauses the snapshot and resumes at latest actual data', () => {
    const view = mount();
    fireEvent.click(screen.getByRole('button', { name: '暂停画面' }));
    view.rerender(<DataStreamWorkspace trend={trend(200, 20, 5000)} now={now + 5000} context={{}}/>);
    expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('80.0');
    fireEvent.click(screen.getByRole('button', { name: '继续画面' }));
    expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('200.0');
  });
  it('honors global motion and background visibility without generating new observations', async () => {
    mount();
    await act(async () => document.documentElement.setAttribute('data-motion', 'off'));
    expect(screen.getByRole('region', { name: '三维数据流工作台' })).toHaveAttribute('data-motion', 'off');
    const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    fireEvent(document, new Event('visibilitychange'));
    expect(screen.getByRole('region', { name: '三维数据流工作台' })).toHaveAttribute('data-motion', 'off');
    visibility.mockRestore();
  });
  it('has keyboard view controls and does not create a missing detail action', () => {
    mount();
    expect(screen.getByRole('button', { name: '向左旋转' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '复位视角' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: '完整事件证据' })).not.toBeInTheDocument();
  });
  it('does not promote a future context when wall-clock time catches up', () => {
    const lineage = { available: true, fresh: true, source: 'observed_tof_formula_v1', provenance: 'observed', observedAtMs: now + 60000 };
    const context = { inbox: { items: [{ symbol: 'BTC-PERP', tofMetrics: { tofScore: 99, lineage } }] } };
    const view = mount({ context });
    view.rerender(<DataStreamWorkspace trend={trend(80, 20, 60000)} now={now + 60000} context={context}/>);
    expect(screen.getByLabelText('当前独立观察指标')).not.toHaveTextContent('99.0');
  });
  it('does not promote a rejected future event without a newly received event payload', () => {
    const futureEvents = [{ ...events[0], ts: now + 60000, displaySignalType: '未来事件' }];
    const view = mount({ events: futureEvents });
    view.rerender(<DataStreamWorkspace events={futureEvents} trend={trend(80, 20, 60000)} now={now + 60000} context={{}}/>);
    expect(screen.queryAllByText('未来事件')).toHaveLength(0);
  });
  it('passes only source timestamps to the renderer and respects reduced motion', () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener: vi.fn(), removeEventListener: vi.fn() }));
    mount();
    const renderer = createStreamRenderer.mock.results.at(-1).value;
    expect(renderer.update.mock.calls.at(-1)[0]).toMatchObject({ sourceTime: now, buy: 80, sell: 20, animate: false });
    expect(screen.getByRole('region', { name: '三维数据流工作台' })).toHaveAttribute('data-motion', 'off');
  });
  it('stops offscreen rendering and releases resources on context loss while keeping the readings', () => {
    let intersect;
    const disconnect = vi.fn();
    vi.stubGlobal('IntersectionObserver', class { constructor(callback) { intersect = callback; } observe() {} disconnect = disconnect; });
    mount();
    const renderer = createStreamRenderer.mock.results.at(-1).value;
    act(() => intersect([{ isIntersecting: false }]));
    expect(renderer.update.mock.calls.at(-1)[0].animate).toBe(false);
    fireEvent(screen.getByRole('img', { name: /三维成交压力网络/ }), new Event('webglcontextlost', { cancelable: true }));
    expect(renderer.dispose).toHaveBeenCalled();
    expect(screen.getByText('静态视图 · 三维加速不可用')).toBeInTheDocument();
    expect(screen.getByLabelText('实时主动买量')).toHaveTextContent('80.0');
  });
});
