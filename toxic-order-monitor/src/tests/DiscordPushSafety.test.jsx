import "@testing-library/jest-dom/vitest";
import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import React from "react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { pushDiscordAlert, sendDiscordTestMessage } from "../api/discord.js";
import { mockSignals } from "../data/mockSignals.js";
import Dashboard from "../pages/Dashboard.jsx";
import { useSignalsStore } from "../store/signalsStore.js";

vi.mock("../api/signals.js", async () => {
  const actual = await vi.importActual("../api/signals.js");
  const { mockSignals } = await import("../data/mockSignals.js");
  const runtime = {
    phase: "confirmed",
    readOnly: true,
    monitoringStarted: true,
    executionEnabled: false,
    runtimeModified: false,
    analysisOnly: true,
    checkedAtMs: Date.now(),
  };
  const safeSignals = mockSignals.map((signal) => ({
    ...signal,
    riskScore: signal.score,
    dataQualityScore: signal.dataQuality,
    alertEligible: true,
    isLive: true,
    runtimeBoundary: runtime,
  }));
  return {
    ...actual,
    fetchSignals: vi.fn(() => Promise.resolve(safeSignals)),
    fetchSignalsSnapshot: vi.fn(() =>
      Promise.resolve({
        signals: safeSignals,
        request: { phase: "ready", source: "backend", errorCode: null, fetchedAtMs: 1 },
        runtime,
      }),
    ),
  };
});

vi.mock("../api/scanLogs.js", async () => {
  const actual = await vi.importActual("../api/scanLogs.js");
  return {
    ...actual,
    fetchScanLogs: vi.fn(() => Promise.resolve([])),
  };
});

vi.mock("../api/contractWhale.js", async () => import("./__mocks__/contractWhale.js"));

vi.mock("../hooks/useReconnectingWebSocket.js", () => ({
  useReconnectingWebSocket: vi.fn(() => ({ status: "idle", socket: null })),
}));

vi.mock("../api/discord.js", () => ({
  pushDiscordAlert: vi.fn(),
  sendDiscordTestMessage: vi.fn(),
}));

vi.mock("echarts/core", () => ({
  use: vi.fn(),
  init: vi.fn(() => ({
    setOption: vi.fn(),
    resize: vi.fn(),
    dispose: vi.fn(),
  })),
}));

vi.mock("echarts/charts", () => ({
  BarChart: {},
  PieChart: {},
}));

vi.mock("echarts/components", () => ({
  GridComponent: {},
  LegendComponent: {},
  TooltipComponent: {},
}));

vi.mock("echarts/renderers", () => ({
  CanvasRenderer: {},
}));

