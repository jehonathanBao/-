/**
 * FX · 支撑压力通道 —— 纯 TypeScript 原生引擎。
 *
 * 原脚本 Pine v6（带 UDT/label/plotshape），预览沙盒禁 Worker+Function()，
 * Pine 跑不起来，故逐逻辑转译为原生引擎。零依赖、主线程直算。
 * 提醒功能（alert）无原生通道，未转译；其余视觉与计算逻辑对标原脚本。
 *
 * 注册：engines: { ..., fx: () => new FxChannelEngine() }，以 language: 'fx' 添加。
 */
import type {
    ScriptingEngine,
    PreparedScript,
    ExecutionRequest,
    ExecutionHandlers,
    ExecutionSession,
    EngineContextSnapshot,
    ContextSelect,
    InputSchema,
    InputValue,
    IndicatorModel,
    LineLikeSeries,
    MarkerSeries,
    DrawingLabel,
    OHLCV,
} from '@luxalgo/vela/plugin';
import { stableSeriesId } from '@luxalgo/vela/plugin';
import type { IdentifiableKind } from '@luxalgo/vela/plugin';

const TITLE = 'FX · 支撑压力通道';
const SHORT_TITLE = 'FX 支撑压力';

/** #rrggbb + transp(0-100) → rgba() */
function withTransp(hex: string, transp: number): string {
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    const a = Math.max(0, Math.min(1, 1 - transp / 100));
    return `rgba(${r},${g},${b},${Number(a.toFixed(3))})`;
}

/** 颜色混合：mix(h1, h2, t) */
function mix(h1: string, h2: string, t: number): string {
    const c = (h: string) => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
    const [r1, g1, b1] = c(h1);
    const [r2, g2, b2] = c(h2);
    const m = (a: number, b2: number) => Math.round(a + (b2 - a) * t);
    const hx = (n: number) => n.toString(16).padStart(2, '0');
    return `#${hx(m(r1, r2))}${hx(m(g1, g2))}${hx(m(b1, b2))}`;
}

/** 价格格式化（对标 format.mintick 的可读性） */
function fmtPrice(p: number | null): string {
    if (p == null || !Number.isFinite(p)) return '—';
    const dec = p >= 1000 ? 2 : p >= 100 ? 2 : p >= 1 ? 4 : 6;
    return p.toFixed(dec);
}

const INPUTS: InputSchema[] = [
    { key: 'markStyle', title: '触沿标记', type: 'string', defval: '文字', options: ['文字', '圆点', '关闭'], group: '界面' },
    { key: 'showLabels', title: '右端状态', type: 'bool', defval: true, group: '界面' },
    { key: 'showAxis', title: '中轴', type: 'bool', defval: false, group: '界面' },
    { key: 'showGuides', title: '内部参考线', type: 'bool', defval: false, group: '界面' },
    { key: 'theme', title: '颜色主题', type: 'string', defval: '自动', options: ['自动', '浅色', '深色'], group: '界面' },
    { key: 'cSupport', title: '支撑', type: 'color', defval: '#346c98', group: '界面' },
    { key: 'cResistance', title: '压力', type: 'color', defval: '#98582f', group: '界面' },
    { key: 'bandWidth', title: '色带宽度（ATR）', type: 'float', defval: 0.65, min: 0.1, max: 1, step: 0.05, group: '界面' },
    { key: 'basisLen', title: '趋势中轴长度', type: 'int', defval: 55, min: 10, max: 300, group: '通道' },
    { key: 'atrLen', title: '波动参考长度', type: 'int', defval: 21, min: 5, max: 100, group: '通道' },
    { key: 'halfLife', title: '边缘收拢半衰期（根）', type: 'int', defval: 30, min: 5, max: 150, group: '通道' },
    { key: 'minSpace', title: '中轴两侧最小空间（ATR）', type: 'float', defval: 1.5, min: 0.5, max: 4, step: 0.1, group: '通道' },
    { key: 'tolerance', title: '触沿容差（前一根ATR）', type: 'float', defval: 0.15, min: 0, max: 0.5, step: 0.05, group: '触沿确认' },
    { key: 'wickATR', title: '影线最小长度（前一根ATR）', type: 'float', defval: 0.4, min: 0.1, max: 2, step: 0.05, group: '触沿确认' },
    { key: 'wickShare', title: '影线占当根范围至少（%）', type: 'float', defval: 20, min: 10, max: 70, step: 5, group: '触沿确认' },
    { key: 'reclaim', title: '收盘收回旧边缘内（ATR）', type: 'float', defval: 0.2, min: 0.05, max: 1, step: 0.05, group: '触沿确认' },
];

