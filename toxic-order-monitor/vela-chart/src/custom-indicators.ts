/**
 * 自定义指标（出厂预置列表）。
 *
 * 右侧栏「自定义指标」区：只展示我（开发者）内置的原生指标，
 * 点行应用到图表，× 从图表移除。用户以后发来的指标代码，
 * 由我转译成原生引擎后加到 PRESETS 里。
 * - 持久化：localStorage，重启自动恢复
 * - 文案走 zh.ts 翻译层（全局固定中文）
 */
import type { VelaWorkspace } from '@luxalgo/vela/workspace';

interface CustomIndicator {
    id: string;
    name: string;
    script: string;
    /** 引擎语言：默认 'pine'；WTT 预置用原生 'wtt' 引擎（免 Worker/Function，沙盒可跑） */
    language?: string;
}

const CI_KEY = 'vela-custom-indicators';

/** 出厂预置：WTT（原生）。以后用户发来的指标代码转译后加在这里。 */
const PRESETS: CustomIndicator[] = [
    { id: 'ci-preset-wtt', name: 'WTT Volume Trend', script: '', language: 'wtt' },
];

/** 旧版 Pine 预置 → 原生引擎的就地升级；已下架的预置（FX）直接清理 */
function migrateItem(x: CustomIndicator): CustomIndicator | null {
    if (x.id === 'ci-preset-fx') return null; // FX 已下架
    if (x.id === 'ci-preset-wtt' && x.language === 'pine') return { ...x, script: '', language: 'wtt' };
    return x;
}

function loadCI(): CustomIndicator[] {
    try {
        const raw = localStorage.getItem(CI_KEY);
        if (raw) {
            const arr = JSON.parse(raw) as CustomIndicator[];
            if (Array.isArray(arr)) {
                const list = arr
                    .filter((x) => x && x.id && x.name && (x.script || x.language === 'wtt' || x.language === 'fx'))
                    .map(migrateItem)
                    .filter((x): x is CustomIndicator => x != null);
                // 老用户补上新增的出厂预置
                let changed = list.length !== arr.length;
                for (const p of PRESETS) {
                    if (!list.some((x) => x.id === p.id)) { list.push({ ...p }); changed = true; }
                }
                if (changed || list.some((x, i) => x !== arr[i])) saveCI(list);
                return list;
            }
        }
    } catch { /* ignore */ }
    // 首次运行：写入出厂预置
    saveCI([...PRESETS]);
    return [...PRESETS];
}

function saveCI(list: CustomIndicator[]): void {
    try { localStorage.setItem(CI_KEY, JSON.stringify(list)); } catch { /* ignore */ }
}

export function initCustomIndicators(ws: VelaWorkspace): void {
    const panel = document.getElementById('wl-panel');
    if (!panel) return;
    let list = loadCI();
    const errors = new Map<string, string>(); // id -> 最近一次报错

    // ── 面板区 ──
    const sec = document.createElement('div');
    sec.className = 'wl-sec wl-custom';
    sec.innerHTML = `
        <div class="wl-head">
            <span class="wl-title">Custom indicators</span>
        </div>
        <div class="wl-ci-list" id="wl-ci-list"></div>`;
    panel.appendChild(sec);
    const listEl = sec.querySelector<HTMLElement>('#wl-ci-list')!;

    const isApplied = (id: string): boolean =>
        (ws.active.instances as any[]).some((it) => it?.external && it?.id === id);

    function applyToChart(item: CustomIndicator): void {
        if (isApplied(item.id)) return;
        try {
            ws.active.addExternalIndicator({
                id: item.id, name: item.name, script: item.script, language: item.language ?? 'pine',
            } as any);
        } catch { /* ignore */ }
    }

    function removeFromChart(id: string): void {
        try {
            const cell = ws.active as any;
            const it = (cell.instances as any[]).find((x) => x?.external && x?.id === id);
            if (it) cell.dropInstance(it); // 内部完整清理（实例列表/handle/通知）
        } catch { /* ignore */ }
    }

    function renderList(): void {
        listEl.innerHTML = '';
        if (!list.length) {
            const empty = document.createElement('div');
            empty.className = 'wl-ci-empty';
            empty.textContent = 'No custom indicators yet';
            listEl.appendChild(empty);
            return;
        }
        for (const item of list) {
            const applied = isApplied(item.id);
            const err = errors.get(item.id);
            const row = document.createElement('div');
            row.className = 'wl-ci-row' + (applied ? ' applied' : '');
            row.title = err ? `Script error: ${err}` : (applied ? 'Applied' : '');
            row.innerHTML = `
                <span class="wl-ci-dot ${err ? 'err' : applied ? 'on' : ''}"></span>
                <span class="wl-ci-name"></span>
                <button class="wl-del" title="Remove">×</button>`;
            row.querySelector('.wl-ci-name')!.textContent = item.name;
            row.addEventListener('click', (e) => {
                if ((e.target as HTMLElement).closest('.wl-del')) return;
                applyToChart(item);
                renderList();
            });
            row.querySelector('.wl-del')!.addEventListener('click', () => {
                removeFromChart(item.id);
                errors.delete(item.id);
                list = list.filter((x) => x.id !== item.id);
                saveCI(list);
                renderList();
            });
            listEl.appendChild(row);
        }
    }

    // 监听实例的报错，标红对应行
    function watchErrors(item: CustomIndicator): void {
        try {
            const it = (ws.active.instances as any[]).find((x) => x?.id === item.id);
            const handle = it?.handle;
            if (!handle?.on) return;
            handle.on('error', (p: any) => {
                errors.set(item.id, p?.error?.message || '脚本运行出错');
                renderList();
            });
        } catch { /* ignore */ }
    }

    // ── 启动：恢复已保存的 ──
    // 下架的 FX 预置：从图表上移除残留实例
    try {
        const cell = ws.active as any;
        const fx = (cell.instances as any[])?.find((x) => x?.external && x?.id === 'ci-preset-fx');
        if (fx) cell.dropInstance(fx);
    } catch { /* ignore */ }
    for (const item of list) {
        applyToChart(item);
        watchErrors(item);
    }
    renderList();

    // 跟随图表变化刷新应用状态（用户可能在指标对话框里删了实例）
    setInterval(renderList, 2000);
}
