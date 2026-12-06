/**
 * FX · 支撑压力通道 —— 原生指标（Pine v6 脚本的 TypeScript 转译）。
 *
 * 逻辑对标用户提供的 "FX · 支撑压力通道 v1.9"：
 * - 趋势中轴 = EMA(close, 55)，波动 = ATR(21)
 * - PriceChannel 状态机逐根更新：触沿确认（影线+收回）、证据分、边缘扩张/收拢
 * - 输出：价格上沿/下沿、压力/支撑色带（fill）、趋势中轴（虚线，可选）、
 *   触沿文字标记（受压/获撑）、右端状态标签
 *
 * 注册为内置指标（registerNativeIndicator），指标弹窗可搜到添加。
 */
import type {
    NativeIndicator,
    NativeIndicatorContext,
    NativeIndicatorDescriptor,
    InputSchema,
    InputValue,
    LineLikeSeries,
    Fill,
    DrawingLabel,
    OHLCV,
} from '@luxalgo/vela';
import { registerNativeIndicator, stableSeriesId } from '@luxalgo/vela';

const TYPE = 'fx-support-resistance-channel';
const TITLE = '布林大法';
const SHORT_TITLE = '布林大法';

// ── Pine 基础函数 ──────────────────────────────────────────────

function pineEma(values: number[], length: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    if (!values.length || length <= 0) return out;
    const alpha = 2 / (length + 1);
    let ema = values[0]!;
    out[0] = ema;
    for (let i = 1; i < values.length; i++) {
        ema = alpha * values[i]! + (1 - alpha) * ema;
        out[i] = ema;
    }
    return out;
}

/** SMA */
function pineSma(values: number[], length: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    if (!values.length || length <= 0) return out;
    let sum = 0;
    for (let i = 0; i < values.length; i++) {
        sum += values[i]!;
        if (i >= length) sum -= values[i - length]!;
        if (i >= length - 1) out[i] = sum / length;
    }
    return out;
}

/** 标准差（Pine ta.stdev，总体标准差） */
function pineStdev(values: number[], length: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    if (!values.length || length <= 0) return out;
    const sma = pineSma(values, length);
    for (let i = 0; i < values.length; i++) {
        if (sma[i] == null) continue;
        let sumSq = 0;
        for (let j = i - length + 1; j <= i; j++) {
            const d = values[j]! - sma[i]!;
            sumSq += d * d;
        }
        out[i] = Math.sqrt(sumSq / length);
    }
    return out;
}

/** Wilder RMA（Pine ta.atr 用的平滑） */
function pineRma(values: number[], length: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    if (!values.length || length <= 0) return out;
    const alpha = 1 / length;
    let rma = values[0]!;
    out[0] = rma;
    for (let i = 1; i < values.length; i++) {
        rma = alpha * values[i]! + (1 - alpha) * rma;
        out[i] = rma;
    }
    return out;
}

function pineAtr(bars: OHLCV[], length: number): Array<number | null> {
    const tr: number[] = new Array(bars.length);
    for (let i = 0; i < bars.length; i++) {
        const b = bars[i]!;
        const prevClose = i > 0 ? bars[i - 1]!.close : b.close;
        tr[i] = Math.max(b.high - b.low, Math.abs(b.high - prevClose), Math.abs(b.low - prevClose));
    }
    return pineRma(tr, length);
}

function withTransp(hex: string, transp: number): string {
    const m = /^#([0-9a-fA-F]{6})$/.exec(hex);
    if (!m) return hex;
    const r = parseInt(m[1]!.slice(0, 2), 16);
    const g = parseInt(m[1]!.slice(2, 4), 16);
    const b = parseInt(m[1]!.slice(4, 6), 16);
    const a = Math.max(0, Math.min(100, transp)) / 100;
    // Pine transp: 0=不透明，100=全透明 → alpha = 1 - transp/100
    return `rgba(${r},${g},${b},${(1 - a).toFixed(3)})`;
}

// ── 输入 ───────────────────────────────────────────────────────

