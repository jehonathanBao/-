import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { buildStreamGeometry, createStreamRenderer, mapStreamState } from "../components/data-stream/renderer.js";

const live = { buy: 80, sell: 20, scale: 100, animate: true, pulse: 0.4, sourceTime: 1_788_840_000_000 };
const next = extra => ({ ...live, buy: 90, sell: 30, sourceTime: live.sourceTime + 5000, ...extra });

function gpu() {
  let id = 0;
  const gl = {
    VERTEX_SHADER: 1, FRAGMENT_SHADER: 2, COMPILE_STATUS: 3, LINK_STATUS: 4,
    ARRAY_BUFFER: 5, STATIC_DRAW: 6, FLOAT: 7, LINES: 8, POINTS: 9,
    COLOR_BUFFER_BIT: 10, BLEND: 11, SRC_ALPHA: 12, ONE: 13, DEPTH_TEST: 14,
    createShader: vi.fn(() => ({ id: ++id })), createProgram: vi.fn(() => ({ id: ++id })),
    createBuffer: vi.fn(() => ({ id: ++id })),
    getShaderParameter: vi.fn(() => true), getProgramParameter: vi.fn(() => true),
    getShaderInfoLog: vi.fn(() => "ERROR: 0:4: shader compilation failed"),
    getProgramInfoLog: vi.fn(() => "Precisions of uniform u_point differ between stages"),
    getAttribLocation: vi.fn(() => 0), getUniformLocation: vi.fn((_, name) => name),
    isContextLost: vi.fn(() => false),
  };
  for (const name of ["shaderSource", "compileShader", "attachShader", "linkProgram", "deleteShader", "deleteProgram", "deleteBuffer", "bindBuffer", "bufferData", "useProgram", "enableVertexAttribArray", "vertexAttribPointer", "uniform1f", "uniform2f", "uniform3f", "viewport", "clearColor", "clear", "enable", "disable", "blendFunc", "drawArrays"]) gl[name] = vi.fn();
  return gl;
}

describe("deterministic data stream geometry", () => {
  it("builds finite cached paths with bounded line and particle budgets", () => {
    const a = buildStreamGeometry();
    const b = buildStreamGeometry();
    expect(a.lines).toEqual(b.lines);
    expect(a.points).toEqual(b.points);
    expect(a.curves).toBeGreaterThan(0);
    expect(a.points.length / 4).toBe(1000);
    expect(a.curves).toBeLessThanOrEqual(160);
    expect(a.segments).toBeLessThanOrEqual(80);
    expect(a.points.length / 4).toBeLessThanOrEqual(1000);
    expect(a.lines.length / 4).toBe(a.curves * a.segments * 2);
    expect([...a.lines, ...a.points].every(Number.isFinite)).toBe(true);
  });

  it("maps both directions linearly with the same scale and zero stays zero", () => {
    const normal = mapStreamState(live);
    expect(normal.buyCount).toBe(400);
    expect(normal.sellCount).toBe(100);
    expect(mapStreamState({ ...live, buy: 40 }).buyCount).toBe(200);
    expect(mapStreamState({ ...live, buy: 0, sell: 0 })).toMatchObject({ buyCount: 0, sellCount: 0, animate: false });
    expect(mapStreamState({ ...live, buy: Number.MAX_VALUE, sell: Number.MAX_VALUE })).toMatchObject({ buyCount: 500, sellCount: 500 });
    expect(mapStreamState({ ...live, buy: 0.01 }).buyCount).toBe(0);
  });

  it.each([undefined, null, -1, NaN, Infinity, "20", true])("fails closed on invalid quantity %s", buy => {
    expect(mapStreamState({ ...live, buy })).toMatchObject({ buyCount: 0, sellCount: 0, animate: false });
  });

  it("fails closed on unusable scale or pulse", () => {
    for (const state of [{ ...live, scale: 0 }, { ...live, scale: Infinity }, { ...live, pulse: NaN }, null]) {
      expect(mapStreamState(state)).toMatchObject({ buyCount: 0, sellCount: 0, animate: false });
    }
  });

  it.each([undefined, null, 0, -1, NaN, Infinity, "123", true])("rejects invalid source time %s", sourceTime => {
    expect(mapStreamState({ ...live, sourceTime })).toMatchObject({ buyCount: 0, sellCount: 0, animate: false });
  });
});