interface FxParams {
    markStyle: string;
    showLabels: boolean;
    showAxis: boolean;
    showGuides: boolean;
    dark: boolean;
    cSupport: string;
    cResistance: string;
    bandWidth: number;
    basisLen: number;
    atrLen: number;
    halfLife: number;
    minSpace: number;
    tolerance: number;
    wickATR: number;
    wickShare: number;
    reclaim: number;
}

function readParams(raw: Record<string, InputValue>): FxParams {
    const num = (k: string, d: number): number => {
        const v = raw[k];
        return typeof v === 'number' && Number.isFinite(v) ? v : d;
    };
    const bool = (k: string, d: boolean): boolean => {
        const v = raw[k];
        return typeof v === 'boolean' ? v : d;
    };
    const str = (k: string, d: string): string => {
        const v = raw[k];
        return typeof v === 'string' ? v : d;
    };
    const color = (k: string, d: string): string => {
        const v = raw[k];
        return typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v) ? v : d;
    };
    const theme = str('theme', '自动');
    return {
        markStyle: str('markStyle', '文字'),
        showLabels: bool('showLabels', true),
        showAxis: bool('showAxis', false),
        showGuides: bool('showGuides', false),
        dark: theme !== '浅色', // 应用为深色主题，"自动"按深色处理
        cSupport: color('cSupport', '#346c98'),
        cResistance: color('cResistance', '#98582f'),
        bandWidth: num('bandWidth', 0.65),
        basisLen: Math.max(2, Math.floor(num('basisLen', 55))),
        atrLen: Math.max(2, Math.floor(num('atrLen', 21))),
        halfLife: Math.max(1, Math.floor(num('halfLife', 30))),
        minSpace: num('minSpace', 1.5),
        tolerance: num('tolerance', 0.15),
        wickATR: num('wickATR', 0.4),
        wickShare: num('wickShare', 20) / 100,
        reclaim: num('reclaim', 0.2),
    };
}

/** Pine ta.ema（alpha=2/(n+1)，首值 SMA 播种） */
function pineEma(values: number[], n: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    const alpha = 2 / (n + 1);
    let prev: number | null = null;
    let acc = 0;
    for (let i = 0; i < values.length; i++) {
        const v = values[i]!;
        if (i < n - 1) { acc += v; continue; }
        if (i === n - 1) { acc += v; prev = acc / n; }
        else { prev = alpha * v + (1 - alpha) * prev!; }
        out[i] = prev;
    }
    return out;
}

/** Pine ta.atr（RMA 平滑的真实波幅） */
function pineAtr(bars: OHLCV[], n: number): Array<number | null> {
    const tr: number[] = bars.map((b, i) => {
        const hl = b.high - b.low;
        if (i === 0) return hl;
        const pc = bars[i - 1]!.close;
        return Math.max(hl, Math.abs(b.high - pc), Math.abs(b.low - pc));
    });
    const out: Array<number | null> = new Array(tr.length).fill(null);
    let prev: number | null = null;
    let acc = 0;
    for (let i = 0; i < tr.length; i++) {
        const v = tr[i]!;
        if (i < n - 1) { acc += v; continue; }
        if (i === n - 1) { acc += v; prev = acc / n; }
        else { prev = (v + (n - 1) * prev!) / n; }
        out[i] = prev;
    }
    return out;
}

interface Channel {
    upper: number | null; lower: number | null;
    referenceUpper: number | null; referenceLower: number | null;
    upperScore: number; lowerScore: number;
    upperArmed: boolean; lowerArmed: boolean;
    rejectUp: boolean; rejectDown: boolean;
    expandUp: boolean; expandDown: boolean;
    breakUp: boolean; breakDown: boolean;
}