const INPUTS: InputSchema[] = [
    // 界面
    { key: 'edgeMarkStyle', type: 'options', title: '触沿标记', group: '界面', defval: '三角+文字', options: ['三角+文字', '文字', '圆点', '关闭'] } as any,
    { key: 'edgeLabels', type: 'bool', title: '右端状态', group: '界面', defval: true } as any,
    { key: 'edgeShowAxis', type: 'bool', title: '中轴', group: '界面', defval: true } as any,
    { key: 'edgeGuides', type: 'bool', title: '内部参考线', group: '界面', defval: false } as any,
    { key: 'edgeTheme', type: 'options', title: '颜色主题', group: '界面', defval: '自动', options: ['自动', '浅色', '深色'] } as any,
    { key: 'edgeSupport', type: 'color', title: '支撑', group: '界面', defval: '#346C98' } as any,
    { key: 'edgeResistance', type: 'color', title: '压力', group: '界面', defval: '#98582F' } as any,
    { key: 'edgeWidth', type: 'float', title: '色带宽度（ATR）', group: '界面', defval: 0.65, min: 0.1, max: 1, step: 0.05 } as any,
    // 通道（原 FX 逻辑：中轴=EMA，带宽=ATR）
    { key: 'edgeBasisLength', type: 'int', title: '趋势中轴长度', group: '通道', defval: 55, min: 10, max: 300 } as any,
    { key: 'edgeAtrLength', type: 'int', title: '波动参考长度', group: '通道', defval: 21, min: 5, max: 100 } as any,
    { key: 'edgeHalfLife', type: 'int', title: '边缘收拢半衰期（根）', group: '通道', defval: 30, min: 5, max: 150 } as any,
    { key: 'edgeMinimum', type: 'float', title: '中轴两侧最小空间（ATR）', group: '通道', defval: 1.5, min: 0.5, max: 4, step: 0.1 } as any,
    // 触沿确认（容差/影线单位：ATR）
    { key: 'edgeTolerance', type: 'float', title: '触沿容差（前一根ATR）', group: '触沿确认', defval: 0.15, min: 0, max: 0.5, step: 0.05 } as any,
    { key: 'edgeWickATR', type: 'float', title: '影线最小长度（前一根ATR）', group: '触沿确认', defval: 0.4, min: 0.1, max: 2, step: 0.05 } as any,
    { key: 'edgeWickShare', type: 'float', title: '影线占当根范围至少（%）', group: '触沿确认', defval: 20, min: 10, max: 70, step: 5 } as any,
    { key: 'edgeReclaim', type: 'float', title: '收盘收回旧边缘内（ATR）', group: '触沿确认', defval: 0.2, min: 0.05, max: 1, step: 0.05 } as any,
    // 提醒（原生指标暂不支持 TV 告警通道，仅保留开关）
    { key: 'edgeReactionAlerts', type: 'bool', title: '支撑／压力反应', group: '提醒', defval: true } as any,
    { key: 'edgeExpansionAlerts', type: 'bool', title: '收盘穿越旧边缘', group: '提醒', defval: false } as any,
];

interface FxValues {
    edgeMarkStyle: string;
    edgeLabels: boolean;
    edgeShowAxis: boolean;
    edgeGuides: boolean;
    edgeTheme: string;
    edgeSupport: string;
    edgeResistance: string;
    edgeWidth: number;
    edgeBasisLength: number;
    edgeAtrLength: number;
    edgeHalfLife: number;
    edgeMinimum: number;
    edgeTolerance: number;
    edgeWickATR: number;
    edgeWickShare: number;
    edgeReclaim: number;
    edgeReactionAlerts: boolean;
    edgeExpansionAlerts: boolean;
}

function readValues(raw: Record<string, InputValue>): FxValues {
    const g = (k: string, d: any): any => (raw[k] !== undefined ? raw[k] : d);
    return {
        edgeMarkStyle: String(g('edgeMarkStyle', '三角+文字')),
        edgeLabels: Boolean(g('edgeLabels', true)),
        edgeShowAxis: Boolean(g('edgeShowAxis', true)),
        edgeGuides: Boolean(g('edgeGuides', false)),
        edgeTheme: String(g('edgeTheme', '自动')),
        edgeSupport: String(g('edgeSupport', '#346C98')),
        edgeResistance: String(g('edgeResistance', '#98582F')),
        edgeWidth: Number(g('edgeWidth', 0.65)),
        edgeBasisLength: Math.round(Number(g('edgeBasisLength', 55))),
        edgeAtrLength: Math.round(Number(g('edgeAtrLength', 21))),
        edgeHalfLife: Math.round(Number(g('edgeHalfLife', 30))),
        edgeMinimum: Number(g('edgeMinimum', 1.5)),
        edgeTolerance: Number(g('edgeTolerance', 0.15)),
        edgeWickATR: Number(g('edgeWickATR', 0.4)),
        edgeWickShare: Number(g('edgeWickShare', 20)) / 100,
        edgeReclaim: Number(g('edgeReclaim', 0.2)),
        edgeReactionAlerts: Boolean(g('edgeReactionAlerts', true)),
        edgeExpansionAlerts: Boolean(g('edgeExpansionAlerts', false)),
    };
}

