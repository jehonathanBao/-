// Optional, bounded DTO projection. A rejected explanation never rejects its parent.
const object=v=>v!==null&&typeof v==="object"&&!Array.isArray(v);
const finite=v=>typeof v==="number"&&Number.isFinite(v);
const nonnegative=v=>finite(v)&&v>=0;
const fraction=v=>nonnegative(v)&&v<=1;
const time=v=>Number.isSafeInteger(v)&&v>0&&v<8.64e15;
const count=v=>Number.isSafeInteger(v)&&v>=0&&v<=1e9;
const nullable=(v,check)=>v==null||check(v);
const reasons=v=>Array.isArray(v)&&v.length<=8&&v.every(x=>typeof x==="string"&&/^[a-zA-Z0-9_: .+-]{1,160}$/.test(x));
const pick=(raw,fields)=>Object.fromEntries(fields.map(k=>[k,raw[k]]));
const AVAILABILITY=["available","gap","stale","invalidated","expired"];
const SOURCE=["established","not_established","missing","invalidated","expired"];
const PRICE=["same_direction","weak_or_opposing","unknown"];
function hypothesis(raw,width){
 if(!object(raw)||!["H1","H2"].includes(raw.id)||!SOURCE.includes(raw.sourceState)||!PRICE.includes(raw.priceState)
   ||!["support","conflicts","missing","alternatives"].every(k=>reasons(raw[k])))return null;
 const h1=raw.id==="H1";
 if(!(h1?["active_buy","active_sell","unknown"]:["passive_bid","passive_ask","unknown"]).includes(raw.side)
   ||!(h1?["q","unknown"]:["nq","unknown"]).includes(raw.quantityBasis)
   ||!nullable(raw.alignedResponseBps,finite))return null;
 const response=raw.alignedResponseBps??null;
 if(response===null ? raw.priceState!=="unknown"||raw.priceBasis!=="unknown"||raw.returnConvention!=="unknown"
   : raw.priceBasis!=="binance_perp_last"||raw.returnConvention!=="simple_bps"||raw.side==="unknown"
     ||raw.priceState!==(response>0?"same_direction":"weak_or_opposing"))return null;
 let persistence=null,passive=null;
 if(raw.persistence!=null){
  const p=raw.persistence,expected={60000:6,300000:5,900000:15,3600000:60}[width];
  if(!h1||!object(p)||!count(p.observedBins)||!count(p.expectedBins)||!expected||p.expectedBins!==expected
    ||p.observedBins>p.expectedBins||!fraction(p.alignedBinFraction)||!fraction(p.netParticipation))return null;
  persistence=pick(p,["observedBins","expectedBins","alignedBinFraction","netParticipation"]);
 }
 if(raw.passive!=null){
  const p=raw.passive;
  if(h1||!object(p)||p.quantityBasis!=="nq"||!nonnegative(p.matchedNormalNotionalUsd)||p.matchedNormalNotionalUsd<=0||!nonnegative(p.replenishedNormalNotionalUsd)
    ||(raw.sourceState==="established"&&p.replenishedNormalNotionalUsd<=0)
    ||p.replenishedNormalNotionalUsd>p.matchedNormalNotionalUsd+1e-6||!count(p.independentBins)||!fraction(p.activityCoverage)
    ||!nullable(p.pairedSideNormalNotionalUsd,nonnegative)||!nullable(p.pairedTotalNormalNotionalUsd,nonnegative)
    ||!nullable(p.coveredDurationMs,v=>count(v)&&v>0&&v<=width))return null;
  const discovery=[p.pairedSideNormalNotionalUsd,p.pairedTotalNormalNotionalUsd,p.coveredDurationMs];
  // V2 has no discovery denominator. Keep all three unknown rather than filling zero.
  if(discovery.every(v=>v==null)&&p.replenishedNormalNotionalUsd>p.matchedNormalNotionalUsd)return null;
  if(discovery.some(v=>v!=null)&&(!discovery.every(v=>v!=null)
    ||p.pairedSideNormalNotionalUsd>p.pairedTotalNormalNotionalUsd||p.pairedTotalNormalNotionalUsd<=0
    ||p.matchedNormalNotionalUsd>p.pairedSideNormalNotionalUsd+1e-6
    ||p.independentBins>Math.floor(width/10000)+1||Math.abs(p.coveredDurationMs/width-p.activityCoverage)>1e-9))return null;
  passive={...pick(p,["quantityBasis","matchedNormalNotionalUsd","replenishedNormalNotionalUsd","independentBins","activityCoverage"]),
    pairedSideNormalNotionalUsd:p.pairedSideNormalNotionalUsd??null,pairedTotalNormalNotionalUsd:p.pairedTotalNormalNotionalUsd??null,coveredDurationMs:p.coveredDurationMs??null};
 }
 return {...pick(raw,["id","side","quantityBasis","sourceState","priceState","priceBasis","returnConvention"]),
  ...Object.fromEntries(["support","conflicts","missing","alternatives"].map(k=>[k,[...raw[k]]])),persistence,passive,alignedResponseBps:response};
}
function timing(raw,parent,at){
 if(!object(raw)||raw.priceBasis!=="monitor_btc_composite_mid"||raw.returnConvention!=="simple_bps"||!reasons(raw.reasonCodes)
   ||!nullable(raw.confirmationDelayMs,count)||!nullable(raw.priceChangeUsd,finite)||!nullable(raw.priceChangeBps,finite))return null;
 const values=[raw.confirmationDelayMs,raw.priceChangeUsd,raw.priceChangeBps];
 if(values.some(v=>v!=null)){
  const t=parent.behaviorConfirmedAtMs,a=parent.firstSeenPrice,b=parent.confirmationPrice;
  const price=(p,t)=>p?.status==="available"&&finite(p.value)&&p.value>0&&p.unit==="USD"&&p.source==="monitor_btc_composite_mid"
    &&time(p.sourceAtMs)&&time(p.receivedAtMs)&&p.sourceAtMs<=p.receivedAtMs&&p.receivedAtMs<=t&&t-p.sourceAtMs<=5000;
  if(!values.every(v=>v!=null)||!time(t)||t<parent.firstSeenAtMs||t>at||raw.confirmationDelayMs!==t-parent.firstSeenAtMs
    ||!price(a,parent.firstSeenAtMs)||!price(b,t)||Math.abs(raw.priceChangeUsd-(b.value-a.value))>1e-8
    ||Math.abs(raw.priceChangeBps-(b.value/a.value-1)*10000)>1e-8)return null;
 }
 return {confirmationDelayMs:raw.confirmationDelayMs??null,priceChangeUsd:raw.priceChangeUsd??null,priceChangeBps:raw.priceChangeBps??null,
  priceBasis:raw.priceBasis,returnConvention:raw.returnConvention,reasonCodes:[...raw.reasonCodes]};
}
export function projectBehaviorExplanation(raw,parent,at){
 if(!object(raw)||raw.schemaVersion!=="cwm_behavior_explanation_v1"||raw.evidenceScope!=="latest_frozen_source_window"
   ||raw.processPriceBasis!=="monitor_btc_composite_mid"||raw.processEvidenceScope!=="existing_process_summary"
   ||raw.validationStatus!=="unvalidated"||raw.sameVenueAcceptanceProven!==false||!AVAILABILITY.includes(raw.availability)
   ||!["sourceQuality","sourceAdmitted","sourcePriceAccepted","sourceQualified","processConfirmed"].every(k=>typeof raw[k]==="boolean")
   ||!["support","conflicts","missing"].every(k=>reasons(raw[k]))||raw.sourceEventId!==parent.sourceEventId
   ||raw.sourceEventId.length>200||raw.sourceKnownAtMs!==parent.sourceKnownAtMs||raw.evidenceCutoffMs!==at
   ||![raw.windowStartMs,raw.windowEndMs,raw.sourceKnownAtMs,raw.evidenceCutoffMs].every(time)
   ||raw.windowEndMs!==parent.eventAtMs+1||raw.windowStartMs>=raw.windowEndMs
   ||raw.windowEndMs>raw.sourceKnownAtMs||raw.sourceKnownAtMs>at)return null;
 const width=raw.windowEndMs-raw.windowStartMs;
 if(width>3600000||width%1000!==0||!Array.isArray(raw.hypotheses)||raw.hypotheses.length!==2)return null;
 // Only a genuinely matching Binance source may corroborate this frozen window.
 const sources=parent.confluence?.sources?.filter(s=>s.venue==="binance"&&s.market==="perp"&&s.sourceAtMs===parent.eventAtMs+1&&s.knownAtMs===parent.sourceKnownAtMs)||[];
 if(sources.some(s=>s.windowStartAtMs!==raw.windowStartMs||s.windowEndAtMs!==raw.windowEndMs||s.knownAtMs!==raw.sourceKnownAtMs))return null;
 const hypotheses=raw.hypotheses.map(h=>hypothesis(h,width)),t=timing(raw.timing,parent,at);
 if(hypotheses.some(h=>!h)||new Set(hypotheses.map(h=>h.id)).size!==2||!t)return null;
 for(const h of hypotheses){
  const sign=["active_buy","passive_bid"].includes(h.side)?1:-1;
  if(h.alignedResponseBps!==null&&sources.some(s=>s.priceResponseBps?.status==="available"
    &&s.priceResponseBps.source==="binance_perp_last_price_basis_not_mid"
    &&Math.abs(h.alignedResponseBps-s.priceResponseBps.value*sign)>1e-8))return null;
 }
 return {...pick(raw,["schemaVersion","evidenceScope","sourceEventId","sourceKnownAtMs","evidenceCutoffMs","windowStartMs","windowEndMs",
  "sourceQuality","sourceAdmitted","sourcePriceAccepted","sourceQualified","processConfirmed","availability","processPriceBasis","sameVenueAcceptanceProven","processEvidenceScope","validationStatus"]),
  ...Object.fromEntries(["support","conflicts","missing"].map(k=>[k,[...raw[k]]])),hypotheses,timing:t};
}
export function retractBehaviorExplanation(explanation,parent,live,now){
 if(!explanation)return null;
 let availability=explanation.availability;
 if(!["invalidated","expired","stale"].includes(availability)){
  if(["invalidated","reversed"].includes(parent.behaviorStage)||parent.currentPriceValidation==="invalidated")availability="invalidated";
  else if(["expired","expired_unconfirmed"].includes(parent.behaviorStage)||parent.expiresAtMs<=now)availability="expired";
  else if(!live)availability="stale";
 }
 return {...explanation,availability};
}
