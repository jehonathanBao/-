/**
 * OBV 变色版 —— 数据按标准 OBV 计算，颜色用 OBV MACD 的蓝红切换逻辑。
 *
 * 用户需求：OBV 的 K 线（数据）更准，但想要 OBVMACD 的蓝线红线转变逻辑。
 * 实现：OBV = cum(sign(change(close)) * volume)（标准）；
 * 颜色 = 复刻 OBVMACD 的 oc 趋势状态机（DEMA9 → MACD26 → 线性回归 → T-Channel 滤波，
 * 上升变蓝 #2962FF / 下降变红）。
 *
 * 注册为内置指标，独立窗格（放在 WTT 上面），默认加载。
 */
import type {
    NativeIndicator,
    NativeIndicatorContext,
    NativeIndicatorDescriptor,
    InputSchema,
    InputValue,
    LineLikeSeries,
    OHLCV,
} from '@luxalgo/vela';
import { registerNativeIndicator, stableSeriesId } from '@luxalgo/vela';

const TYPE = 'obv-color';
const TITLE = 'OBV';
const SHORT_TITLE = 'OBV';

const C_BLUE = '#2962FF';
const C_RED = '#FF5252';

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

function dema(values: number[], len: number): Array<number | null> {
    const ma1 = pineEma(values, len);
    const ma1f = ma1.map((v) => v ?? 0);
    const ma2 = pineEma(ma1f, len);
    return values.map((_, i) => (ma1[i] != null && ma2[i] != null ? 2 * ma1[i]! - ma2[i]! : null));
}

/** OBVMACD 的 calcSlope（len=2 线性回归端点） */
function calcSlopeEndpoint(src: Array<number | null>, len: number): Array<number | null> {
    const out: Array<number | null> = new Array(src.length).fill(null);
    for (let idx = 0; idx < src.length; idx++) {
        if (idx < len - 1) continue;
        let sumX = 0, sumY = 0, sumXSqr = 0, sumXY = 0;
        let ok = true;
        for (let i = 1; i <= len; i++) {
            const val = src[idx - (len - i)];
            if (val == null) { ok = false; break; }
            const per = i + 1.0;
            sumX += per; sumY += val;
            sumXSqr += per * per; sumXY += val * per;
        }
        if (!ok) continue;
        const denom = len * sumXSqr - sumX * sumX;
        if (denom === 0) continue;
        const slope = (len * sumXY - sumX * sumY) / denom;
        const average = sumY / len;
        const intercept = average - (slope * sumX) / len + slope;
        out[idx] = intercept + slope * (len - 0);
    }
    return out;
}

const INPUTS: InputSchema[] = [
    { key: 'demaLen', type: 'int', title: 'DEMA 长度', group: '参数', defval: 9, min: 1, max: 100 } as any,
    { key: 'slowLen', type: 'int', title: '慢线长度', group: '参数', defval: 26, min: 1, max: 200 } as any,
];

interface ObvValues {
    demaLen: number;
    slowLen: number;
}

function readValues(raw: Record<string, InputValue>): ObvValues {
    const g = (k: string, d: any): any => (raw[k] !== undefined ? raw[k] : d);
    return {
        demaLen: Math.round(Number(g('demaLen', 9))),
        slowLen: Math.round(Number(g('slowLen', 26))),
    };
}

