// Isolated synthetic UI review. No production backend or exchange connection.
import {createServer} from "vite";
import react from "@vitejs/plugin-react";
import {fileURLToPath} from "node:url";
import {deskFixture,inboxFixture} from "../src/tests/fixtures/btcDesk.js";
import {contextFixture,NOW,venuePriceFixture} from "../src/tests/fixtures/traderContext.js";
const root=fileURLToPath(new URL("..",import.meta.url));
function shift(value,offset){
 if(typeof value==="number"&&value>NOW-10000000&&value<NOW+1000000)return value+offset;
 if(Array.isArray(value))return value.map(v=>shift(v,offset));
 if(value&&typeof value==="object")return Object.fromEntries(Object.entries(value).map(([k,v])=>[k,shift(v,offset)]));
 return value;
}
function fixtures(mode){
 const serverNow=Date.now(),now=Math.floor(serverNow/5000)*5000,offset=now-NOW-(mode==="stale"?20000:0);
 const d=deskFixture(),c=contextFixture(),inbox=inboxFixture(),s=venuePriceFixture();c.cases[0].expiresAtMs=NOW+15000;
 for(const key of ["firstSeenPrice","confirmationPrice"])c.cases[0][key].value*=1000;
 for(const key of ["currentPrice","vwap"])c.cases[0].structure[key].value*=1000;
 c.cases[0].invalidation.boundary.value*=1000;
 c.cases[0].confluence.sources=[s];c.cases[0].pressure.netNotionalUsd.sourceAtMs=s.windowEndAtMs;
 c.cases[0].confluence.oiDetails=[{venue:"binance",market:"perp",windowStartAtMs:s.windowStartAtMs,windowEndAtMs:s.windowEndAtMs,startSourceAtMs:s.windowStartAtMs,endSourceAtMs:s.windowEndAtMs,startKnownAtMs:s.windowStartAtMs+10,endKnownAtMs:s.windowEndAtMs+10,startQuantityBtc:100,endQuantityBtc:110,delta:{status:"available",value:10,unit:"BTC",source:"binance_same_contract_oi_quantity_change",sourceAtMs:s.windowEndAtMs,receivedAtMs:s.windowEndAtMs+10,reasonCodes:[]}}];
 if(mode==="stale"){d.quote.status="stale";d.windows.forEach(w=>w.status="stale");d.cvd.status="stale";c.dataState="stale";}
 if(mode==="warming"){d.sessionStartedAtMs=NOW-5000;d.windows.forEach(w=>{w.status="warming_up";w.observedDurationMs=5000;});d.tape=[];d.cvd.startAtMs=NOW-5000;d.cvd.points=[{atMs:NOW-5000,allBtc:0,largeBtc:0},{atMs:NOW,allBtc:10,largeBtc:15}];}
 if(mode==="empty"){d.tape=[];d.windows.forEach(w=>{for(const b of [w.all,...w.buckets])b.buyBtc=b.sellBtc=b.netBtc=0;});d.cvd.points.forEach(p=>p.allBtc=p.largeBtc=0);inbox.items=[];c.cases=[];}
 const result=shift({d,c,inbox},offset);result.d.serverTimeMs=serverNow;result.c.serverTimeMs=serverNow;
 return result;
}
const server=await createServer({root,configFile:false,server:{host:"127.0.0.1",port:4187,strictPort:true},plugins:[react(),{
 name:"isolated-synthetic-desk-review",configureServer(server){server.middlewares.use(async(req,res,next)=>{
  if(req.method!=="GET"){res.statusCode=405;res.end();return;}
  const pathname=new URL(req.url,"http://127.0.0.1").pathname;
  if(pathname.startsWith("/api/")){
   const mode=new URL(req.headers.referer||"http://127.0.0.1").searchParams.get("state")||"fresh";
   res.setHeader("Content-Type","application/json");res.setHeader("Cache-Control","no-store");
   if(mode==="offline"){res.statusCode=503;res.end(JSON.stringify({error:"synthetic_offline"}));return;}
   const f=fixtures(mode),body=pathname.endsWith("btc-desk")?f.d:pathname.includes("signal-inbox")?f.inbox:pathname.endsWith("trader-context")?f.c:{readOnly:true,analysisOnly:true,executionEnabled:false,dataState:"unavailable"};
   res.end(JSON.stringify(body));return;
  }
  if(pathname!=="/"){
   if(req.headers.accept?.includes("text/html")){res.statusCode=404;res.end("Synthetic desk preview is available only at /; no live application is served here.");return;}
   return next();
  }
  const page=new URL(req.url,"http://127.0.0.1");
  if(page.searchParams.get("layout")==="mobile"){
   const mode=["fresh","stale","warming","empty","offline"].includes(page.searchParams.get("state"))?page.searchParams.get("state"):"fresh";
   res.setHeader("Content-Type","text/html; charset=utf-8");res.end(`<!doctype html><html lang="zh-CN"><title>BTC 观察台 · 390px 响应式验收</title><body style="margin:0;background:#d6dfe8"><p style="text-align:center;font:13px system-ui">390px 内嵌视口 · 本地合成回放，非实时行情</p><iframe title="390px 手机布局" style="display:block;width:390px;height:1600px;border:0;margin:auto" src="/?state=${mode}&frame=mobile"></iframe></body></html>`);return;
  }
  const html=`<!doctype html><html lang="zh-CN"><head><meta name="viewport" content="width=device-width,initial-scale=1"/><title>BTC 观察台 · 合成回放验收</title></head><body><p style="margin:0;padding:10px 24px;background:#fcf3e9;color:#875019;font:13px system-ui">本地合成回放 · 非实时行情 · 验收模式：fresh / stale / warming / empty / offline（URL 的 state 参数）</p><main id="root" style="max-width:1380px;margin:24px auto;padding:0 16px"></main><script type="module">import React from 'react';import {createRoot} from 'react-dom/client';import BtcTradingDesk from '/src/components/BtcTradingDesk.jsx';import '/src/styles/silver-console.css';createRoot(document.getElementById('root')).render(React.createElement(BtcTradingDesk));</script></body></html>`;
  try{res.setHeader("Content-Type","text/html; charset=utf-8");res.end(await server.transformIndexHtml(req.url,html));}catch(error){next(error);}
 });}
}]});
await server.listen();server.printUrls();
for(const name of ["SIGINT","SIGTERM"])process.on(name,async()=>{await server.close();process.exit(0);});
