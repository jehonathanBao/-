import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import React, { Suspense } from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";

const loading = vi.hoisted(() => ({
  modules: [],
  contractPending: false,
  contractGate: null,
  chartsPending: false,
  chartsGate: null,
}));

vi.mock("../api/signals.js", () => ({
  fetchSignalsSnapshot: vi.fn(async () => ({
    signals: [],
    request: { phase: "ready", source: "backend", fetchedAtMs: 1 },
    runtime: { phase: "unavailable", checkedAtMs: 1 },
  })),
  mapInboxItemToSignal: item => item,
  runtimeFromPayload: () => ({ phase: "unavailable", checkedAtMs: 1 }),
}));
vi.mock("../api/discord.js", () => ({ pushDiscordAlert: vi.fn(), sendDiscordTestMessage: vi.fn() }));
vi.mock("../hooks/useReconnectingWebSocket.js", () => ({
  useReconnectingWebSocket: vi.fn(() => ({ status: "idle" })),
}));
vi.mock("../components/ContractWhaleMonitor.jsx", () => {
  loading.modules.push("contract");
  return { default: function ContractProbe() {
    if (loading.contractPending) throw loading.contractGate;
    return <div data-testid="contract-lazy-probe">Contract workspace</div>;
  } };
});
vi.mock("../components/MonitorFlowDashboard.jsx", () => {
  loading.modules.push("overview");
  return { default: () => <div data-testid="overview-lazy-probe">Overview workspace</div> };
});
vi.mock("../components/AltAnomalyMonitor.jsx", () => {
  loading.modules.push("alt");
  return { default: () => <div>Alt workspace</div> };
});
vi.mock("../components/LiquidationCascadeDashboard.jsx", () => {
  loading.modules.push("liquidation");
  return { default: () => <div>Liquidation workspace</div> };
});
vi.mock("../components/NewTokenWatch.jsx", () => {
  loading.modules.push("new-token");
  return { default: () => <div>New token workspace</div> };
});
vi.mock("../components/SpotWhaleMonitor.jsx", () => {
  loading.modules.push("spot");
  return { default: () => <div>Spot workspace</div> };
});
vi.mock("../components/UsageGuide.jsx", () => {
  loading.modules.push("guide");
  return { default: () => <div>Usage guide</div> };
});
vi.mock("../components/RiskCharts.jsx", () => {
  loading.modules.push("charts");
  return { default: function ChartsProbe() {
    if (loading.chartsPending) throw loading.chartsGate;
    return <div data-testid="charts-lazy-probe">Risk charts</div>;
  } };
});
vi.mock("../components/SignalTable.jsx", () => ({ default: () => <div data-testid="signal-list-probe">Signal list</div> }));
vi.mock("../components/ScanLogPanel.jsx", () => ({ default: () => <div>Scan logs</div> }));
vi.mock("../components/RuleStatus.jsx", () => ({ default: () => <div>Rules</div> }));

afterEach(() => {
  cleanup();
  loading.contractPending = false;
  loading.chartsPending = false;
  window.localStorage.clear();
});

async function renderWorkspace(path) {
  const { default: Dashboard } = await import("../pages/Dashboard.jsx");
  return render(<MemoryRouter initialEntries={[path]}><Suspense fallback={<div data-testid="outer-loading">Outer loading</div>}><Dashboard /></Suspense></MemoryRouter>);
}

describe("Dashboard loading boundaries", () => {
  it("loads only the selected BTC module rather than unrelated workspaces or charts", async () => {
    await renderWorkspace("/contract-whale/btc");
    expect(await screen.findByTestId("contract-lazy-probe")).toBeInTheDocument();
    expect(loading.modules).toEqual(["contract"]);
  });

  it("keeps the real navigation usable while the selected workspace suspends", async () => {
    let resolve;
    loading.contractGate = new Promise(done => { resolve = done; });
    loading.contractPending = true;
    await renderWorkspace("/contract-whale/btc");

    expect(screen.getByRole("navigation", { name: "主导航" })).toBeVisible();
    expect(screen.getByRole("link", { name: "总览", exact: true })).toHaveAttribute("href", "/dashboard");
    expect(screen.getByTestId("workspace-main")).toBeVisible();
    expect(screen.queryByTestId("outer-loading")).not.toBeInTheDocument();
    expect(screen.queryByTestId("contract-lazy-probe")).not.toBeInTheDocument();

    await act(async () => { loading.contractPending = false; resolve(); });
    expect(await screen.findByTestId("contract-lazy-probe")).toBeInTheDocument();
  });

  it("keeps signal content and the visible right column available while charts load", async () => {
    let resolve;
    loading.chartsGate = new Promise(done => { resolve = done; });
    loading.chartsPending = true;
    await renderWorkspace("/signals");

    expect(await screen.findByTestId("signal-list-probe")).toBeVisible();
    expect(screen.getByText("Discord 推送记录")).toBeVisible();
    expect(screen.getByText("Scan logs")).toBeVisible();
    expect(screen.queryByTestId("outer-loading")).not.toBeInTheDocument();
    expect(screen.queryByTestId("charts-lazy-probe")).not.toBeInTheDocument();

    await act(async () => { loading.chartsPending = false; resolve(); });
    expect(await screen.findByTestId("charts-lazy-probe")).toBeVisible();
  });
});
