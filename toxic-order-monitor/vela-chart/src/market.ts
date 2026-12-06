/**
 * 自选表 / 品种详情的数据层。
 *
 * 两种模式：
 * - live：币安现货公开接口 api.binance.com（无需 Key）
 *   - 24h 行情：GET /api/v3/ticker/24hr?symbols=["BTCUSDT",...]
 *   - 表现统计：GET /api/v3/klines?symbol=X&interval=1d&limit=400
 * - demo：用 SyntheticProvider 的确定性模拟数据同样口径计算
 *
 * 以 .P 结尾的合约 ticker（如 BTCUSDT.P）取统计时自动用现货等价（BTCUSDT）。
 */
import { SyntheticProvider } from './synthetic';

export interface Ticker24h {
    symbol: string;
    lastPrice: number;
    priceChange: number;
    priceChangePercent: number;
    highPrice: number;
    lowPrice: number;
    volume: number;
    quoteVolume: number;
}

export interface PerfStats {
    h4: number | null;
    d1: number | null;
    d3: number | null;
    d7: number | null;
    d30: number | null;
    d90: number | null;
}

export interface SymbolStats extends Ticker24h {
    perf: PerfStats;
}

export interface MarketSource {
    tickers24h(symbols: string[]): Promise<Ticker24h[]>;
    symbolStats(symbol: string): Promise<SymbolStats>;
}

/** 合约 ticker 转现货等价：BTCUSDT.P -> BTCUSDT */
export function spotOf(ticker: string): string {
    const t = ticker.toUpperCase();
    return t.endsWith('.P') ? t.slice(0, -2) : t;
}

// ── 数字格式 ──────────────────────────────────────────────