export function buildObvOutput(
    bars: OHLCV[], rawValues: Record<string, InputValue>, instanceId: string,
): { series: LineLikeSeries[] } {
    const v = readValues(rawValues);
    const n = bars.length;

    // 1) 标准 OBV
    const obv: number[] = new Array(n);
    let cum = 0;
    for (let i = 0; i < n; i++) {
        const chg = i === 0 ? 0 : bars[i]!.close - bars[i - 1]!.close;
        const s = chg > 0 ? 1 : chg < 0 ? -1 : 0;
        cum += s * (bars[i]!.volume ?? 0);
        obv[i] = cum;
    }

    // 2) OBVMACD 颜色链：shadow → out → DEMA → MACD → 回归 → T-Channel → oc
    const closes = bars.map((b) => b.close);
    const highs = bars.map((b) => b.high);
    const lows = bars.map((b) => b.low);
    const smooth = pineSma(obv, 14);
    const obvMinusSmooth = obv.map((x, i) => (smooth[i] != null ? x - smooth[i]! : 0));
    const vSpread = pineStdev(obvMinusSmooth, 28);
    const hlRange = highs.map((h, i) => h - lows[i]!);
    const priceSpread = pineStdev(hlRange, 28);
    const out = new Array(n);
    for (let i = 0; i < n; i++) {
        const vs = vSpread[i];
        const ps = priceSpread[i];
        const sm = smooth[i];
        if (vs == null || ps == null || sm == null || vs === 0) {
            out[i] = closes[i]!;
            continue;
        }
        const shadow = ((obv[i]! - sm) / vs) * ps;
        out[i] = shadow > 0 ? highs[i]! + shadow : lows[i]! + shadow;
    }
    const ma = dema(out, v.demaLen);
    const slowMa = pineEma(closes, v.slowLen);
    const macd = ma.map((x, i) => (x != null && slowMa[i] != null ? x - slowMa[i]! : null));
    const tt1 = calcSlopeEndpoint(macd, 2);

    // ── OBVMACD 的 oc 趋势状态机（严格按 Pine v4 语义）──
    // b5 是 T-Channel 滤波后的 MACD；oc=1(蓝) 当 b5 向上突破，oc=-1(红) 当 b5 向下突破；
    // 滤波阈值 a15 = 从第 0 根起的平均绝对波动，小波动不触发，保持上一状态。
    const oc: number[] = new Array(n).fill(0);
    let b5Prev: number | null = null; // b5[1] 在第 0 根为 na
    let ocPrev = 0;                   // Pine 里 oc 初始为 0
    let cumAbs = 0;
    for (let i = 0; i < n; i++) {
        const src = tt1[i];
        if (src == null || Number.isNaN(src)) { oc[i] = ocPrev; continue; }
        const n5 = i; // cum(1) - 1
        const nzB5 = b5Prev ?? src; // nz(b5[1], src)
        cumAbs += Math.abs(src - nzB5);
        const a15 = n5 > 0 ? cumAbs / n5 : NaN; // 第 0 根为 na
        let b5: number;
        if (!Number.isNaN(a15) && src > nzB5 + a15) b5 = src;
        else if (!Number.isNaN(a15) && src < nzB5 - a15) b5 = src;
        else b5 = nzB5;
        const chg = b5Prev != null ? b5 - b5Prev : NaN; // change(b5)
        let o: number;
        if (!Number.isNaN(chg) && chg > 0) o = 1;
        else if (!Number.isNaN(chg) && chg < 0) o = -1;
        else o = ocPrev; // nz(oc[1])
        oc[i] = o;
        b5Prev = b5;
        ocPrev = o;
    }

    const sid = stableSeriesId({ instanceId, kind: 'line', title: 'OBV', ordinal: 0 });
    const series: LineLikeSeries[] = [
        {
            id: sid,
            title: 'OBV',
            paneId: '',
            kind: 'line',
            points: bars.map((b, i) => ({
                time: b.time,
                value: obv[i]!,
                color: oc[i] === 1 ? C_BLUE : C_RED,
            })),
            style: { color: C_BLUE, width: 2, lineStyle: 'solid' },
        },
    ];
    return { series };
}

class ObvNativeIndicator implements NativeIndicator {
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
            const { series } = buildObvOutput(bars, this.inputs, `${TYPE}:${ctx.id}`);
            ctx.emit({ series });
        } catch { /* 忽略 */ }
    }
}

const descriptor: NativeIndicatorDescriptor = {
    type: TYPE,
    title: TITLE,
    shortTitle: SHORT_TITLE,
    paneHint: 'new',
    overlay: false,
    inputsSchema: () => INPUTS,
    defaultInputs: () => Object.fromEntries(INPUTS.map((i) => [i.key, (i as any).defval])),
    create: () => new ObvNativeIndicator(),
};

export function registerObvNative(): void {
    registerNativeIndicator(descriptor);
}

export const OBV_NATIVE_TYPE = TYPE;
