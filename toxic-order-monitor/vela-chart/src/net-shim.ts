/**
 * 币安国内直连垫片。
 *
 * api.binance.com 在部分地区会返回 451 / 直接被墙，导致品种目录拉不到、
 * 图表报 "No registered provider serves"。data-api.binance.vision 是币安官方的
 * 纯行情接口（现货 K 线 / exchangeInfo / WS 订阅），数据与主站完全一致，
 * 且通常不受地域限制。
 *
 * 库本身写死了 host 且没有 configure 钩子，所以在应用层统一重写：
 *   https://api.binance.com            → https://data-api.binance.vision
 *   wss://stream.binance.com:9443     → wss://data-stream.binance.vision
 * 期货域名（fapi.binance.com / fstream.binance.com）没有官方镜像，保持原样。
 * Coinbase / Hyperliquid 不动。
 *
 * 必须在任何行情请求发出前调用一次（main.ts 入口最先执行）。
 */
const REST_REWRITE: Record<string, string> = {
    'api.binance.com': 'data-api.binance.vision',
};

const WS_REWRITE: Record<string, string> = {
    'stream.binance.com:9443': 'data-stream.binance.vision',
};

export function rewriteBinanceUrl(url: string): string {
    let u: URL;
    try {
        u = new URL(url);
    } catch {
        return url; // 相对路径或非法 URL，原样放过
    }
    if (u.protocol === 'http:' || u.protocol === 'https:') {
        const host = REST_REWRITE[u.host];
        if (host) {
            u.host = host;
            return u.toString();
        }
    }
    if (u.protocol === 'ws:' || u.protocol === 'wss:') {
        const host = WS_REWRITE[u.host];
        if (host) {
            u.hostname = host;
            u.port = '';
            return u.toString();
        }
    }
    return url;
}

export function installBinanceShim(): void {
    const origFetch = globalThis.fetch.bind(globalThis);
    const patchedFetch = (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
        if (typeof input === 'string') return origFetch(rewriteBinanceUrl(input), init);
        if (input instanceof URL) return origFetch(rewriteBinanceUrl(input.toString()), init);
        if (typeof Request !== 'undefined' && input instanceof Request) {
            const rewritten = rewriteBinanceUrl(input.url);
            if (rewritten !== input.url) return origFetch(new Request(rewritten, input), init);
        }
        return origFetch(input, init);
    };
    globalThis.fetch = patchedFetch as typeof fetch;

    const OrigWS = globalThis.WebSocket;
    if (typeof OrigWS !== 'undefined') {
        const PatchedWS = function (url: string | URL, protocols?: string | string[]) {
            const u = typeof url === 'string' ? rewriteBinanceUrl(url) : rewriteBinanceUrl(url.toString());
            return new OrigWS(u, protocols as string[]);
        } as unknown as typeof WebSocket;
        PatchedWS.prototype = OrigWS.prototype;
        // WebSocket.OPEN 等静态常量是只读的，用 defineProperty 复制
        for (const k of ['CONNECTING', 'OPEN', 'CLOSING', 'CLOSED'] as const) {
            Object.defineProperty(PatchedWS, k, { value: OrigWS[k] });
        }
        globalThis.WebSocket = PatchedWS;
    }
}
