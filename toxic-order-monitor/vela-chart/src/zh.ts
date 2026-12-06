/**
 * Vela 工作台中文翻译层。
 *
 * Vela 官方没有 UI 多语言机制（所有 chrome 文案硬编码英文），这里在应用层做
 * 运行时翻译：MutationObserver 监听 DOM 变化，对文本节点与 aria-label /
 * placeholder / title 属性做整句词典匹配翻译。指标名、品种代码、时区名、
 * 时间周期等专有名词保持英文。
 *
 * 默认中文，右下角悬浮按钮可切 EN，偏好存 localStorage。
 */
export type Lang = 'zh' | 'en';

const LANG_KEY = 'vela-ui-lang';

/** 英 → 中词典（整句精确匹配）。 */
const DICT: Record<string, string> = {
    // ── 顶栏 ──────────────────────────────────────────────
    'Indicators': '指标',
    'Symbol search': '品种搜索',
    'Symbol Search': '品种搜索',
    'Symbol': '品种',
    'Symbol name': '品种名称',
    'Symbol watermark': '品种水印',
    'Chart settings': '图表设置',
    'Chart style': '图表类型',
    'Chart type': '图表类型',
    'Timeframe': '周期',
    'Change timeframe': '切换周期',
    'Undo': '撤销',
    'Redo': '重做',
    'Alerts': '预警',
    'No alerts yet': '暂无预警',
    'Data window': '数据窗口',
    'Object tree': '对象树',
    'Main chart': '主图',
    'Download screenshot': '下载截图',
    'Search symbol…': '搜索品种…',
    'Search…': '搜索…',
    'Replay': '回放',
    'Show chart': '显示图表',
    'Hide': '隐藏',
    'More': '更多',
    'Settings': '设置',
    'Settings…': '设置…',
    'Close': '关闭',
    'All': '全部',
    'Stocks': '股票',
    'ETFs': 'ETF',
    'Crypto': '加密货币',
    'Futures': '期货',
    'Forex': '外汇',
    'Commodities': '商品',
    'Exchange': '交易所',
    'Add to favorites': '加入收藏',
    // ── 图表类型 ──────────────────────────────────────────
    'Candles': 'K线',
    'Bars': '美国线',
    'Hollow candles': '空心K线',
    'Heikin Ashi': '平均K线',
    'Line': '线形图',
    'Area': '面积图',
    'Baseline': '基准线',
    'Columns': '柱状图',
    // ── 左侧画线工具 ──────────────────────────────────────
    'Cursor': '光标',
    'Lines': '趋势线',
    'Fibonacci': '斐波那契',
    'Patterns': '形态',
    'Measurements': '测量',
    'Shapes': '图形',
    'Text': '文本',
    'Icons': '图标',
    'Measure': '测量',
    'Eraser': '橡皮擦',
    'Eraser (click/drag to delete)': '橡皮擦（点击/拖动删除）',
    'Magnet snap': '磁吸吸附',
    'Stay in drawing mode': '保持绘图模式',
    'Sync drawings on all charts': '所有图表同步绘图',
    'Collapse toolbar': '收起工具栏',
    'Exit drawing mode': '退出绘图模式',
    'Scroll to most recent bar': '滚动到最新K线',
    'Drawings': '绘图',
    'Remove drawings': '删除全部图形',
    'Remove indicators': '删除全部指标',
    'Remove indicator': '删除指标',
    'Move to pane': '移至独立窗格',
    'Reset chart': '重置图表',
    'Reset chart view': '重置图表视图',
    'Zoom in': '放大',
    'Zoom out': '缩小',
    // ── 底部栏 ────────────────────────────────────────────
    'Time zone': '时区',
    'Market Open': '盘中',
    'Market status': '市场状态',
    // ── 设置对话框 ────────────────────────────────────────
    'Style': '样式',
    'Color': '颜色',
    'Color Up': '上涨颜色',
    'Color Down': '下跌颜色',
    'Wick': '影线',
    'Body': '实体',
    'Borders': '边框',
    'Line color': '线条颜色',
    'Width': '线宽',
    'Fill top area': '填充上方区域',
    'Fill bottom area': '填充下方区域',
    'Top line': '上轨线',
    'Bottom line': '下轨线',
    'Top fill': '上部填充',
    'Bottom fill': '下部填充',
    'Base level %': '基准水平 %',
    'Scales and lines': '坐标轴与线条',
    'Price scale': '价格轴',
    'Logarithmic scale': '对数坐标',
    'Invert scale': '反转坐标',
    'Auto (fits data to screen)': '自动（缩放适应屏幕）',
    'Margins': '边距',
    'Top': '上方',
    'Bottom': '下方',
    'Right': '右侧',
    'Canvas': '画布',
    'Background': '背景',
    'Background & text': '背景与文字',
    'Text color': '文字颜色',
    'Text size': '文字大小',
    'Grid': '网格',
    'Vertical': '垂直',
    'Horizontal': '水平',
    'Crosshair': '十字光标',
    'Axis labels': '坐标轴标签',
    'Pane separator color': '窗格分隔线颜色',
    'Scale border color': '坐标轴边框颜色',
    'Status line': '状态栏',
    'OHLC values': 'OHLC 数值',
    'Titles': '标题',
    'Values': '数值',
    'Bar change values': '涨跌幅数值',
    'Countdown to bar close': 'K线收盘倒计时',
    'Volume': '成交量',
    'Last Price Line': '最新价线',
    'Last price label': '最新价标签',
    'Watermark': '水印',
    'Theme': '主题',
    'Color theme': '颜色主题',
    'Mode': '模式',
    'Regular': '常规',
    'Animation': '动画效果',
    'Animate price changes': '价格变化动画',
    'Animate price scale': '价格轴动画',
    'Animate zoom': '缩放动画',
    'Pan momentum': '平移动量',
    'Glide the chart to each zoom step instead of jumping.': '缩放时平滑过渡到每一级，而非直接跳变。',
    'Glide the live bar to each new price instead of snapping.': '实时K线平滑跟随最新价，而非直接跳变。',
    'Glide the price scale to its new range while zooming or panning.': '缩放/平移时价格轴平滑过渡到新区间。',
    'Keep gliding briefly after a drag release, and ease scroll-to-latest and keyboard pans.': '松开拖拽后保持短暂惯性，滚动到最新与键盘平移更平滑。',
    'Bars to fetch': '加载K线数量',
    'bars': '根',
    'Reveal on load': '加载时揭示动画',
    'Draw the candles in when a chart first loads. Takes effect on the next load.': '图表首次加载时以动画绘制K线，设置在下次加载时生效。',
    'Replay watermark': '回放水印',
    'Reset defaults': '恢复默认设置',
    'Inputs': '输入',
    'Ok': '确定',
    'Advanced': '高级',
    'Increase': '增加',
    'Decrease': '减少',
    'Type': '类型',
    'Spacing': '间距',
    // ── 数据窗口 ──────────────────────────────────────────
    'Date': '日期',
    'Time': '时间',
    'Open': '开盘',
    'High': '最高',
    'Low': '最低',
    'Price': '价格',
    // ── 快捷键面板 ────────────────────────────────────────
    'Keyboard shortcuts': '键盘快捷键',
    'Chart': '图表',
    'Edit': '编辑',
    'Help': '帮助',
    'Mouse': '鼠标',
    'Reset view (all history)': '重置视图（全部历史）',
    'Scroll through history': '滚动浏览历史',
    'Pan toward history': '向历史方向平移',
    'Pan toward now': '向最新方向平移',
    'Undo (active chart)': '撤销（当前图表）',
    'Redo (active chart)': '重做（当前图表）',
    'Open the indicator picker': '打开指标选择器',
    'Download a screenshot of the layout': '下载当前布局截图',
    'Show this shortcuts panel': '显示快捷键面板',
    'Arm the trend line tool': '启用趋势线工具',
    'Delete the drawing under the cursor': '删除光标处的图形',
    'Horizontal line at the cursor price': '在光标价格处画水平线',
    'Vertical line at the cursor time': '在光标时间处画垂直线',
    'Measure from the press point': '从按压点开始测量',
    'Toggle logarithmic scale': '切换对数坐标',
    'Toggle percent scale': '切换百分比坐标',
    'Middle-click': '鼠标中键',
    'Shift+Click': 'Shift+左键',
    'Shift+Scroll': 'Shift+滚轮',
    'Typing a letter or 0 opens the symbol search; typing a digit from 1 to 9 opens the timeframe entry.': '输入字母或数字 0 打开品种搜索；输入数字 1～9 打开周期输入。',
    'Interactive price chart. Use Left/Right arrows to move between bars, Shift+Arrow to pan, plus/minus to zoom, Home/End to jump, 0 to reset.': '交互式价格图表：左右方向键切换K线，Shift+方向键平移，+/- 缩放，Home/End 跳转，0 重置。',
    // ── 指标对话框分组 ──────────────────────────────────────
    'Built-in': '内置指标',
    // ── 画线工具（完整 65 个，registry.ts）──────────────────────
    'Trend Line': '趋势线',
    'Horizontal Line': '水平线',
    'Ray': '射线',
    'Extended Line': '延长线',
    'Vertical Line': '垂直线',
    'Horizontal Ray': '水平射线',
    'Cross Line': '十字线',
    'Info Line': '信息线',
    'Trend Angle': '趋势角度',
    'Rectangle': '矩形',
    'Callout': '标注',
    'Note': '便签',
    'Price Note': '价格便签',
    'Comment': '评论',
    'Price Label': '价格标签',
    'Signpost': '路标',
    'Parallel Channel': '平行通道',
    'Disjoint Channel': '不相交通道',
    'Flat Top/Bottom': '平顶/平底',
    'Linear Regression': '线性回归',
    'Pitchfork': '干草叉',
    'Schiff Pitchfork': '希夫干草叉',
    'Modified Schiff Pitchfork': '修正希夫干草叉',
    'Inside Pitchfork': '内含干草叉',
    'Arrow': '箭头',
    'Ellipse': '椭圆',
    'Triangle': '三角形',
    'Polyline': '折线',
    'Brush': '画笔',
    'Highlighter': '荧光笔',
    'Circle': '圆',
    'Rotated Rectangle': '旋转矩形',
    'Path': '路径',
    'Arc': '弧形',
    'Curve': '曲线',
    'Arrow Mark Up': '上涨箭头标记',
    'Arrow Mark Down': '下跌箭头标记',
    'Flag': '旗形',
    'Fib Retracement': '斐波那契回调',
    'Fib Extension': '斐波那契扩展',
    'Trend-Based Fib Extension': '趋势斐波那契扩展',
    'Fib Fan': '斐波那契扇形',
    'Fib Time Zones': '斐波那契时间周期',
    'Fib Channel': '斐波那契通道',
    'Fib Speed Resistance Fan': '斐波那契速度阻力扇形',
    'Trend-Based Fib Time': '趋势斐波那契时间',
    'Fib Circles': '斐波那契圆',
    'Fib Speed Resistance Arcs': '斐波那契速度阻力弧线',
    'Fib Wedge': '斐波那契楔形',
    'Fib Spiral': '斐波那契螺旋',
    'Gann Fan': '江恩扇形',
    'Gann Box': '江恩箱体',
    'Gann Square': '江恩正方形',
    'Dedekind Tessellation': '戴德金镶嵌',
    'Sonic': '声波',
    'Supersonic': '超声波',
    'Golden Sonic': '黄金声波',
    'Golden Supersonic': '黄金超声波',
    'XABCD Pattern': 'XABCD形态',
    'ABCD Pattern': 'ABCD形态',
    'Elliott Impulse Wave (1-5)': '艾略特推动浪(1-5)',
    'Elliott Correction Wave (ABC)': '艾略特调整浪(ABC)',
    'Head & Shoulders': '头肩形态',
    'Gartley': '加特利',
    'Bat': '蝙蝠形态',
    'Butterfly': '蝴蝶形态',
    'Crab': '螃蟹形态',
    'Shark': '鲨鱼形态',
    'Cypher': '赛福形态',
    'Date & Price Range': '日期/价格区间',
    'Long/Short Position': '多空仓位',
    'Magnifier': '放大镜',
    'Anchored VWAP': '锚定VWAP',
    'Fixed Range Volume Profile': '固定区间成交量分布',
    'Fair Value Gap': '公允价值缺口',
    'Order Block': '订单块',
    'Liquidity': '流动性',
    // 画线分组标题
    'Channels': '通道',
    'Pitchforks': '干草叉',
    'Geometry': '几何图形',
    'Annotations': '注释',
    'Price Action': '价格行为',
    'Stamps': '印章',
    // 画线分组标题（flyout 里 JS 直接 toUpperCase 显示）
    'LINES': '线条',
    'CHANNELS': '通道',
    'PITCHFORKS': '干草叉',
    'FIBONACCI': '斐波那契',
    'PRICE ACTION': '价格行为',
    'GANN': '江恩',
    'PATTERNS': '形态',
    'MEASUREMENTS': '测量',
    'SHAPES': '图形',
    'ARROWS': '箭头',
    'BRUSHES': '画笔',
    'ELLIOTT WAVES': '艾略特波浪',
    'HARMONICS': '谐波形态',
    'ICONS': '图标',
    'TEXT': '文本',
    'VOLUME': '成交量分布',
    // ── 自选表（应用自带 UI，英文原文 → 中文）───────────────────
    'Watchlist': '自选表',
    'Last': '最新价',
    'Chg': '涨跌',
    'Chg%': '涨跌%',
    'Add symbol': '添加品种',
    'Add': '添加',
    'Cancel': '取消',
    'Enter a ticker, e.g. BTCUSDT': '输入品种代码，如 BTCUSDT',
    '24h High': '24h最高',
    '24h Low': '24h最低',
    '24h Volume': '24h成交量',
    'Performance': '表现',
    'Statistics': '统计',
    'Remove': '移除',
    // ── 自定义指标 ──────────────────────────────────────────
    'Custom indicators': '自定义指标',
    'Add custom indicator': '添加自定义指标',
    'No custom indicators yet': '还没有自定义指标',
    'Indicator name': '指标名称',
    'Pine Script v5 code': 'Pine Script v5 代码',
    'Add to chart': '添加到图表',
    'Compiling…': '编译中…',
    'Applied': '已应用',
};

