const TAU = Math.PI * 2;
const SEGMENTS = 80;
const SCAFFOLD_CURVES = 40;
const SIDE_CURVES = 48;
const SIDE_POINTS = 500;
const DEFAULT_YAW = 0.32;
const DEFAULT_PITCH = 0.68;
const FRAME_MS = 1000 / 60;
const TRANSITION_MS = 900;
const LIVE_SETTLE_MS = 200;
const LIVE_RESPONSE_MS = 45;
const finiteAmount = value => typeof value === "number" && Number.isFinite(value) && value >= 0;

function validFlow(flow) {
  if (!flow || !Number.isSafeInteger(flow.sequence) || flow.sequence <= 0
    || !finiteAmount(flow.sourceTime) || flow.sourceTime === 0
    || !finiteAmount(flow.buy) || !finiteAmount(flow.sell)
    || !Number.isSafeInteger(flow.buyCount) || flow.buyCount < 0
    || !Number.isSafeInteger(flow.sellCount) || flow.sellCount < 0
    || (flow.buy > 0) !== (flow.buyCount > 0)
    || (flow.sell > 0) !== (flow.sellCount > 0)) return false;
  const age = Date.now() - flow.sourceTime;
  return age >= -1000 && age <= 5000;
}

// Parametric paths are a diagram, not synthesized trades. The GPU reuses them;
// only the visible prefix count of each side encodes the supplied quantity.
export function buildStreamGeometry() {
  const curves = SCAFFOLD_CURVES + SIDE_CURVES * 2;
  const lines = new Float32Array(curves * SEGMENTS * 2 * 4);
  const points = new Float32Array(SIDE_POINTS * 2 * 4);
  let offset = 0;
  for (let curve = 0; curve < curves; curve++) {
    const route = curve < SCAFFOLD_CURVES ? 0 : curve < SCAFFOLD_CURVES + SIDE_CURVES ? 1 : 2;
    const index = route === 0 ? curve : (curve - SCAFFOLD_CURVES) % SIDE_CURVES;
    const phase = index / (route === 0 ? SCAFFOLD_CURVES : SIDE_CURVES) * TAU;
    for (let segment = 0; segment < SEGMENTS; segment++) {
      for (let end = 0; end < 2; end++) {
        lines.set([(segment + end) / SEGMENTS * TAU, phase, route, (index * 0.61803398875) % 1], offset);
        offset += 4;
      }
    }
  }
  for (let side = 0; side < 2; side++) {
    for (let index = 0; index < SIDE_POINTS; index++) {
      // A low-discrepancy sequence prevents low counts clustering in one sector.
      points.set([((index * 0.61803398875) % 1) * TAU, (index % SIDE_CURVES) / SIDE_CURVES * TAU, side + 1, (index * 0.41421356237) % 1], (side * SIDE_POINTS + index) * 4);
    }
  }
  return { lines, points, curves, segments: SEGMENTS };
}

export function mapStreamState(state) {
  const empty = { valid: false, sourceTime: null, buyCount: 0, sellCount: 0, buyCurves: 0, sellCurves: 0, animate: false, pulse: 0 };
  if (!state || !finiteAmount(state.buy) || !finiteAmount(state.sell) || !finiteAmount(state.scale) || state.scale === 0 || !finiteAmount(state.pulse ?? 0) || !finiteAmount(state.sourceTime) || state.sourceTime === 0) return empty;
  const buyFraction = Math.min(1, state.buy / state.scale);
  const sellFraction = Math.min(1, state.sell / state.scale);
  return {
    valid: true,
    sourceTime: state.sourceTime,
    buy: state.buy,
    sell: state.sell,
    scale: state.scale,
    buyCount: Math.floor(buyFraction * SIDE_POINTS),
    sellCount: Math.floor(sellFraction * SIDE_POINTS),
    buyCurves: Math.floor(buyFraction * SIDE_CURVES),
    sellCurves: Math.floor(sellFraction * SIDE_CURVES),
    animate: state.animate === true && (state.buy > 0 || state.sell > 0),
    pulse: Math.min(1, state.pulse ?? 0),
  };
}

