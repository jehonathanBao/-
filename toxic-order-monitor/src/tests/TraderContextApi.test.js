import {behaviorFixture,BEHAVIOR_NOW,BEHAVIOR_CASE_IDS} from "./fixtures/behaviorExplanation.js";
import {afterEach,describe,expect,it,vi} from "vitest";
import axios from "axios";
import {fetchTraderContext,normalizeTraderContext,expireTraderContext} from "../api/traderContext.js";
import {contextFixture,NOW,venuePriceFixture} from "./fixtures/traderContext.js";
vi.mock("axios",()=>({default:{get:vi.fn()}}));afterEach(()=>vi.clearAllMocks());
describe("versioned trader context boundary",()=>{
 it("preserves explicit return conventions and eligibility without guessing legacy metadata",()=>{
  const raw=contextFixture();const venue=venuePriceFixture();raw.cases[0].confluence.sources=[venue];
  raw.cases[0].pressure.returnConvention="log_bps";
  venue.pricePath.returnConvention="simple_bps";venue.pricePath.priceEligibility="validated_aggtrade_including_zero_normal_quantity";
  const c=normalizeTraderContext(raw).cases[0];expect(c.pressure.returnConvention).toBe("log_bps");
  expect(c.confluence.sources[0].pricePath.returnConvention).toBe("simple_bps");
  expect(c.confluence.sources[0].pricePath.priceEligibility).toBe("validated_aggtrade_including_zero_normal_quantity");
  delete raw.cases[0].pressure.returnConvention;delete venue.pricePath.returnConvention;delete venue.pricePath.priceEligibility;
  const old=normalizeTraderContext(raw).cases[0];expect(old.pressure.returnConvention).toBeNull();
  expect(old.confluence.sources[0].pricePath.returnConvention).toBeNull();expect(old.confluence.sources[0].priceResponseBps.value).toBe(10);
  raw.cases[0].pressure.returnConvention="invented";expect(normalizeTraderContext(raw).cases[0].pressure.returnConvention).toBeNull();
  for(const [key,value] of [["returnConvention","log_bps"],["returnConvention","invented"],["priceEligibility","normal_only"]]){
    const bad=contextFixture();const row=venuePriceFixture();row.pricePath[key]=value;bad.cases[0].confluence.sources=[row];
    expect(normalizeTraderContext(bad).cases[0].confluence.sources[0].priceResponseBps.value).toBeNull();
  }
 });
 it("retains observed terminal invalidation when the transport later expires",()=>{
  const raw=contextFixture();raw.cases[0].currentPriceValidation="invalidated";raw.cases[0].invalidation.status="invalidated";
  const old=expireTraderContext(normalizeTraderContext(raw),NOW+16000);
  expect(old.dataState).toBe("stale");expect(old.cases[0].direction).toBe("unknown");
  expect(old.cases[0].currentPriceValidation).toBe("invalidated");expect(old.cases[0].invalidation.status).toBe("invalidated");
 });
 it("preserves actual same-venue endpoints and rejects bad activation or coverage",()=>{
   const raw=contextFixture();raw.cases[0].confluence.sources=[venuePriceFixture()];
   const source=normalizeTraderContext(raw).cases[0].confluence.sources[0];
   expect(source.pricePath.end.transactionAtMs).toBe(NOW-19500);
   expect(source.pricePath.nativeSlotCoverage).toBe(1);
   expect(source.priceResponseBps.value).toBe(10);
   expect(JSON.stringify(source)).not.toContain("do-not-copy");
   for(const change of [p=>p.end.activationFenceMs=NOW+5000,p=>p.nativeSlotCoverage=.5,p=>p.maxNativeGapMs=15000,p=>p.end.price=200000,p=>p.windowEndAtMs-=1000]){
     const bad=contextFixture();const venue=venuePriceFixture();change(venue.pricePath);bad.cases[0].confluence.sources=[venue];
     const rejected=normalizeTraderContext(bad).cases[0].confluence.sources[0];
     expect(rejected.pricePath).toBeNull();expect(rejected.priceResponseBps.value).toBeNull();
   }
 });

 it("preserves measured structure sampling and keeps missing or inconsistent quality unknown",()=>{const s=contextFixture();const z={kind:"closed_utc_300s_sampled_high",lowerUsd:100,upperUsd:101,source:"monitor_btc_composite_mid",sourceAtMs:NOW-3000,knownAtMs:NOW-2500,frozenAtMs:NOW-2000,windowSec:300,sampling:{coverage:0.95,observedSamples:114,observedSlots:114,expectedSlots:120,slotMs:2500,maxGapMs:5000}};s.cases[0].structure.zones=[z,{...z,sampling:null},{...z,sampling:{...z.sampling,coverage:1.1}}];const zones=normalizeTraderContext(s).cases[0].structure.zones;expect(zones[0].sampling).toEqual(z.sampling);expect(zones[1].sampling).toBeNull();expect(zones[2].sampling).toBeNull();});
 it("bounds one cache-only BTC GET and forwards cancellation",async()=>{axios.get.mockResolvedValue({data:contextFixture()});const signal=new AbortController().signal;const s=await fetchTraderContext({signal});expect(s.asOfMs).toBe(NOW);expect(axios.get).toHaveBeenCalledWith("/api/contract-whale/trader-context",{params:{symbol:"BTC"},timeout:4000,signal});});
 it("rejects foreign versions or unsafe modes",()=>{for(const patch of [{version:"v2"},{ruleVersion:"foreign"},{executionEnabled:true},{readOnly:false},{analysisOnly:false},{forecastStatus:"validated"}])expect(()=>normalizeTraderContext({...contextFixture(),...patch})).toThrow();});
 it("never mixes grade and execution identities",()=>{const s=contextFixture();s.cases[0].gradeProcessId=s.cases[0].executionProcessId;expect(()=>normalizeTraderContext(s)).toThrow();});
 it("does not convert missing or nonfinite values into zero",()=>{const s=contextFixture();s.cases[0].pressure.netNotionalUsd.value=NaN;const m=normalizeTraderContext(s).cases[0].pressure.netNotionalUsd;expect(m.value).toBeNull();expect(m.status).not.toBe("available");});
 it("future-known metric cannot support the present",()=>{const s=contextFixture();s.cases[0].structure.currentPrice.receivedAtMs=NOW+1;expect(normalizeTraderContext(s).cases[0].structure.currentPrice.value).toBeNull();});
 it("unknown direction and opportunity cannot become a strong state",()=>{const s=contextFixture();s.cases[0].direction="definitely_buy";s.cases[0].opportunity.state="enter_now";const c=normalizeTraderContext(s).cases[0];expect(c.direction).toBe("unknown");expect(c.opportunity.state).toBe("insufficient_evidence");});
 it("projects only public fields without raw tokens",()=>{const s=contextFixture();s.secret="do-not-copy";s.cases[0].webhook="do-not-copy";s.cases[0].structure.currentPrice.rawToken="do-not-copy";expect(JSON.stringify(normalizeTraderContext(s))).not.toContain("do-not-copy");});
 it("retains evidence time on expired snapshots instead of renewing it",()=>{const s=contextFixture();s.serverTimeMs=NOW+16000;const v=normalizeTraderContext(s);expect(v.asOfMs).toBe(NOW);expect(v.dataState).toBe("stale");expect(v.cases[0].direction).toBe("unknown");});
 it("propagates unavailable transport without fabricated values",async()=>{axios.get.mockRejectedValue(new Error("offline"));await expect(fetchTraderContext()).rejects.toThrow();});
 it("rejects fake complete results with poor coverage and future-known evaluations",()=>{const s=contextFixture();const ack=NOW-910000;const row={ruleVersion:"trader_context_receipt_path_v1",deliveryAckAtMs:ack,direction:"bullish",referencePrice:{status:"available",value:100000,unit:"USD",source:"monitor_btc_composite_mid",sourceAtMs:ack,receivedAtMs:ack},horizonSec:900,horizonEndMs:ack+900000,evaluatedAtMs:NOW-1000,status:"complete",coverage:0.8,maxGapMs:15000,mfeUsd:600,maeUsd:0,favorable500:true,firstTouch:"favorable",webhook:"do-not-copy"};s.cases[0].receiptOutcomes=[row,{...row,coverage:1,maxGapMs:2500,evaluatedAtMs:NOW+1}];const c=normalizeTraderContext(s).cases[0];expect(c.receiptOutcomes[0].status).toBe("unknown");expect(c.receiptOutcomes[0].mfeUsd).toBeNull();expect(c.receiptOutcomes[1].status).toBe("pending");expect(c.receiptOutcomes[1].favorable500).toBeNull();expect(JSON.stringify(c)).not.toContain("do-not-copy");});
 it("does not expose routing or a future edit as already applied",()=>{const s=contextFixture();s.cases[0].messageUpdate={status:"applied",observedAtMs:NOW-1000,updatedAtMs:NOW+1,messageId:"do-not-copy",webhook:"do-not-copy"};const c=normalizeTraderContext(s).cases[0];expect(c.messageUpdate.status).toBe("update_unknown");expect(JSON.stringify(c)).not.toContain("do-not-copy");});
});