describe("WebGL resource and motion lifecycle", () => {
  let gl, canvas, pending, raf, cancel, renderer, resize;
  beforeEach(() => {
    gl = gpu();
    canvas = document.createElement("canvas");
    Object.defineProperties(canvas, { clientWidth: { value: 600 }, clientHeight: { value: 400 } });
    canvas.getContext = vi.fn(() => gl);
    pending = new Map();
    let next = 0;
    raf = vi.fn(fn => { const id = ++next; pending.set(id, fn); return id; });
    cancel = vi.fn(id => pending.delete(id));
    vi.stubGlobal("requestAnimationFrame", raf);
    vi.stubGlobal("cancelAnimationFrame", cancel);
    vi.stubGlobal("devicePixelRatio", 3);
    resize = { observe: vi.fn(), disconnect: vi.fn() };
    vi.stubGlobal("ResizeObserver", class { constructor(callback) { resize.callback = callback; return resize; } });
  });
  afterEach(() => { renderer?.dispose(); vi.unstubAllGlobals(); vi.unstubAllEnvs(); });
  const tick = timestamp => { const [id, fn] = pending.entries().next().value; pending.delete(id); fn(timestamp); };

  it("returns a graceful fallback and frees partial allocations after shader failure", () => {
    canvas.getContext.mockReturnValueOnce(null);
    expect(createStreamRenderer(canvas)).toBeNull();
    gl.getShaderParameter.mockReturnValue(false);
    expect(createStreamRenderer(canvas)).toBeNull();
    expect(gl.createShader).toHaveBeenCalled();
    expect(gl.deleteShader).toHaveBeenCalledTimes(gl.createShader.mock.calls.length);
    expect(pending.size).toBe(0);
  });

  it("links under a driver that requires matching precision across shader stages", () => {
    gl.getProgramParameter.mockImplementation(() => {
      const sources = gl.shaderSource.mock.calls.map(([, source]) => source);
      const precision = (source, storage, type, name) => {
        const declaration = source.match(new RegExp(`${storage}\\s+(?:(lowp|mediump|highp)\\s+)?${type}\\s+${name}\\s*;`));
        if (!declaration) return undefined;
        return declaration[1] || source.match(/precision\s+(lowp|mediump|highp)\s+float\s*;/)?.[1];
      };
      return [["uniform", "float", "u_point"], ["varying", "vec3", "v_color"], ["varying", "float", "v_alpha"], ["varying", "vec2", "v_tangent"], ["varying", "float", "v_activity"]]
        .every(args => precision(sources[0], ...args) !== undefined && precision(sources[0], ...args) === precision(sources[1], ...args));
    });
    renderer = createStreamRenderer(canvas);
    expect(renderer).not.toBeNull();
  });

  it("marks context failures without copying an exception to DOM", () => {
    canvas.getContext.mockImplementation(() => { throw new Error("untrusted page contents"); });
    expect(createStreamRenderer(canvas)).toBeNull();
    expect(canvas.dataset.streamFailureStage).toBe("context");
    expect(canvas.dataset.streamStatus).toBe("unavailable");
    expect(canvas.dataset.streamFailureDetail).toBeUndefined();
  });

  it("marks shader and link stages with bounded compiler-only details in development", () => {
    vi.stubEnv("DEV", true);
    gl.getShaderParameter.mockReturnValue(false);
    gl.getShaderInfoLog.mockReturnValue("ERROR:\n0:4: " + "x".repeat(500));
    expect(createStreamRenderer(canvas)).toBeNull();
    expect(canvas.dataset.streamFailureStage).toBe("shader");
    expect(canvas.dataset.streamShaderStage).toBe("vertex");
    expect(canvas.dataset.streamFailureDetail.length).toBeLessThanOrEqual(240);
    expect(canvas.dataset.streamFailureDetail).not.toContain("\n");
    gl.getShaderParameter.mockReturnValue(true);
    gl.getProgramParameter.mockReturnValue(false);
    expect(createStreamRenderer(canvas)).toBeNull();
    expect(canvas.dataset.streamFailureStage).toBe("link");
    expect(canvas.dataset.streamShaderStage).toBeUndefined();
    expect(canvas.dataset.streamFailureDetail).toContain("u_point");
    expect(gl.deleteShader).toHaveBeenCalledTimes(gl.createShader.mock.calls.length);
    expect(gl.deleteProgram).toHaveBeenCalledTimes(gl.createProgram.mock.calls.length);
  });

  it("omits compiler details in production and clears old failure markers after recovery", () => {
    vi.stubEnv("DEV", false);
    gl.getShaderParameter.mockReturnValue(false);
    expect(createStreamRenderer(canvas)).toBeNull();
    expect(canvas.dataset.streamFailureStage).toBe("shader");
    expect(canvas.dataset.streamFailureDetail).toBeUndefined();
    gl.getShaderParameter.mockReturnValue(true);
    renderer = createStreamRenderer(canvas);
    expect(renderer).not.toBeNull();
    expect(canvas.dataset.streamStatus).toBe("ready");
    expect(canvas.dataset.streamFailureStage).toBeUndefined();
    expect(canvas.dataset.streamShaderStage).toBeUndefined();
  });

  it("returns null and frees every allocation if the initial draw fails", () => {
    gl.clear.mockImplementation(() => { throw new Error("Unavailable GPU"); });
    expect(createStreamRenderer(canvas)).toBeNull();
    expect(canvas.dataset.streamFailureStage).toBe("initial-draw");
    expect(gl.deleteBuffer).toHaveBeenCalledTimes(gl.createBuffer.mock.calls.length);
    expect(gl.deleteProgram).toHaveBeenCalledTimes(gl.createProgram.mock.calls.length);
    expect(gl.deleteShader).toHaveBeenCalledTimes(gl.createShader.mock.calls.length);
    expect(resize.disconnect).toHaveBeenCalledTimes(1);
    expect(pending.size).toBe(0);
  });

  it("cleans up when resize observer initialization fails", () => {
    resize.observe.mockImplementation(() => { throw new Error("Observer unavailable"); });
    expect(() => createStreamRenderer(canvas)).not.toThrow();
    expect(gl.deleteBuffer).toHaveBeenCalledTimes(gl.createBuffer.mock.calls.length);
    expect(resize.disconnect).toHaveBeenCalledTimes(1);
  });

  it("updates quantities without uploading or allocating geometry again", () => {
    renderer = createStreamRenderer(canvas);
    const uploads = gl.bufferData.mock.calls.length;
    const buffers = gl.createBuffer.mock.calls.length;
    renderer.update(live);
    renderer.update(next({ buy: 40, sell: 10 }));
    expect(gl.bufferData).toHaveBeenCalledTimes(uploads);
    expect(gl.createBuffer).toHaveBeenCalledTimes(buffers);
    expect(gl.drawArrays.mock.calls).toContainEqual([gl.POINTS, 0, 200]);
    expect(gl.drawArrays.mock.calls).toContainEqual([gl.POINTS, 500, 50]);
    expect(canvas.width).toBe(900);
    expect(canvas.height).toBe(600);
    expect(pending.size).toBe(1);
  });

  it("limits frames to 60 FPS and cancels the one loop on pause and zero", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next());
    tick(1000);
    const draws = gl.clear.mock.calls.length;
    tick(1016);
    expect(gl.clear).toHaveBeenCalledTimes(draws);
    tick(1034);
    expect(gl.clear).toHaveBeenCalledTimes(draws + 1);
    renderer.update(next({ animate: false }));
    expect(pending.size).toBe(0);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 95 }));
    expect(pending.size).toBe(1);
    renderer.update(next({ sourceTime: live.sourceTime + 15_000, buy: 0, sell: 0 }));
    expect(pending.size).toBe(0);
  });

  it("retains the last time while paused, including view and resize redraws", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next());
    tick(1000);
    tick(1100);
    renderer.update(next({ animate: false }));
    const times = () => gl.uniform2f.mock.calls.filter(([name]) => name === "u_phase").map(([, buy, sell]) => [buy, sell]);
    const frozen = times().at(-1);
    renderer.setView(0.5, 0.2);
    renderer.resetView();
    resize.callback();
    expect(times().slice(-3)).toEqual([frozen, frozen, frozen]);
    expect(pending.size).toBe(0);
  });

  it("draws the first real snapshot statically and does not animate repeated data or pulse changes", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    expect(pending.size).toBe(0);
    expect(canvas.dataset.streamStatus).toBe("settled");
    const requests = raf.mock.calls.length;
    renderer.update({ ...live, pulse: 1 });
    renderer.update(live);
    expect(raf).toHaveBeenCalledTimes(requests);
    expect(pending.size).toBe(0);
  });

  it("advances only for a strictly newer source and settles within 900 milliseconds", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next());
    expect(pending.size).toBe(1);
    tick(1000);
    tick(1450);
    const phase = () => gl.uniform2f.mock.calls.filter(([name]) => name === "u_phase").at(-1)[1];
    expect(phase()).toBeGreaterThan(0);
    expect(phase()).toBeLessThan(0.5);
    tick(1900);
    expect(phase()).toBe(0.5);
    expect(pending.size).toBe(0);
    expect(canvas.dataset.streamStatus).toBe("settled");
    renderer.update(next({ sourceTime: live.sourceTime + 60_000, buy: 100, sell: 40 }));
    tick(2000);
    tick(2900);
    expect(phase()).toBe(1);
    expect(pending.size).toBe(0);
  });

  it("does not restart transitions or roll back quantities on equal or older timestamps", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next({ buy: 40, sell: 10 }));
    const draws = gl.drawArrays.mock.calls.length;
    const requests = raf.mock.calls.length;
    renderer.update(next({ buy: 99, sell: 99 }));
    renderer.update({ ...live, buy: 1, sell: 1 });
    expect(gl.drawArrays).toHaveBeenCalledTimes(draws);
    expect(raf).toHaveBeenCalledTimes(requests);
    expect(pending.size).toBe(1);
    tick(1000);
    tick(1900);
    expect(gl.drawArrays.mock.calls.slice(-2)).toEqual([[gl.POINTS, 0, 200], [gl.POINTS, 500, 50]]);
    renderer.update(next({ buy: 99, sell: 99 }));
    expect(pending.size).toBe(0);
  });

  it("stops immediately on off and does not replay the same source on resume", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next());
    tick(1000);
    tick(1200);
    renderer.update(next({ animate: false }));
    expect(pending.size).toBe(0);
    renderer.update(next({ animate: true }));
    expect(pending.size).toBe(0);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 95 }));
    expect(pending.size).toBe(1);
  });

  it("renders new snapshots statically while off and starts only on the next newer source", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, animate: false });
    renderer.update(next({ animate: false, buy: 60, sell: 20 }));
    expect(pending.size).toBe(0);
    expect(gl.drawArrays.mock.calls.slice(-2)).toEqual([[gl.POINTS, 0, 300], [gl.POINTS, 500, 100]]);
    renderer.update(next({ animate: true, buy: 60, sell: 20 }));
    expect(pending.size).toBe(0);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 70, sell: 20 }));
    expect(pending.size).toBe(1);
  });

  it("consumes a newer timestamp with unchanged values without motion, including pulse-only changes", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next({ buy: live.buy, sell: live.sell, pulse: 1 }));
    expect(pending.size).toBe(0);
    expect(canvas.dataset.streamStatus).toBe("settled");
    renderer.update(next({ sourceTime: live.sourceTime + 4000, buy: 99 }));
    expect(pending.size).toBe(0);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 90, sell: live.sell }));
    expect(pending.size).toBe(1);
  });

  it("advances buy and sell phases independently only when that side changes", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next({ buy: 90, sell: live.sell }));
    const phases = () => gl.uniform2f.mock.calls.filter(([name]) => name === "u_phase").at(-1).slice(1);
    tick(1000);
    tick(1900);
    expect(phases()).toEqual([0.5, 0]);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 90, sell: 30 }));
    tick(2000);
    tick(2900);
    expect(phases()).toEqual([0.5, 0.5]);
    expect(pending.size).toBe(0);
  });

  it("boosts comet heads only during the changed side's finite transition and clears the boost on settle or off", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    const activity = () => gl.uniform2f.mock.calls.filter(([name]) => name === "u_activity").at(-1)?.slice(1);
    expect(activity()).toEqual([0, 0]);
    renderer.update(next({ buy: 90, sell: live.sell }));
    tick(1000);
    tick(1450);
    expect(activity()[0]).toBeGreaterThan(0);
    expect(activity()[1]).toBe(0);
    tick(1900);
    expect(activity()).toEqual([0, 0]);
    expect(pending.size).toBe(0);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 100, sell: live.sell }));
    tick(2000);
    tick(2450);
    renderer.update(next({ sourceTime: live.sourceTime + 10_000, buy: 100, sell: live.sell, animate: false }));
    expect(activity()).toEqual([0, 0]);
    expect(pending.size).toBe(0);
  });

  it("paints the exact final phase even when the final callback is within the frame throttle", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next({ sell: live.sell }));
    tick(1000);
    tick(1850);
    tick(1884);
    const draws = gl.clear.mock.calls.length;
    tick(1900);
    expect(gl.clear).toHaveBeenCalledTimes(draws + 1);
    expect(gl.uniform2f.mock.calls.filter(([name]) => name === "u_phase").at(-1).slice(1)).toEqual([0.5, 0]);
    expect(gl.uniform2f.mock.calls.filter(([name]) => name === "u_activity").at(-1).slice(1)).toEqual([0, 0]);
    expect(pending.size).toBe(0);
  });

  it("clears event pulse after the finite transition without replaying duplicate or old source data", () => {
    renderer = createStreamRenderer(canvas);
    const pulse = () => gl.uniform1f.mock.calls.filter(([name]) => name === "u_pulse").at(-1)[1];
    renderer.update({ ...live, pulse: 1 });
    expect(pulse()).toBe(0);
    renderer.update(next({ pulse: 1, sell: live.sell }));
    tick(1000);
    tick(1450);
    expect(pulse()).toBeGreaterThan(0);
    tick(1900);
    expect(pulse()).toBe(0);
    expect(pending.size).toBe(0);
    const requests = raf.mock.calls.length;
    renderer.update(next({ pulse: 0, sell: live.sell }));
    renderer.update({ ...live, pulse: 1 });
    expect(pulse()).toBe(0);
    expect(raf).toHaveBeenCalledTimes(requests);
    expect(pending.size).toBe(0);
  });

  it("stops safely on context loss and releases all resources once on disposal", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next());
    const loss = new Event("webglcontextlost", { cancelable: true });
    canvas.dispatchEvent(loss);
    expect(loss.defaultPrevented).toBe(true);
    expect(pending.size).toBe(0);
    expect(canvas.dataset.streamStatus).toBe("lost");
    const draws = gl.clear.mock.calls.length;
    renderer.update(live);
    renderer.setView(1, 1);
    expect(gl.clear).toHaveBeenCalledTimes(draws);
    renderer.dispose();
    renderer.dispose();
    expect(gl.deleteBuffer).toHaveBeenCalledTimes(gl.createBuffer.mock.calls.length);
    expect(gl.deleteProgram).toHaveBeenCalledTimes(gl.createProgram.mock.calls.length);
    expect(gl.deleteShader).toHaveBeenCalledTimes(gl.createShader.mock.calls.length);
    expect(resize.disconnect).toHaveBeenCalledTimes(1);
    expect(pending.size).toBe(0);
  });

  const flow = extra => ({ sequence: 1, sourceTime: Date.now(), buy: 2, sell: 0, buyCount: 3, sellCount: 0, ...extra });
  const phases = () => gl.uniform2f.mock.calls.filter(([name]) => name === "u_phase").at(-1).slice(1);

  it("preserves frame pacing residual across jittered 60 Hz callbacks", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update(live);
    renderer.update(next());
    const painted = [];
    for (let i = 0; i < 40; i++) {
      const timestamp = 1000 + i * 1000 / 60 + (i % 2 ? -0.12 : 0.12);
      const before = gl.clear.mock.calls.length;
      tick(timestamp);
      if (gl.clear.mock.calls.length > before) painted.push(timestamp);
    }
    expect(painted.length).toBeGreaterThanOrEqual(37);
    expect(painted.slice(1).every((value, index) => value - painted[index] < 51)).toBe(true);
  });

  it("moves a buy impulse despite an unchanged or decreasing rolling window and keeps sell still", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, live: true });
    renderer.update({ ...live, buy: 70, sourceTime: live.sourceTime + 1000, live: true });
    expect(pending.size).toBe(0);
    renderer.update({ ...live, live: true, flow: flow() });
    expect(pending.size).toBe(1);
    tick(1000);
    tick(1100);
    expect(phases()[0]).toBeGreaterThan(0);
    expect(phases()[1]).toBe(0);
    tick(1200);
    expect(pending.size).toBe(0);
    expect(canvas.dataset.streamStatus).toBe("settled");
  });

  it("accumulates every 100 ms batch without resetting motion and settles to the full consumed displacement", () => {
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, live: true });
    const batch = flow();
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    tick(1100);
    const firstStep = phases()[0];
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2 } });
    tick(1200);
    expect(phases()[0]).toBeGreaterThan(firstStep);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 3 } });
    tick(1300);
    expect(phases()[0]).toBeGreaterThan(firstStep);
    renderer.update({ ...live, live: true }); // A heartbeat cannot reset justified movement.
    tick(1500);
    const finalPhase = phases()[0];
    expect(pending.size).toBe(0);
    renderer.dispose();
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, live: true, flow: batch });
    tick(2000);
    tick(2200);
    expect(finalPhase).toBeCloseTo(phases()[0] * 3, 12);
    expect(phases()[1]).toBe(0);
  });

  it("consumes buy and sell batches independently and rejects duplicate or older sequences", () => {
    renderer = createStreamRenderer(canvas);
    const batch = flow();
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    tick(1200);
    const previous = phases();
    renderer.update({ ...live, live: true, flow: { ...batch, buy: 10 } });
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 0 } });
    expect(pending.size).toBe(0);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2, buy: 0, buyCount: 0, sell: 2, sellCount: 3 } });
    tick(1300);
    tick(1500);
    expect(phases()[0]).toBe(previous[0]);
    expect(phases()[1]).toBeGreaterThan(0);
  });

  it.each([
    { buy: NaN }, { buy: "2" }, { sell: -1 }, { buyCount: 0 }, { buyCount: 1.5 },
    { sellCount: 1 }, { sequence: Infinity }, { sequence: "2" }, { sourceTime: null },
    { sourceTime: Date.now() + 5000 }, { sourceTime: Date.now() - 6000 },
    { buy: 0, buyCount: 0, sell: 0, sellCount: 0 },
  ])("does not create motion from malformed, future, stale or empty live batches %j", extra => {
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, live: true });
    renderer.update({ ...next(), live: true, flow: flow(extra) });
    expect(pending.size).toBe(0);
    expect(phases()).toEqual([0, 0]);
  });

  it("rejects older trade times but accepts equal trade times with a new sequence", () => {
    renderer = createStreamRenderer(canvas);
    const batch = flow();
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    tick(1200);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2, sourceTime: batch.sourceTime - 1 } });
    expect(pending.size).toBe(0);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2 } });
    expect(pending.size).toBe(1);
  });

  it("consumes paused live batches without replay and cancels the pending loop immediately", () => {
    renderer = createStreamRenderer(canvas);
    const batch = flow();
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    tick(1100);
    renderer.update({ ...live, live: true, animate: false, flow: { ...batch, sequence: 2 } });
    const frozen = phases();
    expect(pending.size).toBe(0);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2 } });
    expect(pending.size).toBe(0);
    expect(phases()).toEqual(frozen);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 3 } });
    expect(pending.size).toBe(1);
  });

  it("exposes bounded frame and consumed batch counters only in development", () => {
    vi.stubEnv("DEV", true);
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, live: true, flow: flow() });
    tick(1000);
    tick(1040);
    renderer.update({ ...live, live: true, animate: false });
    expect(Number(canvas.dataset.streamFrameCount)).toBeGreaterThan(0);
    expect(Number(canvas.dataset.streamFrameIntervalMs)).toBe(40);
    expect(canvas.dataset.streamBatchCount).toBe("1");
    renderer.dispose();
    vi.stubEnv("DEV", false);
    renderer = createStreamRenderer(canvas);
    expect(canvas.dataset.streamFrameCount).toBeUndefined();
    expect(canvas.dataset.streamFrameIntervalMs).toBeUndefined();
    expect(canvas.dataset.streamBatchCount).toBeUndefined();
  });

  it("does not cancel a valid finite impulse when an invalid batch or empty heartbeat arrives", () => {
    renderer = createStreamRenderer(canvas);
    const batch = flow();
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2, buy: NaN } });
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2, buy: 0, buyCount: 0 } });
    tick(1200);
    const consumed = phases()[0];
    expect(consumed).toBeGreaterThan(0);
    expect(pending.size).toBe(0);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2 } });
    expect(pending.size).toBe(0); // The valid empty heartbeat consumed its sequence.
    expect(phases()[0]).toBe(consumed);
  });

  it("sizes real impulses by amount and count and releases the live loop on context loss", () => {
    const batch = flow();
    renderer = createStreamRenderer(canvas);
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    tick(1200);
    const small = phases()[0];
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 2, buy: 8, buyCount: 6 } });
    tick(1300);
    tick(1500);
    expect(phases()[0] - small).toBeGreaterThan(small);
    renderer.update({ ...live, live: true, flow: { ...batch, sequence: 3 } });
    expect(pending.size).toBe(1);
    canvas.dispatchEvent(new Event("webglcontextlost", { cancelable: true }));
    expect(pending.size).toBe(0);
    expect(canvas.dataset.streamStatus).toBe("lost");
  });

  it("allows explicitly enabled numeric diagnostics in production without creating another loop", () => {
    vi.stubEnv("DEV", false);
    renderer = createStreamRenderer(canvas, { diagnostics: true });
    renderer.update({ ...live, live: true, flow: flow() });
    expect(pending.size).toBe(1);
    tick(1000);
    tick(1040);
    renderer.update({ ...live, live: true, animate: false });
    expect(canvas.dataset.streamFrameCount).toBe("2");
    expect(canvas.dataset.streamFrameIntervalMs).toBe("40");
    expect(canvas.dataset.streamFrameIntervalCount).toBe("1");
    expect(canvas.dataset.streamFrameElapsedMs).toBe("40");
    expect(canvas.dataset.streamBatchCount).toBe("1");
    expect(pending.size).toBe(0);
  });

  it("publishes diagnostics at most once per second during motion and flushes the final frame", () => {
    vi.stubEnv("DEV", false);
    const data = {}, writes = [];
    Object.defineProperty(canvas, "dataset", { value: new Proxy(data, {
      set(target, key, value) { if (key.startsWith("streamFrame")) writes.push([key, value]); target[key] = value; return true; },
    }) });
    renderer = createStreamRenderer(canvas, { diagnostics: true });
    const batch = flow();
    renderer.update({ ...live, live: true, flow: batch });
    tick(1000);
    const published = writes.length;
    tick(1040);
    expect(writes.length).toBe(published);
    for (let index = 1; index <= 12; index++) {
      renderer.update({ ...live, live: true, flow: { ...batch, sequence: index + 1 } });
      tick(1040 + index * 100);
    }
    expect(writes.filter(([key]) => key === "streamFrameCount").length).toBeLessThanOrEqual(3);
    tick(2440);
    expect(Number(data.streamFrameCount)).toBe(15);
    expect(Number(data.streamFrameIntervalCount)).toBe(14);
    expect(Number(data.streamFrameElapsedMs)).toBe(1440);
    expect(pending.size).toBe(0);
  });

  it.each([false, undefined, "true", 1])("requires explicit boolean diagnostics opt-in in production: %s", diagnostics => {
    vi.stubEnv("DEV", false);
    renderer = createStreamRenderer(canvas, { diagnostics });
    renderer.update({ ...live, live: true, flow: flow() });
    tick(1000);
    tick(1200);
    expect(canvas.dataset.streamFrameCount).toBeUndefined();
    expect(canvas.dataset.streamFrameElapsedMs).toBeUndefined();
    expect(canvas.dataset.streamBatchCount).toBeUndefined();
  });
});