const VERTEX_SHADER = `
precision highp float;
attribute vec4 a_path;
uniform vec2 u_phase;
uniform vec2 u_activity;
uniform mediump float u_point;
uniform float u_ratio;
uniform float u_pulse;
uniform float u_aspect;
uniform vec2 u_view;
varying mediump vec3 v_color;
varying mediump float v_alpha;
varying mediump vec2 v_tangent;
varying mediump float v_activity;
vec3 torusPoint(float theta, float phi, float tube) {
  float radius = 1.04 + tube * cos(phi);
  vec3 p = vec3(radius * cos(theta), tube * sin(phi), radius * sin(theta));
  p.xz = mat2(cos(u_view.x), -sin(u_view.x), sin(u_view.x), cos(u_view.x)) * p.xz;
  p.yz = mat2(cos(u_view.y), -sin(u_view.y), sin(u_view.y), cos(u_view.y)) * p.yz;
  return p;
}
vec2 projectPoint(vec3 p) {
  float fit = 2.4 * min(1.0, u_aspect);
  return vec2(p.x / u_aspect, p.y) * fit / (3.9 - p.z);
}
void main() {
  float route = a_path.z;
  float phase = route < 0.5 ? 0.0 : route > 1.5 ? u_phase.y : u_phase.x;
  float direction = route > 1.5 ? -1.0 : 1.0;
  float theta = a_path.x + phase * direction * 0.18 * u_point;
  float winding = route < 0.5 ? 2.0 : 3.0 * direction;
  float phi = a_path.y + theta * winding;
  float tube = route < 0.5 ? 0.37 : 0.39 + 0.025 * sin(a_path.y * 3.0);
  vec3 p = torusPoint(theta, phi, tube);
  vec2 screen = projectPoint(p);
  gl_Position = vec4(screen, 0.0, 1.0);
  // Derive the screen-space flow direction from the same helix rather than
  // adding trail vertices or extra particles. Aspect correction gives pixels.
  float aheadTheta = theta + 0.025 * direction;
  vec3 ahead = torusPoint(aheadTheta, a_path.y + aheadTheta * winding, tube);
  vec2 tangent = (projectPoint(ahead) - screen) * vec2(u_aspect, 1.0);
  float tangentLength = length(tangent);
  v_tangent = tangentLength > 0.00001 ? tangent / tangentLength : vec2(direction, 0.0);
  v_activity = route < 0.5 ? 0.0 : route > 1.5 ? u_activity.y : u_activity.x;
  float front = clamp((p.z + 1.45) / 2.9, 0.0, 1.0);
  float depth = front * front;
  vec3 ice = mix(vec3(0.055, 0.19, 0.39), vec3(0.52, 0.84, 1.0), depth);
  vec3 side = route > 1.5 ? vec3(0.95, 0.47, 0.43) : vec3(0.24, 0.97, 0.84);
  v_color = route < 0.5 ? ice : side;
  float highlight = pow(max(0.0, sin(theta * 2.0 - phase * direction * 1.15 + a_path.y)), 14.0);
  v_color = mix(v_color, vec3(0.89, 0.98, 1.0), highlight * depth * 0.72);
  float lineAlpha = route < 0.5 ? 0.035 + depth * 0.24 : 0.025 + depth * 0.21;
  v_alpha = mix(lineAlpha + highlight * depth * (0.18 + u_pulse * v_activity * 0.09), 0.18 + depth * 0.78, u_point);
  gl_PointSize = u_ratio * (8.0 + a_path.w * 4.0 + highlight * 3.0) * (0.50 + front * 0.70);
}`;

