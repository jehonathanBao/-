/**
 * 右侧自选表（仿 TV）：自选行情列表 + 当前品种详情（实时价、24h 统计、表现）。
 *
 * - 列表 5 秒刷新一次 24h 行情；点行切换图表品种；悬停 × 删除；+ 添加
 * - 详情随图表品种变化（监听 workspace state:changed），30 秒刷新一次
 * - 自选名单存 localStorage
 * - 文案写英文原文，走 zh.ts 翻译层（默认中文，EN 切换生效）
 */
import type { VelaWorkspace } from '@luxalgo/vela/workspace';
import {
    MarketSource, Ticker24h,
    fmtPrice, fmtCompact, fmtPct,
} from './market';

const WL_KEY = 'vela-watchlist';
const DEFAULT_WL = ['BTCUSDT', 'ETHUSDT', 'SOLUSDT', 'BNBUSDT', 'AAPLBUSDT', 'TSLABUSDT', 'NVDABUSDT'];

const DOT_COLORS = ['#f7931a', '#627eea', '#00ffa3', '#f3ba2f', '#e6007a', '#26a17b', '#9945ff', '#ff4d67'];

function dotColor(sym: string): string {
    let h = 0;
    for (const c of sym) h = (h * 31 + c.charCodeAt(0)) >>> 0;
    return DOT_COLORS[h % DOT_COLORS.length];
}

function loadList(): string[] {
    try {
        const raw = localStorage.getItem(WL_KEY);
        if (raw) {
            const arr = JSON.parse(raw) as string[];
            if (Array.isArray(arr) && arr.length) return arr.map((s) => s.toUpperCase());
        }
    } catch { /* ignore */ }
    return [...DEFAULT_WL];
}

function dirClass(v: number): string {
    if (!isFinite(v) || v === 0) return '';
    return v > 0 ? 'up' : 'down';
}

function signed(v: number, fmt: (n: number) => string): string {
    if (!isFinite(v)) return '—';
    return (v > 0 ? '+' : '') + fmt(v);
}

