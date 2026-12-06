import { createContext, useEffect, useState } from "react";
import { RUNTIME_BOUNDARY_TTL_MS } from "../api/alertGate.js";
import { fetchRuntimeBoundary } from "../api/runtimeBoundary.js";

// Kept outside the signal store so status reads cannot authorize manual pushes.
export const RuntimeBoundaryContext = createContext(null);
const REFRESH_MS = Math.max(1, Math.min(30_000, Math.floor(RUNTIME_BOUNDARY_TTL_MS / 2)));

export default function useRuntimeBoundary() {
  const [boundary, setBoundary] = useState(null);

  useEffect(() => {
    let stopped = false;
    let inFlight = false;
    let timer;
    let controller;

    const refresh = async () => {
      if (stopped || inFlight || document.visibilityState === "hidden") return;
      inFlight = true;
      controller = new AbortController();
      const next = await fetchRuntimeBoundary({ signal: controller.signal });
      if (!stopped) setBoundary(next);
      inFlight = false;
      if (!stopped && document.visibilityState !== "hidden") {
        timer = window.setTimeout(refresh, REFRESH_MS);
      }
    };

    const onVisibilityChange = () => {
      window.clearTimeout(timer);
      if (document.visibilityState !== "hidden") void refresh();
    };

    void refresh();
    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      controller?.abort();
      document.removeEventListener("visibilitychange", onVisibilityChange);
    };
  }, []);

  return boundary;
}