const FRAGMENT_SHADER = `
precision mediump float;
uniform mediump float u_point;
varying mediump vec3 v_color;
varying mediump float v_alpha;
varying mediump vec2 v_tangent;
varying mediump float v_activity;
void main() {
  vec3 color = v_color;
  float alpha = v_alpha;
  if (u_point > 0.5) {
    vec2 uv = vec2(gl_PointCoord.x, 1.0 - gl_PointCoord.y) * 2.0 - 1.0;
    float r = dot(uv, uv);
    if (r > 1.0) discard;
    vec2 normal = vec2(-v_tangent.y, v_tangent.x);
    vec2 flow = vec2(dot(uv, v_tangent), dot(uv, normal));
    vec2 headOffset = flow - vec2(0.36, 0.0);
    float headRadius = dot(headOffset, headOffset);
    float head = exp(-headRadius * 42.0);
    float halo = exp(-headRadius * 7.5) * 0.12;
    float tail = exp(-flow.y * flow.y * 72.0)
      * smoothstep(-0.98, -0.12, flow.x) * (1.0 - smoothstep(0.12, 0.42, flow.x));
    alpha *= halo + tail * 0.39 + head * (0.92 + v_activity * 0.35);
    color = mix(color, vec3(0.97, 1.0, 1.0), head * (0.92 + v_activity * 0.08));
  }
  gl_FragColor = vec4(color, alpha);
}`;

