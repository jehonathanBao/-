import { expect, it, vi } from 'vitest';
import { LazyPineEngine } from '../../vela-chart/src/lazy-pine-engine';

it('defers Pine loading until preparation and shares concurrent imports', async () => {
  const prepare = vi.fn(async (source) => source), execute = vi.fn(() => ({ stop() {} }));
  class Engine { prepare = prepare; execute = execute; }
  const load = vi.fn(async () => ({ PineWorkerEngine: Engine, PineEngine: Engine }));
  const engine = new LazyPineEngine(load);
  expect(load).not.toHaveBeenCalled();
  expect(engine.capabilities.streaming).toBe(true);
  expect(() => engine.execute({}, {})).toThrow(/prepare/);
  expect(await Promise.all([engine.prepare('one', '1'), engine.prepare('two', '2')])).toEqual(['one', 'two']);
  expect(load).toHaveBeenCalledOnce();
  const req = {}, handlers = {};
  engine.execute(req, handlers);
  expect(execute).toHaveBeenCalledWith(req, handlers);
});

it('keeps the original in-page fallback when workers cannot start', async () => {
  class Worker { constructor() { throw new Error('Worker unavailable'); } }
  class Engine { async prepare(source) { return 'fallback:' + source; } }
  const engine = new LazyPineEngine(async () => ({ PineWorkerEngine: Worker, PineEngine: Engine }));
  expect(await engine.prepare('pine', '1')).toBe('fallback:pine');
});

it('allows retry after a failed module download', async () => {
  class Engine { async prepare(source) { return source; } }
  const load = vi.fn().mockRejectedValueOnce(new Error('network')).mockResolvedValue({ PineWorkerEngine: Engine, PineEngine: Engine });
  const engine = new LazyPineEngine(load);
  await expect(engine.prepare('pine', '1')).rejects.toThrow('network');
  expect(await engine.prepare('pine', '1')).toBe('pine');
  expect(load).toHaveBeenCalledTimes(2);
});
