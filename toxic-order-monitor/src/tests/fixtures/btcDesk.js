import {NOW,contextFixture,venuePriceFixture,fact} from "./traderContext.js";
export function deskFixture() {
  const buckets=[{key:"small",buyBtc:5,sellBtc:15,netBtc:-10},{key:"medium",buyBtc:10,sellBtc:5,netBtc:5},{key:"large",buyBtc:20,sellBtc:5,netBtc:15}];
  return {version:"btc_desk_v1",symbol:"BTCUSDT",venue:"binance",market:"usd_m_perpetual",quantityBasis:"aggregate_total_q_including_rpi",thresholdVersion:"usd_notional_25k_150k_v1",thresholds:{smallBelowUsd:25000,largeFromUsd:150000},readOnly:true,analysisOnly:true,executionEnabled:false,enabled:true,serverTimeMs:NOW,asOfMs:NOW,sessionStartedAtMs:NOW-3600000,gapCount:0,lastGapAtMs:null,
    toxicGate:{minScore:85,minConfidence:70,minDataQuality:70},quote:{mid:100000,sourceAtMs:NOW-1000,receivedAtMs:NOW-900,status:"fresh",source:"binance_public_book_mid"},
    windows:[60,300,3600].map(windowSec=>({windowSec,startAtMs:NOW-windowSec*1000,endAtMs:NOW,status:"fresh",observedDurationMs:windowSec*1000,all:{buyBtc:35,sellBtc:25,netBtc:10},buckets:buckets.map(b=>({...b}))})),
    tape:[{id:"100",eventAtMs:NOW-2000,receivedAtMs:NOW-1900,side:"buy",price:100000,quantityBtc:2,notionalUsd:200000}],
    cvd:{startAtMs:NOW-60000,endAtMs:NOW,basis:"retained_session_up_to_1h",status:"fresh",points:[{atMs:NOW-60000,allBtc:0,largeBtc:0},{atMs:NOW,allBtc:10,largeBtc:15}]}};
}
export function inboxFixture(){return {readOnly:true,analysisOnly:true,executionEnabled:false,items:[{signalId:"toxic-1",symbol:"BTCUSDT",createdAtMs:NOW-1000,toxicScore:86,toxicExpiresAt:NOW+30000,
  effectiveAlertGate:{family:"short_toxic_order",score:86,minScore:85,minConfidence:70,minDataQuality:70,eligible:false,reason:"data_quality_below_threshold"},
  discordAlert:{autoSent:false,autoEligible:false,lastDecision:"skipped",reason:"data_quality_below_threshold",sentAt:null}}]};}
export function alignedContextFixture(){
 const raw=contextFixture(),c=raw.cases[0],s=venuePriceFixture();c.confluence.sources=[s];c.pressure.netNotionalUsd.sourceAtMs=s.windowEndAtMs;
 const delta={...fact(10,"BTC","binance_same_contract_oi_quantity_change"),sourceAtMs:s.windowEndAtMs,receivedAtMs:s.windowEndAtMs+10};
 c.confluence.oiSources=[delta];
 c.confluence.oiDetails=[{venue:"binance",market:"perp",windowStartAtMs:s.windowStartAtMs,windowEndAtMs:s.windowEndAtMs,startSourceAtMs:s.windowStartAtMs,endSourceAtMs:s.windowEndAtMs,startKnownAtMs:s.windowStartAtMs+10,endKnownAtMs:s.windowEndAtMs+10,startQuantityBtc:100,endQuantityBtc:110,delta}];
 return raw;
}