/** 前缀型规则（动态后缀保留原文，如周期值、K线类型名）。 */
function ruleTranslate(s: string): string | null {
    let m = /^Timeframe — (.+)$/.exec(s);
    if (m) return `周期 — ${m[1]}`;
    m = /^Chart style — (.+)$/.exec(s);
    if (m) return `图表类型 — ${DICT[m[1]] ?? m[1]}`;
    m = /^(.+) — more$/.exec(s);
    if (m) return `${DICT[m[1]] ?? m[1]}（更多）`;
    m = /^On chart · (\d+)$/.exec(s);
    if (m) return `主图指标 · ${m[1]}`;
    return null;
}

/** 不翻译：纯数字符号串、时区名、过长文本、品牌署名。 */
function shouldSkip(s: string): boolean {
    if (!s || s.length > 140) return true;
    if (/^[0-9.,:+\-%$()\/\s·•—–\-–*x×]+$/i.test(s)) return true;
    if (s.includes('(UTC')) return true;
    if (/^Charting by /.test(s)) return true;
    return false;
}

export function translate(text: string, lang: Lang): string {
    const s = text.trim();
    if (lang !== 'zh' || shouldSkip(s)) return text;
    const hit = DICT[s];
    if (hit !== undefined) {
        // 保留首尾空白
        const lead = text.match(/^\s*/)?.[0] ?? '';
        const trail = text.match(/\s*$/)?.[0] ?? '';
        return lead + hit + trail;
    }
    const ruled = ruleTranslate(s);
    return ruled ?? text;
}

