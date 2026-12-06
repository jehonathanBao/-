import { useEffect, useMemo, useState } from "react";
import { appendPressure, normalizePressure } from "./model.js";

export default function usePressureHistory(trend, symbol, { paused = false, stale = false, now: suppliedNow } = {}) {
  const sample = useMemo(() => {
    const value = normalizePressure(trend, symbol);
    // Validate at receipt, not on clock ticks: a rejected future sample cannot
    // become a live trade merely because wall-clock time caught up with it.
    return value && value.time <= (suppliedNow ?? Date.now()) + 5000 ? value : null;
  }, [trend, symbol]);
  const [history, setHistory] = useState(() => sample ? [sample] : []);
  const [clock, setClock] = useState(Date.now);
  const [visible, setVisible] = useState(() => typeof document === "undefined" || document.visibilityState !== "hidden");
  const [motion, setMotion] = useState(true);
  const now = suppliedNow ?? clock;

  useEffect(() => {
    const media = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    const refresh = () => {
      setVisible(document.visibilityState !== "hidden");
      setMotion(!media?.matches && document.documentElement.dataset.motion !== "off");
      setClock(Date.now());
    };
    const observer = new MutationObserver(refresh);
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-motion"] });
    document.addEventListener("visibilitychange", refresh);
    media?.addEventListener?.("change", refresh);
    refresh();
    return () => { observer.disconnect(); document.removeEventListener("visibilitychange", refresh); media?.removeEventListener?.("change", refresh); };
  }, []);

  useEffect(() => {
    if (!visible || suppliedNow !== undefined) return undefined;
    const timer = window.setInterval(() => setClock(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, [visible, suppliedNow]);

  useEffect(() => {
    if (paused || !visible || !sample || sample.time > now + 5000) return;
    setHistory(previous => appendPressure(previous, sample));
  }, [sample, symbol, paused, visible, now]);

  const rows = history.filter(row => row.symbol === symbol && row.time <= now + 5000);
  const current = rows.at(-1) ?? null;
  const delayed = Boolean(current && (stale || !sample || now - current.time > 20000 || sample.time > now + 5000));
  return { current, history: rows, now, delayed, visible, motion: motion && visible && !paused && !delayed };
}
