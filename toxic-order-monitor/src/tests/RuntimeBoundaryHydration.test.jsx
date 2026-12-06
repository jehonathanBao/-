import "@testing-library/jest-dom/vitest";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import axios from "axios";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App.jsx";
import { evaluateDiscordAlertGate, RUNTIME_BOUNDARY_TTL_MS } from "../api/alertGate.js";
import { runtimeFromPayload } from "../api/signals.js";
import { useReconnectingWebSocket } from "../hooks/useReconnectingWebSocket.js";
import { useSignalsStore } from "../store/signalsStore.js";

// Keep the real route, Dashboard, Sidebar, badge, runtime parser and store.
// Market panels and network transports are outside this shell regression.
vi.mock("../components/ContractWhaleMonitor.jsx", () => ({ default: () => <p>合约事件已加载</p> }));
vi.mock("../components/BinanceOrderflowChart.jsx", () => ({ default: () => null }));
vi.mock("../hooks/useReconnectingWebSocket.js", () => ({
  useReconnectingWebSocket: vi.fn(() => ({ status: "idle", socket: null })),
}));
vi.mock("axios", () => ({ default: { get: vi.fn(), post: vi.fn() } }));

const diagnosticPayload = {
  readOnly: true,
  monitoringStarted: true,
  executionEnabled: false,
  runtimeModified: false,
  analysisOnly: true,
  diagnosticStatus: "healthy",
  venues: [],
};

beforeAll(async () => {
  await Promise.all([import("../pages/Dashboard.jsx"), import("../pages/BinanceOrderflowRoute.jsx")]);
});

beforeEach(() => {
  vi.clearAllMocks();
  vi.stubEnv("VITE_API_BASE_URL", "");
  axios.get.mockResolvedValue({ data: diagnosticPayload });
  useSignalsStore.setState({
    runtimeBoundary: runtimeFromPayload(null),
    rawInboxSignals: [],
    signals: [],
    selectedSignal: null,
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllEnvs();
});

function renderRoute(path = "/contract-whale/btc") {
  return render(<MemoryRouter initialEntries={[path]}><App /></MemoryRouter>);
}

describe("independent shell runtime hydration", () => {
  it.each(["/contract-whale/btc", "/contract-whale/eth", "/binance-orderflow"])(
    "hydrates a direct visit to %s without opening the signal feed or enabling manual pushes",
    async (path) => {
      renderRoute(path);
      expect((await screen.findAllByText("READ ONLY")).length).toBeGreaterThan(0);
      expect(screen.getByText(/后台通知由服务端独立控制/)).toBeInTheDocument();
      expect(screen.getByText(/页面手动推送受限/)).toBeInTheDocument();
      expect(axios.get).toHaveBeenCalledTimes(1);
      expect(axios.get).toHaveBeenCalledWith("/api/venues/diagnostics", expect.objectContaining({
        timeout: 4_000,
        signal: expect.any(AbortSignal),
      }));
      expect(useReconnectingWebSocket.mock.calls.every(([, options]) => options.enabled === false)).toBe(true);
      expect(useSignalsStore.getState().runtimeBoundary.phase).toBe("unavailable");
      expect(evaluateDiscordAlertGate({ risk: "high", runtimeBoundary: useSignalsStore.getState().runtimeBoundary }))
        .toMatchObject({ ok: false, reason: "DISCORD_SUPPRESSED_RUNTIME_UNCONFIRMED" });
      expect(axios.post).not.toHaveBeenCalled();
    },
  );

  it("uses the configured API prefix without fetching the unrelated inbox", async () => {
    vi.stubEnv("VITE_API_BASE_URL", "/monitor/");
    renderRoute();
    await screen.findByText("READ ONLY");
    expect(axios.get).toHaveBeenCalledWith("/monitor/api/venues/diagnostics", expect.any(Object));
  });

  it.each([
    ["empty response", {}],
    ["status payload without the full boundary", { readOnly: true, runtimeControl: { monitoringStarted: true } }],
    ["missing field", { ...diagnosticPayload, analysisOnly: undefined }],
    ["string boolean", { ...diagnosticPayload, readOnly: "true" }],
  ])("keeps %s unknown even while contract events render", async (_, data) => {
    axios.get.mockResolvedValue({ data });
    renderRoute();
    await waitFor(() => expect(axios.get).toHaveBeenCalled());
    expect(screen.getByText("合约事件已加载")).toBeInTheDocument();
    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
    expect(screen.queryByText("READ ONLY")).not.toBeInTheDocument();
    expect(screen.getByText(/后台通知由服务端独立控制/)).toBeInTheDocument();
  });

  it.each([401, 403, 404, 500, "timeout"])("fails closed for %s without changing event rendering", async (status) => {
    axios.get.mockRejectedValue(status === "timeout" ? new Error("timeout") : { response: { status } });
    renderRoute();
    await waitFor(() => expect(axios.get).toHaveBeenCalled());
    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
    expect(screen.getByText("合约事件已加载")).toBeInTheDocument();
    expect(axios.post).not.toHaveBeenCalled();
  });

  it("renders a conflicting diagnostic boundary as a conflict", async () => {
    axios.get.mockResolvedValue({ data: { ...diagnosticPayload, executionEnabled: true } });
    renderRoute();
    await screen.findByText("RUNTIME CONFLICT");
    expect(screen.queryByText("READ ONLY")).not.toBeInTheDocument();
  });

  it("does not overwrite an explicit signal boundary conflict with a healthy shell status", async () => {
    renderRoute();
    await screen.findByText("READ ONLY");
    act(() => useSignalsStore.getState().setRuntimeBoundary(runtimeFromPayload({ ...diagnosticPayload, readOnly: false })));
    expect(screen.getByText("RUNTIME CONFLICT")).toBeInTheDocument();
  });

  it("refreshes within the TTL and fails closed after a failed refresh", async () => {
    vi.useFakeTimers();
    await act(async () => renderRoute());
    expect(screen.getByText("READ ONLY")).toBeInTheDocument();
    axios.get.mockRejectedValue(new Error("offline"));
    await act(async () => vi.advanceTimersByTimeAsync(RUNTIME_BOUNDARY_TTL_MS));
    expect(axios.get.mock.calls.length).toBeGreaterThan(1);
    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
  });

  it("expires while hidden and rechecks when visible", async () => {
    vi.useFakeTimers();
    await act(async () => renderRoute());
    expect(screen.getByText("READ ONLY")).toBeInTheDocument();
    const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    fireEvent(document, new Event("visibilitychange"));
    await act(async () => vi.advanceTimersByTimeAsync(RUNTIME_BOUNDARY_TTL_MS + 1));
    expect(axios.get).toHaveBeenCalledTimes(1);
    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
    visibility.mockReturnValue("visible");
    await act(async () => fireEvent(document, new Event("visibilitychange")));
    expect(screen.getByText("READ ONLY")).toBeInTheDocument();
    expect(axios.get).toHaveBeenCalledTimes(2);
  });

  it("aborts an outstanding request when the shared shell unmounts", async () => {
    axios.get.mockReturnValue(new Promise(() => {}));
    const view = renderRoute();
    await waitFor(() => expect(axios.get).toHaveBeenCalledTimes(1));
    const requestSignal = axios.get.mock.calls[0][1].signal;
    view.unmount();
    expect(requestSignal.aborted).toBe(true);
  });
});
