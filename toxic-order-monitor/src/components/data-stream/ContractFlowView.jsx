import {useEffect,useMemo,useState} from 'react';
import PressureField from '../pressure-field/PressureField.jsx';
import {readStreamContext} from './model.js';
import useStreamContext from './useStreamContext.js';
import {signed} from '../flow-terminal/model.js';
import '../../styles/pressure-field.css';
const EMPTY_EVENTS=[];

export default function ContractFlowView(props){
 if(props.symbol!=='BTC')return <PressureField {...props} events={props.events??EMPTY_EVENTS}/>;
 return <BtcMarketFacts {...props}/>;
}

// Static context only: the BTC desk already provides flow, buckets and CVD.
function BtcMarketFacts({symbol='BTC',context,demo=false,now:fixedNow}){
 const observed=useStreamContext(symbol,context===undefined&&!demo&&fixedNow===undefined);
 const received=context??observed;
 const source=useMemo(()=>({...received,receivedAtMs:received.receivedAtMs??Date.now()}),[received]);
 const [wallNow,setWallNow]=useState(Date.now);
 useEffect(()=>{
  if(fixedNow!==undefined)return undefined;
  const timer=window.setInterval(()=>setWallNow(Date.now()),1000);
  return()=>window.clearInterval(timer);
 },[fixedNow]);
 const metrics=readStreamContext(source,symbol,fixedNow??wallNow);
 const oi=metrics.oi===null?'—':metrics.oi>=1e9?`$${(metrics.oi/1e9).toFixed(2)}B`:metrics.oi>=1e6?`$${(metrics.oi/1e6).toFixed(2)}M`:`$${metrics.oi.toLocaleString('en-US',{maximumFractionDigits:0})}`;
 return <section className="console-panel px-4 py-3" aria-label="BTC 市场背景">
  <div className="flex flex-wrap items-baseline gap-x-8 gap-y-2">
   <h2 className="text-sm font-semibold text-slate-200">市场背景</h2>
   <dl className="flex flex-wrap gap-x-8 gap-y-2 text-sm">
    <div className="flex items-baseline gap-2"><dt className="text-slate-400">聚合资金费率</dt><dd className="font-semibold text-slate-100">{metrics.funding===null?'—':`${signed(metrics.funding*100,4)}%`}<span className="ml-1 text-xs font-normal text-slate-400">/ 8 小时等值</span></dd></div>
    <div className="flex items-baseline gap-2"><dt className="text-slate-400">聚合持仓名义额</dt><dd className="font-semibold text-slate-100">{oi}</dd></div>
   </dl>
  </div>
  <p className="mt-2 text-xs text-slate-400">{metrics.fundingAt?`资费来源 ${new Date(metrics.fundingAt).toLocaleTimeString('zh-CN',{hour12:false})} · ${metrics.sourceCount} 个资费来源 · 观察值非最终结算值`:'暂无有效资费与持仓快照'}</p>
 </section>;
}