// ── PriceChannel 状态机 ────────────────────────────────────────

interface PriceChannel {
    upper: number | null;
    lower: number | null;
    referenceUpper: number | null;
    referenceLower: number | null;
    upperScore: number;
    lowerScore: number;
    upperArmed: boolean;
    lowerArmed: boolean;
    rejectUp: boolean;
    rejectDown: boolean;
    expandUp: boolean;
    expandDown: boolean;
    breakUp: boolean;
    breakDown: boolean;
}

function newChannel(): PriceChannel {
    return {
        upper: null, lower: null, referenceUpper: null, referenceLower: null,
        upperScore: 8, lowerScore: 8,
        upperArmed: true, lowerArmed: true,
        rejectUp: false, rejectDown: false,
        expandUp: false, expandDown: false,
        breakUp: false, breakDown: false,
    };
}

function priceStep(
    q: PriceChannel, v: FxValues,
    basis: number | null, volatility: number | null, previousATR: number | null,
    o: number, h: number, l: number, c: number,
): void {
    q.rejectUp = false; q.rejectDown = false;
    q.expandUp = false; q.expandDown = false;
    q.breakUp = false; q.breakDown = false;
    q.referenceUpper = q.upper;
    q.referenceLower = q.lower;
    q.upperScore = Math.max(8, q.upperScore * 0.985);
    q.lowerScore = Math.max(8, q.lowerScore * 0.985);

    if (q.upper != null && q.lower != null && previousATR != null && previousATR > 0) {
        const touchesUp = h >= q.referenceUpper! - v.edgeTolerance * previousATR;
        const touchesDown = l <= q.referenceLower! + v.edgeTolerance * previousATR;
        const topWick = h - Math.max(o, c);
        const bottomWick = Math.min(o, c) - l;
        const candleRange = h - l;
        const topPin = candleRange > 0 && topWick >= v.edgeWickATR * previousATR && topWick / candleRange >= v.edgeWickShare;
        const bottomPin = candleRange > 0 && bottomWick >= v.edgeWickATR * previousATR && bottomWick / candleRange >= v.edgeWickShare;
        const topReclaim = (q.referenceUpper! - c) / previousATR;
        const bottomReclaim = (c - q.referenceLower!) / previousATR;
        q.rejectUp = q.upperArmed && touchesUp && topPin && topReclaim >= v.edgeReclaim;
        q.rejectDown = q.lowerArmed && touchesDown && bottomPin && bottomReclaim >= v.edgeReclaim;
        q.breakUp = c > q.referenceUpper! + previousATR * 0.15;
        q.breakDown = c < q.referenceLower! - previousATR * 0.15;
        q.expandUp = h > q.referenceUpper! + previousATR * 0.30 && !q.rejectUp;
        q.expandDown = l < q.referenceLower! - previousATR * 0.30 && !q.rejectDown;
        if (q.rejectUp) {
            q.upperScore = Math.min(100, q.upperScore + 30 + Math.min(3, topWick / previousATR) * 10 + Math.min(2, topReclaim) * 5);
        } else if (q.breakUp) {
            q.upperScore = 8;
        } else if (q.expandUp) {
            q.upperScore = Math.max(8, q.upperScore * 0.5);
        }
        if (q.rejectDown) {
            q.lowerScore = Math.min(100, q.lowerScore + 30 + Math.min(3, bottomWick / previousATR) * 10 + Math.min(2, bottomReclaim) * 5);
        } else if (q.breakDown) {
            q.lowerScore = 8;
        } else if (q.expandDown) {
            q.lowerScore = Math.max(8, q.lowerScore * 0.5);
        }
        if (q.rejectUp) q.upperArmed = false;
        else if (h < q.referenceUpper! - previousATR * 0.25) q.upperArmed = true;
        if (q.rejectDown) q.lowerArmed = false;
        else if (l > q.referenceLower! + previousATR * 0.25) q.lowerArmed = true;
    }

    if (basis != null && volatility != null && volatility >= 0) {
        const alpha = 1 - Math.pow(0.5, 1.0 / v.edgeHalfLife);
        // 原 FX 逻辑：上下轨 = 中轴 ± 最小空间×ATR
        const baseUpper = basis + v.edgeMinimum * volatility;
        const baseLower = basis - v.edgeMinimum * volatility;
        const releasingUpper = q.upper == null ? baseUpper : q.upper + (baseUpper - q.upper) * alpha;
        const releasingLower = q.lower == null ? baseLower : q.lower + (baseLower - q.lower) * alpha;
        q.upper = Math.max(h, Math.max(baseUpper, releasingUpper));
        q.lower = Math.min(l, Math.min(baseLower, releasingLower));
    }
}

