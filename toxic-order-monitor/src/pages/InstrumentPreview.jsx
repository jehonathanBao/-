import { Link } from "react-router-dom";
import { useEffect, useState } from "react";
import Sidebar from "../components/Sidebar.jsx";
import ContractFlowView from "../components/data-stream/ContractFlowView.jsx";
import { pressureSamples, pressureEvents } from "../components/pressure-field/demoData.js";

export default function InstrumentPreview() {
  const [empty, setEmpty] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [cursor, setCursor] = useState(0);
  const [epoch, setEpoch] = useState(0);
  const ended = cursor >= pressureSamples.length - 1;
  useEffect(() => {
    if (!playing || empty || ended) return undefined;
    const timer = window.setInterval(() => {
      if (document.visibilityState !== "hidden") setCursor(previous => Math.min(pressureSamples.length - 1, previous + 1));
    }, 1_500);
    return () => window.clearInterval(timer);
  }, [playing, empty, ended]);
  const sample = pressureSamples[cursor];
  const lineage = { available: true, fresh: true, source: 'observed_tof_formula_v1', provenance: 'calculated_from_observed', observedAtMs: sample.updatedAtMs };
  const demoContext = empty ? {} : {
    inbox: { items: [{ symbol: 'BTC-PERP', tofMetrics: { tofScore: 48.5, vpinProxy: 37.2, bidDepthWithdrawal: 42.7, askDepthWithdrawal: 23.5,
      metricsDirection: 'mixed', lineage, metricLineage: { vpin: lineage, depth: lineage } } }] },
    funding: { enabled: true, symbol: 'BTCUSDT', unit: 'ratio_per_8h', status: 'healthy', sourceAsOfMs: sample.updatedAtMs,
      latest: { close: -.000012, observedAtMs: sample.updatedAtMs, sourceCount: 3, venues: [8.1e9, 3.4e9, 4.2e9].map(oiNotionalUsd => ({ status: 'healthy', oiNotionalUsd, oiTimeMs: sample.updatedAtMs })) } },
  };
  const seek = next => { setCursor(next); setEpoch(value => value + 1); setPlaying(false); };
  return <div className="control-room-shell data-stream-demo-shell">
    <div className="flow-preview-banner"><span><b>交互预览</b> 固定合成样本 · 非实时行情</span><Link to="/contract-whale/btc">返回合约监控 ↗</Link></div>
    <Sidebar runtimeBoundary={null}/>
    <main className="workspace-content data-stream-preview" id="workspace-main">
      <header className="flow-page-heading"><div><p>合约监控 <span>/ BTC 永续</span></p><h1>合约资金观察<span>买卖力量，直接可见</span></h1></div><span className="flow-workspace-label">成交压力 / 事件证据</span></header>
      <div className="flow-preview-playback"><div><b>数据回放</b><span>快照 {cursor + 1} / {pressureSamples.length} · 仅用于验证形态变化</span></div><div><label>回放进度<input type="range" aria-label="演示回放进度" min="0" max={pressureSamples.length - 1} value={cursor} onChange={event => seek(Number(event.target.value))}/></label><button type="button" disabled={empty} onClick={() => { if (ended) { seek(0); setPlaying(true); } else setPlaying(value => !value); }}>{playing && !ended ? "暂停回放" : "播放数据变化"}</button><button type="button" onClick={() => { setEmpty(value => !value); setPlaying(false); setEpoch(value => value + 1); }}>{empty ? "恢复数据" : "查看空状态"}</button></div></div>
      <ContractFlowView key={epoch} trend={empty ? null : sample} events={empty ? [] : pressureEvents.filter(event => event.ts <= sample.updatedAtMs)} symbol="BTC" now={sample.updatedAtMs} demo context={demoContext}/>
      <footer className="flow-workspace-footer"><span>资金行为观察 · 只读</span><span>数据改变形态 · 历史事件独立计量</span></footer>
    </main>
  </div>;
}
