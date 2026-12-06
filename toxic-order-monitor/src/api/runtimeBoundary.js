import axios from "axios";
import { runtimeFromPayload } from "./signals.js";

// Display-only confirmation. Never attach this snapshot to inbox signals.
export async function fetchRuntimeBoundary({ signal } = {}) {
  const baseURL = (import.meta.env.VITE_API_BASE_URL || "").replace(/\/$/, "");
  try {
    const response = await axios.get(`${baseURL}/api/venues/diagnostics`, { timeout: 4_000, signal });
    return runtimeFromPayload(response.data);
  } catch {
    return runtimeFromPayload(null);
  }
}