function newChannel(): Channel {
    return {
        upper: null, lower: null, referenceUpper: null, referenceLower: null,
        upperScore: 8, lowerScore: 8, upperArmed: true, lowerArmed: true,
        rejectUp: false, rejectDown: false, expandUp: false, expandDown: false,
        breakUp: false, breakDown: false,
    };
}

/** 对标 f_price_step */
function priceStep(ch: Channel, basis: number | null, vol: number | null, prevATR: number | null,
    o: number, h: number, l: number, c: number, p: FxParams): void {
    ch.rejectUp = false; ch.rejectDown = false;
    ch.expandUp = false; ch.expandDown = false;
    ch.breakUp = false; ch.breakDown = false;
    ch.referenceUpper = ch.upper;
    ch.referenceLower = ch.lower;
    ch.upperScore = Math.max(8, ch.upperScore * 0.985);
    ch.lowerScore = Math.max(8, ch.lowerScore * 0.985);
    const ru = ch.referenceUpper, rl = ch.referenceLower;
    if (ru != null && rl != null && prevATR != null && prevATR > 0) {
        const touchesUp = h >= ru - p.tolerance * prevATR;
        const touchesDown = l <= rl + p.tolerance * prevATR;
        const topWick = h - Math.max(o, c);
        const bottomWick = Math.min(o, c) - l;
        const range = h - l;
        const topPin = range > 0 && topWick >= p.wickATR * prevATR && topWick / range >= p.wickShare;
        const bottomPin = range > 0 && bottomWick >= p.wickATR * prevATR && bottomWick / range >= p.wickShare;
        const topReclaim = (ru - c) / prevATR;
        const bottomReclaim = (c - rl) / prevATR;
        ch.rejectUp = ch.upperArmed && touchesUp && topPin && topReclaim >= p.reclaim;
        ch.rejectDown = ch.lowerArmed && touchesDown && bottomPin && bottomReclaim >= p.reclaim;
        ch.breakUp = c > ru + prevATR * 0.15;
        ch.breakDown = c < rl - prevATR * 0.15;
        ch.expandUp = h > ru + prevATR * 0.30 && !ch.rejectUp;
        ch.expandDown = l < rl - prevATR * 0.30 && !ch.rejectDown;
        if (ch.rejectUp) {
            ch.upperScore = Math.min(100, ch.upperScore + 30 + Math.min(3, topWick / prevATR) * 10 + Math.min(2, topReclaim) * 5);
        } else if (ch.breakUp) { ch.upperScore = 8; }
        else if (ch.expandUp) { ch.upperScore = Math.max(8, ch.upperScore * 0.5); }
        if (ch.rejectDown) {
            ch.lowerScore = Math.min(100, ch.lowerScore + 30 + Math.min(3, bottomWick / prevATR) * 10 + Math.min(2, bottomReclaim) * 5);
        } else if (ch.breakDown) { ch.lowerScore = 8; }
        else if (ch.expandDown) { ch.lowerScore = Math.max(8, ch.lowerScore * 0.5); }
        if (ch.rejectUp) { ch.upperArmed = false; }
        else if (h < ru - prevATR * 0.25) { ch.upperArmed = true; }
        if (ch.rejectDown) { ch.lowerArmed = false; }
        else if (l > rl + prevATR * 0.25) { ch.lowerArmed = true; }
    }
    if (basis != null && vol != null && vol >= 0) {
        const alpha = 1 - Math.pow(0.5, 1.0 / p.halfLife);
        const baseUpper = basis + p.minSpace * vol;
        const baseLower = basis - p.minSpace * vol;
        const relUp = ch.upper == null ? baseUpper : ch.upper + (baseUpper - ch.upper) * alpha;
        const relLo = ch.lower == null ? baseLower : ch.lower + (baseLower - ch.lower) * alpha;
        ch.upper = Math.max(h, Math.max(baseUpper, relUp));
        ch.lower = Math.min(l, Math.min(baseLower, relLo));
    }
}

function edgeCaption(isUpper: boolean, score: number, expanding: boolean): string {
    const base = isUpper ? '压力带' : '支撑带';
    const s = expanding ? ' · 待检验' : score >= 65 ? ' · 较强' : score >= 35 ? ' · 一般' : ' · 较弱';
    return base + s;
}

