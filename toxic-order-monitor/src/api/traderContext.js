import {projectBehaviorExplanation,retractBehaviorExplanation} from "./behaviorExplanation.js";
import axios from "axios";

const VERSION = "trader_context_v1";
const object = v => v && typeof v === "object" && !Array.isArray(v);
const finite = v => typeof v === "number" && Number.isFinite(v);
const time = v => Number.isSafeInteger(v) && v > 0 && v < 8.64e15 ? v : null;
const count = v => Number.isSafeInteger(v) && v >= 0 && v <= 1e9 ? v : null;
const token = (v, max = 120) => typeof v === "string" && v.length <= max && /^[a-zA-Z0-9_: .+-]+$/.test(v) && !/token|secret|webhook/i.test(v) ? v : "";
const id = v => token(v,512) && !v.includes(" ");
const codes = v => Array.isArray(v) ? v.filter(x => token(x)).slice(0,24) : [];
const choose = (v, list, fallback) => list.includes(v) ? v : fallback;
const STATES = ["fresh","stale","unavailable","disabled"];
const DIRECTIONS = ["bullish","bearish","unknown"];
const STAGES = ["observed","waiting","confirmed","strengthened","invalidated","reversed","expired","expired_unconfirmed"];
const VALIDATIONS = ["accepted","observe","unknown","invalidated","stale","source_unconfirmed","source_expired","not_observed"];
const OPPORTUNITIES = ["insufficient_evidence","invalidated","awaiting_confirmation","already_extended","space_limited","context_available"];
const PRESSURE_FIELDS = ["aggressiveBuyBtc","aggressiveSellBtc","aggressiveBuyNotionalUsd","aggressiveSellNotionalUsd","netNotionalUsd","imbalance","priceMoveBps","alignedResponseBps","responsePerMillionNet","baselinePercentile","baselineMedianResponse"];
const OPPORTUNITY_FIELDS = ["firstFrozenTarget","currentOpposingTarget","movedSinceFirstSeen","distanceToOpposingZone","distanceToInvalidation","structuralRatio","progressToFrozenZone","costAdjustedDistance"];
function invalid() { throw new Error("trader_context_unavailable"); }
function metric(raw, cutoff) {
  const r = object(raw) ? raw : {};
  const sourceAtMs = time(r.sourceAtMs), receivedAtMs = time(r.receivedAtMs);
  const unit = typeof r.unit === "string" && /^[A-Za-z0-9_/% .-]{1,80}$/.test(r.unit) ? r.unit : "";
  const source = token(r.source,100);
  const valid = r.status === "available" && finite(r.value) && source && sourceAtMs !== null
    && receivedAtMs !== null && sourceAtMs <= receivedAtMs && receivedAtMs <= cutoff;
  return { status: valid ? "available" : choose(r.status,["stale","conflicting","insufficient_samples"],"unavailable"),
    value: valid ? r.value : null, unit, source, sourceAtMs, receivedAtMs, reasonCodes: codes(r.reasonCodes) };
}
const metrics = (raw, fields, at) => Object.fromEntries(fields.map(k => [k,metric(raw?.[k],at)]));
const available = m => m?.status === "available" && finite(m.value);
function venuePricePath(raw,source,at){
  if(!object(raw)||raw.venue!==source.venue||raw.market!==source.market||raw.venue!=="binance"||raw.market!=="perp"||raw.basis!=="last_executed_trade_price"
    ||raw.windowStartAtMs!==source.windowStartAtMs||raw.windowEndAtMs!==source.windowEndAtMs)return null;
  if((raw.returnConvention!=null&&raw.returnConvention!=="simple_bps")
    ||(raw.priceEligibility!=null&&raw.priceEligibility!=="validated_aggtrade_including_zero_normal_quantity"))return null;
  const width=raw.windowEndAtMs-raw.windowStartAtMs,expected=Math.ceil(width/2500);
  const observed=count(raw.observedNativeSlots),coverage=raw.nativeSlotCoverage,maxGap=count(raw.maxNativeGapMs);
  if(width<=0||width>3600000||raw.expectedNativeSlots!==expected||observed===null||observed>expected
    ||!finite(coverage)||coverage<0||coverage>1||Math.abs(coverage-observed/expected)>1e-9||maxGap===null)return null;
  const endpoint=(p,target)=>{
    if(!object(p)||!finite(p.price)||p.price<=0)return null;
    const fields=["transactionAtMs","eventAtMs","receivedAtMs","observedAtMs","sampleCommitWitnessAtMs","activationFenceMs"];
    if(fields.some(k=>!time(p[k]))||p.transactionAtMs>p.receivedAtMs||p.eventAtMs>p.receivedAtMs
      ||p.receivedAtMs-p.transactionAtMs>5000||p.receivedAtMs-p.eventAtMs>5000||p.observedAtMs<p.receivedAtMs
      ||p.observedAtMs-p.receivedAtMs>5000||p.sampleCommitWitnessAtMs<p.observedAtMs
      ||p.activationFenceMs<=p.sampleCommitWitnessAtMs||p.activationFenceMs>at||p.activationFenceMs%5000!==0
      ||p.boundaryDistanceMs!==Math.abs(p.transactionAtMs-target)||p.boundaryDistanceMs>5000)return null;
    return {price:p.price,...Object.fromEntries(fields.map(k=>[k,p[k]])),boundaryDistanceMs:p.boundaryDistanceMs};
  };
  const start=endpoint(raw.start,raw.windowStartAtMs),end=endpoint(raw.end,raw.windowEndAtMs);
  if(!start||!end||start.transactionAtMs>=end.transactionAtMs)return null;
  const response=metric(raw.responseBps,at);
  if(raw.responseBps?.status==="available"&&(response.status!=="available"||response.unit!=="bps"||response.source!=="binance_perp_last_price_basis_not_mid"
    ||response.sourceAtMs!==end.transactionAtMs||response.receivedAtMs<Math.max(start.activationFenceMs,end.activationFenceMs)
    ||Math.abs(response.value-(end.price/start.price-1)*10000)>1e-8||coverage<.95||maxGap>10000))return null;
  return {returnConvention:raw.returnConvention??null,priceEligibility:raw.priceEligibility??null,venue:raw.venue,market:raw.market,basis:raw.basis,windowStartAtMs:raw.windowStartAtMs,windowEndAtMs:raw.windowEndAtMs,
    start,end,nativeSlotCoverage:coverage,observedNativeSlots:observed,expectedNativeSlots:expected,maxNativeGapMs:maxGap,responseBps:response,
    samplingSemantics:"first_observed_trade_per_2500ms_rx_slot_native_slot_coverage"};
}
function structureSampling(raw,windowSec){
  if(!object(raw)||raw.slotMs!==2500||count(windowSec)===null||windowSec<=0
    ||count(raw.observedSamples)===null||count(raw.observedSlots)===null||count(raw.expectedSlots)===null
    ||raw.expectedSlots!==windowSec*1000/2500||raw.observedSlots<=0||raw.observedSlots>raw.expectedSlots
    ||raw.observedSamples<raw.observedSlots||!finite(raw.coverage)||raw.coverage<0||raw.coverage>1
    ||Math.abs(raw.coverage-raw.observedSlots/raw.expectedSlots)>1e-9
    ||count(raw.maxGapMs)===null||raw.maxGapMs>windowSec*1000)return null;
  return {coverage:raw.coverage,observedSamples:raw.observedSamples,observedSlots:raw.observedSlots,
    expectedSlots:raw.expectedSlots,slotMs:2500,maxGapMs:raw.maxGapMs};
}
function receiptOutcome(raw,at){
  if(!object(raw)||raw.ruleVersion!=="trader_context_receipt_path_v1"||![60,300,900].includes(raw.horizonSec)
    ||!time(raw.deliveryAckAtMs)||raw.deliveryAckAtMs>at||raw.horizonEndMs!==raw.deliveryAckAtMs+raw.horizonSec*1000)return null;
  const done=["complete","unknown"].includes(raw.status)&&time(raw.evaluatedAtMs)&&raw.evaluatedAtMs>=raw.horizonEndMs&&raw.evaluatedAtMs<=at;
  const referencePrice=metric(raw.referencePrice,raw.deliveryAckAtMs);
  const quality=available(referencePrice)&&referencePrice.value>0&&referencePrice.unit==="USD"&&referencePrice.source==="monitor_btc_composite_mid"
    &&raw.deliveryAckAtMs-referencePrice.sourceAtMs<=5000&&finite(raw.coverage)&&raw.coverage>=0.95&&raw.coverage<=1
    &&count(raw.maxGapMs)!==null&&raw.maxGapMs<=10000;
  const status=done?(raw.status==="complete"&&!quality?"unknown":raw.status):"pending",direction=choose(raw.direction,DIRECTIONS,"unknown");
  const directional=status==="complete"&&direction!=="unknown";
  const positive=v=>directional&&finite(v)&&v>=0?v:null;
  const last=time(raw.lastObservedSourceAtMs);
  return {deliveryAckAtMs:raw.deliveryAckAtMs,direction,referencePrice,horizonSec:raw.horizonSec,status,lastObservedSourceAtMs:last&&last>raw.deliveryAckAtMs&&last<=raw.horizonEndMs?last:null,
    coverage:finite(raw.coverage)&&raw.coverage>=0&&raw.coverage<=1?raw.coverage:null,maxGapMs:count(raw.maxGapMs),
    mfeUsd:positive(raw.mfeUsd),maeUsd:positive(raw.maeUsd),endChangeUsd:status==="complete"&&finite(raw.endChangeUsd)?raw.endChangeUsd:null,
    favorable500:directional&&typeof raw.favorable500==="boolean"?raw.favorable500:null,adverse500:directional&&typeof raw.adverse500==="boolean"?raw.adverse500:null,
    firstTouch:directional?choose(raw.firstTouch,["favorable","adverse","none","ambiguous"],"unknown"):"unknown"};
}
function projectCase(raw, at) {
  if (!object(raw) || !id(raw.caseId) || !id(raw.sourceEventId) || raw.executionProcessId !== raw.caseId
      || !time(raw.eventAtMs) || !time(raw.sourceKnownAtMs) || raw.eventAtMs > raw.sourceKnownAtMs || raw.sourceKnownAtMs > at
      || !time(raw.firstSeenAtMs) || raw.firstSeenAtMs > at || !time(raw.expiresAtMs)
      || (raw.gradeProcessId != null && (!id(raw.gradeProcessId) || raw.gradeProcessId === raw.executionProcessId))
      || (raw.canonicalGrade != null && (!['S','A','B','C'].includes(raw.canonicalGrade) || !id(raw.gradeProcessId)))) invalid();
  const c = { caseId:raw.caseId,sourceEventId:raw.sourceEventId,executionProcessId:raw.executionProcessId,
    gradeProcessId:raw.gradeProcessId ?? null,canonicalGrade:raw.canonicalGrade ?? null,eventAtMs:raw.eventAtMs,
    sourceKnownAtMs:raw.sourceKnownAtMs,firstSeenAtMs:raw.firstSeenAtMs,firstSeenPrice:metric(raw.firstSeenPrice,raw.firstSeenAtMs),
    behaviorConfirmedAtMs:time(raw.behaviorConfirmedAtMs),confirmationPrice:metric(raw.confirmationPrice,Math.min(time(raw.behaviorConfirmedAtMs) ?? at,at)),
    deliveryAckAtMs:time(raw.deliveryAckAtMs),deliveryReferencePrice:metric(raw.deliveryReferencePrice,Math.min(time(raw.deliveryAckAtMs) ?? at,at)),
    behavior:token(raw.behavior,100),behaviorStage:choose(raw.behaviorStage,STAGES,"unknown"),
    direction:choose(raw.direction,DIRECTIONS,"unknown"),currentPriceValidation:choose(raw.currentPriceValidation,VALIDATIONS,"unknown"),
    expiresAtMs:raw.expiresAtMs,pressure:null,structure:null,opportunity:null,confluence:null,invalidation:null,
    timeline:[],receiptOutcomes:[],messageUpdate:{status:"unavailable",observedAtMs:null,updatedAtMs:null},evaluationSummary:null,missingReasons:codes(raw.missingReasons) };
  if (c.behaviorConfirmedAtMs && (c.behaviorConfirmedAtMs < c.firstSeenAtMs || c.behaviorConfirmedAtMs > at)) c.behaviorConfirmedAtMs = null;
  if (c.deliveryAckAtMs && c.deliveryAckAtMs > at) c.deliveryAckAtMs = null;
  if (object(raw.pressure)) c.pressure = {...metrics(raw.pressure,PRESSURE_FIELDS,at),windowSec:count(raw.pressure.windowSec),
    returnConvention:raw.pressure.returnConvention==="log_bps"?"log_bps":null,
    baselineSamples:count(raw.pressure.baselineSamples),interpretation:token(raw.pressure.interpretation)};
  if (object(raw.structure)) {
    const s = raw.structure;
    c.structure = {currentPrice:metric(s.currentPrice,at),vwap:metric(s.vwap,at),v2BoundaryProven:s.v2BoundaryProven === true,
      priceValidationStatus:choose(s.priceValidationStatus,VALIDATIONS,"unknown"),volumeProfileStatus:"unavailable",missingReasons:codes(s.missingReasons),
      zones:(Array.isArray(s.zones) ? s.zones : []).slice(0,20).filter(z => object(z) && finite(z.lowerUsd) && z.lowerUsd > 0
        && finite(z.upperUsd) && z.upperUsd >= z.lowerUsd && time(z.sourceAtMs) && time(z.knownAtMs) && time(z.frozenAtMs)
        && z.sourceAtMs <= z.knownAtMs && z.knownAtMs <= z.frozenAtMs && z.frozenAtMs <= c.firstSeenAtMs && token(z.source,100))
        .map(z => ({kind:token(z.kind),lowerUsd:z.lowerUsd,upperUsd:z.upperUsd,source:token(z.source,100),sourceAtMs:z.sourceAtMs,
          knownAtMs:z.knownAtMs,frozenAtMs:z.frozenAtMs,windowSec:count(z.windowSec),sampling:structureSampling(z.sampling,z.windowSec)}))};
  }
  if (object(raw.opportunity)) c.opportunity = {...metrics(raw.opportunity,OPPORTUNITY_FIELDS,at),
    state:choose(raw.opportunity.state,OPPORTUNITIES,"insufficient_evidence"),reasonCodes:codes(raw.opportunity.reasonCodes)};
  if (object(raw.invalidation)) c.invalidation = {boundary:metric(raw.invalidation.boundary,at),
    status:choose(raw.invalidation.status,["active","unconfirmed","invalidated","stale"],"unconfirmed"),criteria:codes(raw.invalidation.criteria)};
  if (object(raw.confluence)) {
    const f=raw.confluence;
    c.confluence={status:choose(f.status,["available","conflicting","stale"],"unavailable"),
      ...metrics(f,["oi","funding","liquidationSampleBtc"],at),leadLagStatus:"unknown",coverageSemantics:"observed_sources_not_total_market_coverage",
      supportingEvidence:codes(f.supportingEvidence),contradictingEvidence:codes(f.contradictingEvidence),missingReasons:codes(f.missingReasons),
      oiSources:(Array.isArray(f.oiSources)?f.oiSources:[]).slice(0,12).map(m=>metric(m,at)),
      oiDetails:[],
      fundingSources:(Array.isArray(f.fundingSources)?f.fundingSources:[]).slice(0,12).map(m=>metric(m,at)),
      fundingDetails:(Array.isArray(f.fundingDetails)?f.fundingDetails:[]).slice(0,3).filter(v=>object(v)&&["binance","okx","bybit"].includes(v.venue))
        .map(v=>({venue:v.venue,rate:metric(v.rate,at),intervalHours:metric(v.intervalHours,at),nextFundingTimeMs:time(v.nextFundingTimeMs),kind:"current_observation_settlement_unverified"})),
      sources:(Array.isArray(f.sources)?f.sources:[]).slice(0,12).filter(v=>object(v)&&["binance","okx","bybit"].includes(v.venue)&&["spot","perp"].includes(v.market)
        &&time(v.windowStartAtMs)&&time(v.windowEndAtMs)&&v.windowStartAtMs<v.windowEndAtMs&&v.windowEndAtMs<=v.knownAtMs&&v.knownAtMs<=at)
        .map(v=>{const path=venuePricePath(v.pricePath,v,at);return {venue:v.venue,market:v.market,direction:choose(v.direction,DIRECTIONS,"unknown"),status:choose(v.status,["available","stale","conflicting"],"unavailable"),
          sourceAtMs:time(v.sourceAtMs),knownAtMs:time(v.knownAtMs),netNotionalUsd:finite(v.netNotionalUsd)?v.netNotionalUsd:null,
          windowStartAtMs:v.windowStartAtMs,windowEndAtMs:v.windowEndAtMs,activityCoverage:finite(v.activityCoverage)&&v.activityCoverage>=0&&v.activityCoverage<=1?v.activityCoverage:null,
          pricePath:path,priceResponseBps:v.pricePath?(path?.responseBps??metric(null,at)):metric(v.priceResponseBps,at),reasonCodes:codes(v.reasonCodes)};})};
  }
  if(c.confluence){
    c.confluence.oiDetails=(Array.isArray(raw.confluence.oiDetails)?raw.confluence.oiDetails:[]).slice(0,12).flatMap(d=>{
      if(!object(d)||!["binance","okx","bybit"].includes(d.venue)||d.market!=="perp"
        ||!["windowStartAtMs","windowEndAtMs","startSourceAtMs","endSourceAtMs","startKnownAtMs","endKnownAtMs"].every(k=>time(d[k]))
        ||d.windowStartAtMs>=d.windowEndAtMs||d.windowEndAtMs>at||d.startSourceAtMs>d.windowStartAtMs||d.windowStartAtMs-d.startSourceAtMs>30000
        ||d.endSourceAtMs>d.windowEndAtMs||d.windowEndAtMs-d.endSourceAtMs>30000||d.startSourceAtMs>=d.endSourceAtMs
        ||d.startKnownAtMs<d.startSourceAtMs||d.endKnownAtMs<d.endSourceAtMs||Math.max(d.startKnownAtMs,d.endKnownAtMs)>at
        ||![d.startQuantityBtc,d.endQuantityBtc].every(x=>finite(x)&&x>=0))return [];
      const delta=metric(d.delta,at);
      if(!available(delta)||delta.unit!=="BTC"||delta.source!==`${d.venue}_same_contract_oi_quantity_change`
        ||delta.sourceAtMs!==d.endSourceAtMs||delta.receivedAtMs!==Math.max(d.startKnownAtMs,d.endKnownAtMs)
        ||Math.abs(delta.value-(d.endQuantityBtc-d.startQuantityBtc))>1e-8
        ||!c.confluence.sources.some(s=>s.venue===d.venue&&s.market==="perp"&&s.windowStartAtMs===d.windowStartAtMs&&s.windowEndAtMs===d.windowEndAtMs))return [];
      return [{venue:d.venue,market:"perp",windowStartAtMs:d.windowStartAtMs,windowEndAtMs:d.windowEndAtMs,startSourceAtMs:d.startSourceAtMs,endSourceAtMs:d.endSourceAtMs,
        startKnownAtMs:d.startKnownAtMs,endKnownAtMs:d.endKnownAtMs,startQuantityBtc:d.startQuantityBtc,endQuantityBtc:d.endQuantityBtc,delta}];
    });
  }
  c.timeline=(Array.isArray(raw.timeline)?raw.timeline:[]).slice(-24).filter(t=>object(t)&&time(t.observedAtMs)&&t.observedAtMs>=c.firstSeenAtMs&&t.observedAtMs<=at&&id(t.sourceEventId))
    .map(t=>({observedAtMs:t.observedAtMs,stage:choose(t.stage,STAGES,"unknown"),direction:choose(t.direction,DIRECTIONS,"unknown"),sourceEventId:t.sourceEventId,reasonCodes:codes(t.reasonCodes)}));
  if (object(raw.evaluationSummary)) c.evaluationSummary=Object.fromEntries(["caseCount","messageCount","complete","pending","unknown"].map(k=>[k,count(raw.evaluationSummary[k])]));
  c.receiptOutcomes=(Array.isArray(raw.receiptOutcomes)?raw.receiptOutcomes:[]).slice(0,9).map(o=>receiptOutcome(o,at)).filter(Boolean);
  if(object(raw.messageUpdate)){
    const u=raw.messageUpdate,observed=time(u.observedAtMs),updated=time(u.updatedAtMs);
    let status=choose(u.status,["not_requested","applied","unavailable","update_unknown"],"unavailable");
    if(status!=="not_requested"&&(!observed||observed>at))status="unavailable";
    else if(status==="applied"&&(!updated||updated>at||updated<observed))status="update_unknown";
    c.messageUpdate={status,observedAtMs:observed&&observed<=at?observed:null,updatedAtMs:updated&&updated<=at?updated:null};
  }
  c.behaviorExplanation=projectBehaviorExplanation(raw.behaviorExplanation,c,at);
  return c;
}
export function normalizeTraderContext(data) {
  if (!object(data) || data.version!==VERSION || data.ruleVersion!==VERSION || data.symbol!=="BTC"
      || data.readOnly!==true || data.analysisOnly!==true || data.executionEnabled!==false || data.forecastStatus!=="unvalidated"
      || !STATES.includes(data.dataState) || !time(data.serverTimeMs) || !Array.isArray(data.cases) || data.cases.length>20) invalid();
  const at=time(data.asOfMs), expires=time(data.expiresAtMs), server=time(data.serverTimeMs);
  if (at===null ? data.cases.length>0 || data.dataState==="fresh"
      : data.evidenceCutoffMs!==at || !expires || expires>at+15000 || expires<=at || at>server
        || !time(data.calculatedAtMs) || data.calculatedAtMs<at || !time(data.publishedAtMs) || data.publishedAtMs<data.calculatedAtMs || data.publishedAtMs>server) invalid();
  const s={version:VERSION,ruleVersion:VERSION,symbol:"BTC",readOnly:true,analysisOnly:true,executionEnabled:false,forecastStatus:"unvalidated",
    dataState:data.dataState,serverTimeMs:server,asOfMs:at,evidenceCutoffMs:at,expiresAtMs:expires,
    calculatedAtMs:time(data.calculatedAtMs),publishedAtMs:time(data.publishedAtMs),missingReasons:codes(data.missingReasons),
    cases:at===null?[]:data.cases.map(c=>projectCase(c,at))};
  return expireTraderContext(s,server);
}
export function expireTraderContext(snapshot, serverNow, disconnected=false) {
  const stale=disconnected || snapshot.dataState!=="fresh" || !finite(serverNow) || snapshot.asOfMs===null
    || serverNow<snapshot.asOfMs || serverNow>=snapshot.expiresAtMs || serverNow-snapshot.asOfMs>15000;
  return {...snapshot,dataState:disconnected || (stale&&snapshot.dataState==="fresh")?"stale":snapshot.dataState,
    cases:snapshot.cases.map(c=>{
      const current=c.structure?.currentPrice;
      const priceLive=available(current)&&current.unit==="USD"&&current.source==="monitor_btc_composite_mid"
        &&current.sourceAtMs<=serverNow&&serverNow-current.sourceAtMs<=10000;
      const live=!stale&&c.expiresAtMs>serverNow&&priceLive;
      const direction=live&&c.currentPriceValidation==="accepted"&&["confirmed","strengthened"].includes(c.behaviorStage)?c.direction:"unknown";
      let opportunity=c.opportunity;
      if (opportunity) {
        const geometry=[opportunity.currentOpposingTarget,opportunity.distanceToOpposingZone,opportunity.distanceToInvalidation,opportunity.structuralRatio,opportunity.progressToFrozenZone].every(available);
        let state=opportunity.state;
        if (!live||!geometry) state="insufficient_evidence";
        else if (state==="context_available"&&(direction==="unknown"||!c.structure?.v2BoundaryProven||opportunity.structuralRatio.value<1.5||opportunity.progressToFrozenZone.value>=.6)) state="insufficient_evidence";
        opportunity={...opportunity,state};
        if (!live) opportunity={...opportunity,...Object.fromEntries(OPPORTUNITY_FIELDS.filter(k=>k!=="firstFrozenTarget").map(k=>[k,{...opportunity[k],status:"stale",value:null}]))};
      }
      return {...c,direction,opportunity,behaviorExplanation:retractBehaviorExplanation(c.behaviorExplanation,c,live,serverNow),currentPriceValidation:c.currentPriceValidation==="invalidated"?"invalidated":live?c.currentPriceValidation:"stale",
        structure:!live&&c.structure?{...c.structure,currentPrice:{...current,status:"stale",value:null}}:c.structure,
        invalidation:!live&&c.invalidation?{...c.invalidation,status:c.invalidation.status==="invalidated"?"invalidated":"stale",boundary:{...c.invalidation.boundary,status:"stale",value:null}}:c.invalidation};
    })};
}
export async function fetchTraderContext({signal}={}) {
  const response=await axios.get("/api/contract-whale/trader-context",{params:{symbol:"BTC"},timeout:4000,signal});
  return normalizeTraderContext(response.data);
}