// P2-1 mutations below are synthetic adversarial variants of the Rust DTO.
describe("optional frozen behavior explanation",()=>{
 it.each(BEHAVIOR_CASE_IDS)("preserves complete actual Rust DTO %s without upgrading its parent",id=>{
  const raw=behaviorFixture(id),c=normalizeTraderContext(raw).cases[0];
  expect(c.behaviorExplanation).toEqual(raw.cases[0].behaviorExplanation);
  expect(c.behaviorStage).toBe(raw.cases[0].behaviorStage);expect(c.direction).toBe(raw.cases[0].direction);
 });
 it("strips arbitrary subobject keys and preserves old parents",()=>{
  const raw=behaviorFixture();raw.cases[0].behaviorExplanation.rawToken="synthetic-do-not-copy";
  const c=normalizeTraderContext(raw).cases[0];expect(c.behaviorExplanation).toBeDefined();expect(JSON.stringify(c)).not.toContain("synthetic-do-not-copy");
  delete raw.cases[0].behaviorExplanation;expect(normalizeTraderContext(raw).cases[0].caseId).toBe(c.caseId);
 });
 const bad=[
  ["schema",e=>e.schemaVersion="future"],["enum",e=>e.availability="future"],
  ["identity",e=>e.sourceEventId="other"],["known",e=>e.sourceKnownAtMs++],["cutoff",e=>e.evidenceCutoffMs++],
  ["end",e=>e.windowEndMs--],["start",e=>e.windowStartMs=e.windowEndMs],
  ["future",e=>e.windowEndMs=e.evidenceCutoffMs+1],["boolean",e=>e.sourceQuality=1],
  ["acceptance",e=>e.sameVenueAcceptanceProven=true],["array",e=>e.support=Array(9).fill("unknown")],
  ["duplicate",e=>e.hypotheses[1]=structuredClone(e.hypotheses[0])],
  ["negative",e=>e.hypotheses[0].persistence.netParticipation=-1],
  ["nan",e=>e.hypotheses[0].alignedResponseBps=NaN],["infinite",e=>e.timing.priceChangeUsd=Infinity],
  ["count",e=>e.hypotheses[0].persistence.observedBins=1.5],
  ["count overflow",e=>e.hypotheses[0].persistence.expectedBins=1e12],
  ["response sign",e=>e.hypotheses[0].priceState="weak_or_opposing"],
  ["timing",e=>e.timing.confirmationDelayMs++],
 ];
 it.each(bad)("rejects only new layer for %s",(_,mutate)=>{
  const raw=behaviorFixture();mutate(raw.cases[0].behaviorExplanation);const c=normalizeTraderContext(raw).cases[0];
  expect(c.behaviorExplanation).toBeNull();expect(c.caseId).toBe(raw.cases[0].caseId);expect(c.direction).toBe("bullish");
 });
 it("keeps legacy paired fields null and valid missing/mixed scope facts",()=>{
  const raw=behaviorFixture("H2_confirmed"),e=raw.cases[0].behaviorExplanation,p=e.hypotheses[1].passive;
  p.pairedSideNormalNotionalUsd=null;p.pairedTotalNormalNotionalUsd=null;p.coveredDurationMs=null;
  e.sourceQualified=false;e.sourceAdmitted=false;e.hypotheses[0].quantityBasis="unknown";
  const out=normalizeTraderContext(raw).cases[0].behaviorExplanation;
  expect(out).not.toBeNull();expect(out.hypotheses[1].passive.coveredDurationMs).toBeNull();expect(out.sourceQualified).toBe(false);
 });
 it("uses original v3 tolerances without rejecting valid near-boundary values",()=>{
  const raw=behaviorFixture("H2_confirmed"),p=raw.cases[0].behaviorExplanation.hypotheses[1].passive;
  p.matchedNormalNotionalUsd=p.pairedSideNormalNotionalUsd+0.0000005;
  p.replenishedNormalNotionalUsd=p.matchedNormalNotionalUsd+0.0000005;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).not.toBeNull();
  p.replenishedNormalNotionalUsd=p.matchedNormalNotionalUsd+0.001;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it.each(["available","gap","stale","expired","invalidated"])("retracts %s source history when disconnected without changing historical state",availability=>{
  const raw=behaviorFixture();raw.cases[0].behaviorExplanation.availability=availability;
  const s=normalizeTraderContext(raw),c=expireTraderContext(s,BEHAVIOR_NOW,true).cases[0];
  expect(c.behaviorExplanation.availability).toBe(["expired","invalidated","stale"].includes(availability)?availability:"stale");
  expect(c.behaviorExplanation.hypotheses[0].sourceState).toBe("established");expect(c.direction).toBe("unknown");
 });
 it.each(["invalidated","reversed","expired","expired_unconfirmed"])("retracts terminal parent %s",stage=>{
  const raw=behaviorFixture();raw.cases[0].behaviorStage=stage;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation.availability).not.toBe("available");
 });
});

