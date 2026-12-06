/**
 * WTT Volume Trend —— 纯 TypeScript 实现（原 Pine v4 脚本的逐逻辑转译）。
 *
 * 计算逻辑被原生指标（wtt-native.ts）和旧脚本引擎共用。
 * 用户要求加入内置指标列表，故注册为原生指标（registerNativeIndicator）。
 */
import type {
    InputSchema,
    InputValue,
    LineLikeSeries,
    OHLCV,
} from '@luxalgo/vela/plugin';
import { stableSeriesId } from '@luxalgo/vela/plugin';

// Pine v5 内置命名色（Material 色板）
const C_BLUE = '#2196f3';
const C_GREEN = '#4caf50';
const C_RED = '#ff5252';
const C_GRAY = '#9e9e9e';
const C_LIGHT_GREEN = '#afd4ab';
const C_LIGHT_RED = '#e39e9c';

const TITLE = 'WTT Volume Trend [Morty]';
const SHORT_TITLE = 'WTT Vol';

/** #rrggbb + transp(0-100) → rgba() */
function withTransp(hex: string, transp: number): string {
    const r = parseInt(hex.slice(1, 3), 16);
    const g = parseInt(hex.slice(3, 5), 16);
    const b = parseInt(hex.slice(5, 7), 16);
    const a = Math.max(0, Math.min(1, 1 - transp / 100));
    return `rgba(${r},${g},${b},${Number(a.toFixed(3))})`;
}

const INPUTS: InputSchema[] = [
    { key: 'showVolume', title: '显示成交量柱', type: 'bool', defval: true, group: '成交量柱' },
    { key: 'showColor', title: '成交量柱着色', type: 'bool', defval: true, group: '成交量柱' },
    { key: 'cBullStrong', title: '强势阳线', type: 'color', defval: '#4caf50', group: '柱体颜色' },
    { key: 'cBearStrong', title: '强势阴线', type: 'color', defval: '#ff5252', group: '柱体颜色' },
    { key: 'cBullWeak', title: '弱势阳线', type: 'color', defval: '#afd4ab', group: '柱体颜色' },
    { key: 'cBearWeak', title: '弱势阴线', type: 'color', defval: '#e39e9c', group: '柱体颜色' },
    { key: 'cDoji', title: '十字星', type: 'color', defval: '#2196f3', group: '柱体颜色' },
    { key: 'cNeutral', title: '中性', type: 'color', defval: '#9e9e9e', group: '柱体颜色' },
    { key: 'showTrend', title: '显示成交量趋势线', type: 'bool', defval: true, group: '成交量趋势' },
    { key: 'trend_ma_length', title: '趋势均线长度', type: 'int', defval: 5, group: '成交量趋势' },
    { key: 'strong_f', title: '强势权重系数', type: 'float', defval: 0.8, min: 0, max: 1, step: 0.1, group: '权重系数' },
    { key: 'weak_f', title: '弱势权重系数', type: 'float', defval: 0.4, min: 0, max: 1, step: 0.1, group: '权重系数' },
];

/** Pine ta.sma：前 length-1 根为 null */
function pineSma(values: number[], length: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    const len = Math.max(1, Math.floor(length));
    let sum = 0;
    for (let i = 0; i < values.length; i++) {
        sum += values[i]!;
        if (i >= len) sum -= values[i - len]!;
        if (i >= len - 1) out[i] = sum / len;
    }
    return out;
}

/** Pine ta.ema：alpha=2/(length+1)，首个值取 sma 播种 */
function pineEma(values: number[], length: number): Array<number | null> {
    const out: Array<number | null> = new Array(values.length).fill(null);
    const len = Math.max(1, Math.floor(length));
    const alpha = 2 / (len + 1);
    let prev: number | null = null;
    let acc = 0;
    for (let i = 0; i < values.length; i++) {
        const v = values[i]!;
        if (i < len - 1) { acc += v; continue; }
        if (i === len - 1) { acc += v; prev = acc / len; }
        else { prev = alpha * v + (1 - alpha) * prev!; }
        out[i] = prev;
    }
    return out;
}

interface WttValues {
    showVolume: boolean;
    showColor: boolean;
    showTrend: boolean;
    trendLen: number;
    strongF: number;
    weakF: number;
    cBullStrong: string;
    cBearStrong: string;
    cBullWeak: string;
    cBearWeak: string;
    cDoji: string;
    cNeutral: string;
}

