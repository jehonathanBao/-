import {describe,it,expect} from "vitest";
import {positionScenario,deskReading,activeObservation,fundingSummary} from "../components/btcDeskModel.js";
import {normalizeTraderContext} from "../api/traderContext.js";
import {contextFixture,NOW,fact,venuePriceFixture} from "./fixtures/traderContext.js";
import {deskFixture,alignedContextFixture} from "./fixtures/btcDesk.js";
function alignedCase(){const c=contextFixture().cases[0],s=venuePriceFixture();c.confluence.sources=[s];c.pressure.windowSec=60;c.pressure.netNotionalUsd.sourceAtMs=s.windowEndAtMs;
 c.confluence.oiDetails=[{venue:"binance",market:"perp",windowStartAtMs:s.windowStartAtMs,windowEndAtMs:s.windowEndAtMs,startSourceAtMs:s.windowStartAtMs,endSourceAtMs:s.windowEndAtMs,startKnownAtMs:s.windowStartAtMs+10,endKnownAtMs:s.windowEndAtMs+10,startQuantityBtc:100,endQuantityBtc:110,delta:{...fact(10,"BTC","binance_same_contract_oi_quantity_change"),sourceAtMs:s.windowEndAtMs,receivedAtMs:s.windowEndAtMs+10}}];return c;}
describe("observable position scenarios",()=>{
 it("validates the actual normalized endpoint contract and drops foreign price bases",()=>{
  const raw=alignedContextFixture();expect(positionScenario(normalizeTraderContext(raw).cases[0],NOW).state).toBe("compatible");
  for(const patch of [{unit:"USD"},{source:"monitor_btc_composite_mid"},{sourceAtMs:NOW-120000}]){
   const bad=alignedContextFixture(),s=bad.cases[0].confluence.sources[0];delete s.pricePath;Object.assign(s.priceResponseBps,patch);
   expect(positionScenario(normalizeTraderContext(bad).cases[0],NOW).state).toBe("unavailable");
  }
 });
 it("never picks a side when two active confirmed cases disagree",()=>{const raw=contextFixture();raw.cases.push({...raw.cases[0],direction:"bearish"});expect(activeObservation(raw,NOW)).toBeNull();});
 it("does not borrow an internally aligned OI/price window from another case window",()=>{const c=alignedCase();c.pressure.netNotionalUsd.sourceAtMs-=60000;expect(positionScenario(c,NOW).state).toBe("unavailable");});
 it("does not convert an unavailable funding metric to zero percent",()=>{
  const c=alignedCase();c.confluence.fundingDetails=[{venue:"binance",rate:{status:"unavailable",value:null},intervalHours:fact(8),nextFundingTimeMs:NOW+10000}];
  expect(fundingSummary(c,NOW)).toEqual([]);
 });
 it("describes compatible accumulation without assigning probabilities or actor identity",()=>{
  const r=positionScenario(alignedCase(),NOW);expect(r.state).toBe("compatible");expect(r.label).toContain("增仓");expect(r).not.toHaveProperty("probability");
 });
 it.each([c=>c.confluence.oiDetails=[],c=>c.confluence.oiDetails[0].windowStartAtMs--,c=>c.confluence.oiDetails[0].venue="okx",c=>c.direction="unknown",c=>c.expiresAtMs=NOW-1])("withholds a scenario for missing, mismatched or inactive evidence",change=>{
  const c=alignedCase();change(c);expect(positionScenario(c,NOW).state).toBe("unavailable");
 });
 it("shows conflicting price and flow instead of forcing a four-way label",()=>{const c=alignedCase();c.confluence.sources[0].priceResponseBps.value=-10;expect(positionScenario(c,NOW).state).toBe("conflicting");});
 it("fresh public quotes cannot renew old flow or behavior",()=>{const r=deskReading(deskFixture(),null,NOW+16000);expect(r.flowLive).toBe(false);expect(r.quoteLive).toBe(false);expect(r.label).toContain("过期");});
});