export function createStreamRenderer(canvas, { diagnostics = false } = {}) {
  const diagnosticsEnabled = import.meta.env.DEV || diagnostics === true;
  const setStatus = status => { if (canvas?.dataset) canvas.dataset.streamStatus = status; };
  const diagnosticKeys = ["streamFrameCount", "streamFrameIntervalMs", "streamFrameMaxIntervalMs", "streamFrameIntervalCount", "streamFrameElapsedMs", "streamBatchCount"];
  for (const key of diagnosticKeys) if (canvas?.dataset) delete canvas.dataset[key];
  const clearFailure = () => {
    if (!canvas?.dataset) return;
    delete canvas.dataset.streamFailureStage;
    delete canvas.dataset.streamShaderStage;
    delete canvas.dataset.streamFailureDetail;
  };
  const markFailure = (stage, shaderStage, compilerDetail) => {
    clearFailure();
    if (canvas?.dataset) {
      canvas.dataset.streamFailureStage = stage;
      if (shaderStage) canvas.dataset.streamShaderStage = shaderStage;
      // Only the compiler output for our fixed shaders is inspected. Never copy
      // exception text, runtime inputs, page state, or account data into the DOM.
      if (import.meta.env.DEV && typeof compilerDetail === "string" && compilerDetail) {
        canvas.dataset.streamFailureDetail = compilerDetail.replace(/[\u0000-\u001f\u007f]/g, " ").slice(0, 240);
      }
    }
    setStatus("unavailable");
  };
  clearFailure();
  let gl;
  try { gl = canvas?.getContext("webgl", { alpha: true, antialias: true, depth: false, powerPreference: "low-power" }); } catch { markFailure("context"); return null; }
  if (!gl) { markFailure("context"); return null; }
  const shaders = [];
  const buffers = [];
  let program;
  const release = () => {
    // Deletion is also safe after a lost context; the browser may ignore it.
    for (const buffer of buffers) { try { gl.deleteBuffer(buffer); } catch { /* already lost */ } }
    if (program) { try { gl.deleteProgram(program); } catch { /* already lost */ } }
    for (const shader of shaders) { try { gl.deleteShader(shader); } catch { /* already lost */ } }
  };
  let path, uniforms, lineBuffer, pointBuffer;
  let failureStage = "shader";
  let shaderStage;
  let compilerDetail;
  try {
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX_SHADER], [gl.FRAGMENT_SHADER, FRAGMENT_SHADER]]) {
      shaderStage = type === gl.VERTEX_SHADER ? "vertex" : "fragment";
      const shader = gl.createShader(type);
      if (!shader) throw new Error("Shader allocation failed");
      shaders.push(shader);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
        compilerDetail = gl.getShaderInfoLog?.(shader);
        throw new Error("Shader unavailable");
      }
    }
    failureStage = "link";
    shaderStage = undefined;
    program = gl.createProgram();
    if (!program) throw new Error("Program allocation failed");
    shaders.forEach(shader => gl.attachShader(program, shader));
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
      compilerDetail = gl.getProgramInfoLog?.(program);
      throw new Error("Program unavailable");
    }
    path = gl.getAttribLocation(program, "a_path");
    if (path < 0) throw new Error("Path unavailable");
    uniforms = Object.fromEntries(["phase", "activity", "point", "ratio", "pulse", "aspect", "view"].map(key => [key, gl.getUniformLocation(program, `u_${key}`)]));
    failureStage = "buffers";
    const geometry = buildStreamGeometry();
    for (const data of [geometry.lines, geometry.points]) {
      const buffer = gl.createBuffer();
      if (!buffer) throw new Error("Buffer allocation failed");
      buffers.push(buffer);
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    }
    [lineBuffer, pointBuffer] = buffers;
  } catch {
    release();
    markFailure(failureStage, shaderStage, compilerDetail);
    return null;
  }

  let state = mapStreamState(null);
  let disposed = false;
  let lost = false;
  let frame = null;
  let lastFrame = null;
  let phase = [0, 0];
  let activity = [0, 0];
  let sourceTime = null;
  let flowSequence = 0;
  let flowSourceTime = null;
  let frameCount = 0;
  let batchCount = 0;
  let lastPaint = null;
  let paintInterval = 0;
  let maxPaintInterval = 0;
  let paintIntervalCount = 0;
  let paintElapsed = 0;
  let lastTickTimestamp = null;
  let lastDiagnosticsAt = null;
  let transition = null;
  let yaw = DEFAULT_YAW;
  let pitch = DEFAULT_PITCH;
  let observer;
  const publishDiagnostics = (timestamp, force = false) => {
    if (!diagnosticsEnabled || !canvas?.dataset) return;
    if (!force && lastDiagnosticsAt !== null && timestamp - lastDiagnosticsAt < 1000) return;
    if (timestamp !== null) lastDiagnosticsAt = timestamp;
    const values = {
      streamFrameCount: frameCount,
      streamFrameIntervalMs: Math.round(paintInterval * 10) / 10,
      streamFrameMaxIntervalMs: Math.round(maxPaintInterval * 10) / 10,
      streamFrameIntervalCount: paintIntervalCount,
      streamFrameElapsedMs: Math.round(paintElapsed * 10) / 10,
      streamBatchCount: batchCount,
    };
    // Opt-in numeric diagnostics share the existing finite drawing loop. Avoid
    // changing attributes on every paint, and flush the last counters on stop.
    for (const [key, value] of Object.entries(values)) {
      const text = String(value);
      if (canvas.dataset[key] !== text) canvas.dataset[key] = text;
    }
  };
  const stop = () => {
    publishDiagnostics(lastTickTimestamp, true);
    if (frame !== null) globalThis.cancelAnimationFrame?.(frame);
    frame = null;
    lastFrame = null;
    transition = null;
    activity = [0, 0];
    lastPaint = null;
  };
  const onLoss = event => {
    event.preventDefault();
    lost = true;
    stop();
    setStatus("lost");
  };
  const draw = () => {
    if (disposed || lost) return;
    if (gl.isContextLost?.()) { lost = true; stop(); setStatus("lost"); return; }
    try {
      const ratio = Math.min(1.5, Math.max(1, Number(globalThis.devicePixelRatio) || 1));
      const width = Math.max(1, Math.round((canvas.clientWidth || 600) * ratio));
      const height = Math.max(1, Math.round((canvas.clientHeight || 400) * ratio));
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      gl.viewport(0, 0, width, height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
      gl.disable(gl.DEPTH_TEST);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE);
      gl.useProgram(program);
      gl.uniform2f(uniforms.phase, phase[0], phase[1]);
      gl.uniform2f(uniforms.activity, activity[0], activity[1]);
      gl.uniform1f(uniforms.ratio, ratio);
      gl.uniform1f(uniforms.pulse, state.pulse * Math.max(activity[0], activity[1]));
      gl.uniform1f(uniforms.aspect, width / height);
      gl.uniform2f(uniforms.view, yaw, pitch);
      const bind = buffer => {
        gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
        gl.enableVertexAttribArray(path);
        gl.vertexAttribPointer(path, 4, gl.FLOAT, false, 16, 0);
      };
      bind(lineBuffer);
      gl.uniform1f(uniforms.point, 0);
      const stride = SEGMENTS * 2;
      gl.drawArrays(gl.LINES, 0, SCAFFOLD_CURVES * stride);
      if (state.buyCurves) gl.drawArrays(gl.LINES, SCAFFOLD_CURVES * stride, state.buyCurves * stride);
      if (state.sellCurves) gl.drawArrays(gl.LINES, (SCAFFOLD_CURVES + SIDE_CURVES) * stride, state.sellCurves * stride);
      bind(pointBuffer);
      gl.uniform1f(uniforms.point, 1);
      if (state.buyCount) gl.drawArrays(gl.POINTS, 0, state.buyCount);
      if (state.sellCount) gl.drawArrays(gl.POINTS, SIDE_POINTS, state.sellCount);
    } catch {
      lost = true;
      stop();
      setStatus("lost");
    }
  };
  const tick = timestamp => {
    frame = null;
    if (disposed || lost || !transition) return;
    lastTickTimestamp = timestamp;
    let settled;
    if (transition.type === "live") {
      if (transition.lastTick === null) transition.lastTick = timestamp;
      if (transition.refresh) {
        transition.deadline = timestamp + LIVE_SETTLE_MS;
        transition.refresh = false;
      }
      const elapsed = Math.max(0, timestamp - transition.lastTick);
      transition.lastTick = timestamp;
      settled = timestamp >= transition.deadline;
      const fraction = 1 - Math.exp(-elapsed / LIVE_RESPONSE_MS);
      // The target is the sum of accepted real batches. A new batch extends the
      // target without discarding existing displacement or restarting a tween.
      phase = phase.map((value, side) => settled ? transition.to[side] : value + (transition.to[side] - value) * fraction);
      activity = phase.map((value, side) => settled ? 0 : Math.min(1, Math.max(0, transition.to[side] - value) * 3));
    } else {
      if (transition.started === null) transition.started = timestamp;
      const progress = Math.min(1, Math.max(0, (timestamp - transition.started) / TRANSITION_MS));
      phase = transition.from.map((value, side) => value + (transition.to[side] - value) * progress);
      const glow = progress === 1 ? 0 : 4 * progress * (1 - progress);
      activity = transition.from.map((value, side) => transition.to[side] === value ? 0 : glow);
      settled = progress === 1;
    }
    const elapsed = lastFrame === null ? FRAME_MS : timestamp - lastFrame;
    if (settled || lastFrame === null || elapsed >= FRAME_MS) {
      // Keep fractional refresh time; resetting the anchor to each callback can
      // turn a 60 Hz display into irregular 33/50 ms paints under small jitter.
      lastFrame = lastFrame === null ? timestamp : timestamp - elapsed % FRAME_MS;
      draw();
      if (diagnosticsEnabled && !lost) {
        frameCount = Math.min(Number.MAX_SAFE_INTEGER, frameCount + 1);
        if (lastPaint !== null) {
          paintInterval = Math.min(60_000, Math.max(0, timestamp - lastPaint));
          maxPaintInterval = Math.max(maxPaintInterval, paintInterval);
          paintIntervalCount = Math.min(Number.MAX_SAFE_INTEGER, paintIntervalCount + 1);
          paintElapsed = Math.min(Number.MAX_SAFE_INTEGER, paintElapsed + paintInterval);
        }
        lastPaint = timestamp;
        publishDiagnostics(timestamp);
      }
    }
    if (disposed || lost) return;
    if (settled) { stop(); setStatus("settled"); return; }
    if (transition) frame = globalThis.requestAnimationFrame(tick);
  };
  try {
    canvas.addEventListener("webglcontextlost", onLoss);
    if (typeof globalThis.ResizeObserver === "function") {
      observer = new globalThis.ResizeObserver(draw);
      observer.observe(canvas);
    }
    setStatus("ready");
    draw();
    publishDiagnostics(null, true);
    if (lost) throw new Error("Initial render unavailable");
  } catch {
    disposed = true;
    stop();
    observer?.disconnect();
    canvas.removeEventListener("webglcontextlost", onLoss);
    release();
    markFailure("initial-draw");
    return null;
  }

  return {
    update(next) {
      if (disposed || lost) return;
      const incoming = mapStreamState(next);
      if (!incoming.valid) {
        stop();
        if (sourceTime === null) state = incoming;
        draw();
        if (!lost) setStatus("paused");
        return;
      }
      if (next.live === true) {
        const first = sourceTime === null;
        const newerSnapshot = first || incoming.sourceTime > sourceTime;
        if (newerSnapshot) {
          sourceTime = incoming.sourceTime;
          state = incoming;
        }
        // Live motion permission is independent of a rolling total becoming
        // zero. Only the actual positive batch below can justify displacement.
        state.animate = next.animate === true;
        const flow = next.flow;
        const accepted = validFlow(flow) && flow.sequence > flowSequence
          && (flowSourceTime === null || flow.sourceTime >= flowSourceTime);
        if (accepted) {
          flowSequence = flow.sequence;
          flowSourceTime = flow.sourceTime;
          if (flow.buy > 0 || flow.sell > 0) {
            batchCount = Math.min(Number.MAX_SAFE_INTEGER, batchCount + 1);
          }
        }
        if (!state.animate) {
          stop();
          draw();
          if (!lost) setStatus("paused");
          return;
        }
        if (accepted && (flow.buy > 0 || flow.sell > 0) && typeof globalThis.requestAnimationFrame === "function") {
          const steps = [
            flow.buy > 0 ? Math.min(1, 2 * Math.sqrt(flow.buy / state.scale) + Math.log1p(flow.buyCount) * 0.04) : 0,
            flow.sell > 0 ? Math.min(1, 2 * Math.sqrt(flow.sell / state.scale) + Math.log1p(flow.sellCount) * 0.04) : 0,
          ];
          if (transition?.type !== "live") {
            stop();
            transition = { type: "live", to: phase.slice(), lastTick: null, deadline: null, refresh: true };
          }
          transition.to = transition.to.map((value, side) => value + steps[side]);
          transition.refresh = true;
          setStatus("running");
          if (frame === null) frame = globalThis.requestAnimationFrame(tick);
        } else if (!transition) {
          if (newerSnapshot) draw();
          if (!lost) setStatus("settled");
        }
        return;
      }
      // Duplicate or out-of-order snapshots cannot change quantities, pulse,
      // or restart a consumed transition. Motion-off still takes effect now.
      if (sourceTime !== null && incoming.sourceTime <= sourceTime) {
        if (!incoming.animate) { stop(); draw(); if (!lost) setStatus("paused"); }
        return;
      }
      const first = sourceTime === null;
      const sourceStep = first ? 0 : Math.min(5, (incoming.sourceTime - sourceTime) / 1000);
      // These are differences between overlapping window quantities, not new
      // trades. Each side's schematic movement requires that side to change.
      const steps = first ? [0, 0] : [
        Math.min(1, Math.abs(incoming.buy - state.buy) / incoming.scale) * sourceStep,
        Math.min(1, Math.abs(incoming.sell - state.sell) / incoming.scale) * sourceStep,
      ];
      stop();
      sourceTime = incoming.sourceTime;
      state = incoming;
      const targetPhase = phase.map((value, side) => value + steps[side]);
      const canTransition = !first && steps.some(value => value > 0) && state.animate && typeof globalThis.requestAnimationFrame === "function";
      if (!canTransition) phase = targetPhase;
      draw();
      if (lost) return;
      if (canTransition) {
        transition = { from: phase.slice(), to: targetPhase, started: null };
        setStatus("running");
        frame = globalThis.requestAnimationFrame(tick);
      } else {
        setStatus(state.animate ? "settled" : "paused");
      }
    },
    setView(nextYaw, nextPitch) {
      if (disposed || lost || !Number.isFinite(nextYaw) || !Number.isFinite(nextPitch)) return;
      yaw = nextYaw % TAU;
      pitch = Math.max(-1.4, Math.min(1.4, nextPitch));
      draw();
    },
    resetView() { yaw = DEFAULT_YAW; pitch = DEFAULT_PITCH; draw(); },
    dispose() {
      if (disposed) return;
      disposed = true;
      stop();
      observer?.disconnect();
      canvas.removeEventListener("webglcontextlost", onLoss);
      release();
      setStatus("disposed");
    },
  };
}