describe("Discord push safety", () => {
  beforeEach(() => {
    resetSignalsStore();
    pushDiscordAlert.mockReset();
    sendDiscordTestMessage.mockReset();
  });

  afterEach(() => {
    cleanup();
    window.localStorage.clear();
    vi.restoreAllMocks();
  });

  it("previews the selected authoritative candidate without sending a webhook", async () => {
    const user = userEvent.setup();
    sendDiscordTestMessage.mockResolvedValueOnce({ ok: true });
    renderDashboard();

    await user.click(screen.getByRole("button", { name: /预览 Discord 候选/ }));

    expect(sendDiscordTestMessage).toHaveBeenCalledWith(
      expect.objectContaining({ id: "sig_001" }),
    );
    expect(pushDiscordAlert).not.toHaveBeenCalled();
    expect(useSignalsStore.getState().rawInboxSignals.find((signal) => signal.id === "sig_001").status).toBe(
      "unhandled",
    );
    const status = await screen.findByText(/Discord 候选预览已通过/, { selector: '[role="status"]' });
    expect(status).toHaveTextContent("候选预览已通过");
    expect(status).toHaveTextContent("未发送 Webhook");
  });

  it("explains Discord 403 test failures without leaking webhook details", async () => {
    const user = userEvent.setup();
    sendDiscordTestMessage.mockRejectedValueOnce({
      response: { status: 403, data: { reason: "Request failed with status code 403" } },
    });
    renderDashboard();

    await user.click(screen.getByRole("button", { name: /预览 Discord 候选/ }));

    const status = await screen.findByText(/Discord Webhook 被拒绝/, { selector: '[role="status"]' });
    expect(status).toHaveTextContent("Discord Webhook 被拒绝(403)");
    expect(status).toHaveTextContent("后端 .env");
    expect(status).not.toHaveTextContent("discord.com/api/webhooks");
  });

  it("requires confirmation before manual signal push", async () => {
    const user = userEvent.setup();
    vi.spyOn(window, "confirm").mockReturnValue(false);
    renderDashboard();

    await user.click(await screen.findByRole("button", { name: /推送 sig_001 到 Discord/ }));

    expect(window.confirm).toHaveBeenCalledWith(
      "确认推送该高风险候选信号到 Discord？\n该操作会真实发送到告警频道。",
    );
    expect(pushDiscordAlert).not.toHaveBeenCalled();
  });

  it("disables pending manual push and avoids duplicate clicks", async () => {
    const user = userEvent.setup();
    vi.spyOn(window, "confirm").mockReturnValue(true);
    let resolvePush;
    pushDiscordAlert.mockReturnValueOnce(
      new Promise((resolve) => {
        resolvePush = resolve;
      }),
    );
    renderDashboard();

    const button = await screen.findByRole("button", { name: /推送 sig_001 到 Discord/ });
    await user.click(button);

    expect(pushDiscordAlert).toHaveBeenCalledTimes(1);
    expect(button).toBeDisabled();
    expect(button).toHaveTextContent("推送中");

    await user.click(button);
    expect(pushDiscordAlert).toHaveBeenCalledTimes(1);

    resolvePush({ ok: true });
    await waitFor(() => expect(useSignalsStore.getState().lastPushedAt).toBeTruthy());
  });

  it("keeps medium signals display-only and lets high signals push", async () => {
    const user = userEvent.setup();
    vi.spyOn(window, "confirm").mockReturnValue(true);
    pushDiscordAlert.mockResolvedValue({ ok: true });
    renderDashboard();

    await user.click(screen.getByRole("button", { name: /Medium Risk Candidates/ }));
    const mediumButton = await screen.findByRole("button", { name: /推送 sig_003 到 Discord/ });
    expect(mediumButton).toHaveTextContent("仅页面展示");
    expect(mediumButton).toBeDisabled();

    await user.click(screen.getByRole("button", { name: /推送 sig_001 到 Discord/ }));
    await waitFor(() => expect(pushDiscordAlert).toHaveBeenCalledTimes(1));
  });

  it("manual push failure shows backend reason", async () => {
    const user = userEvent.setup();
    vi.spyOn(window, "confirm").mockReturnValue(true);
    pushDiscordAlert.mockResolvedValueOnce({ ok: false, reason: "DISCORD_NOT_CONFIGURED" });
    renderDashboard();

    await user.click(await screen.findByRole("button", { name: /推送 sig_001 到 Discord/ }));

    expect(await screen.findByText("Discord 未配置，推送未发送。", { selector: '[role="status"]' })).toBeInTheDocument();
    expect(useSignalsStore.getState().pushStatus.sig_001).toMatchObject({
      status: "failed",
      reason: "DISCORD_NOT_CONFIGURED",
    });
  });
});

function renderDashboard() {
  return render(
    <MemoryRouter>
      <Dashboard />
    </MemoryRouter>,
  );
}

function resetSignalsStore() {
  const safeSignals = alertEligibleSignals();
  const firstHighRiskSignal = safeSignals.find((signal) => signal.risk === "high") ?? safeSignals[0];
  useSignalsStore.setState({
    rawInboxSignals: safeSignals,
    signals: safeSignals,
    selectedSignal: firstHighRiskSignal,
    activeRiskFilter: "high",
    pushStatus: {},
    storageWarning: null,
    pushLogs: [],
    discordConnected: false,
    lastPushedAt: null,
    clearedAtMs: 0,
    clearedSignalKeys: [],
    signalsRequest: { phase: "idle", source: null, errorCode: null, fetchedAtMs: 0 },
    runtimeBoundary: firstHighRiskSignal.runtimeBoundary,
  });
}

function alertEligibleSignals() {
  const runtimeBoundary = {
    phase: "confirmed",
    readOnly: true,
    monitoringStarted: true,
    executionEnabled: false,
    runtimeModified: false,
    analysisOnly: true,
    checkedAtMs: Date.now(),
  };
  return mockSignals.map((signal) => ({
    ...signal,
    riskScore: signal.score,
    dataQualityScore: signal.dataQuality,
    alertEligible: true,
    isLive: true,
    runtimeBoundary,
  }));
}
