import {useEffect,useRef,useState} from "react";

// Request success cannot renew the source cutoff. Clocks advance even when a
// request hangs, the page was backgrounded, or a response is replayed.
export default function useObservedResource(fetcher){
  const [data,setData]=useState(null),[failed,setFailed]=useState(false),[,tick]=useState(0);
  const dataRef=useRef(null),clockRef=useRef(null);
  useEffect(()=>{
    let active=true,inFlight=false,controller;
    const refresh=async()=>{
      if(!active||inFlight||document.hidden)return;
      inFlight=true;controller=new AbortController();const requested=performance.now();
      try{
        const next=await fetcher({signal:controller.signal});
        if(active&&(!dataRef.current||next.asOfMs===null||dataRef.current.asOfMs===null||next.asOfMs>=dataRef.current.asOfMs)){
          const mono=performance.now(),wall=Date.now(),old=clockRef.current;
          const prior=old?old.server+Math.max(0,mono-old.mono,wall-old.wall):0;
          clockRef.current={server:Math.max(prior,next.serverTimeMs+Math.max(0,mono-requested)),mono,wall};
          dataRef.current=next;setData(next);setFailed(false);
        }
      }catch{if(active)setFailed(true);}finally{inFlight=false;}
    };
    refresh();const poll=setInterval(refresh,5000),timer=setInterval(()=>tick(x=>x+1),1000);
    const resume=()=>{tick(x=>x+1);if(!document.hidden)refresh();};
    document.addEventListener("visibilitychange",resume);
    return()=>{active=false;controller?.abort();clearInterval(poll);clearInterval(timer);document.removeEventListener("visibilitychange",resume);};
  },[fetcher]);
  const a=clockRef.current;
  const now=a?a.server+Math.max(0,performance.now()-a.mono,Date.now()-a.wall):Date.now();
  return {data,failed,now};
}