function readValues(raw: Record<string, InputValue>): WttValues {
    const num = (k: string, d: number): number => {
        const v = raw[k];
        return typeof v === 'number' && Number.isFinite(v) ? v : d;
    };
    const bool = (k: string, d: boolean): boolean => {
        const v = raw[k];
        return typeof v === 'boolean' ? v : d;
    };
    const color = (k: string, d: string): string => {
        const v = raw[k];
        return typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v) ? v : d;
    };
    return {
        showVolume: bool('showVolume', true),
        showColor: bool('showColor', true),
        showTrend: bool('showTrend', true),
        trendLen: Math.max(1, Math.floor(num('trend_ma_length', 5))),
        strongF: num('strong_f', 0.8),
        weakF: num('weak_f', 0.4),
        cBullStrong: color('cBullStrong', C_GREEN),
        cBearStrong: color('cBearStrong', C_RED),
        cBullWeak: color('cBullWeak', C_LIGHT_GREEN),
        cBearWeak: color('cBearWeak', C_LIGHT_RED),
        cDoji: color('cDoji', C_BLUE),
        cNeutral: color('cNeutral', C_GRAY),
    };
}

/** 核心计算：与 wtt-v5.pine 逐行对标 */
function compute(bars: OHLCV[], v: WttValues) {
    const n = bars.length;
    const vols = bars.map((b) => b.volume ?? 0);
    const bodies = bars.map((b) => Math.max(b.close, b.open) - Math.min(b.close, b.open));
    const bodyAvg = pineEma(bodies, 10);
    const volEma14 = pineEma(vols, 14);

    const palette: string[] = new Array(n);
    const volBull: number[] = new Array(n);
    const volBear: number[] = new Array(n);
    const largeVol: boolean[] = new Array(n);

    for (let i = 0; i < n; i++) {
        const b = bars[i]!;
        const vol = vols[i]!;
        const bodyHi = Math.max(b.close, b.open);
        const bodyLo = Math.min(b.close, b.open);
        const body = bodyHi - bodyLo;
        const avg = bodyAvg[i];
        const longBody = avg != null && body > avg;
        const upShadow = b.high - bodyHi;
        const dnShadow = bodyLo - b.low;
        const whiteBody = b.open < b.close;
        const blackBody = b.open > b.close;
        const range = b.high - b.low;

        let shadowEquals = upShadow === dnShadow;
        if (!shadowEquals && dnShadow !== 0 && upShadow !== 0) {
            shadowEquals =
                (Math.abs(upShadow - dnShadow) / dnShadow * 100) < 100 &&
                (Math.abs(dnShadow - upShadow) / upShadow * 100) < 100;
        }
        const isDojiBody = range > 0 && body <= (range * 8.5) / 100;
        const doji = isDojiBody && shadowEquals;
        const dragonfly = isDojiBody && upShadow <= body;
        const gravestone = isDojiBody && dnShadow <= body;
        const isDoji = doji && !dragonfly && !gravestone;

        const longLowerBull = dnShadow > (range / 100) * 55;
        const longUpperBear = upShadow > (range / 100) * 55;
        const bullStrong = whiteBody && (longLowerBull || longBody);
        const bullWeak =
            longLowerBull || (whiteBody && (body >= 0.45 * upShadow || body <= 0.55 * upShadow));
        const bearStrong = blackBody && (longUpperBear || longBody);
        const bearWeak =
            longUpperBear || (blackBody && (body >= 0.45 * upShadow || body <= 0.55 * upShadow));

        const wb = isDoji ? 1
            : bullStrong ? 1 + v.strongF
            : bearStrong ? 1 - v.strongF
            : bullWeak ? 1 + v.weakF
            : bearWeak ? 1 - v.weakF : 1;
        const wr = isDoji ? 1
            : bullStrong ? 1 - v.strongF
            : bearStrong ? 1 + v.strongF
            : bullWeak ? 1 - v.weakF
            : bearWeak ? 1 + v.weakF : 1;
        volBull[i] = vol * wb;
        volBear[i] = vol * wr;
        palette[i] = isDoji ? v.cDoji
            : bullStrong ? v.cBullStrong
            : bearStrong ? v.cBearStrong
            : bullWeak ? v.cBullWeak
            : bearWeak ? v.cBearWeak : v.cNeutral;

        const e = volEma14[i];
        largeVol[i] = e != null && e > 0 && vol > 2.25 * e;
    }

    const bullSma = pineSma(volBull, v.trendLen);
    const bearSma = pineSma(volBear, v.trendLen);
    return { palette, bullSma, bearSma, largeVol, vols };
}

