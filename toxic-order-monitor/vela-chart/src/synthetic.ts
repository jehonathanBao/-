/**
 * Synthetic demo market-data provider for @luxalgo/vela.
 *
 * Generates deterministic random-walk OHLCV bars per symbol/timeframe and ticks
 * the forming candle live. Used for local previews and offline demos — never in
 * production. Same tickers as Binance spot so the UI behaves identically.
 */
import type {
    BarRange,
    DataProvider,
    ProviderInfo,
    SymbolDescriptor,
    SymbolInfo,
} from '@luxalgo/vela/plugin';

/** 取消订阅函数 */
type Unsubscribe = () => void;

interface OHLCV {
    time: number;
    open: number;
    high: number;
    low: number;
    close: number;
    volume?: number;
}

const TF_MS: Record<string, number> = {
    '1': 60_000, '3': 180_000, '5': 300_000, '15': 900_000, '30': 1_800_000,
    '60': 3_600_000, '120': 7_200_000, '240': 14_400_000, '360': 21_600_000,
    '480': 28_800_000, '720': 43_200_000,
    D: 86_400_000, W: 604_800_000, M: 2_592_000_000,
};

const TF_ALIAS: Record<string, string> = {
    '1m': '1', '3m': '3', '5m': '5', '15m': '15', '30m': '30',
    '1h': '60', '2h': '120', '4h': '240', '6h': '360', '8h': '480', '12h': '720',
    '1d': 'D', '1D': 'D', '1w': 'W', '1W': 'W', '1M': 'M',
};

interface DemoSymbol { ticker: string; name: string; base: number; vol: number; type?: string; }

const SYMBOLS: DemoSymbol[] = [
    { ticker: 'BTCUSDT', name: 'Bitcoin / TetherUS', base: 97_500, vol: 0.004 },
    { ticker: 'ETHUSDT', name: 'Ethereum / TetherUS', base: 3_420, vol: 0.005 },
    { ticker: 'SOLUSDT', name: 'Solana / TetherUS', base: 172, vol: 0.007 },
    { ticker: 'BNBUSDT', name: 'BNB / TetherUS', base: 648, vol: 0.005 },
    { ticker: 'XRPUSDT', name: 'XRP / TetherUS', base: 2.35, vol: 0.008 },
    { ticker: 'DOGEUSDT', name: 'Dogecoin / TetherUS', base: 0.32, vol: 0.009 },
    { ticker: 'HYPEUSDT', name: 'Hyperliquid / TetherUS', base: 24.8, vol: 0.01 },
    { ticker: 'ADAUSDT', name: 'Cardano / TetherUS', base: 0.98, vol: 0.008 },
    { ticker: 'AVAXUSDT', name: 'Avalanche / TetherUS', base: 38.5, vol: 0.008 },
    { ticker: 'LINKUSDT', name: 'Chainlink / TetherUS', base: 22.4, vol: 0.008 },
    { ticker: 'TONUSDT', name: 'Toncoin / TetherUS', base: 5.42, vol: 0.007 },
    { ticker: 'SUIUSDT', name: 'Sui / TetherUS', base: 4.68, vol: 0.009 },
    // 币股（Binance 现货代币化股票，ticker 同真实品种一致，均带 B 后缀）
    { ticker: 'AAPLBUSDT', name: 'Apple / TetherUS', base: 232, vol: 0.012, type: 'stock' },
    { ticker: 'NVDABUSDT', name: 'NVIDIA / TetherUS', base: 138, vol: 0.015, type: 'stock' },
    { ticker: 'TSLABUSDT', name: 'Tesla / TetherUS', base: 248, vol: 0.016, type: 'stock' },
    { ticker: 'MSFTBUSDT', name: 'Microsoft / TetherUS', base: 428, vol: 0.011, type: 'stock' },
    { ticker: 'GOOGLBUSDT', name: 'Alphabet / TetherUS', base: 176, vol: 0.011, type: 'stock' },
    { ticker: 'AMZNBUSDT', name: 'Amazon / TetherUS', base: 205, vol: 0.012, type: 'stock' },
    { ticker: 'METABUSDT', name: 'Meta / TetherUS', base: 585, vol: 0.013, type: 'stock' },
    { ticker: 'NFLXBUSDT', name: 'Netflix / TetherUS', base: 762, vol: 0.012, type: 'stock' },
    { ticker: 'COINBUSDT', name: 'Coinbase / TetherUS', base: 265, vol: 0.018, type: 'stock' },
    { ticker: 'MSTRBUSDT', name: 'MicroStrategy / TetherUS', base: 340, vol: 0.02, type: 'stock' },
];

function hashStr(s: string): number {
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); }
    return h >>> 0;
}

