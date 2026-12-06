import {behaviorFixture,BEHAVIOR_NOW} from "./fixtures/behaviorExplanation.js";
import "@testing-library/jest-dom/vitest";
import {act,cleanup,render,screen,within} from "@testing-library/react";
import {afterEach,beforeEach,describe,it,expect,vi} from "vitest";
import axios from "axios";
import BtcTradingDesk from "../components/BtcTradingDesk.jsx";
import {deskFixture,inboxFixture} from "./fixtures/btcDesk.js";
import {contextFixture,NOW} from "./fixtures/traderContext.js";
vi.mock("axios",()=>({default:{get:vi.fn()}}));
vi.mock("../components/MonitorUsefulnessPanel.jsx",()=>({default:()=>null}));
function respond({desk=deskFixture(),context=contextFixture(),inbox=inboxFixture()}={}){
 axios.get.mockImplementation(url=>Promise.resolve({data:url.includes("btc-desk")?desk:url.includes("signal-inbox")?inbox:context}));
}
beforeEach(()=>{vi.useFakeTimers();vi.setSystemTime(NOW);respond();});
afterEach(()=>{cleanup();vi.resetAllMocks();vi.useRealTimers();});
describe("BTC day trader desk",()=>{
 it("keeps native-clock deferrals in folded source detail without changing flow gaps or enabling execution",async()=>{
  const desk=deskFixture();desk.clockPolicy={version:1,timeBasis:"native_transaction_time",maxSourceLeadMs:1000};
  desk.quote.sourceAtMs=NOW;desk.quote.receivedAtMs=NOW-1;
  desk.diagnostics={tradeGapCount:0,quoteInvalidCount:0,duplicateCount:0,reasons:[],lastTradeGapReason:null,lastQuoteInvalidReason:null,clockLeadDeferredCount:12,pendingCount:2};
  respond({desk});await act(async()=>render(<BtcTradingDesk/>));
  const detail=screen.getByText("数据口径与连续性").closest("details");expect(detail).not.toHaveAttribute("open");
  expect(within(detail).getByText("源时间领先接收的延后计数 12 次 · 当前等待 2 条（最多 2,048 条）。等待原始时间到达后再发布。" )).toBeInTheDocument();
  expect(screen.getByText("成交缺口 0 次 · 报价异常 0 次")).toBeInTheDocument();expect(screen.getByText("60 秒窗口完整")).toBeInTheDocument();
  expect(screen.getByText("报价实时 · 0 秒前")).toBeInTheDocument();expect(screen.queryByRole("button",{name:/开仓|下单|推送|重试/})).not.toBeInTheDocument();
 });
 it("keeps the optional clock detail absent for older backend diagnostics",async()=>{
  const desk=deskFixture();desk.diagnostics={tradeGapCount:0,quoteInvalidCount:0,duplicateCount:0,reasons:[],lastTradeGapReason:null,lastQuoteInvalidReason:null};
  respond({desk});await act(async()=>render(<BtcTradingDesk/>));expect(screen.queryByText(/源时间领先接收的延后计数/)).not.toBeInTheDocument();
  expect(screen.getByText("60 秒窗口完整")).toBeInTheDocument();
 });
 it("shows a known missing-input reason for an empty candidate source without rendering raw warnings",async()=>{
  respond({inbox:{...inboxFixture(),items:[],status:"empty_signal_inbox",monitoringStarted:true,selectedSymbol:"BTC-PERP",warnings:["No flow windows are currently populated.","rawToken=private"]}});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText(/来源说明：暂无已填充的成交窗口/)).toBeInTheDocument();expect(screen.queryByText(/rawToken/)).not.toBeInTheDocument();
 });
 it("explains quote-only failures while independently complete trade windows stay readable",async()=>{
  const desk=deskFixture();desk.quote.status="stale";desk.diagnostics={tradeGapCount:0,quoteInvalidCount:2,duplicateCount:0,reasons:[{reason:"invalid_source",count:2}],lastTradeGapReason:null,lastQuoteInvalidReason:"invalid_source"};
  respond({desk});await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText("成交缺口 0 次 · 报价异常 2 次")).toBeInTheDocument();expect(screen.getByText("60 秒窗口完整")).toBeInTheDocument();expect(screen.getByText(/^报价过期/)).toBeInTheDocument();
 });
 it("explains an authoritative empty fusion inbox without treating missing risk as zero",async()=>{
  respond({inbox:{...inboxFixture(),items:[],status:"empty_signal_inbox",monitoringStarted:true,selectedSymbol:"BTC-PERP"}});
  await act(async()=>render(<BtcTradingDesk/>));
  expect(screen.getByLabelText("有毒流分数与有效门槛")).toHaveTextContent("— / 85");
  expect(screen.getByText("当前融合候选为空；不代表风险为零")).toBeInTheDocument();
  expect(screen.getByText(/风险来源 BTC-PERP/)).toBeInTheDocument();
 });
 it("distinguishes disabled risk monitoring from a successful empty response",async()=>{
  respond({inbox:{...inboxFixture(),items:[],status:"empty_signal_inbox",monitoringStarted:false,selectedSymbol:"BTC-PERP"}});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText("风险监控未启动")).toBeInTheDocument();
  expect(screen.queryByText("当前融合候选为空；不代表风险为零")).not.toBeInTheDocument();
 });
 it("ages out a previously empty inbox while its refresh hangs",async()=>{
  respond({inbox:{...inboxFixture(),items:[],status:"empty_signal_inbox",monitoringStarted:true,selectedSymbol:"BTC-PERP"}});
  await act(async()=>render(<BtcTradingDesk/>));axios.get.mockImplementation(()=>new Promise(()=>{}));
  await act(async()=>vi.advanceTimersByTimeAsync(11000));
  expect(screen.getByText("风险候选响应已过期；无法确认当前风险")).toBeInTheDocument();
  expect(screen.queryByText("当前融合候选为空；不代表风险为零")).not.toBeInTheDocument();
 });
 it("keeps failed risk reads separate from empty candidates and recovers on the next poll",async()=>{
  axios.get.mockImplementation(url=>url.includes("signal-inbox")?Promise.reject(new Error("offline")):Promise.resolve({data:url.includes("btc-desk")?deskFixture():contextFixture()}));
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText("风险候选读取失败；无法确认当前风险")).toBeInTheDocument();
  respond({inbox:{...inboxFixture(),items:[],status:"empty_signal_inbox",monitoringStarted:true,selectedSymbol:"BTC-PERP"}});
  await act(async()=>vi.advanceTimersByTimeAsync(5000));expect(screen.getByText("当前融合候选为空；不代表风险为零")).toBeInTheDocument();
  expect(screen.queryByText("风险候选读取失败；无法确认当前风险")).not.toBeInTheDocument();
 });
 it("does not describe a candidate without a toxic score as an empty candidate inbox",async()=>{
  const inbox=inboxFixture();delete inbox.items[0].effectiveAlertGate;inbox.items[0].toxicScore=null;respond({inbox});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText("候选缺少有效毒性评分")).toBeInTheDocument();
  expect(screen.getByLabelText("有毒流分数与有效门槛")).toHaveTextContent("— / 85");
 });
 it.each([[79,"score_below_threshold","分数未达门槛"],[80,"data_quality_below_threshold","数据质量未达门槛"],[80,"confidence_below_threshold","置信度未达门槛"]])("shows final score %s and actual gate reason %s without claiming delivery",async(score,reason,label)=>{
  const inbox=inboxFixture();inbox.items[0].toxicScore=99;Object.assign(inbox.items[0].effectiveAlertGate,{score,minScore:80,minConfidence:73,minDataQuality:74,eligible:false,reason});respond({inbox});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByLabelText("有毒流分数与有效门槛")).toHaveTextContent(`${score} / 80`);
  expect(screen.getByText(label)).toBeInTheDocument();expect(screen.getByText("置信度 ≥ 73 · 数据质量 ≥ 74")).toBeInTheDocument();
  expect(screen.getByText("尚无此毒性提醒的送达回执")).toBeInTheDocument();expect(screen.queryByText(/历史已送达/)).not.toBeInTheDocument();
 });
 it("keeps backend eligibility independent of an actual delivery receipt",async()=>{
  const inbox=inboxFixture();Object.assign(inbox.items[0].effectiveAlertGate,{score:80,minScore:80,eligible:true,reason:"passed"});respond({inbox});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText("后端资格通过")).toBeInTheDocument();
  expect(screen.getByText("尚无此毒性提醒的送达回执")).toBeInTheDocument();
 });
 it("leads with quote, rolling deltas and authoritative risk eligibility rather than score-only sending",async()=>{
  await act(async()=>render(<BtcTradingDesk/>));
  const desk=screen.getByRole("region",{name:"BTCUSDT 日内观察台"});
  expect(within(desk).getByLabelText("BTCUSDT 最新公开中间价")).toHaveTextContent("100,000");
  expect(within(desk).getByLabelText("有毒流分数与有效门槛")).toHaveTextContent("86 / 85");
  expect(within(desk).getByText("数据质量未达门槛")).toBeInTheDocument();
  expect(screen.getByText(/近 60 秒主动买入占优/)).toBeInTheDocument();
  expect(screen.queryByRole("button",{name:/开仓|下单|推送|重试/})).not.toBeInTheDocument();
  expect(screen.getByText("行为证据与历史记录").closest("details")).not.toHaveAttribute("open");
 });
 it("retracts expired flow and intent during hung refresh while retaining timestamped last-good quote",async()=>{
  await act(async()=>render(<BtcTradingDesk/>));axios.get.mockImplementation(()=>new Promise(()=>{}));
  await act(async()=>vi.advanceTimersByTimeAsync(16000));
  expect(screen.getByText(/^报价过期/)).toBeInTheDocument();
  expect(screen.getByLabelText("BTCUSDT 最新公开中间价")).toHaveTextContent("100,000");
  expect(screen.queryByText(/近 60 秒主动买入占优/)).not.toBeInTheDocument();
  expect(screen.getByText(/成交流已过期/)).toBeInTheDocument();
 });
 it("allows quotes to update even while evidence request fails and keeps interpretation unavailable",async()=>{
  respond();axios.get.mockImplementation(url=>url.includes("trader-context")?Promise.reject(new Error("offline")):Promise.resolve({data:url.includes("btc-desk")?deskFixture():inboxFixture()}));
  await act(async()=>render(<BtcTradingDesk/>));
  expect(screen.getByText(/^报价实时/)).toBeInTheDocument();
  expect(screen.getByText("行为信息暂不可用")).toBeInTheDocument();
  expect(screen.getByText("开平仓倾向暂不可辨")).toBeInTheDocument();
 });
 it("distinguishes no large trades in a complete window from incomplete coverage",async()=>{
  const d=deskFixture();d.tape=[];d.windows[0].status="warming_up";d.windows[0].observedDurationMs=1000;respond({desk:d});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText(/正在积累完整窗口/)).toBeInTheDocument();
  expect(screen.getByText(/仅已观测 1 秒/)).toBeInTheDocument();
  expect(screen.queryByText("完整窗口内无大额聚合成交")).not.toBeInTheDocument();
 });
 it("retains historical delivery independently of an expired toxic score",async()=>{
  const inbox=inboxFixture();inbox.items[0].toxicExpiresAt=NOW-1;inbox.items[0].discordAlert.autoSent=true;inbox.items[0].discordAlert.sentAt=new Date(NOW-3000).toISOString();respond({inbox});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText(/历史读数/)).toBeInTheDocument();
  expect(screen.getByText(/历史已送达/)).toBeInTheDocument();
 });
 it("distinguishes disabled observation from connection failure or stale flow",async()=>{
  const d=deskFixture(),c=contextFixture();d.enabled=false;d.windows.forEach(w=>w.status="unavailable");d.quote.status="stale";c.dataState="disabled";c.cases=[];respond({desk:d,context:c});
  await act(async()=>render(<BtcTradingDesk/>));expect(screen.getByText("行为监控未启用")).toBeInTheDocument();
  expect(screen.queryByText("成交流连接暂不可用")).not.toBeInTheDocument();
  expect(screen.queryByText("成交数据过期")).not.toBeInTheDocument();
 });
});