export function initWatchlist(ws: VelaWorkspace, source: MarketSource): void {
    const panel = document.getElementById('wl-panel');
    if (!panel) return;

    panel.innerHTML = `
        <div class="wl-sec">
            <div class="wl-head">
                <span class="wl-title">Watchlist</span>
                <span class="wl-head-btns">
                    <button class="wl-icon-btn" id="wl-add-btn" title="Add symbol">＋</button>
                </span>
            </div>
            <div class="wl-add" id="wl-add-box" hidden>
                <input id="wl-add-input" placeholder="Enter a ticker, e.g. BTCUSDT" spellcheck="false" />
                <button id="wl-add-ok">Add</button>
                <button id="wl-add-cancel">Cancel</button>
            </div>
            <div class="wl-cols"><span>Symbol</span><span>Last</span><span>Chg</span><span>Chg%</span></div>
            <div class="wl-rows" id="wl-rows"></div>
        </div>
        <div class="wl-sec wl-detail">
            <div class="wl-d-sym"><span class="wl-d-ticker" id="wl-d-ticker">—</span></div>
            <div class="wl-d-price"><span class="wl-d-last" id="wl-d-last">—</span><span class="wl-d-chg" id="wl-d-chg"></span></div>
            <div class="wl-d-stats">
                <div><label>24h High</label><b id="wl-d-high">—</b></div>
                <div><label>24h Low</label><b id="wl-d-low">—</b></div>
                <div><label>24h Volume</label><b id="wl-d-vol">—</b></div>
            </div>
            <div class="wl-d-perf-t">Statistics</div>
            <div class="wl-d-perf" id="wl-d-perf"></div>
        </div>`;

    let list = loadList();
    const rowsEl = panel.querySelector<HTMLElement>('#wl-rows')!;
    const save = () => { try { localStorage.setItem(WL_KEY, JSON.stringify(list)); } catch { /* ignore */ } };

    const rowEls = new Map<string, HTMLElement>();
    function renderRows() {
        rowsEl.innerHTML = '';
        rowEls.clear();
        const cur = ws.active.symbol.toUpperCase();
        for (const sym of list) {
            const row = document.createElement('div');
            row.className = 'wl-row' + (sym === cur ? ' active' : '');
            row.dataset.sym = sym;
            row.innerHTML = `
                <span class="wl-c-sym"><i class="wl-dot" style="background:${dotColor(sym)}">${sym[0]}</i><em>${sym}</em></span>
                <span class="wl-c-last">—</span>
                <span class="wl-c-chg">—</span>
                <span class="wl-c-pct">—</span>
                <button class="wl-del" title="Remove">×</button>`;
            row.addEventListener('click', (e) => {
                if ((e.target as HTMLElement).closest('.wl-del')) return;
                ws.active.setSymbol(sym);
            });
            row.querySelector('.wl-del')!.addEventListener('click', () => {
                list = list.filter((s) => s !== sym);
                save();
                renderRows();
                void refreshTickers();
            });
            rowsEl.appendChild(row);
            rowEls.set(sym, row);
        }
    }

    function paintTicker(t: Ticker24h): void {
        const row = rowEls.get(t.symbol);
        if (!row) return;
        const set = (sel: string, text: string, cls: string) => {
            const el = row.querySelector<HTMLElement>(sel)!;
            el.textContent = text;
            el.classList.remove('up', 'down');
            if (cls) el.classList.add(cls);
        };
        set('.wl-c-last', fmtPrice(t.lastPrice), '');
        set('.wl-c-chg', signed(t.priceChange, fmtPrice), dirClass(t.priceChange));
        set('.wl-c-pct', fmtPct(t.priceChangePercent), dirClass(t.priceChangePercent));
    }

    let ticking = false;
    async function refreshTickers(): Promise<void> {
        if (ticking || !list.length) return;
        ticking = true;
        try {
            const arr = await source.tickers24h(list);
            arr.forEach(paintTicker);
        } catch { /* 网络抖动时保留旧值 */ }
        ticking = false;
    }

    // ── 详情 ──
    const dTicker = panel.querySelector<HTMLElement>('#wl-d-ticker')!;
    const dLast = panel.querySelector<HTMLElement>('#wl-d-last')!;
    const dChg = panel.querySelector<HTMLElement>('#wl-d-chg')!;
    const dHigh = panel.querySelector<HTMLElement>('#wl-d-high')!;
    const dLow = panel.querySelector<HTMLElement>('#wl-d-low')!;
    const dVol = panel.querySelector<HTMLElement>('#wl-d-vol')!;
    const dPerf = panel.querySelector<HTMLElement>('#wl-d-perf')!;
    let detailSym = '';

    const PERF_LABELS: Array<[string, keyof import('./market').PerfStats]> = [
        ['4H', 'h4'], ['1D', 'd1'], ['3D', 'd3'], ['7D', 'd7'], ['30D', 'd30'], ['90D', 'd90'],
    ];

    async function refreshDetail(force = false): Promise<void> {
        const sym = ws.active.symbol.toUpperCase();
        if (!force && sym === detailSym) return;
        detailSym = sym;
        dTicker.textContent = sym;
        try {
            const s = await source.symbolStats(sym);
            if (ws.active.symbol.toUpperCase() !== sym) return; // 切换了，丢弃
            dLast.textContent = fmtPrice(s.lastPrice);
            dChg.textContent = `${signed(s.priceChange, fmtPrice)}  ${fmtPct(s.priceChangePercent)}`;
            dChg.className = 'wl-d-chg ' + dirClass(s.priceChange);
            dHigh.textContent = fmtPrice(s.highPrice);
            dLow.textContent = fmtPrice(s.lowPrice);
            dVol.textContent = fmtCompact(s.quoteVolume);
            dPerf.innerHTML = PERF_LABELS.map(([label, k]) => {
                const v = s.perf[k];
                return `<div class="wl-perf-box ${dirClass(v ?? NaN)}"><b>${fmtPct(v)}</b><span>${label}</span></div>`;
            }).join('');
        } catch {
            dLast.textContent = '—';
        }
    }

    // ── 添加 ──
    const addBox = panel.querySelector<HTMLElement>('#wl-add-box')!;
    const addInput = panel.querySelector<HTMLInputElement>('#wl-add-input')!;
    panel.querySelector('#wl-add-btn')!.addEventListener('click', () => {
        addBox.hidden = !addBox.hidden;
        if (!addBox.hidden) addInput.focus();
    });
    panel.querySelector('#wl-add-cancel')!.addEventListener('click', () => { addBox.hidden = true; });
    const doAdd = () => {
        const sym = addInput.value.trim().toUpperCase();
        if (!sym) return;
        if (!list.includes(sym)) {
            list.push(sym);
            save();
            renderRows();
            void refreshTickers();
        }
        addInput.value = '';
        addBox.hidden = true;
    };
    panel.querySelector('#wl-add-ok')!.addEventListener('click', doAdd);
    addInput.addEventListener('keydown', (e) => { if (e.key === 'Enter') doAdd(); });

    // ── 启动 ──
    renderRows();
    void refreshTickers();
    void refreshDetail(true);
    setInterval(refreshTickers, 5000);
    setInterval(() => void refreshDetail(true), 30000);
    let lastSym = ws.active.symbol;
    setInterval(() => {
        const cur = ws.active.symbol;
        if (cur !== lastSym) {
            lastSym = cur;
            renderRows(); // 高亮当前行
            void refreshTickers();
            void refreshDetail(true);
        }
    }, 1000);
}
