import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import ToxicDeliveryNotice from "../components/ToxicDeliveryNotice.jsx";

afterEach(cleanup);

describe("toxic delivery notice", () => {
  it("shows blocked and retained uncertain records", () => {
    render(<ToxicDeliveryNotice wsStatus="open" delivery={{ mode: "guarded", status: "blocked", quarantinedUncertainCount: 2 }} />);
    expect(screen.getByRole("status").textContent).toContain("交付受阻");
    expect(screen.getByRole("status").textContent).toContain("历史待确认 2 条");
  });
  it("does not show a stale ready state as current after disconnect", () => {
    render(<ToxicDeliveryNotice wsStatus="closed" delivery={{ mode: "guarded", status: "ready", quarantinedUncertainCount: 0 }} />);
    expect(screen.getByRole("status").textContent).toContain("状态未知");
  });
  it("retains the warning after recovery when old outcomes are uncertain", () => {
    render(<ToxicDeliveryNotice wsStatus="open" delivery={{ mode: "guarded", status: "ready", quarantinedUncertainCount: 1 }} />);
    expect(screen.getByRole("status").textContent).toContain("历史记录结果仍未确认");
  });
  it("keeps a previous ready snapshot unknown during reconnect", () => {
    render(<ToxicDeliveryNotice wsStatus="connecting" delivery={{ mode: "guarded", status: "ready", quarantinedUncertainCount: 0 }} />);
    expect(screen.getByRole("status").textContent).toContain("状态未知");
  });
});
