/**
 * 价格轴固定。
 *
 * 用户要求：
 * - 主图：价格轴固定为现价上下 5%（如现价 8 万 → 显示 7.6 万 ~ 8.4 万），跟随价格移动。
 * - WTT 副窗格：价格轴固定为 0 ~ 50K。
 *
 * 原理：Vela renderer 的 setManualScale(pane, {min, max}) 可锁定某窗格的价格轴。
 * 定时刷新（跟随现价）+ 币种切换时重设。
 */
import type { VelaWorkspace } from '@luxalgo/vela/workspace';

const WTT_MAX = 50000;
const MAIN_PAD = 0.05; // 上下 5%

function getRenderer(ws: VelaWorkspace): any | null {
    try {
        return (ws.active as any)?.inner?.panesControl?.controller?.renderer ?? null;
    } catch {
        return null;
    }
}

function getPanes(r: any): any[] {
    try {
        return r?.scene?.orderedPanes?.() ?? [];
    } catch {
        return [];
    }
}

/** 从 K 线取现价（最后一根收盘） */
function getLastPrice(ws: VelaWorkspace): number | null {
    try {
        const cell = ws.active as any;
        const bars = cell?.controller?.bars ?? cell?.inner?.panesControl?.controller?.bars;
        if (Array.isArray(bars) && bars.length) {
            const c = bars[bars.length - 1]?.close;
            if (typeof c === 'number' && c > 0) return c;
        }
    } catch { /* ignore */ }
    return null;
}

function applyScales(ws: VelaWorkspace): void {
    const r = getRenderer(ws);
    if (!r || typeof r.setManualScale !== 'function') return;
    const panes = getPanes(r);
    if (!panes.length) return;
    const price = getLastPrice(ws);
    try {
        for (const pn of panes) {
            if (pn.id === 'price') {
                if (price) {
                    r.setManualScale(pn, {
                        min: price * (1 - MAIN_PAD),
                        max: price * (1 + MAIN_PAD),
                    });
                }
            } else {
                // WTT 等副窗格固定 0~50K
                r.setManualScale(pn, { min: 0, max: WTT_MAX });
            }
        }
    } catch { /* ignore */ }
}

export function initFixedScales(ws: VelaWorkspace): void {
    let lastSymbol: string | null = null;
    const getSymbol = (): string | null => {
        try {
            const s = (ws.active as any)?.symbol;
            return typeof s === 'string' ? s : null;
        } catch {
            return null;
        }
    };

    // 启动后等图表就绪应用
    const t = setInterval(() => {
        if (getLastPrice(ws)) {
            applyScales(ws);
            clearInterval(t);
        }
    }, 1000);
    setTimeout(() => clearInterval(t), 20000);

    // 轮询：只在币种切换时重设默认值；用户手动拖过价格轴后不再干预
    setInterval(() => {
        const sym = getSymbol();
        if (sym !== lastSymbol) {
            lastSymbol = sym;
            // 切币种后等数据加载再应用默认值
            setTimeout(() => applyScales(ws), 3000);
        }
    }, 2000);
}