// ── DOM 应用 ────────────────────────────────────────────────

const textOrig = new WeakMap<Text, string>();
const attrOrig = new WeakMap<Element, Map<string, string>>();
const ATTRS = ['aria-label', 'placeholder', 'title'] as const;

let currentLang: Lang = 'zh';
const tracked = new Set<Text | Element>();

function applyToTextNode(t: Text): void {
    const parent = t.parentElement;
    if (!parent) return;
    const tag = parent.tagName;
    if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT' || tag === 'TEMPLATE') return;
    if (parent.closest('[data-zh-skip]')) return;
    const raw = t.nodeValue ?? '';
    if (!raw.trim()) return;
    if (!textOrig.has(t)) {
        const zh = translate(raw, currentLang);
        if (zh !== raw) {
            textOrig.set(t, raw);
            tracked.add(t);
            t.nodeValue = zh;
        }
    }
}

function applyAttrs(el: Element): void {
    if (!(el instanceof HTMLElement) || el.closest('[data-zh-skip]')) return;
    for (const name of ATTRS) {
        const raw = el.getAttribute(name);
        if (!raw || !raw.trim()) continue;
        let m = attrOrig.get(el);
        if (!m) { m = new Map(); attrOrig.set(el, m); }
        if (m.has(name)) continue;
        const zh = translate(raw, currentLang);
        if (zh !== raw) {
            m.set(name, raw);
            tracked.add(el);
            el.setAttribute(name, zh);
        }
    }
}

