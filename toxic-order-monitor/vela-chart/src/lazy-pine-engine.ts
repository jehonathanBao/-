import type { ScriptingEngine, ExecutionRequest, ExecutionHandlers } from '@luxalgo/vela/plugin';

type EngineModule = { PineWorkerEngine: new () => ScriptingEngine; PineEngine: new () => ScriptingEngine };

// Native candles/drawings/indicators do not need the Pine interpreter. The host
// awaits prepare before execute, so the scripting runtime can load on first use.
export class LazyPineEngine implements ScriptingEngine {
  readonly language = 'pine';
  readonly capabilities = { streaming: true, visibleRange: true, inputs: true, props: true };
  private engine: ScriptingEngine | null = null;
  private pending: Promise<ScriptingEngine> | null = null;
  constructor(private load: () => Promise<EngineModule>) {}
  async prepare(source: string, instanceId: string) {
    if (!this.pending) this.pending = this.load().then(({ PineWorkerEngine, PineEngine }) => {
      try { this.engine = new PineWorkerEngine(); } catch { this.engine = new PineEngine(); }
      return this.engine;
    }).catch((error) => { this.pending = null; throw error; });
    return (await this.pending).prepare(source, instanceId);
  }
  execute(request: ExecutionRequest, handlers: ExecutionHandlers) {
    if (!this.engine) throw new Error('Pine prepare must complete before execute');
    return this.engine.execute(request, handlers);
  }
}