/** 构建 WTT 的 series/fills/backgrounds（原生指标与脚本引擎共用） */
export function buildWttOutput(
    bars: OHLCV[],
    rawValues: Record<string, InputValue>,
    instanceId: string,
): { series: LineLikeSeries[]; fills: typeof fills; backgrounds: typeof backgrounds; values: Record<string, InputValue> } {
    const values: Record<string, InputValue> = {
        ...Object.fromEntries(INPUTS.map((i) => [i.key, i.defval])),
        ...rawValues,
    };
    const v = readValues(values);
    const { palette, bullSma, bearSma, largeVol, vols } = compute(bars, v);

    const volId = stableSeriesId({ instanceId, kind: 'columns', title: 'volume', ordinal: 0 });
    const bullId = stableSeriesId({ instanceId, kind: 'line', title: 'Bullish Volume Trend', ordinal: 1 });
    const bearId = stableSeriesId({ instanceId, kind: 'line', title: 'Bearish Volume Trend', ordinal: 2 });

    const series: LineLikeSeries[] = [
        {
            id: volId,
            title: 'volume',
            paneId: '',
            kind: 'columns',
            points: bars.map((b, i) => ({
                time: b.time,
                value: v.showVolume ? vols[i]! : null,
                color: withTransp(
                    v.showColor ? palette[i]! : b.close > b.open ? v.cBullStrong : v.cBearStrong,
                    v.showColor ? 10 : 35,
                ),
            })),
            style: { color: C_GRAY, width: 1, lineStyle: 'solid' },
        },
        {
            id: bullId,
            title: 'Bullish Volume Trend',
            paneId: '',
            kind: 'line',
            points: bars.map((b, i) => ({ time: b.time, value: v.showTrend ? bullSma[i] : null })),
            style: { color: C_GREEN, width: 2, lineStyle: 'solid' },
        },
        {
            id: bearId,
            title: 'Bearish Volume Trend',
            paneId: '',
            kind: 'line',
            points: bars.map((b, i) => ({ time: b.time, value: v.showTrend ? bearSma[i] : null })),
            style: { color: C_RED, width: 2, lineStyle: 'solid' },
        },
    ];

    // 两根均线之间的填充（多头在上染绿，反之染红）
    const fills = [
        {
            id: stableSeriesId({ instanceId, kind: 'fill', title: 'trend-fill', ordinal: 3 }),
            paneId: '',
            fromSeriesId: bullId,
            toSeriesId: bearId,
            colors: bars.map((_, i) => {
                const bu = bullSma[i];
                const be = bearSma[i];
                if (!v.showTrend || bu == null || be == null) return null;
                return withTransp(bu > be ? C_GREEN : C_RED, 75);
            }),
        },
    ];

    // 大成交量高亮背景
    let interval = 3600000;
    if (bars.length > 1) {
        const diffs: number[] = [];
        for (let i = 1; i < bars.length; i++) diffs.push(bars[i]!.time - bars[i - 1]!.time);
        diffs.sort((a, b2) => a - b2);
        interval = diffs[Math.floor(diffs.length / 2)]! || interval;
    }
    const backgrounds = bars
        .map((b, i) =>
            largeVol[i]
                ? {
                      id: `${instanceId}:bg:${i}`,
                      paneId: '',
                      from: b.time,
                      to: i + 1 < bars.length ? bars[i + 1]!.time : b.time + interval,
                      color: withTransp(palette[i]!, 90),
                  }
                : null,
        )
        .filter((x): x is NonNullable<typeof x> => x != null);

    return { series, fills, backgrounds, values };
}

export const WTT_INPUTS = INPUTS;
export const WTT_TITLE = TITLE;
export const WTT_SHORT_TITLE = SHORT_TITLE;
