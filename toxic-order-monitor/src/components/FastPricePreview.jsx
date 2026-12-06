import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { buildDeltaLabels, isRange, toVelaBars } from '../charts/velaProtocol.js';

const date = new Intl.DateTimeFormat('zh-CN', { timeZone: 'Asia/Shanghai', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false });
const price = (value) => Number(value).toLocaleString('en-US', { maximumFractionDigits: 2 });
const clamp = (value, min, max) => Math.max(min, Math.min(max, value));
function focusedView(bars, range) {
  if (!bars.length || !isRange(range)) return { offset: 0, count: 80 };
  const lower = (time) => { let lo = 0, hi = bars.length; while (lo < hi) { const mid = (lo + hi) >>> 1; if (bars[mid].time < time) lo = mid + 1; else hi = mid; } return lo; };
  const first = Math.min(bars.length - 1, lower(range.from)), end = Math.max(first + 1, lower(range.to));
  return { offset: bars.length - end, count: end - first };
}

// Small, real-OHLC first view while the full drawing/indicator workspace downloads.
// Both views consume the same validated payload and share the user's final range.
export default function FastPricePreview({ payload, symbol, interval, deltaVisible, onRangeChange, focusRange }) {
  const bars = useMemo(() => toVelaBars(payload, { symbol, interval }), [payload, symbol, interval]);
  const labels = useMemo(() => deltaVisible ? buildDeltaLabels(payload, { symbol, interval }) : [], [payload, symbol, interval, deltaVisible]);
  const [view, setView] = useState(() => focusedView(bars, focusRange));
  const [size, setSize] = useState({ width: 800, height: 500 });
  const [hover, setHover] = useState(null);
  const host = useRef(null), drag = useRef(null), selection = useRef(null);
  const wheel = useRef(null);
  const appliedFocus = useRef(null);
  useLayoutEffect(() => {
    const key = `${symbol}:${interval}:${focusRange?.from}:${focusRange?.to}`;
    if (bars.length && appliedFocus.current !== key) { appliedFocus.current = key; setView(focusedView(bars, focusRange)); setHover(null); }
  }, [bars, symbol, interval, focusRange]);
  useEffect(() => {
    const resize = () => {
      const rect = host.current?.getBoundingClientRect();
      if (rect?.width && rect?.height) setSize({ width: rect.width, height: rect.height });
    };
    resize();
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(resize) : null;
    observer?.observe(host.current);
    const target = host.current, onWheel = (event) => wheel.current?.(event);
    target.addEventListener('wheel', onWheel, { passive: false });
    return () => { observer?.disconnect(); target.removeEventListener('wheel', onWheel); };
  }, []);
  const count = Math.min(bars.length, Math.max(1, Math.round(view.count)));
  const end = clamp(bars.length - Math.round(view.offset), count, bars.length), start = end - count;
  const visible = bars.slice(start, end), active = visible[hover ?? visible.length - 1];
  const width = Math.max(200, size.width), height = Math.max(250, size.height), right = width - 70, top = 55, bottom = height - 70;
  const plotWidth = right - 8, step = plotWidth / Math.max(count, 1);
  const low = visible.length ? Math.min(...visible.map((bar) => bar.low)) : 0;
  const high = visible.length ? Math.max(...visible.map((bar) => bar.high)) : 1;
  const padding = Math.max((high - low) * 0.12, high * 0.0001), min = low - padding, max = high + padding;
  const y = (value) => bottom - (value - min) / (max - min) * (bottom - top);
  const maximumVolume = Math.max(1, ...visible.map((bar) => bar.volume));
  const byTime = new Map(labels.map((label) => [label.x, label]));
  const currentRange = (next) => {
    const n = Math.min(bars.length, Math.max(1, Math.round(next.count)));
    const last = clamp(bars.length - Math.round(next.offset), n, bars.length), first = last - n;
    if (last <= first) return;
    const stepMs = { '1m': 60000, '5m': 300000, '15m': 900000, '30m': 1800000, '1h': 3600000, '4h': 14400000, '1d': 86400000 }[interval];
    onRangeChange?.({ from: bars[first].time, to: bars[last - 1].time + stepMs });
  };
  selection.current = view;
  const zoom = (factor, anchor = 0.5) => {
    if (!bars.length) return;
    const nextCount = clamp(count * factor, Math.min(5, count), bars.length);
    const next = { count: nextCount, offset: clamp(bars.length - (start + anchor * count + (1 - anchor) * nextCount), 0, bars.length - nextCount) };
    selection.current = next; setView(next); currentRange(next);
  };
  wheel.current = (event) => { event.preventDefault(); const rect = host.current.getBoundingClientRect(); zoom(event.deltaY < 0 ? 0.85 : 1.18, clamp((event.clientX - rect.left) / plotWidth, 0, 1)); };
  return <div ref={host} className="h-full w-full outline-none" data-testid="vela-fast-preview" data-candles={bars.length}
    role="application" aria-label={`${symbol} ${interval} 价格预览，可拖动和缩放，画线与指标正在加载`} tabIndex={0}
    style={{ background: '#131722', color: '#d1d4dc', touchAction: 'none' }}
    onKeyDown={(event) => {
      if (['+', '=', '-'].includes(event.key)) { event.preventDefault(); zoom(event.key === '-' ? 1.18 : 0.85); }
      if (['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) {
        event.preventDefault(); const offset = event.key === 'Home' ? bars.length - count : event.key === 'End' ? 0 : clamp(view.offset + (event.key === 'ArrowLeft' ? count / 5 : -count / 5), 0, bars.length - count);
        const next = { ...view, offset }; selection.current = next; setView(next); currentRange(next);
      }
    }}
    onPointerDown={(event) => { drag.current = { x: event.clientX, offset: view.offset }; event.currentTarget.setPointerCapture?.(event.pointerId); }}
    onPointerMove={(event) => {
      const rect = event.currentTarget.getBoundingClientRect();
      setHover(clamp(Math.floor((event.clientX - rect.left - 8) / step), 0, Math.max(0, visible.length - 1)));
      if (drag.current) { const next = { count: view.count, offset: clamp(drag.current.offset + (event.clientX - drag.current.x) / step, 0, bars.length - count) }; selection.current = next; setView(next); currentRange(next); }
    }}
    onPointerUp={() => { if (drag.current) currentRange(selection.current); drag.current = null; }}
    onPointerCancel={() => { drag.current = null; }} onPointerLeave={() => setHover(null)}>
    <svg width="100%" height="100%" viewBox={`0 0 ${width} ${height}`} role="img" aria-label={`${bars.length} 根真实币安永续K线，画线与指标正在加载`}>
      <text x="10" y="18" fill="#d1d4dc" fontSize="12">{symbol} · {interval} · Binance 永续</text>
      <text x="10" y="37" fill="#b2b5be" fontSize="11">{active ? `O ${price(active.open)}  H ${price(active.high)}  L ${price(active.low)}  C ${price(active.close)}` : '正在读取行情…'}</text>
      {visible.length > 0 && Array.from({ length: 5 }, (_, i) => { const value = min + (max - min) * i / 4; return <g key={i}><line x1="8" x2={right} y1={y(value)} y2={y(value)} stroke="#2a2e39" /><text x={right + 6} y={y(value) + 4} fill="#b2b5be" fontSize="11">{price(value)}</text></g>; })}
      {visible.map((bar, i) => { const x = 8 + (i + 0.5) * step, color = bar.close >= bar.open ? '#26a69a' : '#ef5350', label = byTime.get(bar.time); return <g key={bar.time}>
        <rect x={x - step * 0.32} y={bottom - bar.volume / maximumVolume * 55} width={Math.max(1, step * 0.64)} height={bar.volume / maximumVolume * 55} fill={color} opacity="0.2" />
        <line x1={x} x2={x} y1={y(bar.high)} y2={y(bar.low)} stroke={color} />
        <rect x={x - step * 0.32} y={Math.min(y(bar.open), y(bar.close))} width={Math.max(1, step * 0.64)} height={Math.max(1, Math.abs(y(bar.open) - y(bar.close)))} fill={color} />
        {label && step >= 16 && <text x={x} y={bar.close >= bar.open ? y(bar.low) + 14 : y(bar.high) - 6} fill={label.textColor} textAnchor="middle" fontSize="10">{label.text}</text>}
      </g>; })}
      {active && <><line x1="8" x2={right} y1={y(active.close)} y2={y(active.close)} stroke="#787b86" strokeDasharray="3 3" /><text x="10" y={height - 44} fill="#b2b5be" fontSize="11">{date.format(active.time)} UTC+8</text></>}
      <text x="10" y={height - 22} fill="#b2b5be" fontSize="11">价格可缩放、拖动 · 正在加载画线 / 指标…</text>
    </svg>
  </div>;
}
