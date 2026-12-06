import "@testing-library/jest-dom/vitest";
import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";
import Dashboard from "../pages/Dashboard.jsx";
import { fetchAltAnomalyEvents, fetchAltAnomalySummary } from "../api/altAnomaly.js";
import { useReconnectingWebSocket } from "../hooks/useReconnectingWebSocket.js";
import { altEvent, altSummary } from "./altAnomalyFixtures.js";

vi.mock("../api/altAnomaly.js", () => ({ fetchAltAnomalySummary: vi.fn(), fetchAltAnomalyEvents: vi.fn() }));
vi.mock("../hooks/useReconnectingWebSocket.js", () => ({ useReconnectingWebSocket: vi.fn(() => ({ status: "idle", socket: null })) }));
afterEach(() => { cleanup(); vi.clearAllMocks(); });

it("opens the existing alt route on the new read-only module without the unrelated signal feed", async () => {
  fetchAltAnomalySummary.mockResolvedValue(altSummary());
  fetchAltAnomalyEvents.mockResolvedValue({ items: [altEvent()], hasMore: false, nextCursor: null });
  render(<MemoryRouter initialEntries={["/alt-contract-monitor"]}><Dashboard /></MemoryRouter>);
  expect(await screen.findByRole("article", { name: "SOLUSDT B 级异常" })).toBeInTheDocument();
  expect(screen.getByText("山寨合约异常监控")).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "资源预算" })).toBeInTheDocument();
  expect(fetchAltAnomalySummary).toHaveBeenCalledTimes(1);
  expect(useReconnectingWebSocket.mock.calls.every(([, options]) => options.enabled === false)).toBe(true);
  expect(screen.queryByRole("button", { name: /发送测试|推送|下单|启动|删除/ })).not.toBeInTheDocument();
});


it("shows only the module status instead of unrelated global runtime and Discord state", async () => {
  fetchAltAnomalySummary.mockResolvedValue(altSummary({ notificationMode: "live" }));
  fetchAltAnomalyEvents.mockResolvedValue({ items: [], hasMore: false, nextCursor: null });
  render(<MemoryRouter initialEntries={["/alt-contract-monitor"]}><Dashboard /></MemoryRouter>);
  expect(await screen.findByText("正式通知模式")).toBeInTheDocument();
  expect(screen.queryByTestId("workspace-command-header")).not.toBeInTheDocument();
  expect(screen.queryByText("RUNTIME UNKNOWN")).not.toBeInTheDocument();
  expect(screen.queryByText(/高风险未处理/)).not.toBeInTheDocument();
  expect(screen.queryByText("未配置", { exact: true })).not.toBeInTheDocument();
});

it("reports a module connection failure without claiming the main system is running", async () => {
  fetchAltAnomalySummary.mockRejectedValue(Object.assign(new Error("unavailable"), { code: "http_503" }));
  fetchAltAnomalyEvents.mockResolvedValue({ items: [], hasMore: false, nextCursor: null });
  render(<MemoryRouter initialEntries={["/alt-contract-monitor"]}><Dashboard /></MemoryRouter>);
  expect(await screen.findByText("连接失败")).toBeInTheDocument();
  expect(screen.queryByText("READ ONLY")).not.toBeInTheDocument();
  expect(screen.queryByText("RUNTIME UNKNOWN")).not.toBeInTheDocument();
});