function edgeAlpha(score: number): number {
    return Math.round(94 - Math.max(0, Math.min(100, score)) * 0.28);
}

function edgeCaption(upper: boolean, score: number, expanding: boolean): string {
    return (upper ? '压力带' : '支撑带') +
        (expanding ? ' · 待检验' : score >= 65 ? ' · 较强' : score >= 35 ? ' · 一般' : ' · 较弱');
}

// ── 构建输出 ───────────────────────────────────────────────────

export function buildFxOutput(
    bars: OHLCV[], rawValues: Record<string, InputValue>, instanceId: string,
): { series: LineLikeSeries[]; fills: Fill[]; labels: DrawingLabel[] } {
    const v = readValues(rawValues);
    const n = bars.length;
    const closes = bars.map((b) => b.close);
    // 原 FX 逻辑：中轴=EMA，波动=ATR
    const basisArr = pineEma(closes, v.edgeBasisLength);
    const volArr = pineAtr(bars, v.edgeAtrLength);

    // 逐根跑状态机
    const up: Array<number | null> = new Array(n).fill(null);
    const dn: Array<number | null> = new Array(n).fill(null);
    const axis: Array<number | null> = new Array(n).fill(null);
    const upIn: Array<number | null> = new Array(n).fill(null);
    const dnIn: Array<number | null> = new Array(n).fill(null);
    const reactUp: boolean[] = new Array(n).fill(false);
    const reactDn: boolean[] = new Array(n).fill(false);
    const scores: Array<{ us: number; ls: number; eu: boolean; ed: boolean; bu: boolean; bd: boolean }> =
        new Array(n);

    const ch = newChannel();
    const readyAt = Math.max(v.edgeBasisLength, v.edgeAtrLength);
    for (let i = 0; i < n; i++) {
        const b = bars[i]!;
        const basis = basisArr[i];
        const vol = volArr[i];
        const channelReady = i >= readyAt && basis != null && vol != null;
        if (channelReady) {
            const prevATR = i > 0 ? volArr[i - 1]! : null;
            priceStep(ch, v, basis, vol, prevATR, b.open, b.high, b.low, b.close);
        }
        if (channelReady) {
            up[i] = ch.upper;
            dn[i] = ch.lower;
            axis[i] = basis;
            // 色带宽度（用当根 ATR；Pine 用 volatility[closedOffset]，历史根取当根值）
            const bw = Math.min((vol ?? 0) * v.edgeWidth, ((ch.upper ?? 0) - (ch.lower ?? 0)) * 0.15);
            upIn[i] = ch.upper != null ? ch.upper - bw : null;
            dnIn[i] = ch.lower != null ? ch.lower + bw : null;
            reactUp[i] = ch.rejectUp;
            reactDn[i] = ch.rejectDown;
            scores[i] = {
                us: ch.upperScore, ls: ch.lowerScore,
                eu: ch.expandUp || ch.breakUp, ed: ch.expandDown || ch.breakDown,
                bu: ch.breakUp, bd: ch.breakDown,
            };
        }
    }

    // 主题色（简化：深色背景用提亮）
    const supportTone = v.edgeSupport;
    const resistanceTone = v.edgeResistance;
    const axisTone = '#A3ADB9';

    const sid = (kind: 'line' | 'fill', title: string, ordinal: number) =>
        stableSeriesId({ instanceId, kind, title, ordinal });

    const upId = sid('line', '价格上沿', 0);
    const upInId = sid('line', '压力区内边界', 1);
    const dnId = sid('line', '价格下沿', 2);
    const dnInId = sid('line', '支撑区内边界', 3);
    const axId = sid('line', '趋势中轴', 4);

    // 最后一根的分数决定整条线的透明度（Pine 是 series 但每根用当根分数；这里简化用末值）
    const lastScore = scores[n - 1];
    const upStrokeT = lastScore ? Math.round(62 - lastScore.us * 0.42) : 50;
    const dnStrokeT = lastScore ? Math.round(62 - lastScore.ls * 0.42) : 50;

    const mkLine = (
        id: string, title: string, vals: Array<number | null>, color: string, style?: any,
    ): LineLikeSeries => ({
        id, title, paneId: '', kind: 'line',
        points: bars.map((b, i) => ({ time: b.time, value: vals[i] })),
        style: { color, width: 1, lineStyle: 'solid', ...style },
    });

    const series: LineLikeSeries[] = [
        mkLine(upId, '价格上沿', up, withTransp(resistanceTone, upStrokeT)),
        mkLine(upInId, '压力区内边界', upIn, withTransp(resistanceTone, 82)),
        mkLine(dnId, '价格下沿', dn, withTransp(supportTone, dnStrokeT)),
        mkLine(dnInId, '支撑区内边界', dnIn, withTransp(supportTone, 82)),
    ];
    if (v.edgeShowAxis) {
        series.push(mkLine(axId, '趋势中轴', axis, '#FFFFFF', { lineStyle: 'solid', width: 1 }));
    }

    // 色带 fill（用末根分数算透明度；Pine 是逐根的，这里近似）
    const upFillT = lastScore ? edgeAlpha(lastScore.us) : 70;
    const dnFillT = lastScore ? edgeAlpha(lastScore.ls) : 70;
    const fills: Fill[] = [
        {
            id: sid('fill', '压力色带', 5), paneId: '',
            fromSeriesId: upId, toSeriesId: upInId,
            color: withTransp(resistanceTone, upFillT),
        } as any,
        {
            id: sid('fill', '支撑色带', 6), paneId: '',
            fromSeriesId: dnInId, toSeriesId: dnId,
            color: withTransp(supportTone, dnFillT),
        } as any,
    ];

    // 触沿标记：小三角对准 K 线 + 文字标注在三角外侧
    // 受压：三角朝下打在上影线尖，文字"受压"在三角上方
    // 获撑：三角朝上打在下影线尖，文字"获撑"在三角下方
    const labels: DrawingLabel[] = [];
    if (v.edgeMarkStyle !== '关闭') {
        for (let i = 0; i < n; i++) {
            const t = bars[i]!.time;
            if (reactUp[i]) {
                if (v.edgeMarkStyle === '文字' || v.edgeMarkStyle === '三角+文字') {
                    labels.push({
                        id: `${instanceId}:tri:u:${i}`, paneId: '',
                        xloc: 'bar_time', x: t,
                        y: bars[i]!.high, yloc: 'price',
                        style: 'triangledown',
                        color: resistanceTone, size: 'small' as any,
                        textAlign: 'center' as any, fontFamily: 'default' as any,
                        overlay: true,
                    });
                    labels.push({
                        id: `${instanceId}:txt:u:${i}`, paneId: '',
                        xloc: 'bar_time', x: t,
                        y: bars[i]!.high, yloc: 'abovebar',
                        text: '压力', style: 'none',
                        textColor: resistanceTone,
                        size: 'small' as any, textAlign: 'center' as any,
                        fontFamily: 'default' as any, overlay: true, noFill: true,
                    });
                } else if (v.edgeMarkStyle === '圆点') {
                    labels.push({
                        id: `${instanceId}:dot:u:${i}`, paneId: '',
                        xloc: 'bar_time', x: t,
                        y: bars[i]!.high, yloc: 'price',
                        style: 'circle',
                        color: resistanceTone, size: 'small' as any,
                        textAlign: 'center' as any, fontFamily: 'default' as any,
                        overlay: true,
                    });
                }
            }
            if (reactDn[i]) {
                if (v.edgeMarkStyle === '文字' || v.edgeMarkStyle === '三角+文字') {
                    labels.push({
                        id: `${instanceId}:tri:d:${i}`, paneId: '',
                        xloc: 'bar_time', x: t,
                        y: bars[i]!.low, yloc: 'price',
                        style: 'triangleup',
                        color: supportTone, size: 'small' as any,
                        textAlign: 'center' as any, fontFamily: 'default' as any,
                        overlay: true,
                    });
                    labels.push({
                        id: `${instanceId}:txt:d:${i}`, paneId: '',
                        xloc: 'bar_time', x: t,
                        y: bars[i]!.low, yloc: 'belowbar',
                        text: '支撑', style: 'none',
                        textColor: supportTone,
                        size: 'small' as any, textAlign: 'center' as any,
                        fontFamily: 'default' as any, overlay: true, noFill: true,
                    });
                } else if (v.edgeMarkStyle === '圆点') {
                    labels.push({
                        id: `${instanceId}:dot:d:${i}`, paneId: '',
                        xloc: 'bar_time', x: t,
                        y: bars[i]!.low, yloc: 'price',
                        style: 'circle',
                        color: supportTone, size: 'small' as any,
                        textAlign: 'center' as any, fontFamily: 'default' as any,
                        overlay: true,
                    });
                }
            }
        }
    }

    // 右端状态标签
    if (v.edgeLabels && lastScore && n > 0) {
        const lastBar = bars[n - 1]!;
        const iv = lastBar.time + (n > 1 ? (lastBar.time - bars[n - 2]!.time) * 4 : 3600000 * 4);
        const upV = up[n - 1];
        const dnV = dn[n - 1];
        if (upV != null) {
            labels.push({
                id: `${instanceId}:tag:u`, paneId: '',
                xloc: 'bar_time', x: iv, y: upV, yloc: 'price',
                text: `${edgeCaption(true, lastScore.us, lastScore.eu)}\n${upV.toFixed(1)}`,
                style: 'label_left', textColor: resistanceTone,
                size: 'small' as any, textAlign: 'left' as any,
                fontFamily: 'default' as any, overlay: true, noFill: true,
            });
        }
        if (dnV != null) {
            labels.push({
                id: `${instanceId}:tag:d`, paneId: '',
                xloc: 'bar_time', x: iv, y: dnV, yloc: 'price',
                text: `${edgeCaption(false, lastScore.ls, lastScore.ed)}\n${dnV.toFixed(1)}`,
                style: 'label_left', textColor: supportTone,
                size: 'small' as any, textAlign: 'left' as any,
                fontFamily: 'default' as any, overlay: true, noFill: true,
            });
        }
    }

    return { series, fills, labels };
}

