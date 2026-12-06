/**
 * 窗格高度记忆。
 *
 * 用户拖动窗格分隔条调整高度后记住设置；切换币种（或任何导致高度
 * 重置的情况）时自动恢复；刷新页面后也恢复。高度对所有币种统一。
 *
 * 原理：Vela renderer 把各窗格高度存为 scene pane 的 heightWeight。
 * 这里轮询读取，变化即保存；检测到币种切换则写回保存值。
 */
import type { VelaWorkspace } from '@luxalgo/vela/workspace';

const KEY = 'vela-pane-heights-v1';

type SavedHeights = Record<string, number>;

function getRenderer(ws: VelaWorkspace): any | null {
    try {
        return (ws.active as any)?.inner?.panesControl?.controller?.renderer ?? null;
    } catch {
        return null;
    }
}

function readHeights(ws: VelaWorkspace): SavedHeights | null {
    const r = getRenderer(ws);
    if (!r?.scene || typeof r.scene.orderedPanes !== 'function') return null;
    const out: SavedHeights = {};
    try {
        for (const pn of r.scene.orderedPanes()) {
            if (pn && typeof pn.id === 'string' && typeof pn.heightWeight === 'number' && pn.heightWeight > 0) {
                out[pn.id] = pn.heightWeight;
            }
        }
    } catch {
        return null;
    }
    return Object.keys(out).length ? out : null;
}

function applyHeights(ws: VelaWorkspace, saved: SavedHeights): boolean {
    const r = getRenderer(ws);
    if (!r?.scene || typeof r.scene.orderedPanes !== 'function') return false;
    let changed = false;
    try {
        for (const pn of r.scene.orderedPanes()) {
            const v = saved[pn.id];
            if (typeof v === 'number' && v > 0 && Math.abs((pn.heightWeight ?? 0) - v) > 1e-9) {
                pn.heightWeight = v;
                changed = true;
            }
        }
        if (changed) {
            if (typeof r.layoutPanes === 'function') r.layoutPanes();
            if (r.scheduler && typeof r.scheduler.invalidate === 'function') r.scheduler.invalidate(4);
        }
    } catch {
        return false;
    }
    return true;
}

function loadSaved(): SavedHeights | null {
    try {
        const raw = localStorage.getItem(KEY);
        if (!raw) return null;
        const o = JSON.parse(raw);
        if (o && typeof o === 'object') {
            const out: SavedHeights = {};
            for (const k of Object.keys(o)) {
                if (typeof o[k] === 'number' && o[k] > 0) out[k] = o[k];
            }
            return Object.keys(out).length ? out : null;
        }
    } catch {
        /* ignore */
    }
    return null;
}

function saveHeights(h: SavedHeights): void {
    try {
        localStorage.setItem(KEY, JSON.stringify(h));
    } catch {
        /* ignore */
    }
}

export function initPaneHeights(ws: VelaWorkspace): void {
    let last: SavedHeights | null = null;
    let lastSymbol: string | null = null;
    let cooldownUntil = 0; // 恢复后短时间内不保存（防止把重置值当用户拖动存下来）

    const getSymbol = (): string | null => {
        try {
            const s = (ws.active as any)?.symbol;
            return typeof s === 'string' ? s : null;
        } catch {
            return null;
        }
    };

    const saveNow = (): void => {
        const cur = readHeights(ws);
        if (cur) {
            saveHeights(cur);
            last = cur;
        }
    };

    // 拖动结束（pointerup）立刻保存，不等轮询
    const host = document.querySelector('#app');
    if (host) {
        let downSnap: string | null = null;
        host.addEventListener('pointerdown', () => {
            const cur = readHeights(ws);
            downSnap = cur ? JSON.stringify(cur) : null;
        });
        host.addEventListener('pointerup', () => {
            if (downSnap === null) return;
            const cur = readHeights(ws);
            const curStr = cur ? JSON.stringify(cur) : null;
            if (curStr && curStr !== downSnap) saveNow();
            downSnap = null;
        });
    }

    // 启动：等图表就绪后恢复上次保存的高度
    const saved = loadSaved();
    if (saved) {
        const t = setInterval(() => {
            const cur = readHeights(ws);
            if (!cur) return;
            if (applyHeights(ws, saved)) {
                clearInterval(t);
                last = { ...saved };
                cooldownUntil = Date.now() + 3000;
            }
        }, 1000);
        setTimeout(() => clearInterval(t), 15000);
    }

    // 轮询：保存用户拖动；币种切换时恢复
    setInterval(() => {
        const cur = readHeights(ws);
        if (!cur) return;
        const sym = getSymbol();

        if (lastSymbol !== null && sym !== null && sym !== lastSymbol) {
            // 币种切换：恢复保存的高度（多试几次，防止重置发生在恢复之后）
            const s = loadSaved();
            if (s) {
                let attempts = 0;
                const t = setInterval(() => {
                    attempts++;
                    const cur2 = readHeights(ws);
                    // 高度已符合保存值 → 停止；超过 10 次也停止
                    if (!cur2 || JSON.stringify(cur2) === JSON.stringify(s) || attempts > 10) {
                        clearInterval(t);
                        return;
                    }
                    applyHeights(ws, s);
                }, 500);
                setTimeout(() => clearInterval(t), 6000);
                last = { ...s };
                cooldownUntil = Date.now() + 6000;
                lastSymbol = sym;
                return;
            }
        }
        lastSymbol = sym;

        // 用户拖动了分隔条 → 保存（冷却期内跳过，避免误存重置值）
        if (Date.now() < cooldownUntil) {
            last = cur;
            return;
        }
        if (last && JSON.stringify(last) !== JSON.stringify(cur)) {
            saveHeights(cur);
        }
        last = cur;
    }, 2000);
}
