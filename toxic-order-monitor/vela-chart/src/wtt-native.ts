/**
 * WTT Volume Trend —— 原生指标注册。
 *
 * 用户要求加入内置指标列表（指标弹窗可搜到、可添加），故注册为
 * registerNativeIndicator 类型。计算逻辑复用 wtt-engine.ts 的 buildWttOutput。
 */
import type {
    NativeIndicator,
    NativeIndicatorContext,
    NativeIndicatorDescriptor,
    InputValue,
} from '@luxalgo/vela';
import { registerNativeIndicator } from '@luxalgo/vela';
import { buildWttOutput, WTT_INPUTS, WTT_TITLE, WTT_SHORT_TITLE } from './wtt-engine';

const TYPE = 'wtt-volume-trend';

class WttNativeIndicator implements NativeIndicator {
    private ctx: NativeIndicatorContext | null = null;
    private inputs: Record<string, InputValue> = {};

    start(ctx: NativeIndicatorContext, inputs: Record<string, InputValue>): void {
        this.ctx = ctx;
        this.inputs = { ...inputs };
        this.run();
        ctx.setStatus('live');
    }

    onBars(): void {
        this.run();
    }

    onViewport(): void {
        /* 不依赖可视范围 */
    }

    setInputs(inputs: Record<string, InputValue>): void {
        this.inputs = { ...inputs };
        this.run();
    }

    suspend(): void {
        /* 无需清理 */
    }

    resume(): void {
        this.run();
    }

    stop(): void {
        this.ctx = null;
    }

    private run(): void {
        const ctx = this.ctx;
        if (!ctx) return;
        try {
            const bars = ctx.bars();
            const { series, fills, backgrounds } = buildWttOutput(
                [...bars],
                this.inputs,
                `${TYPE}:${ctx.id}`,
            );
            ctx.emit({ series, fills, backgrounds });
        } catch {
            /* 忽略单次计算失败 */
        }
    }
}

const descriptor: NativeIndicatorDescriptor = {
    type: TYPE,
    title: WTT_TITLE,
    shortTitle: WTT_SHORT_TITLE,
    paneHint: 'new',
    overlay: false,
    inputsSchema: () => WTT_INPUTS,
    defaultInputs: () => Object.fromEntries(WTT_INPUTS.map((i) => [i.key, i.defval])),
    create: () => new WttNativeIndicator(),
};

export function registerWttNative(): void {
    registerNativeIndicator(descriptor);
}

export const WTT_NATIVE_TYPE = TYPE;
