import axios from "axios";

const finite=Number.isFinite;
const time=x=>Number.isSafeInteger(x)&&x>0;
const nonnegative=x=>finite(x)&&x>=0;
const states=["fresh","warming_up","stale","unavailable"];
const fail=()=>{throw new Error("btc_desk_invalid_source_contract");};
const close=(a,b)=>Math.abs(a-b)<=1e-8*Math.max(1,Math.abs(a),Math.abs(b));
function flow(r){
  if(!r||!nonnegative(r.buyBtc)||!nonnegative(r.sellBtc)||!finite(r.netBtc)||!close(r.netBtc,r.buyBtc-r.sellBtc))fail();
  return {buyBtc:r.buyBtc,sellBtc:r.sellBtc,netBtc:r.netBtc};
}
function gate(r){
  if(!r||![r.minScore,r.minConfidence,r.minDataQuality].every(x=>finite(x)&&x>=0&&x<=100))fail();
  return {minScore:r.minScore,minConfidence:r.minConfidence,minDataQuality:r.minDataQuality};
}
const diagnosticReasons=["channel_reset","malformed_source","invalid_source","invalid_clock","id_gap","out_of_order","conflicting_duplicate","numeric_overflow","receiver_lag","stream_closed","service_stop","pending_overflow"];
const counter=x=>Number.isSafeInteger(x)&&x>=0;
function clockPolicy(raw){
  if(raw===undefined)return undefined;
  if(!raw||raw.version!==1||raw.timeBasis!=="native_transaction_time"||raw.maxSourceLeadMs!==1000)fail();
  return {version:1,timeBasis:"native_transaction_time",maxSourceLeadMs:1000};
}
function continuity(raw,gapCount){
  if(raw===undefined||raw===null)return null;
  if(![raw.tradeGapCount,raw.quoteInvalidCount,raw.duplicateCount].every(counter)||raw.tradeGapCount!==gapCount
    ||!Array.isArray(raw.reasons)||raw.reasons.length>diagnosticReasons.length
    ||![raw.lastTradeGapReason,raw.lastQuoteInvalidReason].every(r=>r===null||diagnosticReasons.includes(r)))fail();
  const reasons=raw.reasons.map(r=>{if(!r||!diagnosticReasons.includes(r.reason)||!counter(r.count))fail();return {reason:r.reason,count:r.count};});
  if(new Set(reasons.map(r=>r.reason)).size!==reasons.length)fail();
  const deferred={};
  if(raw.clockLeadDeferredCount!==undefined){if(!counter(raw.clockLeadDeferredCount))fail();deferred.clockLeadDeferredCount=raw.clockLeadDeferredCount;}
  if(raw.pendingCount!==undefined){if(!counter(raw.pendingCount)||raw.pendingCount>2048)fail();deferred.pendingCount=raw.pendingCount;}
  let lastInvalidClock=null;
  if(raw.lastInvalidClock!==undefined&&raw.lastInvalidClock!==null){
    const c=raw.lastInvalidClock;
    const native=x=>x===null||Number.isSafeInteger(x),lead=(at,value)=>at===null?value===null:Number.isSafeInteger(value)&&value===at-c.receivedAtMs;
    // These are historical rejected inputs, not quote/flow authority. Preserve
    // missing and invalid native clocks; discard only malformed diagnostic detail.
    if(["trades","quotes"].includes(c.channel)&&[c.eventAtMs,c.transactionAtMs].every(native)
      &&[c.receivedAtMs,c.observedAtMs].every(time)&&Number.isSafeInteger(c.receiveAgeMs)&&c.receiveAgeMs===c.observedAtMs-c.receivedAtMs
      &&lead(c.eventAtMs,c.eventLeadMs)&&lead(c.transactionAtMs,c.transactionLeadMs)){
      lastInvalidClock=Object.fromEntries(["channel","eventAtMs","transactionAtMs","receivedAtMs","observedAtMs","receiveAgeMs","eventLeadMs","transactionLeadMs"].map(k=>[k,c[k]]));
    }
  }
  return {tradeGapCount:raw.tradeGapCount,quoteInvalidCount:raw.quoteInvalidCount,duplicateCount:raw.duplicateCount,reasons,lastTradeGapReason:raw.lastTradeGapReason,lastQuoteInvalidReason:raw.lastQuoteInvalidReason,...deferred,...(raw.lastInvalidClock===undefined?{}:{lastInvalidClock})};
}
export function normalizeBtcDesk(r){
  if(!r||r.version!=="btc_desk_v1"||r.symbol!=="BTCUSDT"||r.venue!=="binance"||r.market!=="usd_m_perpetual"
    ||r.quantityBasis!=="aggregate_total_q_including_rpi"||r.thresholdVersion!=="usd_notional_25k_150k_v1"
    ||r.thresholds?.smallBelowUsd!==25000||r.thresholds?.largeFromUsd!==150000||r.readOnly!==true||r.analysisOnly!==true||r.executionEnabled!==false
    ||typeof r.enabled!=="boolean"||!time(r.serverTimeMs)||!time(r.asOfMs)||r.asOfMs>r.serverTimeMs||r.asOfMs%1000!==0
    ||!Array.isArray(r.windows)||r.windows.length!==3||!Array.isArray(r.tape)||r.tape.length>64
    ||!Number.isSafeInteger(r.gapCount)||r.gapCount<0)fail();
  const policy=clockPolicy(r.clockPolicy),maxLeadMs=policy?.maxSourceLeadMs??0;
  const windows=[60,300,3600].map(windowSec=>{
    const w=r.windows.find(w=>w.windowSec===windowSec);
    if(!w||w.startAtMs!==w.endAtMs-windowSec*1000||w.endAtMs!==r.asOfMs||!states.includes(w.status)
      ||!nonnegative(w.observedDurationMs)||w.observedDurationMs>windowSec*1000||w.status==="fresh"&&w.observedDurationMs<windowSec*1000
      ||!Array.isArray(w.buckets)||w.buckets.length!==3)fail();
    const all=flow(w.all),buckets=["small","medium","large"].map(key=>{const b=w.buckets.find(b=>b.key===key);if(!b)fail();return {key,...flow(b)};});
    if(!close(all.buyBtc,buckets.reduce((a,b)=>a+b.buyBtc,0))||!close(all.sellBtc,buckets.reduce((a,b)=>a+b.sellBtc,0)))fail();
    return {windowSec,startAtMs:w.startAtMs,endAtMs:w.endAtMs,status:w.status,observedDurationMs:w.observedDurationMs,all,buckets};
  });
  const q=r.quote;
  if(!q||q.source!=="binance_public_book_mid"||!["fresh","stale","unavailable"].includes(q.status))fail();
  // Receipt may precede native transaction time under the explicit policy, but
  // published source time must already have arrived at the snapshot clock.
  if(q.mid!==null&&(!finite(q.mid)||q.mid<=0||!time(q.sourceAtMs)||!time(q.receivedAtMs)||q.sourceAtMs-q.receivedAtMs>maxLeadMs||q.sourceAtMs>r.serverTimeMs||q.receivedAtMs>r.serverTimeMs))fail();
  if(q.mid===null&&(q.sourceAtMs!==null||q.receivedAtMs!==null))fail();
  if(q.status==="fresh"&&(q.mid===null||r.serverTimeMs-q.sourceAtMs>10000))fail();
  const tape=r.tape.map(t=>{
    if(typeof t.id!=="string"||!/^\d{1,20}$/.test(t.id)||!["buy","sell"].includes(t.side)||!time(t.eventAtMs)||!time(t.receivedAtMs)
      ||t.eventAtMs-t.receivedAtMs>maxLeadMs||t.eventAtMs>r.serverTimeMs||t.receivedAtMs>r.serverTimeMs||![t.price,t.quantityBtc,t.notionalUsd].every(x=>finite(x)&&x>0)
      ||!close(t.price*t.quantityBtc,t.notionalUsd)||t.notionalUsd<150000)fail();
    return {id:t.id,eventAtMs:t.eventAtMs,receivedAtMs:t.receivedAtMs,side:t.side,price:t.price,quantityBtc:t.quantityBtc,notionalUsd:t.notionalUsd};
  });
  const c=r.cvd;
  if(!c||c.basis!=="retained_session_up_to_1h"||!states.includes(c.status)||!Array.isArray(c.points)||c.points.length>122
    ||c.endAtMs!==r.asOfMs||c.startAtMs!==null&&(!time(c.startAtMs)||c.startAtMs>c.endAtMs||c.endAtMs-c.startAtMs>3601000))fail();
  const points=c.points.map((p,i)=>{
    if(!time(p.atMs)||p.atMs<c.startAtMs||p.atMs>c.endAtMs||i&&p.atMs<=c.points[i-1].atMs||!finite(p.allBtc)||!finite(p.largeBtc))fail();
    return {atMs:p.atMs,allBtc:p.allBtc,largeBtc:p.largeBtc};
  });
  if(c.startAtMs===null&&points.length)fail();
  if(r.sessionStartedAtMs!==null&&(!time(r.sessionStartedAtMs)||r.sessionStartedAtMs>r.serverTimeMs))fail();
  if(r.lastGapAtMs!==null&&(!time(r.lastGapAtMs)||r.lastGapAtMs>r.serverTimeMs))fail();
  return {version:r.version,symbol:r.symbol,venue:r.venue,market:r.market,quantityBasis:r.quantityBasis,thresholdVersion:r.thresholdVersion,
    thresholds:{smallBelowUsd:25000,largeFromUsd:150000},readOnly:true,analysisOnly:true,executionEnabled:false,enabled:r.enabled,
    serverTimeMs:r.serverTimeMs,asOfMs:r.asOfMs,sessionStartedAtMs:r.sessionStartedAtMs,gapCount:r.gapCount,lastGapAtMs:r.lastGapAtMs,...(policy===undefined?{}:{clockPolicy:policy}),
    toxicGate:gate(r.toxicGate),diagnostics:continuity(r.diagnostics,r.gapCount),windows,quote:{mid:q.mid,sourceAtMs:q.sourceAtMs,receivedAtMs:q.receivedAtMs,status:q.status,source:q.source},
    tape,cvd:{startAtMs:c.startAtMs,endAtMs:c.endAtMs,points,basis:c.basis,status:c.status}};
}
const epoch=x=>time(x)?(x<1e12?x*1000:x):null;
// Project only known source diagnostics. Aggregated backend warnings can contain
// arbitrary text, so raw warnings never cross this adapter into the desk view.
const inboxWarnings=new Map([
  ["Requested symbol is not active in the current runtime.","symbol_not_active"],
  ["No flow windows are currently populated.","flow_windows_empty"],
  ["Recent flow window has no aggressive trade activity.","flow_window_no_activity"],
  ["Order book context is unavailable; sweep watch is flow-only.","book_context_unavailable"],
  ["Volume spike baseline is limited across current flow windows.","volume_baseline_limited"],
]);
export function normalizeDeskInbox(raw){
  if(!raw||raw.readOnly!==true||raw.analysisOnly!==true||raw.executionEnabled!==false||!Array.isArray(raw.items))fail();
  const items=raw.items.filter(s=>["BTCUSDT","BTC-PERP","BTC"].includes(s.symbol)).slice(0,500).map(s=>{
    const g=s.effectiveAlertGate,short=g&&["short_toxic_order","SHORT_TOXIC"].includes(g.family);
    const score=short?g.score:s.toxicScore;
    let effective=null;
    if(short){const thresholds=gate(g);if(typeof g.eligible!=="boolean"||!finite(g.score)||g.score<0||g.score>100)fail();effective={...thresholds,eligible:g.eligible,reason:typeof g.reason==="string"?g.reason.slice(0,100):"unknown"};}
    const createdAtMs=epoch(s.createdAtMs),expiry=epoch(s.toxicExpiresAt);
    const ttl=finite(s.toxicTtlSec)&&s.toxicTtlSec>0&&s.toxicTtlSec<=300?s.toxicTtlSec*1000:null;
    return {id:String(s.signalId||s.id||"").slice(0,512),score:finite(score)&&score>=0&&score<=100?score:null,createdAtMs,
      expiresAtMs:expiry??(createdAtMs&&ttl?createdAtMs+ttl:null),gate:effective,sent:short&&s.discordAlert?.autoSent===true,
      sentAt:typeof s.discordAlert?.sentAt==="string"?s.discordAlert.sentAt:null};
  }).sort((a,b)=>(b.createdAtMs||0)-(a.createdAtMs||0));
  const warnings=Array.isArray(raw.warnings)?raw.warnings:[],now=Date.now();
  return {serverTimeMs:now,asOfMs:now,items,
    status:["empty_signal_inbox","signal_inbox_ready"].includes(raw.status)?raw.status:null,
    monitoringStarted:typeof raw.monitoringStarted==="boolean"?raw.monitoringStarted:null,
    selectedSymbol:["BTC-PERP","BTCUSDT","BTC"].includes(raw.selectedSymbol)?raw.selectedSymbol:null,
    warnings:[...new Set(warnings.slice(0,32).map(w=>inboxWarnings.get(w)).filter(Boolean))],warningCount:warnings.length};
}
const base=()=>(import.meta.env.VITE_API_BASE_URL||"").replace(/\/$/,"");
export async function fetchBtcDesk({signal}={}){const r=await axios.get(`${base()}/api/contract-whale/btc-desk`,{signal,timeout:6000});return normalizeBtcDesk(r.data);}
export async function fetchDeskInbox({signal}={}){const r=await axios.get(`${base()}/api/toxicity/signal-inbox/recent`,{params:{symbol:"BTC-PERP"},signal,timeout:6000});return normalizeDeskInbox(r.data);}
