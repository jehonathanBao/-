import {describe,it,expect,vi} from "vitest";
import axios from "axios";
import {fetchDeskInbox,normalizeBtcDesk,normalizeDeskInbox} from "../api/btcDesk.js";
import {deskFixture,inboxFixture} from "./fixtures/btcDesk.js";
vi.mock("axios",()=>({default:{get:vi.fn()}}));
describe("BTC desk read-only source contract",()=>{
 const clockPolicy={version:1,timeBasis:"native_transaction_time",maxSourceLeadMs:1000};
 const diagnostics=()=>({tradeGapCount:0,quoteInvalidCount:0,duplicateCount:0,reasons:[],lastTradeGapReason:null,lastQuoteInvalidReason:null});
 it.each([1,1000])("preserves native quote and trade timestamps with an allowed %s ms receive lead",lead=>{
  const raw=deskFixture();raw.clockPolicy={...clockPolicy,rawToken:"private"};
  raw.quote.sourceAtMs=raw.serverTimeMs;raw.quote.receivedAtMs=raw.serverTimeMs-lead;
  raw.tape[0].eventAtMs=raw.serverTimeMs;raw.tape[0].receivedAtMs=raw.serverTimeMs-lead;
  const d=normalizeBtcDesk(raw);expect(d.quote).toEqual(raw.quote);expect(d.tape[0]).toEqual(raw.tape[0]);
  expect(d.clockPolicy).toEqual(clockPolicy);expect(d.serverTimeMs-d.quote.sourceAtMs).toBe(0);expect(JSON.stringify(d)).not.toContain("private");
 });
 it.each(["quote","tape"])("rejects a %s source 1001 ms ahead of receipt even under the known policy",channel=>{
  const raw=deskFixture();raw.clockPolicy=clockPolicy;
  if(channel==="quote"){raw.quote.sourceAtMs=raw.serverTimeMs;raw.quote.receivedAtMs=raw.serverTimeMs-1001;}
  else {raw.tape[0].eventAtMs=raw.serverTimeMs;raw.tape[0].receivedAtMs=raw.serverTimeMs-1001;}
  expect(()=>normalizeBtcDesk(raw)).toThrow("btc_desk_invalid_source_contract");
 });
 it.each(["quote","tape"])("rejects future-published %s source timestamps even within the receive-lead allowance",channel=>{
  const raw=deskFixture();raw.clockPolicy=clockPolicy;
  if(channel==="quote"){raw.quote.sourceAtMs=raw.serverTimeMs+1;raw.quote.receivedAtMs=raw.serverTimeMs;}
  else {raw.tape[0].eventAtMs=raw.serverTimeMs+1;raw.tape[0].receivedAtMs=raw.serverTimeMs;}
  expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it.each([null,{},[],"native_transaction_time",{...clockPolicy,version:2},{...clockPolicy,timeBasis:"event_time"},{...clockPolicy,maxSourceLeadMs:1001},{...clockPolicy,maxSourceLeadMs:"1000"}])("fails closed on an unknown or malformed explicit clock policy %j",policy=>{
  const raw=deskFixture();raw.clockPolicy=policy;expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it.each(["quote","tape"])("keeps a missing clock policy backward compatible with zero %s receive lead",channel=>{
  const raw=deskFixture();expect(normalizeBtcDesk(raw).clockPolicy).toBeUndefined();
  if(channel==="quote")raw.quote.sourceAtMs=raw.quote.receivedAtMs+1;
  else raw.tape[0].eventAtMs=raw.tape[0].receivedAtMs+1;
  expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it.each([0,-1,1.5,"1"])("rejects invalid receive timestamps %j with an explicit clock policy",received=>{
  const raw=deskFixture();raw.clockPolicy=clockPolicy;raw.quote.receivedAtMs=received;expect(()=>normalizeBtcDesk(raw)).toThrow();
  raw.quote=deskFixture().quote;raw.tape[0].receivedAtMs=received;expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it("rejects receive timestamps after the snapshot under an explicit clock policy",()=>{
  const raw=deskFixture();raw.clockPolicy=clockPolicy;raw.quote.receivedAtMs=raw.serverTimeMs+1;expect(()=>normalizeBtcDesk(raw)).toThrow();
  raw.quote=deskFixture().quote;raw.tape[0].receivedAtMs=raw.serverTimeMs+1;expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it("projects bounded optional deferred-clock counters and known queue overflow without raw fields",()=>{
  const raw=deskFixture();raw.diagnostics={...diagnostics(),clockLeadDeferredCount:Number.MAX_SAFE_INTEGER,pendingCount:2048,rawToken:"private"};
  const d=normalizeBtcDesk(raw);expect(d.diagnostics).toMatchObject({clockLeadDeferredCount:Number.MAX_SAFE_INTEGER,pendingCount:2048});expect(JSON.stringify(d)).not.toContain("private");
  raw.gapCount=1;Object.assign(raw.diagnostics,{tradeGapCount:1,lastTradeGapReason:"pending_overflow",reasons:[{reason:"pending_overflow",count:1}]});
  expect(normalizeBtcDesk(raw).diagnostics.lastTradeGapReason).toBe("pending_overflow");
 });
 it.each([d=>d.clockLeadDeferredCount=-1,d=>d.clockLeadDeferredCount=1.5,d=>d.clockLeadDeferredCount=Number.MAX_SAFE_INTEGER+1,d=>d.clockLeadDeferredCount="1",d=>d.clockLeadDeferredCount=null,d=>d.pendingCount=-1,d=>d.pendingCount=2049,d=>d.pendingCount=1.5,d=>d.pendingCount={rawToken:"private"},d=>d.pendingCount=null])("rejects malformed optional deferred-clock counters",mutate=>{
  const raw=deskFixture();raw.diagnostics=diagnostics();mutate(raw.diagnostics);expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it("keeps absent and invalid historical clock fields diagnostic-only without invalidating a fresh quote",()=>{
  const raw=deskFixture(),received=raw.serverTimeMs-25001;raw.diagnostics={tradeGapCount:0,quoteInvalidCount:1,duplicateCount:0,reasons:[{reason:"invalid_clock",count:1}],lastTradeGapReason:null,lastQuoteInvalidReason:"invalid_clock",lastInvalidClock:{channel:"quotes",eventAtMs:-1,transactionAtMs:null,receivedAtMs:received,observedAtMs:received+5001,receiveAgeMs:5001,eventLeadMs:-1-received,transactionLeadMs:null,rawToken:"private"}};
  const d=normalizeBtcDesk(raw);expect(d.quote.status).toBe("fresh");expect(d.diagnostics.lastInvalidClock).toMatchObject({eventAtMs:-1,transactionAtMs:null,receiveAgeMs:5001,transactionLeadMs:null});expect(JSON.stringify(d)).not.toContain("private");
  raw.diagnostics.lastInvalidClock.transactionLeadMs=0;
  const badDetail=normalizeBtcDesk(raw);expect(badDetail.diagnostics.lastInvalidClock).toBeNull();expect(badDetail.quote.status).toBe("fresh");
 });
 it("projects bounded independent trade and quote diagnostics without raw fields",()=>{
  const raw=deskFixture();raw.gapCount=1;raw.diagnostics={tradeGapCount:1,quoteInvalidCount:2,duplicateCount:3,reasons:[{reason:"id_gap",count:1},{reason:"invalid_source",count:2}],lastTradeGapReason:"id_gap",lastQuoteInvalidReason:"invalid_source",rawToken:"private"};
  const d=normalizeBtcDesk(raw);expect(d.diagnostics).toEqual({tradeGapCount:1,quoteInvalidCount:2,duplicateCount:3,reasons:[{reason:"id_gap",count:1},{reason:"invalid_source",count:2}],lastTradeGapReason:"id_gap",lastQuoteInvalidReason:"invalid_source"});expect(JSON.stringify(d)).not.toContain("private");
  expect(normalizeBtcDesk(deskFixture()).diagnostics).toBeNull();
 });
 it.each([d=>d.tradeGapCount=2,d=>d.quoteInvalidCount=-1,d=>d.duplicateCount=1.5,d=>d.lastTradeGapReason="raw-secret",d=>d.reasons=[{reason:"raw-secret",count:1}],d=>d.reasons=[{reason:"id_gap",count:1},{reason:"id_gap",count:1}]])("rejects corrupt or unbounded continuity evidence",mutate=>{
  const raw=deskFixture();raw.diagnostics={tradeGapCount:0,quoteInvalidCount:0,duplicateCount:0,reasons:[],lastTradeGapReason:null,lastQuoteInvalidReason:null};mutate(raw.diagnostics);expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it("requests the canonical risk symbol without changing the market desk symbol",async()=>{
  axios.get.mockResolvedValueOnce({data:inboxFixture()});await fetchDeskInbox();
  expect(axios.get).toHaveBeenCalledWith(expect.stringContaining("/signal-inbox/recent"),expect.objectContaining({params:{symbol:"BTC-PERP"}}));
  expect(normalizeBtcDesk(deskFixture()).symbol).toBe("BTCUSDT");
 });
 it("retains known empty-source state and only bounded known warnings",()=>{
  const raw={...inboxFixture(),items:[],status:"empty_signal_inbox",monitoringStarted:true,selectedSymbol:"BTC-PERP",
   warnings:["No flow windows are currently populated.","rawToken=private",{rawToken:"private"}],rawToken:"private"};
  const d=normalizeDeskInbox(raw);
  expect(d).toMatchObject({status:"empty_signal_inbox",monitoringStarted:true,selectedSymbol:"BTC-PERP",warnings:["flow_windows_empty"],warningCount:3});
  expect(JSON.stringify(d)).not.toContain("private");
  const unknown=normalizeDeskInbox({...raw,status:"private",selectedSymbol:"private",monitoringStarted:null,warnings:[]});
  expect(unknown).toMatchObject({status:null,monitoringStarted:null,selectedSymbol:null});
 });
 it("keeps unavailable and observed zero scores distinct and never substitutes TOF or summary risk",()=>{
  const raw=inboxFixture(),item=raw.items[0];delete item.effectiveAlertGate;item.toxicScore=null;item.riskScore=99;item.tof={score:99};
  expect(normalizeDeskInbox(raw).items[0].score).toBeNull();
  item.toxicScore=0;expect(normalizeDeskInbox(raw).items[0].score).toBe(0);
 });
 it.each([79,80])("uses final short-family score %s and dynamic gates independently of delivery",score=>{
  const raw=inboxFixture(),item=raw.items[0];item.toxicScore=99;Object.assign(item.effectiveAlertGate,{score,minScore:80,minConfidence:73,minDataQuality:74,eligible:false,reason:score<80?"score_below_threshold":"data_quality_below_threshold"});
  const s=normalizeDeskInbox(raw).items[0];expect(s.score).toBe(score);expect(s.gate).toMatchObject({minScore:80,minConfidence:73,minDataQuality:74,eligible:false});expect(s.sent).toBe(false);
 });
 it("keeps total-q source and same-window buckets and strips unknown private fields",()=>{
  const raw=deskFixture();raw.rawToken="private";const d=normalizeBtcDesk(raw);
  expect(d.windows[0].buckets[2].netBtc).toBe(15);expect(JSON.stringify(d)).not.toContain("private");
 });
 it.each([r=>r.quantityBasis="nq",r=>r.executionEnabled=true,r=>r.windows[0].endAtMs++,r=>r.windows[0].all.netBtc=999,r=>r.quote.mid=Infinity,r=>r.windows[0].observedDurationMs=1])("rejects invalid or mixed-basis evidence",mutate=>{
  const raw=deskFixture();mutate(raw);expect(()=>normalizeBtcDesk(raw)).toThrow();
 });
 it("preserves absence rather than pretending a score crossed its gate",()=>{
  expect(normalizeDeskInbox({...inboxFixture(),items:[]}).items).toEqual([]);
  const s=normalizeDeskInbox(inboxFixture()).items[0];expect(s.gate.minScore).toBe(85);expect(s.gate.eligible).toBe(false);expect(s.sent).toBe(false);
 });
 it("rejects nested material in absent quote timestamps",()=>{const raw=deskFixture();raw.quote={source:"binance_public_book_mid",status:"unavailable",mid:null,sourceAtMs:{rawToken:"private"},receivedAtMs:null};expect(()=>normalizeBtcDesk(raw)).toThrow();});
});