export class FxChannelEngine implements ScriptingEngine {
    readonly language = 'fx';
    readonly capabilities = { streaming: false, visibleRange: false, inputs: true };

    prepare(_source: string, _instanceId: string): Promise<PreparedScript> {
        return Promise.resolve({
            language: this.language,
            inputs: INPUTS,
            meta: { title: TITLE, overlay: true },
            reactsToViewport: false,
            token: { fx: true },
        });
    }

    execute(req: ExecutionRequest, handlers: ExecutionHandlers): ExecutionSession {
        const instanceId = req.prepared.meta.title + ':' + this.language;
        const values: Record<string, InputValue> = {
            ...Object.fromEntries(INPUTS.map((i) => [i.key, i.defval])),
            ...req.inputs,
        };
        let snapshot: EngineContextSnapshot | null = null;
        let stopped = false;

        const run = (): void => {
            if (stopped) return;
            const bars = req.getBars?.() ?? req.bars;
            try {
                const p = readParams(values);
                const n = bars.length;
                const closes = bars.map((b) => b.close);
                const basisArr = pineEma(closes, p.basisLen);
                const atrArr = pineAtr(bars, p.atrLen);
                const warmup = Math.max(p.basisLen, p.atrLen);

                const ch = newChannel();
                const upper: Array<number | null> = new Array(n).fill(null);
                const lower: Array<number | null> = new Array(n).fill(null);
                const upScore: number[] = new Array(n).fill(8);
                const loScore: number[] = new Array(n).fill(8);
                const rejectUpAt: boolean[] = new Array(n).fill(false);
                const rejectDnAt: boolean[] = new Array(n).fill(false);
                const expandUpAt: boolean[] = new Array(n).fill(false);
                const expandDnAt: boolean[] = new Array(n).fill(false);
                const breakUpAt: boolean[] = new Array(n).fill(false);
                const breakDnAt: boolean[] = new Array(n).fill(false);

                for (let i = 0; i < n; i++) {
                    const b = bars[i]!;
                    const basis = basisArr[i];
                    const vol = atrArr[i];
                    const ready = i >= warmup && basis != null && vol != null;
                    if (ready) {
                        priceStep(ch, basis, vol, i > 0 ? atrArr[i - 1] : null,
                            b.open, b.high, b.low, b.close, p);
                    }
                    upper[i] = ready ? ch.upper : null;
                    lower[i] = ready ? ch.lower : null;
                    upScore[i] = ch.upperScore;
                    loScore[i] = ch.lowerScore;
                    rejectUpAt[i] = ready && ch.rejectUp;
                    rejectDnAt[i] = ready && ch.rejectDown;
                    expandUpAt[i] = ready && ch.expandUp;
                    expandDnAt[i] = ready && ch.expandDown;
                    breakUpAt[i] = ready && ch.breakUp;
                    breakDnAt[i] = ready && ch.breakDown;
                }

                const dark = p.dark;
                const supportTone = dark ? mix(p.cSupport, '#ffffff', 0.35) : p.cSupport;
                const resistanceTone = dark ? mix(p.cResistance, '#ffffff', 0.35) : p.cResistance;
                const axisTone = dark ? '#a3adb9' : '#5b6a75';

                const upperInside: Array<number | null> = new Array(n).fill(null);
                const lowerInside: Array<number | null> = new Array(n).fill(null);
                const axis: Array<number | null> = new Array(n).fill(null);
                for (let i = 0; i < n; i++) {
                    const u = upper[i], l = lower[i], v = atrArr[i], b = basisArr[i];
                    if (u != null && l != null && v != null) {
                        const bw = Math.min(v * p.bandWidth, (u - l) * 0.15);
                        upperInside[i] = u - bw;
                        lowerInside[i] = l + bw;
                    }
                    axis[i] = p.showAxis && b != null && i >= warmup ? b : null;
                }

                const sid = (kind: IdentifiableKind, title: string, ordinal: number) =>
                    stableSeriesId({ instanceId, kind, title, ordinal });
                const upId = sid('line', '价格上沿', 0);
                const upInId = sid('line', '压力区内边界', 1);
                const dnId = sid('line', '价格下沿', 2);
                const dnInId = sid('line', '支撑区内边界', 3);
                const axId = sid('line', '趋势中轴', 4);
                const gUpId = sid('line', '上半通道参考', 5);
                const gDnId = sid('line', '下半通道参考', 6);

                const line = (id: string, title: string, vals: Array<number | null>, color: string, width: number, ls: 'solid' | 'dotted'): LineLikeSeries => ({
                    id, title, paneId: '', kind: 'line',
                    points: bars.map((b, i) => ({ time: b.time, value: vals[i] ?? null })),
                    style: { color, width, lineStyle: ls },
                });

                const upStroke = (i: number) => withTransp(resistanceTone, Math.round(62 - upScore[i]! * 0.42));
                const dnStroke = (i: number) => withTransp(supportTone, Math.round(62 - loScore[i]! * 0.42));

                const series: LineLikeSeries[] = [
                    { ...line(upId, '价格上沿', upper, resistanceTone, 1, 'solid'),
                      points: bars.map((b, i) => ({ time: b.time, value: upper[i] ?? null, color: upStroke(i) })) },
                    line(upInId, '压力区内边界', upperInside, withTransp(resistanceTone, 82), 1, 'solid'),
                    { ...line(dnId, '价格下沿', lower, supportTone, 1, 'solid'),
                      points: bars.map((b, i) => ({ time: b.time, value: lower[i] ?? null, color: dnStroke(i) })) },
                    line(dnInId, '支撑区内边界', lowerInside, withTransp(supportTone, 82), 1, 'solid'),
                    line(axId, '趋势中轴', axis, withTransp(axisTone, 68), 1, 'dotted'),
                    line(gUpId, '上半通道参考', bars.map((_, i) =>
                        p.showGuides && axis[i] != null && upperInside[i] != null ? (axis[i]! + upperInside[i]!) / 2 : null),
                        withTransp(axisTone, 86), 1, 'solid'),
                    line(gDnId, '下半通道参考', bars.map((_, i) =>
                        p.showGuides && axis[i] != null && lowerInside[i] != null ? (axis[i]! + lowerInside[i]!) / 2 : null),
                        withTransp(axisTone, 86), 1, 'solid'),
                ];

                const fills = [
                    {
                        id: sid('fill', '压力色带', 10), paneId: '',
                        fromSeriesId: upId, toSeriesId: upInId,
                        colors: bars.map((_, i) => {
                            const s = upScore[i]!;
                            return upper[i] != null ? withTransp(resistanceTone, Math.round(94 - Math.min(100, Math.max(0, s)) * 0.28)) : null;
                        }),
                    },
                    {
                        id: sid('fill', '支撑色带', 11), paneId: '',
                        fromSeriesId: dnInId, toSeriesId: dnId,
                        colors: bars.map((_, i) => {
                            const s = loScore[i]!;
                            return lower[i] != null ? withTransp(supportTone, Math.round(94 - Math.min(100, Math.max(0, s)) * 0.28)) : null;
                        }),
                    },
                ];

                // 触沿标记：文字 → label；圆点 → markers
                const labels: DrawingLabel[] = [];
                const dotsUp: MarkerSeries['markers'] = [];
                const dotsDn: MarkerSeries['markers'] = [];
                if (p.markStyle === '文字') {
                    for (let i = 0; i < n; i++) {
                        if (rejectUpAt[i]) {
                            labels.push({
                                id: `${instanceId}:ru:${i}`, paneId: '', xloc: 'bar_index', x: i,
                                y: bars[i]!.high, yloc: 'price', text: '受压',
                                style: 'label_down', textColor: resistanceTone, noFill: true,
                                size: 'tiny', textAlign: 'center', fontFamily: 'default',
                            });
                        }
                        if (rejectDnAt[i]) {
                            labels.push({
                                id: `${instanceId}:rd:${i}`, paneId: '', xloc: 'bar_index', x: i,
                                y: bars[i]!.low, yloc: 'price', text: '获撑',
                                style: 'label_up', textColor: supportTone, noFill: true,
                                size: 'tiny', textAlign: 'center', fontFamily: 'default',
                            });
                        }
                    }
                } else if (p.markStyle === '圆点') {
                    for (let i = 0; i < n; i++) {
                        if (rejectUpAt[i]) dotsUp.push({ time: bars[i]!.time, position: 'aboveBar', shape: 'circle', color: resistanceTone, size: 'tiny' });
                        if (rejectDnAt[i]) dotsDn.push({ time: bars[i]!.time, position: 'belowBar', shape: 'circle', color: supportTone, size: 'tiny' });
                    }
                }
                const markerSeries: MarkerSeries[] = [];
                if (dotsUp.length) markerSeries.push({ id: sid('markers', '压力圆点', 20), title: '压力圆点', paneId: '', kind: 'markers', markers: dotsUp });
                if (dotsDn.length) markerSeries.push({ id: sid('markers', '支撑圆点', 21), title: '支撑圆点', paneId: '', kind: 'markers', markers: dotsDn });

                // 右端状态标签
                const last = n - 1;
                const ready = last >= warmup && upper[last] != null && lower[last] != null;
                if (p.showLabels && ready) {
                    const upExp = expandUpAt[last]! || breakUpAt[last]!;
                    const dnExp = expandDnAt[last]! || breakDnAt[last]!;
                    labels.push({
                        id: `${instanceId}:tag:up`, paneId: '', xloc: 'bar_index', x: last + 4,
                        y: upper[last]!, yloc: 'price',
                        text: edgeCaption(true, upScore[last]!, upExp) + '\n' + fmtPrice(upper[last]),
                        style: 'label_left', color: withTransp(dark ? '#151619' : '#ffffff', 8),
                        textColor: resistanceTone, size: 'small', textAlign: 'left', fontFamily: 'default',
                        tooltip: `压力边缘 ${fmtPrice(upper[last])}\n证据分 ${Math.round(upScore[last]!)}/100`,
                    });
                    labels.push({
                        id: `${instanceId}:tag:dn`, paneId: '', xloc: 'bar_index', x: last + 4,
                        y: lower[last]!, yloc: 'price',
                        text: edgeCaption(false, loScore[last]!, dnExp) + '\n' + fmtPrice(lower[last]),
                        style: 'label_left', color: withTransp(dark ? '#151619' : '#ffffff', 8),
                        textColor: supportTone, size: 'small', textAlign: 'left', fontFamily: 'default',
                        tooltip: `支撑边缘 ${fmtPrice(lower[last])}\n证据分 ${Math.round(loScore[last]!)}/100`,
                    });
                } else if (p.showLabels && !ready && n > 0) {
                    labels.push({
                        id: `${instanceId}:tag:warm`, paneId: '', xloc: 'bar_index', x: last + 4,
                        y: bars[last]!.close, yloc: 'price', text: '通道预热中',
                        style: 'label_left', color: withTransp(dark ? '#151619' : '#ffffff', 8),
                        textColor: axisTone, size: 'small', textAlign: 'left', fontFamily: 'default',
                    });
                }

                const model: IndicatorModel = {
                    id: instanceId,
                    title: TITLE,
                    shorttitle: SHORT_TITLE,
                    overlay: true,
                    paneHint: 'price',
                    series: [...series, ...markerSeries],
                    fills,
                    backgrounds: [],
                    priceLines: [],
                    labels,
                    inputs: INPUTS,
                    inputValues: values,
                };

                snapshot = {
                    language: this.language,
                    phase: 'idle',
                    barIndex: n - 1,
                    meta: { title: TITLE, overlay: true },
                    plots: Object.fromEntries(
                        series.map((s) => [s.title, s.points.map((pt) => ({ time: pt.time, value: pt.value }))]),
                    ),
                    variables: { ...values },
                    warnings: [],
                };
                handlers.onModel(model);
                handlers.onDone?.();
            } catch (e) {
                handlers.onError?.(e instanceof Error ? e : new Error(String(e)));
            }
        };

        run();

        return {
            getContext: (select?: ContextSelect) => {
                if (!snapshot || !select) return Promise.resolve(snapshot);
                const picked = Object.fromEntries(select.map((k) => [k, (snapshot as unknown as Record<string, unknown>)[k]]));
                return Promise.resolve({ ...snapshot, ...picked });
            },
            stop: () => { stopped = true; },
            update: (next) => { Object.assign(values, next); run(); },
            setVisibleRange: () => {},
            notifyBars: (reason) => { if (reason !== 'backfill') run(); },
        };
    }
}
