import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import React from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { evaluateDiscordAlertGate, RUNTIME_BOUNDARY_TTL_MS } from "../api/alertGate.js";
import RuntimeBoundaryBadge, { runtimeDisplay } from "../components/RuntimeBoundaryBadge.jsx";
import { RuntimeBoundaryContext } from "../hooks/useRuntimeBoundary.js";

describe("RuntimeBoundaryBadge", () => {
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("shows UNKNOWN when an otherwise safe runtime confirmation has expired", () => {
    const now = 1_800_000_000_000;

    const display = runtimeDisplay(safeRuntime(now - RUNTIME_BOUNDARY_TTL_MS - 1), now);

    expect(display.label).toBe("RUNTIME UNKNOWN");
    expect(display.detail).toContain("已过期");
  });

  it("shows READ ONLY while the safe runtime confirmation remains fresh", () => {
    const now = 1_800_000_000_000;

    const display = runtimeDisplay(safeRuntime(now - RUNTIME_BOUNDARY_TTL_MS), now);

    expect(display.label).toBe("READ ONLY");
  });

  it("automatically rerenders as UNKNOWN when the runtime confirmation expires", async () => {
    const now = 1_800_000_000_000;
    vi.useFakeTimers();
    vi.setSystemTime(now);
    render(<RuntimeBoundaryBadge runtimeBoundary={safeRuntime(now)} showDetail />);

    expect(screen.getByText("READ ONLY")).toBeInTheDocument();

    await act(async () => {
      vi.advanceTimersByTime(RUNTIME_BOUNDARY_TTL_MS + 1);
    });

    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
    expect(screen.getByText(/运行状态已过期 · 页面手动推送受限/)).toBeInTheDocument();
    expect(screen.getByText(/后台通知由服务端独立控制/)).toBeInTheDocument();
  });

  it("does not represent an unknown UI boundary as disabled server delivery", () => {
    render(<RuntimeBoundaryBadge showDetail />);

    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
    expect(screen.getByText(/页面状态未确认 · 页面手动推送受限/)).toBeInTheDocument();
    expect(screen.getByText(/后台通知由服务端独立控制/)).toBeInTheDocument();
    expect(screen.queryByText(/Push disabled/)).not.toBeInTheDocument();
  });

  it.each([
    ["executionEnabled", true],
    ["readOnly", false],
    ["monitoringStarted", false],
    ["runtimeModified", true],
    ["analysisOnly", false],
  ])("prioritizes a newer diagnostics %s conflict over a fresh safe signal boundary", (field, value) => {
    const now = Date.now();
    const signal = safeRuntime(now);
    const view = render(
      <RuntimeBoundaryContext.Provider value={safeRuntime(now)}>
        <RuntimeBoundaryBadge runtimeBoundary={signal} showDetail />
      </RuntimeBoundaryContext.Provider>,
    );
    expect(screen.getByText("READ ONLY")).toBeInTheDocument();

    view.rerender(
      <RuntimeBoundaryContext.Provider value={{ ...safeRuntime(now + 1), [field]: value }}>
        <RuntimeBoundaryBadge runtimeBoundary={signal} showDetail />
      </RuntimeBoundaryContext.Provider>,
    );
    expect(screen.getByText("RUNTIME CONFLICT")).toBeInTheDocument();
    expect(screen.queryByText("READ ONLY")).not.toBeInTheDocument();
    expect(screen.getByText(/运行边界冲突 · 页面手动推送受限/)).toBeInTheDocument();
  });

  it("retains an explicit signal conflict when diagnostics are healthy", () => {
    const now = Date.now();
    render(
      <RuntimeBoundaryContext.Provider value={safeRuntime(now)}>
        <RuntimeBoundaryBadge runtimeBoundary={{ ...safeRuntime(now), executionEnabled: true }} />
      </RuntimeBoundaryContext.Provider>,
    );
    expect(screen.getByText("RUNTIME CONFLICT")).toBeInTheDocument();
  });

  it("does not refresh an expired signal confirmation with a healthy diagnostic confirmation", () => {
    const now = Date.now();
    render(
      <RuntimeBoundaryContext.Provider value={safeRuntime(now)}>
        <RuntimeBoundaryBadge runtimeBoundary={safeRuntime(now - RUNTIME_BOUNDARY_TTL_MS - 1)} showDetail />
      </RuntimeBoundaryContext.Provider>,
    );
    expect(screen.getByText("RUNTIME UNKNOWN")).toBeInTheDocument();
    expect(screen.getByText(/运行状态已过期/)).toBeInTheDocument();
  });

  it("keeps conflict priority ahead of expiry for either source", () => {
    const now = Date.now();
    render(
      <RuntimeBoundaryContext.Provider value={{ ...safeRuntime(now - RUNTIME_BOUNDARY_TTL_MS - 1), executionEnabled: true }}>
        <RuntimeBoundaryBadge runtimeBoundary={safeRuntime(now)} />
      </RuntimeBoundaryContext.Provider>,
    );
    expect(screen.getByText("RUNTIME CONFLICT")).toBeInTheDocument();
  });

  it("uses healthy diagnostics only for display while manual pushes remain unconfirmed", () => {
    const unconfirmed = { phase: "unavailable" };
    render(
      <RuntimeBoundaryContext.Provider value={safeRuntime(Date.now())}>
        <RuntimeBoundaryBadge runtimeBoundary={unconfirmed} showDetail />
      </RuntimeBoundaryContext.Provider>,
    );
    expect(screen.getByText("READ ONLY")).toBeInTheDocument();
    expect(screen.getByText(/页面手动推送受限/)).toBeInTheDocument();
    expect(evaluateDiscordAlertGate({ risk: "high", runtimeBoundary: unconfirmed }))
      .toMatchObject({ ok: false, reason: "DISCORD_SUPPRESSED_RUNTIME_UNCONFIRMED" });
  });
});

function safeRuntime(checkedAtMs) {
  return {
    phase: "confirmed",
    readOnly: true,
    monitoringStarted: true,
    executionEnabled: false,
    runtimeModified: false,
    analysisOnly: true,
    checkedAtMs,
  };
}