describe("P2-1 additional strict projection boundaries",()=>{
 it.each([
  ["missing required",e=>delete e.sourceQualified],
  ["hypothesis unknown",e=>e.hypotheses[0].sourceState="unsupported"],
  ["wrong quantity",e=>e.hypotheses[0].quantityBasis="nq"],
  ["wrong basis",e=>e.hypotheses[0].priceBasis="monitor_btc_composite_mid"],
  ["response string",e=>e.hypotheses[0].alignedResponseBps="10"],
  ["price basis unknown with value",e=>e.hypotheses[0].returnConvention="unknown"],
  ["hypothesis array length",e=>e.hypotheses.push(structuredClone(e.hypotheses[0]))],
  ["nested boolean",e=>e.hypotheses[0].persistence.observedBins=true],
  ["oversized reasons",e=>e.hypotheses[0].missing=Array(9).fill("unknown")],
  ["timing future source",(e,c)=>c.confirmationPrice.sourceAtMs=c.behaviorConfirmedAtMs+1],
  ["timing aged source",(e,c)=>c.firstSeenPrice.sourceAtMs=c.firstSeenAtMs-5001],
  ["timing wrong reference",(e,c)=>c.firstSeenPrice.source="binance_perp_last"],
  ["wrong frozen width",e=>e.windowStartMs-=1000],
 ])("rejects new layer only: %s",(_,mutate)=>{
  const raw=behaviorFixture(),c=raw.cases[0];mutate(c.behaviorExplanation,c);const out=normalizeTraderContext(raw).cases[0];
  expect(out.behaviorExplanation).toBeNull();expect(out.caseId).toBe(c.caseId);
 });
 it.each([
  ["coverage",p=>p.activityCoverage=0.8],["duration",p=>p.coveredDurationMs=60001],
  ["partial discovery",p=>p.pairedTotalNormalNotionalUsd=null],
  ["paired side",p=>p.pairedSideNormalNotionalUsd=p.pairedTotalNormalNotionalUsd+1],
  ["negative",p=>p.matchedNormalNotionalUsd=-1],["boolean",p=>p.matchedNormalNotionalUsd=true],
  ["fraction",p=>p.independentBins=3.5],["unbounded count",p=>p.independentBins=1e9],
 ])("rejects malformed paired %s",(_,mutate)=>{
  const raw=behaviorFixture("H2_confirmed");mutate(raw.cases[0].behaviorExplanation.hypotheses[1].passive);
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it("does not impose research eligibility on valid unknown quantity and low source flags",()=>{
  const raw=behaviorFixture(),e=raw.cases[0].behaviorExplanation;
  e.sourceQuality=false;e.sourceAdmitted=false;e.sourcePriceAccepted=false;e.sourceQualified=false;
  e.hypotheses[0].quantityBasis="unknown";e.hypotheses[0].sourceState="not_established";
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).not.toBeNull();
 });
 it("matches actual coverage tolerance and keeps legacy undefined discovery fields null",()=>{
  const raw=behaviorFixture("H2_confirmed"),p=raw.cases[0].behaviorExplanation.hypotheses[1].passive;
  p.activityCoverage+=0.5e-9;expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).not.toBeNull();
  p.activityCoverage+=2e-9;expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
  delete p.pairedSideNormalNotionalUsd;delete p.pairedTotalNormalNotionalUsd;delete p.coveredDurationMs;
  const out=normalizeTraderContext(raw).cases[0].behaviorExplanation;
  expect(out.hypotheses[1].passive.coveredDurationMs).toBeNull();
 });
 it("retracts when composite price becomes unavailable or snapshot ages without extending its cutoff",()=>{
  const raw=behaviorFixture(),at=raw.asOfMs;
  const aged=expireTraderContext(normalizeTraderContext(raw),BEHAVIOR_NOW+16000);
  expect(aged.cases[0].behaviorExplanation.availability).not.toBe("available");expect(aged.asOfMs).toBe(at);
  raw.cases[0].structure.currentPrice.status="unavailable";
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation.availability).toBe("stale");
 });
});

