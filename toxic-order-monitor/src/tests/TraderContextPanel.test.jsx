import "@testing-library/jest-dom/vitest";
import {act,cleanup,render,screen,within} from "@testing-library/react";
import {afterEach,describe,expect,it,vi} from "vitest";
import axios from "axios";
import {behaviorFixture,BEHAVIOR_NOW} from "./fixtures/behaviorExplanation.js";
import {normalizeTraderContext,expireTraderContext} from "../api/traderContext.js";
import {TraderContextView} from "../components/TraderContextPanel.jsx";
import TraderContextPanel from "../components/TraderContextPanel.jsx";
import {contextFixture,NOW,venuePriceFixture} from "./fixtures/traderContext.js";
vi.mock("axios",()=>({default:{get:vi.fn()}}));afterEach(()=>{cleanup();vi.clearAllMocks();vi.useRealTimers();});
describe("read-only trader context information",()=>{
 it("puts active cases first and folds terminal history without concealing current invalidation",async()=>{
   const s=contextFixture(),active=s.cases[0];
   s.cases=[{...active,caseId:"expired:1",executionProcessId:"expired:1",behavior:"persistent_sell_pressure",behaviorStage:"expired",expiresAtMs:NOW-1},active];
   axios.get.mockResolvedValue({data:s});render(<TraderContextPanel/>);
   expect(await screen.findByText("持续主动买压")).toBeInTheDocument();
   const history=screen.getByText("历史与已失效案例（1）").closest("details");
   expect(history).not.toHaveAttribute("open");
   expect(history).toHaveTextContent("持续主动卖压");
   expect(screen.getByText("持续主动买压").closest("details")).toBeNull();
 });
 it("shows actual venue endpoint quality without exposing private run data",async()=>{
   const s=contextFixture();s.cases[0].confluence.sources=[venuePriceFixture()];axios.get.mockResolvedValue({data:s});render(<TraderContextPanel/>);
   expect(await screen.findByText(/成交价路径覆盖 100.0%/)).toHaveTextContent("24 / 24");
   expect(screen.getByText(/最大间隔 2.5 秒/)).toBeInTheDocument();
   expect(screen.getByText(/实际成交端点/)).toHaveTextContent("100,000");
   expect(screen.queryByText(/do-not-copy/)).not.toBeInTheDocument();
 });

 it("shows actual structural sampling and leaves old quality unknown",async()=>{const s=contextFixture();const z={kind:"closed_utc_300s_sampled_high",lowerUsd:100,upperUsd:101,source:"monitor_btc_composite_mid",sourceAtMs:NOW-3000,knownAtMs:NOW-2500,frozenAtMs:NOW-2000,windowSec:300,sampling:{coverage:0.95,observedSamples:114,observedSlots:114,expectedSlots:120,slotMs:2500,maxGapMs:5000}};s.cases[0].structure.zones=[z,{...z,kind:"old",sampling:null}];axios.get.mockResolvedValue({data:s});render(<TraderContextPanel/>);expect(await screen.findByText(/采样槽覆盖 95.0%/)).toHaveTextContent("样本 114");expect(screen.getByText(/采样覆盖未知/)).toBeInTheDocument();});
 it("answers the core questions and shows missing evidence as unknown",async()=>{axios.get.mockResolvedValue({data:contextFixture()});render(<TraderContextPanel/>);expect(await screen.findByText("持续主动买压")).toBeInTheDocument();expect(screen.getByText("偏多 · 当前价格支持")).toBeInTheDocument();expect(screen.getByText("原事件评级 B · 行为候选")).toBeInTheDocument();expect(screen.getByText("观察条件齐备")).toBeInTheDocument();expect(screen.getByText("现货同窗证据不足")).toBeInTheDocument();expect(screen.getAllByText(/信息效果尚未验证/).length).toBeGreaterThan(0);expect(screen.queryByRole("button",{name:/开仓|下单|执行/})).not.toBeInTheDocument();});
 it("shows unknown instead of zero or a trading suggestion",async()=>{const s=contextFixture();s.cases[0].structure.currentPrice={...s.cases[0].structure.currentPrice,value:null,status:"unavailable"};s.cases[0].opportunity.state="unrecognized";axios.get.mockResolvedValue({data:s});render(<TraderContextPanel/>);expect(await screen.findByText("证据不足")).toBeInTheDocument();expect(screen.getAllByText("未知").length).toBeGreaterThan(0);expect(screen.queryByText(/适合开仓/)).not.toBeInTheDocument();});
 it("expires direction without waiting for a hung refresh and does not overlap polls",async()=>{vi.useFakeTimers();vi.setSystemTime(NOW);let requests=0;axios.get.mockImplementation(()=>++requests===1?Promise.resolve({data:contextFixture()}):new Promise(()=>{}));await act(async()=>{render(<TraderContextPanel/>);});expect(screen.getByText("偏多 · 当前价格支持")).toBeInTheDocument();await act(async()=>vi.advanceTimersByTime(16000));expect(screen.queryByText("偏多 · 当前价格支持")).not.toBeInTheDocument();expect(screen.getByText(/数据已陈旧/)).toBeInTheDocument();expect(requests).toBe(2);});
 it("preserves old evidence clocks on a failed refresh and strips strong direction",async()=>{vi.useFakeTimers();vi.setSystemTime(NOW);axios.get.mockResolvedValueOnce({data:contextFixture()}).mockRejectedValue(new Error("offline"));await act(async()=>{render(<TraderContextPanel/>);});await act(async()=>vi.advanceTimersByTime(5000));expect(screen.getByRole("status")).toHaveTextContent("连接暂不可用");expect(screen.queryByText("偏多 · 当前价格支持")).not.toBeInTheDocument();expect(screen.getByText(/证据截点/)).toHaveAttribute("data-evidence-at",String(NOW));});
 it("repeated successful old responses cannot roll back the evidence clock",async()=>{vi.useFakeTimers();vi.setSystemTime(NOW);axios.get.mockResolvedValue({data:contextFixture()});await act(async()=>{render(<TraderContextPanel/>);});for(let n=0;n<3;n++)await act(async()=>vi.advanceTimersByTimeAsync(5000));await act(async()=>vi.advanceTimersByTimeAsync(1000));expect(screen.queryByText("偏多 · 当前价格支持")).not.toBeInTheDocument();expect(screen.getByText(/数据已陈旧/)).toBeInTheDocument();expect(screen.getByText(/证据截点/)).toHaveAttribute("data-evidence-at",String(NOW));});
 it("background resume immediately retracts expired evidence before a delayed request",async()=>{vi.useFakeTimers();vi.setSystemTime(NOW);axios.get.mockResolvedValueOnce({data:contextFixture()}).mockImplementation(()=>new Promise(()=>{}));await act(async()=>{render(<TraderContextPanel/>);});const hidden=vi.spyOn(document,"hidden","get").mockReturnValue(true);vi.setSystemTime(NOW+16000);hidden.mockReturnValue(false);await act(async()=>document.dispatchEvent(new Event("visibilitychange")));expect(screen.queryByText("偏多 · 当前价格支持")).not.toBeInTheDocument();hidden.mockRestore();});
 it("ETH never requests BTC context",()=>{render(<TraderContextPanel symbol="ETH"/>);expect(axios.get).not.toHaveBeenCalled();});
 it("shows an uncertain original-message update without claiming success",async()=>{const s=contextFixture();s.cases[0].messageUpdate={status:"update_unknown",observedAtMs:NOW-1000,updatedAtMs:NOW};axios.get.mockResolvedValue({data:s});render(<TraderContextPanel/>);expect(await screen.findByText(/原消息更新：结果未确认/)).toBeInTheDocument();expect(screen.queryByRole("button",{name:/重试|新发/})).not.toBeInTheDocument();});
 it("shows receipt-relative horizons and keeps unknown results unknown",async()=>{const s=contextFixture();s.cases[0].receiptOutcomes=[{deliveryAckAtMs:NOW-910000,direction:"bullish",referencePrice:{status:"unavailable",value:null},ruleVersion:"trader_context_receipt_path_v1",horizonSec:900,horizonEndMs:NOW-10000,evaluatedAtMs:NOW-5000,status:"unknown",coverage:0.8,maxGapMs:15000,mfeUsd:600,maeUsd:20,favorable500:true,adverse500:false,firstTouch:"favorable",reasonCodes:[]}];axios.get.mockResolvedValue({data:s});render(<TraderContextPanel/>);expect(await screen.findByText(/15 分钟 · 无法评价/)).toBeInTheDocument();expect(screen.getByText(/顺向空间 未知/)).toBeInTheDocument();expect(screen.queryByText(/顺向空间 600/)).not.toBeInTheDocument();});
});