describe("P2-1 real desk evidence entry",()=>{
 it.each(["H1_confirmed","H1_waiting","H2_confirmed","H2_waiting"])("exposes six evidence answers outside folded history for %s",async id=>{
  vi.setSystemTime(BEHAVIOR_NOW);respond({context:behaviorFixture(id)});await act(async()=>render(<BtcTradingDesk/>));
  const intent=screen.getByRole("region",{name:"行为情景与失效条件"}),summary=within(intent).getByRole("region",{name:"本源行为证据摘要"});
  expect(summary.closest("details")).toBeNull();
  for(const label of ["证据截点与质量","原过程阶段","本源支持","冲突与缺失","首见至确认","当前可用性"])expect(within(summary).getByText(label)).toBeInTheDocument();
  expect(summary).toHaveTextContent("同场所冻结区间接受未证实");
  if(id.endsWith("waiting")){expect(summary).toHaveTextContent("原过程：待确认");expect(intent).toHaveTextContent("候选源窗事实／方向未确认");expect(intent).toHaveTextContent("当前行为方向尚未确认");expect(intent).toHaveTextContent("开平仓倾向暂不可辨");}
  expect(screen.queryByRole("button",{name:/开仓|下单|发送|执行/})).not.toBeInTheDocument();
 });
 it("withdraws first-screen interpretation while hung or repeatedly receiving old successful snapshots",async()=>{
  vi.setSystemTime(BEHAVIOR_NOW);respond({context:behaviorFixture()});await act(async()=>render(<BtcTradingDesk/>));
  axios.get.mockImplementation(()=>new Promise(()=>{}));await act(async()=>vi.advanceTimersByTimeAsync(16000));
  const intent=screen.getByRole("region",{name:"行为情景与失效条件"});expect(intent).not.toHaveTextContent("本源行为证据摘要");
  const history=screen.getByText("行为证据与历史记录").closest("details");expect(history).toHaveTextContent("当前解释已撤回");
 });
});

