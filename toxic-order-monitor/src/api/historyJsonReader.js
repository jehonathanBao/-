// Immutable archive reads share transport, while each view owns its cancellation.
const pending = new Map();
export const historyCancelled = () => Object.assign(new Error('History request cancelled'), { name: 'AbortError', code: 'ERR_CANCELED' });

function pause(ms, signal) {
  return new Promise((resolve, reject) => {
    const finish = () => { signal.removeEventListener('abort', abort); resolve(); };
    const timer = setTimeout(finish, ms);
    const abort = () => { clearTimeout(timer); reject(historyCancelled()); };
    signal.addEventListener('abort', abort, { once: true });
    if (signal.aborted) abort();
  });
}

async function request(path, controller, timeoutMs) {
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        const response = await fetch('/history/binance/' + path, { signal: controller.signal, cache: /manifest\.json(?:\.gz)?$/.test(path) ? 'no-cache' : 'default' });
        if (!response.ok) throw Object.assign(new Error(`服务器历史归档暂不可用（HTTP ${response.status || '异常'}）`), { retry: !response.status || response.status >= 500 || response.status === 429 });
        return await response.json();
      } catch (error) {
        if (controller.signal.aborted || error.retry === false || attempt === 1) throw error;
        await pause(250, controller.signal);
      }
    }
  } finally { clearTimeout(timer); }
}

export function readHistoryJson(path, signal, timeoutMs = 6000) {
  if (signal?.aborted) return Promise.reject(historyCancelled());
  let entry = pending.get(path);
  if (!entry) {
    entry = { controller: new AbortController(), users: 0, settled: false };
    entry.promise = request(path, entry.controller, timeoutMs).finally(() => {
      entry.settled = true;
      if (pending.get(path) === entry) pending.delete(path);
    });
    pending.set(path, entry);
  }
  entry.users++;
  return new Promise((resolve, reject) => {
    let done = false;
    const finish = (callback, value) => {
      if (done) return;
      done = true; signal?.removeEventListener('abort', abort); entry.users--;
      if (!entry.users && !entry.settled) {
        if (pending.get(path) === entry) pending.delete(path);
        entry.controller.abort();
      }
      callback(value);
    };
    const abort = () => finish(reject, historyCancelled());
    signal?.addEventListener('abort', abort, { once: true });
    entry.promise.then((value) => finish(resolve, value), (error) => finish(reject, error));
    if (signal?.aborted) abort();
  });
}