/** 按量级格式化价格（仿 TV：大数千分位 + 小数位自适应） */
export function fmtPrice(p: number): string {
    if (!isFinite(p)) return '—';
    if (p >= 1000) return p.toLocaleString('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    if (p >= 100) return p.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    if (p >= 1) return p.toFixed(3).replace(/0$/, '');
    if (p >= 0.01) return p.toFixed(4);
    return p.toPrecision(3);
}

/** 28.73K / 1.24M / 2.72B */
export function fmtCompact(v: number): string {
    if (!isFinite(v)) return '—';
    const a = Math.abs(v);
    if (a >= 1e9) return (v / 1e9).toFixed(2) + 'B';
    if (a >= 1e6) return (v / 1e6).toFixed(2) + 'M';
    if (a >= 1e3) return (v / 1e3).toFixed(2) + 'K';
    return v.toFixed(2);
}

export function fmtPct(p: number | null): string {
    if (p === null || !isFinite(p)) return '—';
    return (p >= 0 ? '+' : '') + p.toFixed(2) + '%';
}

// ── live：币安现货 ────────────────────────────────────────

const SPOT = 'https://api.binance.com/api/v3'; // VPS 部署版直连

interface RawTicker {
    symbol: string;
    lastPrice: string;
    priceChange: string;
    priceChangePercent: string;
    highPrice: string;
    lowPrice: string;
    volume: string;
    quoteVolume: string;
}

function toTicker(r: RawTicker): Ticker24h {
    return {
        symbol: r.symbol,
        lastPrice: parseFloat(r.lastPrice),
        priceChange: parseFloat(r.priceChange),
        priceChangePercent: parseFloat(r.priceChangePercent),
        highPrice: parseFloat(r.highPrice),
        lowPrice: parseFloat(r.lowPrice),
        volume: parseFloat(r.volume),
        quoteVolume: parseFloat(r.quoteVolume),
    };
}

function perfFromDailyCloses(
    daily: { time: number; close: number }[],
    hourly?: { time: number; close: number }[],
): PerfStats {
    const empty: PerfStats = { h4: null, d1: null, d3: null, d7: null, d30: null, d90: null };
    if (daily.length < 2) return empty;
    const closes = daily.map((d) => d.close);
    const last = closes[closes.length - 1];
    const pct = (past: number | undefined): number | null =>
        past !== undefined && past > 0 ? ((last - past) / past) * 100 : null;
    const at = (daysAgo: number): number | undefined => closes[closes.length - 1 - daysAgo];
    let h4: number | null = null;
    if (hourly && hourly.length >= 5) {
        const hLast = hourly[hourly.length - 1].close;
        const hPast = hourly[hourly.length - 5].close;
        if (hPast > 0) h4 = ((hLast - hPast) / hPast) * 100;
    }
    return {
        h4,
        d1: pct(at(1)), d3: pct(at(3)), d7: pct(at(7)),
        d30: pct(at(30)), d90: pct(at(90)),
    };
}

export class BinanceMarketSource implements MarketSource {
    async tickers24h(symbols: string[]): Promise<Ticker24h[]> {
        const uniq = [...new Set(symbols.map((s) => s.toUpperCase()))];
        const spot = [...new Set(uniq.map(spotOf))];
        if (!spot.length) return [];
        const bySym = new Map<string, Ticker24h>();
        try {
            const url = `${SPOT}/ticker/24hr?symbols=${encodeURIComponent(JSON.stringify(spot))}`;
            const res = await fetch(url);
            if (!res.ok) throw new Error(`ticker/24hr HTTP ${res.status}`);
            const arr = (await res.json()) as RawTicker[];
            arr.forEach((r) => bySym.set(r.symbol, toTicker(r)));
        } catch {
            // 批量失败（常因某个坏品种）→ 逐个拉，坏的跳过
            const results = await Promise.allSettled(
                spot.map(async (s) => {
                    const res = await fetch(`${SPOT}/ticker/24hr?symbol=${s}`);
                    if (!res.ok) throw new Error(`ticker/24hr HTTP ${res.status}`);
                    return toTicker((await res.json()) as RawTicker);
                }),
            );
            results.forEach((r, i) => { if (r.status === 'fulfilled') bySym.set(spot[i], r.value); });
        }
        return uniq.map((s) => {
            const t = bySym.get(spotOf(s));
            if (t) return { ...t, symbol: s };
            return {
                symbol: s, lastPrice: NaN, priceChange: NaN, priceChangePercent: NaN,
                highPrice: NaN, lowPrice: NaN, volume: NaN, quoteVolume: NaN,
            };
        });
    }

    async symbolStats(symbol: string): Promise<SymbolStats> {
        const s = spotOf(symbol);
        const [tickers, klines, hklines] = await Promise.all([
            this.tickers24h([s]),
            fetch(`${SPOT}/klines?symbol=${s}&interval=1d&limit=400`).then(async (r) => {
                if (!r.ok) throw new Error(`klines HTTP ${r.status}`);
                return (await r.json()) as number[][];
            }),
            fetch(`${SPOT}/klines?symbol=${s}&interval=1h&limit=10`).then(async (r) => {
                if (!r.ok) return [] as number[][];
                return (await r.json()) as number[][];
            }).catch(() => [] as number[][]),
        ]);
        const t = tickers[0];
        const daily = klines.map((k) => ({ time: k[0], close: Number(k[4]) }));
        const hourly = hklines.map((k) => ({ time: k[0], close: Number(k[4]) }));
        return { ...t, symbol: symbol.toUpperCase(), perf: perfFromDailyCloses(daily, hourly) };
    }
}

// ── demo：模拟数据 ────────────────────────────────────────

export class DemoMarketSource implements MarketSource {
    constructor(private provider: SyntheticProvider) {}

    async tickers24h(symbols: string[]): Promise<Ticker24h[]> {
        const out: Ticker24h[] = [];
        for (const s of symbols) {
            // 与图表默认 1h 周期共用同一随机游走序列：最新价≈图表实时价，
            // 24h 涨跌取 24 根 1h bar 之前（之前用日线序列，和图表不是同一条线，价格对不上）
            const bars = await this.provider.getBars(s, '60', { limit: 48 });
            if (bars.length < 25) throw new Error(`no demo data for ${s}`);
            const last = bars[bars.length - 1];
            const dayAgo = bars[bars.length - 25];
            const chg = last.close - dayAgo.close;
            let volume = 0, quoteVolume = 0, high = -Infinity, low = Infinity;
            for (const b of bars.slice(-24)) {
                volume += b.volume ?? 0;
                quoteVolume += (b.volume ?? 0) * b.close;
                if (b.high > high) high = b.high;
                if (b.low < low) low = b.low;
            }
            out.push({
                symbol: s.toUpperCase(),
                lastPrice: last.close,
                priceChange: chg,
                priceChangePercent: (chg / dayAgo.close) * 100,
                highPrice: high,
                lowPrice: low,
                volume,
                quoteVolume,
            });
        }
        return out;
    }

    async symbolStats(symbol: string): Promise<SymbolStats> {
        const [h1, daily] = await Promise.all([
            this.provider.getBars(spotOf(symbol), '60', { limit: 48 }),
            this.provider.getBars(spotOf(symbol), 'D', { limit: 400 }),
        ]);
        if (h1.length < 25 || daily.length < 2) throw new Error(`no demo data for ${symbol}`);
        const last = h1[h1.length - 1];
        const dayAgo = h1[h1.length - 25];
        const chg = last.close - dayAgo.close;
        let volume = 0, quoteVolume = 0, high = -Infinity, low = Infinity;
        for (const b of h1.slice(-24)) {
            volume += b.volume ?? 0;
            quoteVolume += (b.volume ?? 0) * b.close;
            if (b.high > high) high = b.high;
            if (b.low < low) low = b.low;
        }
        return {
            symbol: symbol.toUpperCase(),
            lastPrice: last.close,
            priceChange: chg,
            priceChangePercent: (chg / dayAgo.close) * 100,
            highPrice: high,
            lowPrice: low,
            volume,
            quoteVolume,
            perf: perfFromDailyCloses(
                daily.map((b) => ({ time: b.time, close: b.close })),
                h1.map((b) => ({ time: b.time, close: b.close })),
            ),
        };
    }
}