// ── 原生指标 ───────────────────────────────────────────────────

class FxNativeIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private inputs: Record<string, InputValue> = {};

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.inputs = { ...inputs };
        this.run();
        ctx.setStatus('live');
    }
    onBars(): void { this.run(); }
    onViewport(): void { /* 不依赖 */ }
    setInputs(inputs: Record<string, InputValue>): void {
        this.inputs = { ...inputs };
        this.run();
    }
    suspend(): void { /* 无 */ }
    resume(): void { this.run(); }
    stop(): void { this.ctx = null; }

    private run(): void {
        const ctx = this.ctx;
        if (!ctx) return;
        try {
            const bars = [...ctx.bars()];
            const { series, fills, labels } = buildFxOutput(bars, this.inputs, `${TYPE}:${ctx.id}`);
            ctx.emit({ series, fills, labels });
        } catch { /* 忽略 */ }
    }
}

const descriptor: NativeIndicatorDescriptor = {
    type: TYPE,
    title: TITLE,
    shortTitle: SHORT_TITLE,
    paneHint: 'price',
    overlay: true,
    inputsSchema: () => INPUTS,
    defaultInputs: () => Object.fromEntries(INPUTS.map((i) => [i.key, (i as any).defval])),
    create: () => new FxNativeIndicator(),
};

export function registerFxNative(): void {
    registerNativeIndicator(descriptor);
}

export const FX_NATIVE_TYPE = TYPE;
export const FX_INPUTS = INPUTS;