describe("P2-1 exact source and legacy mathematical contract",()=>{
 it("rejects a same-known Binance END source with a different frozen start",()=>{
  const raw=behaviorFixture();raw.cases[0].confluence.sources[0].windowStartAtMs-=1000;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it("checks an available same-source simple price response against hypothesis alignment",()=>{
  const raw=behaviorFixture();raw.cases[0].behaviorExplanation.hypotheses[0].alignedResponseBps=9;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it("keeps the exact legacy refill upper bound separate from discovery tolerance",()=>{
  const raw=behaviorFixture("H2_confirmed"),p=raw.cases[0].behaviorExplanation.hypotheses[1].passive;
  p.pairedSideNormalNotionalUsd=null;p.pairedTotalNormalNotionalUsd=null;p.coveredDurationMs=null;
  p.replenishedNormalNotionalUsd=p.matchedNormalNotionalUsd+0.0000005;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it("applies the Rust bounded source id only to the new child",()=>{
  const raw=behaviorFixture();raw.cases[0].sourceEventId="s".repeat(201);raw.cases[0].behaviorExplanation.sourceEventId=raw.cases[0].sourceEventId;
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
});

// Independent-review regressions use in-memory synthetic variants only.
describe("P2-1 review R2 passive fact consistency and R3 whole-second window",()=>{
 const legacy=p=>{p.pairedSideNormalNotionalUsd=null;p.pairedTotalNormalNotionalUsd=null;p.coveredDurationMs=null;};
 it.each([["v2",true],["v3",false]])("rejects %s zero matched and zero established refill while retaining the old parent",(_,v2)=>{
  for(const [matched,refill] of [[0,0],[100,0]]){
   const raw=behaviorFixture("H2_confirmed"),c=raw.cases[0],p=c.behaviorExplanation.hypotheses[1].passive;
   if(v2)legacy(p);p.matchedNormalNotionalUsd=matched;p.replenishedNormalNotionalUsd=refill;
   const old=structuredClone(raw);delete old.cases[0].behaviorExplanation;
   expect(normalizeTraderContext(raw).cases[0]).toEqual(normalizeTraderContext(old).cases[0]);
   expect(normalizeTraderContext(raw).cases[0].direction).toBe(c.direction);
  }
 });
 it.each([["v2",true],["v3",false]])("accepts %s positive facts without rebuilding MIN/25-percent eligibility",(_,v2)=>{
  const raw=behaviorFixture("H2_confirmed"),e=raw.cases[0].behaviorExplanation,p=e.hypotheses[1].passive;
  if(v2)legacy(p);p.matchedNormalNotionalUsd=1;p.replenishedNormalNotionalUsd=0.001;e.sourceQualified=false;
  const out=normalizeTraderContext(raw).cases[0].behaviorExplanation;
  expect(out).not.toBeNull();expect(out.hypotheses[1].passive.matchedNormalNotionalUsd).toBe(1);
  expect(out.hypotheses[1].passive.replenishedNormalNotionalUsd).toBe(0.001);
 });
 it.each([["v2",true],["v3",false]])("preserves %s upper bounds and positive tolerance cases",(_,v2)=>{
  const raw=behaviorFixture("H2_confirmed"),p=raw.cases[0].behaviorExplanation.hypotheses[1].passive;
  if(v2)legacy(p);p.replenishedNormalNotionalUsd=p.matchedNormalNotionalUsd+(v2?0:0.0000005);
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).not.toBeNull();
  p.replenishedNormalNotionalUsd=p.matchedNormalNotionalUsd+(v2?0.0000005:0.001);
  expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it("retains unestablished positive paired execution with zero refill as a separate fact",()=>{
  const raw=behaviorFixture("H2_waiting"),e=raw.cases[0].behaviorExplanation,h=e.hypotheses[1];
  h.sourceState="not_established";h.passive.replenishedNormalNotionalUsd=0;e.sourceAdmitted=false;e.sourceQualified=false;
  const out=normalizeTraderContext(raw).cases[0].behaviorExplanation;
  expect(out).not.toBeNull();expect(out.hypotheses[1].passive.replenishedNormalNotionalUsd).toBe(0);
 });
 it("keeps missing/None passive facts and independent price facts compatible",()=>{
  const raw=behaviorFixture("H1_waiting"),out=normalizeTraderContext(raw).cases[0].behaviorExplanation;
  expect(out).not.toBeNull();expect(out.hypotheses[1].passive).toBeNull();expect(out.hypotheses[0].alignedResponseBps).toBe(10);
  delete raw.cases[0].behaviorExplanation;expect(normalizeTraderContext(raw).cases[0].behaviorExplanation).toBeNull();
 });
 it("rejects a 59999ms source window without matching confluence and retains its parent",()=>{
  const raw=behaviorFixture("H2_confirmed"),c=raw.cases[0];c.confluence.sources=[];
  legacy(c.behaviorExplanation.hypotheses[1].passive);c.behaviorExplanation.windowStartMs++;
  const old=structuredClone(raw);delete old.cases[0].behaviorExplanation;
  expect(normalizeTraderContext(raw).cases[0]).toEqual(normalizeTraderContext(old).cases[0]);
 });
 it("accepts the whole-second legacy source window without borrowing a pressure or spot window",()=>{
  const raw=behaviorFixture("H2_confirmed"),c=raw.cases[0];c.confluence.sources=[];c.pressure.windowSec=300;
  legacy(c.behaviorExplanation.hypotheses[1].passive);
  const out=normalizeTraderContext(raw).cases[0].behaviorExplanation;
  expect(out).not.toBeNull();expect(out.windowEndMs-out.windowStartMs).toBe(60000);expect(out.hypotheses[1].passive.coveredDurationMs).toBeNull();
 });
});
