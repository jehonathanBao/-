const finite=Number.isFinite;
const available=m=>m?.status==="available"&&finite(m.value);
export const terminalCase=(c,now)=>["expired","expired_unconfirmed","invalidated","reversed"].includes(c.behaviorStage)||c.expiresAtMs<=now||c.currentPriceValidation==="invalidated";
export function activeObservation(context,now){
  if(context?.dataState!=="fresh"||context.asOfMs>now||now-context.asOfMs>15000)return null;
  const cases=context.cases.filter(c=>!terminalCase(c,now)&&["confirmed","strengthened"].includes(c.behaviorStage)&&c.currentPriceValidation==="accepted"&&["bullish","bearish"].includes(c.direction));
  return new Set(cases.map(c=>c.direction)).size===1?cases[0]:null;
}
export function fundingSummary(c,now){
  return (c?.confluence?.fundingDetails||[]).filter(f=>available(f.rate)&&available(f.intervalHours)&&f.intervalHours.value>0
    &&f.rate.sourceAtMs<=now&&now-f.rate.sourceAtMs<=180000&&f.rate.receivedAtMs<=now&&f.nextFundingTimeMs>now);
}
export function deskReading(desk,context,now,failed=false){
  const flowLive=!failed&&desk?.enabled===true&&desk.asOfMs<=now&&now-desk.asOfMs<=10000&&desk.windows[0].status==="fresh";
  const quoteLive=!failed&&desk?.enabled===true&&desk.quote.status==="fresh"&&desk.quote.sourceAtMs<=now&&now-desk.quote.sourceAtMs<=10000;
  const observation=activeObservation(context,now);
  let label="等待完整观察窗口";
  if(failed)label="连接暂不可用，当前判断已撤销";
  else if(desk&&!desk.enabled)label="监控未启用";
  else if(desk&&now-desk.asOfMs>10000||desk?.windows[0]?.status==="stale")label="成交流已过期，当前方向暂停";
  else if(flowLive){
    const net=desk.windows[0].all.netBtc;
    label=`近 60 秒${net>0?"主动买入占优":net<0?"主动卖出占优":"主动买卖均衡"}`;
    label+=observation?`；${observation.direction==="bullish"?"偏多":"偏空"}行为观察仍有效`:"；行为方向尚未确认";
  }
  return {flowLive,quoteLive,label,observation};
}
const unknown=reason=>({state:"unavailable",label:"开平仓倾向暂不可辨",reason,priceBps:null,flowUsd:null,oiBtc:null});
export function positionScenario(c,now){
  if(!c||terminalCase(c,now)||!["bullish","bearish"].includes(c.direction)||c.currentPriceValidation!=="accepted")return unknown("缺少仍有效的行为与价格观察");
  const sources=c.confluence?.sources||[],details=c.confluence?.oiDetails||[];
  const source=sources.find(s=>s.venue==="binance"&&s.market==="perp"&&s.status==="available"&&available(s.priceResponseBps)
    &&s.priceResponseBps.unit==="bps"&&s.priceResponseBps.source==="binance_perp_last_price_basis_not_mid"
    &&s.priceResponseBps.sourceAtMs===(s.pricePath?s.pricePath.end.transactionAtMs:s.windowEndAtMs)
    &&s.priceResponseBps.receivedAtMs<=now&&finite(s.netNotionalUsd)
    &&available(c.pressure?.netNotionalUsd)&&s.windowEndAtMs===c.pressure.netNotionalUsd.sourceAtMs
    &&s.windowEndAtMs<=now&&now-s.windowEndAtMs<=120000&&s.windowEndAtMs-s.windowStartAtMs===c.pressure?.windowSec*1000);
  if(!source)return unknown("缺少同来源、同窗口的价格响应与主动成交");
  const oi=details.find(d=>d.venue===source.venue&&d.market==="perp"&&d.windowStartAtMs===source.windowStartAtMs&&d.windowEndAtMs===source.windowEndAtMs
    &&available(d.delta)&&d.delta.unit==="BTC"&&d.delta.source===`${d.venue}_same_contract_oi_quantity_change`
    &&d.startSourceAtMs<=d.windowStartAtMs&&d.windowStartAtMs-d.startSourceAtMs<=30000&&d.endSourceAtMs<=d.windowEndAtMs&&d.windowEndAtMs-d.endSourceAtMs<=30000
    &&d.endSourceAtMs>d.startSourceAtMs&&d.startKnownAtMs>=d.startSourceAtMs&&d.endKnownAtMs>=d.endSourceAtMs
    &&Math.max(d.startKnownAtMs,d.endKnownAtMs)<=now&&d.delta.sourceAtMs===d.endSourceAtMs
    &&finite(d.startQuantityBtc)&&d.startQuantityBtc>=0&&finite(d.endQuantityBtc)&&d.endQuantityBtc>=0
    &&Math.abs(d.delta.value-(d.endQuantityBtc-d.startQuantityBtc))<1e-8);
  if(!oi)return unknown("持仓端点缺失、过期或窗口不匹配");
  const px=source.priceResponseBps.value,flow=source.netNotionalUsd,delta=oi.delta.value;
  const fields={priceBps:px,flowUsd:flow,oiBtc:delta};
  if(px===0||flow===0||delta===0)return {...unknown("价格、主动成交或净持仓变化接近零，无法区分情景"),...fields};
  if(Math.sign(px)!==Math.sign(flow))return {state:"conflicting",label:"价格与主动成交分歧",reason:"成交方向未形成同向价格推进，暂不解释开平仓",...fields};
  return {state:"compatible",label:delta>0?(flow>0?"买方推进伴随增仓":"卖方推进伴随增仓"):(flow>0?"买方推进伴随减仓，回补情景相容":"卖方推进伴随减仓，减多情景相容"),
    reason:"公开聚合数据的相容情景；多空同时变化，不能识别具体账户开平仓",...fields};
}
