import "@testing-library/jest-dom/vitest";
import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import axios from "axios";
import MonitorUsefulnessPanel from "../components/MonitorUsefulnessPanel.jsx";
import { fetchBehaviorProcesses } from "../api/monitorUsefulness.js";

vi.mock("axios", () => ({ default: { get: vi.fn() } }));
afterEach(() => { cleanup(); vi.clearAllMocks(); vi.useRealTimers(); });
const fixture = () => ({ readOnly:true, executionEnabled:false, symbol:"BTC", dataState:"fresh", serverTime:Date.now(), items:[],
  diagnostics:{available:true,candidates:5,decisions:7,decisionCounts:{rejected:4},reasonCounts:{measured_signed_event_price_acceptance:4},
    priceQualityLast15m:{sampleCount:320,coverage:0.92,maxGapMs:66000,complete:false}},
  candidateAudit:[{candidateId:"source-1",asOfMs:Date.now(),behavior:"persistent_buy_pressure",direction:"unknown",decision:"rejected",
    reasons:["measured_signed_event_price_acceptance"],missingEvidence:[],supportingEvidence:[],privateToken:"never-render-secret"}],
  sampling:{pending:2,droppedOverflow:1,writeTimeouts:0,privateToken:"never-render-secret"} });

it("shows price gaps and rejected evidence without calling it an effective directional alert", async () => {
  axios.get.mockImplementation(url => url.includes("behavior-process") ? Promise.resolve({data:fixture()}) : Promise.reject(new Error("unavailable")));
  render(<MonitorUsefulnessPanel/>);
  expect(await screen.findByText("采样健康与候选拒绝复核")).toBeInTheDocument();
  expect(screen.getByText(/92.0%/)).toBeInTheDocument();
  expect(screen.getByText(/66.0 秒/)).toBeInTheDocument();
  expect(screen.getByText("未通过")).toBeInTheDocument();
  expect(screen.getByText(/不能作为已确认方向或实际提醒/)).toBeInTheDocument();
  expect(screen.queryByText(/never-render-secret/)).not.toBeInTheDocument();
});

it("projects only finite known diagnostics fields and tolerates absent audit on older servers", async () => {
  axios.get.mockResolvedValue({data:fixture()});
  const value=await fetchBehaviorProcesses();
  expect(value.diagnostics.priceQualityLast15m.maxGapMs).toBe(66000);
  expect(JSON.stringify(value)).not.toContain("never-render-secret");
  const old=fixture();delete old.diagnostics;delete old.candidateAudit;delete old.sampling;
  axios.get.mockResolvedValue({data:old});
  expect((await fetchBehaviorProcesses()).diagnostics).toBeNull();
});

it("keeps current candidate audit when historical summaries are unavailable", async () => {
  const data=fixture();data.diagnostics=null;data.historicalSummaryState="warming_up";
  axios.get.mockResolvedValue({data});
  const result=await fetchBehaviorProcesses();
  expect(result.candidateAudit).toHaveLength(1);
  expect(result.sampling.pending).toBe(2);
  expect(result.historicalSummary.state).toBe("warming_up");
});

it("labels independent historical time and rejects expired history without losing current rows", async () => {
  const data=fixture();data.historicalSummaryState="fresh";
  data.historicalSummaryAsOfMs=data.serverTime-3000;data.historicalSummaryExpiresAtMs=data.serverTime+57000;
  axios.get.mockImplementation(url => url.includes("behavior-process") ? Promise.resolve({data}) : Promise.reject(new Error("unavailable")));
  render(<MonitorUsefulnessPanel/>);
  expect(await screen.findByText(/历史汇总截至/)).toBeInTheDocument();
  data.historicalSummaryExpiresAtMs=data.serverTime;
  const result=await fetchBehaviorProcesses();
  expect(result.diagnostics).toBeNull();
  expect(result.candidateAudit).toHaveLength(1);
});

it("accepts separately versioned strict receipt-deadline evaluation without merging older results", async () => {
  const data=fixture();data.evaluationSummary={readOnly:true,executionEnabled:false,evaluationVersion:"cwm_observation_path_v2",
    referenceSource:"monitor_btc_composite_mid",anchors:0,groups:[]};
  axios.get.mockResolvedValue({data});
  await expect(fetchBehaviorProcesses()).resolves.toMatchObject({evaluation:{evaluationVersion:"cwm_observation_path_v2",anchors:0,groups:[]}});
});

it("renders independent sampler counts while historical summaries are unavailable", async () => {
  const data=fixture();data.diagnostics=null;data.historicalSummaryState="warming_up";
  axios.get.mockImplementation(url=>url.includes("behavior-process") ? Promise.resolve({data}) : Promise.reject(new Error("unavailable")));
  render(<MonitorUsefulnessPanel/>);
  expect(await screen.findByText(/待写价格/)).toHaveTextContent("2");
  expect(screen.getByText(/缓冲溢出/)).toHaveTextContent("1");
  expect(screen.getByText("未通过")).toBeInTheDocument();
});

it("withdraws historical quality and results on its own deadline during a stalled refresh", async () => {
  vi.useFakeTimers();const data=fixture();let reads=0;
  Object.assign(data,{historicalSummaryState:"fresh",historicalSummaryAsOfMs:data.serverTime-1000,
    historicalSummaryExpiresAtMs:data.serverTime+2000,executionVersion:"cwm_execution_process_v2",executionProcesses:[],
    evaluationSummary:{readOnly:true,executionEnabled:false,evaluationVersion:"cwm_observation_path_v2",referenceSource:"monitor_btc_composite_mid",anchors:3,groups:[]}});
  axios.get.mockImplementation(url=>url.includes("behavior-process") ? (++reads===1 ? Promise.resolve({data}) : new Promise(()=>{})) : Promise.reject(new Error("unavailable")));
  await act(async()=>{render(<MonitorUsefulnessPanel/>);});
  expect(screen.getByText(/92.0%/)).toBeInTheDocument();
  expect(screen.getByText(/已记录 3 个阶段起点/)).toBeInTheDocument();
  await act(async()=>{vi.advanceTimersByTime(3000);});
  expect(screen.queryByText(/92.0%/)).not.toBeInTheDocument();
  expect(screen.queryByText(/已记录 3 个阶段起点/)).not.toBeInTheDocument();
  expect(screen.getByText(/待写价格/)).toHaveTextContent("2");
});