describe("P2-1 first-screen candidate isolation and read clock",()=>{
 it("does not resolve conflicting parent directions through the display-only candidate",async()=>{
  vi.setSystemTime(BEHAVIOR_NOW);const raw=behaviorFixture(),other=structuredClone(raw.cases[0]);
  other.caseId+="-opposite";other.executionProcessId=other.caseId;other.direction="bearish";raw.cases.push(other);
  respond({context:raw});await act(async()=>render(<BtcTradingDesk/>));
  const intent=screen.getByRole("region",{name:"行为情景与失效条件"});expect(intent).toHaveTextContent("当前行为方向尚未确认");
  expect(intent).toHaveTextContent("候选源窗事实／方向未确认");expect(intent).toHaveTextContent("开平仓倾向暂不可辨");
  expect(intent).toHaveTextContent("暂未形成有效失效锚");expect(screen.queryByText(/偏多行为观察仍有效|偏空行为观察仍有效/)).not.toBeInTheDocument();
 });
 it("successful old snapshots cannot renew the current source explanation",async()=>{
  vi.setSystemTime(BEHAVIOR_NOW);respond({context:behaviorFixture()});await act(async()=>render(<BtcTradingDesk/>));
  await act(async()=>vi.advanceTimersByTimeAsync(16000));
  const intent=screen.getByRole("region",{name:"行为情景与失效条件"});expect(within(intent).queryByRole("region",{name:"本源行为证据摘要"})).not.toBeInTheDocument();
  expect(intent).toHaveTextContent("当前解释已撤回");expect(screen.getByRole("region",{name:"BTC 交易员上下文"})).toHaveTextContent("历史截点事实；当前解释已撤回");
 });
 it("failed refresh retracts the source explanation without changing the source timestamp",async()=>{
  vi.setSystemTime(BEHAVIOR_NOW);respond({context:behaviorFixture()});await act(async()=>render(<BtcTradingDesk/>));
  axios.get.mockRejectedValue(new Error("synthetic offline"));await act(async()=>vi.advanceTimersByTimeAsync(5000));
  expect(screen.getByRole("region",{name:"行为情景与失效条件"})).toHaveTextContent("当前解释已撤回");
  expect(screen.getByRole("region",{name:"BTC 交易员上下文"})).toHaveTextContent("资料已陈旧，当前解释已撤回");
  expect(screen.getByText(/证据截点.*规则 trader_context_v1/)).toHaveAttribute("data-evidence-at",String(BEHAVIOR_NOW));
 });
});