function mulberry32(seed: number): () => number {
    let a = seed >>> 0;
    return () => {
        a |= 0; a = (a + 0x6d2b79f5) | 0;
        let t = Math.imul(a ^ (a >>> 15), 1 | a);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
}

function normalizeTf(tf: string): string {
    return TF_MS[tf] ? tf : (TF_ALIAS[tf] ?? TF_ALIAS[tf.toLowerCase()] ?? '60');
}

export class SyntheticProvider implements DataProvider {
    info(): ProviderInfo {
        return {
            name: 'demo',
            displayName: 'Demo（模拟数据）',
            supportedTimeframes: ['1', '5', '15', '30', '60', '240', 'D', 'W', 'M'],
            capabilities: { enumerate: true, stream: true, symbolInfo: true },
        };
    }

    async listSymbols(): Promise<SymbolDescriptor[]> {
        return SYMBOLS.map((s) => ({
            ticker: s.ticker,
            description: s.name,
            type: s.type ?? 'crypto',
            provider: 'demo',
        }));
    }

    async getSymbolInfo(ticker: string): Promise<SymbolInfo | undefined> {
        const s = SYMBOLS.find((x) => x.ticker === ticker.toUpperCase());
        if (!s) return undefined;
        return { ticker: s.ticker, description: s.name, type: 'crypto', basePrice: s.base };
    }

    private series(ticker: string, timeframe: string): { spec: DemoSymbol; tf: string; tfMs: number } {
        const t = ticker.toUpperCase();
        const spec = SYMBOLS.find((x) => x.ticker === t) ?? SYMBOLS[0];
        const tf = normalizeTf(timeframe);
        return { spec, tf, tfMs: TF_MS[tf] };
    }

    /** Deterministic walk: the same symbol+timeframe always replays the same history. */
    private buildBars(ticker: string, timeframe: string, endTime: number, count: number): OHLCV[] {
        const { spec, tf, tfMs } = this.series(ticker, timeframe);
        const rng = mulberry32(hashStr(`${spec.ticker}|${tf}`));
        const end = Math.floor(endTime / tfMs) * tfMs;
        // Walk backwards from a "current" anchor so the latest price hovers near base.
        const closes: number[] = new Array(count);
        let c = spec.base;
        closes[count - 1] = c;
        for (let i = count - 2; i >= 0; i--) {
            c = c / (1 + (rng() - 0.485) * spec.vol * 2);
            closes[i] = c;
        }
        const bars: OHLCV[] = [];
        const r2 = mulberry32(hashStr(`${spec.ticker}|${tf}|shape`));
        for (let i = 0; i < count; i++) {
            const open = i === 0 ? closes[0] / (1 + (r2() - 0.5) * spec.vol) : closes[i - 1];
            const close = closes[i];
            const spread = Math.abs(close - open) + close * spec.vol * 0.6 * r2();
            const high = Math.max(open, close) + spread * r2();
            const low = Math.min(open, close) - spread * r2();
            bars.push({
                time: end - (count - 1 - i) * tfMs,
                open, high, low, close,
                volume: Math.round((0.4 + r2() * 1.8) * 1000),
            });
        }
        return bars;
    }

    async getBars(ticker: string, timeframe: string, range: BarRange): Promise<OHLCV[]> {
        const { tfMs } = this.series(ticker, timeframe);
        const limit = Math.min(range.limit ?? 500, 1500);
        const to = range.to ?? Date.now();
        const startBoundary = range.from != null ? Math.ceil(range.from / tfMs) * tfMs : undefined;
        const naturalStart = Math.floor(to / tfMs) * tfMs - (limit - 1) * tfMs;
        const start = startBoundary != null ? Math.max(startBoundary, naturalStart - (limit - 1) * tfMs) : naturalStart;
        const count = Math.max(1, Math.min(limit, Math.round((Math.floor(to / tfMs) * tfMs - start) / tfMs) + 1));
        return this.buildBars(ticker, timeframe, to, count);
    }

    subscribe(ticker: string, timeframe: string, onBar: (bar: OHLCV) => void): Unsubscribe {
        const { spec, tfMs } = this.series(ticker, timeframe);
        const rng = mulberry32((hashStr(`${spec.ticker}|live|${Date.now() >> 20}`)));
        let history = this.buildBars(ticker, timeframe, Date.now(), 120);
        let forming: OHLCV = { ...history[history.length - 1] };
        let boundary = forming.time + tfMs;

        const id = setInterval(() => {
            const now = Date.now();
            if (now >= boundary) {
                history = [...history.slice(-119), { ...forming }];
                forming = {
                    time: boundary, open: forming.close, high: forming.close,
                    low: forming.close, close: forming.close, volume: 0,
                };
                boundary += tfMs;
            }
            const drift = (rng() - 0.5) * spec.vol * 0.35;
            forming.close = Math.max(forming.close * (1 + drift), spec.base * 0.01);
            forming.high = Math.max(forming.high, forming.close);
            forming.low = Math.min(forming.low, forming.close);
            forming.volume = (forming.volume ?? 0) + Math.round(rng() * 40);
            onBar({ ...forming });
        }, 900);

        // Emit the current forming bar immediately so the chart paints without waiting.
        queueMicrotask(() => onBar({ ...forming }));
        return () => clearInterval(id);
    }
}