// Synthetic adversarial variants only; actual Rust fixture remains immutable.
describe("P2-1 bounded source evidence semantics",()=>{
 function view(raw,now=BEHAVIOR_NOW,disconnected=false){
  const snapshot=expireTraderContext(normalizeTraderContext(raw),now,disconnected);
  render(<TraderContextView context={{snapshot,now,failed:disconnected}}/>);
  return screen.getByRole("region",{name:"本源行为证据摘要"});
 }
 it("does not rename weak H1 response without nq pairing as absorption",()=>{
  const raw=behaviorFixture(),h=raw.cases[0].behaviorExplanation.hypotheses[0];
  raw.cases[0].confluence.sources=[]; // Independent synthetic last-price response, no background source to corroborate it.
  h.alignedResponseBps=-1;h.priceState="weak_or_opposing";h.conflicts=["same_window_weak_or_opposing_response"];
  const summary=view(raw);expect(summary).toHaveTextContent("持续主动买压力");expect(summary).toHaveTextContent("同窗价格响应弱或相反");
  expect(summary).toHaveTextContent("缺普通成交配对，不能据此认定承接");expect(summary).not.toHaveTextContent("承接已成立");
  expect(summary).toHaveTextContent("H2 · 行为侧未知：截点资料缺失");
 });
 it("preserves simultaneous active buy support and opposing ask replenishment",()=>{
  const raw=behaviorFixture(),e=raw.cases[0].behaviorExplanation,h2=behaviorFixture("H2_confirmed").cases[0].behaviorExplanation.hypotheses[1];
  h2.side="passive_ask";h2.alignedResponseBps=-10;h2.priceState="weak_or_opposing";h2.conflicts=["same_window_weak_or_opposing_response"];
  e.hypotheses[1]=h2;e.hypotheses[0].conflicts=["opposing_visible_replenishment_observed"];
  const summary=view(raw);expect(summary).toHaveTextContent("H1 · 持续主动买压力");expect(summary).toHaveTextContent("H2 · 卖方盘口可见配对补量");
  expect(summary).toHaveTextContent("主动压力与对侧可见补量并存");expect(summary).toHaveTextContent("普通成交配对口径");
 });
 it("keeps v2 unknown discovery denominators in folded details and labels v3 actual nq",()=>{
  const raw=behaviorFixture("H2_confirmed"),p=raw.cases[0].behaviorExplanation.hypotheses[1].passive;
  p.pairedSideNormalNotionalUsd=null;p.pairedTotalNormalNotionalUsd=null;p.coveredDurationMs=null;
  const summary=view(raw),detail=within(summary).getByText("本源证据口径与原因").closest("details");
  expect(detail).not.toHaveAttribute("open");expect(detail).toHaveTextContent("普通配对侧名义量 未知 USD · 配对总名义量 未知 USD · 已覆盖时长 未知");
  expect(summary).toHaveTextContent("配对 $1,000,000，补量 $250,000");expect(summary).toHaveTextContent("活动覆盖不等于采集完整率");
 });
 it.each(["gap","stale","expired","invalidated"])("labels established history as withdrawn for availability %s",availability=>{
  const raw=behaviorFixture();raw.cases[0].behaviorExplanation.availability=availability;
  const summary=view(raw);expect(summary).toHaveTextContent("历史截点事实；当前解释已撤回");
  expect(summary).toHaveTextContent("截点时已观察到");expect(summary).toHaveTextContent("撤回不产生反向观点");
 });
 it("withdraws current evidence on disconnect while keeping source and cutoff history",()=>{
  const summary=view(behaviorFixture(),BEHAVIOR_NOW,true);
  expect(summary).toHaveTextContent("资料已陈旧，当前解释已撤回");expect(summary).toHaveTextContent("截点时已观察到");
 });
 it("uses fixed reason labels without leaking unknown diagnostics",()=>{
  const raw=behaviorFixture();raw.cases[0].behaviorExplanation.hypotheses[0].missing.push("synthetic_private_diagnostic");
  const summary=view(raw);expect(summary).toHaveTextContent("其他证据状态未知");expect(summary).not.toHaveTextContent("synthetic_private_diagnostic");
 });
 it("labels ordinary signed price differences separately from direction and performance",()=>{
  const raw=behaviorFixture(),c=raw.cases[0],t=c.behaviorExplanation.timing;
  c.confirmationPrice.value=c.firstSeenPrice.value-20;t.priceChangeUsd=-20;t.priceChangeBps=(c.confirmationPrice.value/c.firstSeenPrice.value-1)*10000;
  const summary=view(raw);expect(summary).toHaveTextContent("确认延迟 1 秒 · 普通价差 -20 USD");
  expect(summary).toHaveTextContent("未乘方向，不是收益");expect(summary).toHaveTextContent("同场所冻结区间接受未证实");
  expect(summary).toHaveTextContent("综合中间价过程观察，与本源行为资格分别记录");
 });
 it("keeps waiting confirmation timing unknown instead of zero",()=>{
  const summary=view(behaviorFixture("H1_waiting"));expect(summary).toHaveTextContent("确认延迟 未知 · 普通价差 未知 USD / 未知 bps");
 });
});

describe("P2-1 review R1 fixed Chinese reason dictionary",()=>{
 it.each(["constructor","toString","__proto__"])("maps inherited prototype name %s to the general unknown reason",code=>{
  const raw=behaviorFixture(),e=raw.cases[0].behaviorExplanation;
  e.support=[code];e.conflicts=[code];e.missing=[code];e.hypotheses[0].alternatives=[code];e.timing.reasonCodes=[code];
  const snapshot=normalizeTraderContext(raw);
  expect(snapshot.cases[0].behaviorExplanation).not.toBeNull();
  render(<TraderContextView context={{snapshot,now:BEHAVIOR_NOW,failed:false}}/>);
  const summary=screen.getByRole("region",{name:"本源行为证据摘要"});
  expect(summary).toHaveTextContent("其他证据状态未知");expect(summary).not.toHaveTextContent(code);
  expect(summary).not.toHaveTextContent("[native code]");expect(summary).not.toHaveTextContent("[object Object]");
 });
});