function applyToElement(el: Element): void {
    if (!(el instanceof HTMLElement) || el.closest('[data-zh-skip]')) return;
    applyAttrs(el);
    // 后代元素：属性也要扫（placeholder/aria-label 常在深层节点上）
    const walker = document.createTreeWalker(el, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    let n: Node | null;
    while ((n = walker.nextNode())) {
        if (n.nodeType === Node.ELEMENT_NODE) applyAttrs(n as Element);
        else applyToTextNode(n as Text);
    }
}

function processNode(node: Node): void {
    if (node.nodeType === Node.TEXT_NODE) applyToTextNode(node as Text);
    else if (node.nodeType === Node.ELEMENT_NODE) applyToElement(node as Element);
}

/** 语言已锁定为中文（用户要求去掉切换按钮，全局固定中文）。 */
export function setLang(_lang: Lang): void {
    currentLang = 'zh';
    document.documentElement.lang = 'zh-CN';
    for (const node of tracked) {
        if (node instanceof Text) {
            const orig = textOrig.get(node);
            if (orig !== undefined) node.nodeValue = translate(orig, 'zh');
        } else {
            const m = attrOrig.get(node);
            if (!m) continue;
            for (const [name, orig] of m) {
                node.setAttribute(name, translate(orig, 'zh'));
            }
        }
    }
}

export function getLang(): Lang {
    return 'zh';
}

/** 安装中文翻译（全局固定中文，无切换）。在 workspace 创建后调用。 */
export function installI18n(): void {
    currentLang = 'zh';
    try { localStorage.removeItem(LANG_KEY); } catch { /* ignore */ }
    document.documentElement.lang = 'zh-CN';
    // 首轮全量翻译
    applyToElement(document.body);
    const obs = new MutationObserver((muts) => {
        for (const m of muts) {
            if (m.type === 'childList') {
                m.addedNodes.forEach(processNode);
            } else if (m.type === 'characterData') {
                const t = m.target as Text;
                const orig = textOrig.get(t);
                const cur = t.nodeValue ?? '';
                if (orig !== undefined && cur !== orig && cur !== translate(orig, currentLang)) {
                    textOrig.delete(t); // 库改写了文本，删掉旧记录以便重新翻译
                }
                processNode(t);
            } else if (m.type === 'attributes' && m.attributeName) {
                const el = m.target as Element;
                const name = m.attributeName;
                const map = attrOrig.get(el);
                const orig = map?.get(name);
                const cur = el.getAttribute(name) ?? '';
                if (orig !== undefined) {
                    // 我的写入或库写回原文：不动；库给了新英文值：删记录重译
                    if (cur === orig || cur === translate(orig, currentLang)) continue;
                    map!.delete(name);
                }
                applyToElement(el);
            }
        }
    });
    obs.observe(document.body, {
        childList: true,
        subtree: true,
        characterData: true,
        attributes: true,
        attributeFilter: [...ATTRS],
    });
}
