import{t as e}from"./rolldown-runtime-B0lUwjiP.js";import{Dt as t,Et as n,Ft as r,It as i,J as a,Tt as o,W as s,et as c,nt as l,rt as u,tt as d}from"./vela-core-CCxVvCi8.js";import{d as f,f as p,g as m,m as h,p as g,t as ee,u as _}from"./vela-core-DEJXEpa2.js";import{c as te,o as ne}from"./vela-core-C6T6qKL3.js";import{$ as re,H as v,U as y,V as b,W as x,at as ie,dt as S,et as C,ft as w,it as T,l as ae,lt as E,nt as oe,rt as se,u as ce,ut as le,vt as D,yt as O}from"./vela-core-J0yOS6I9.js";import{C as k,D as ue,E as de,Q as fe,S as pe,T as me,at as A,ct as he,d as ge,f as _e,it as ve,l as ye,lt as be,ot as xe,u as Se,w as Ce,x as we}from"./vela-core-CuWyTnS6.js";import{H as Te,Y as Ee,Z as De}from"./vela-core-T5-7fj4N.js";import{F as Oe,P as ke}from"./vela-core-B5A2jN4R.js";function Ae(e){let t=new Set,n=e=>{let n=[],r=new Set;for(let i of e)!i||r.has(i)||i!==`actions`&&t.has(i)||(r.add(i),t.add(i),n.push(i));return n};return{left:n(e?.left??Me),right:n(e?.right??Ne)}}function je(e,t){return e.left.includes(t)||e.right.includes(t)}var j,Me,Ne;function M(){return(M=e((()=>{j=[`symbol`,`timeframes`,`style`,`layout`,`indicators`,`actions`,`undo-redo`,`alerts`,`panels`,`screenshot`],Me=[`symbol`,`timeframes`,`style`,`layout`,`indicators`,`actions`,`undo-redo`],Ne=[`actions`,`alerts`,`panels`,`screenshot`]})))()}function Pe(e){return e===``?`MIN`:e===`S`||e===`H`||e===`D`||e===`W`||e===`M`||e===`Y`?e:null}function Fe(e,t){return e===`S`?`${t}S`:`${t*Re[e]}`}function N(e){let t=String(e??``).trim();if(!t)return{valid:!1};let n=/^(\d*)\s*([a-zA-Z]?)$/.exec(t);if(!n)return{valid:!1};let r=n[1]??``,i=Pe((n[2]??``).toUpperCase());if(i===null||r===``&&i===`MIN`)return{valid:!1};let a=r===``?1:parseInt(r,10);if(!Number.isFinite(a)||a<1)return{valid:!1};let o=a*I[i],s=Le[i];return{valid:!0,count:a,unit:i,ms:o,canonical:Fe(i,a),label:`${a} ${s}${a===1?``:`s`}`,short:`${a}${L[i]}`}}function P(e){let t=String(e??``).trim();if(!t)return NaN;let n=/^(\d*)\s*([a-zA-Z]?)$/.exec(t);if(!n)return NaN;let r=Pe((n[2]??``).toUpperCase());if(r===null||(n[1]??``)===``&&r===`MIN`)return NaN;let i=(n[1]??``)===``?1:parseInt(n[1],10);return!Number.isFinite(i)||i<1?NaN:i*I[r]}function Ie(e){let t=new Set,n=[];for(let r of e)t.has(r)||(t.add(r),n.push(r));return n.sort((e,t)=>{let n=P(e),r=P(t),i=Number.isFinite(n),a=Number.isFinite(r);return i&&a&&n!==r?n-r:i===a?0:i?-1:1})}function F(e){let t=N(e);if(!t.valid)return e;let n=t.ms;for(let e of[`Y`,`M`,`W`,`D`,`H`,`MIN`,`S`])if(n%I[e]===0&&n/I[e]>=1)return`${n/I[e]}${L[e]}`;return t.short}var I,Le,L,Re;function R(){return(R=e((()=>{I={S:1e3,MIN:6e4,H:36e5,D:864e5,W:6048e5,M:2592e6,Y:31536e6},Le={S:`second`,MIN:`minute`,H:`hour`,D:`day`,W:`week`,M:`month`,Y:`year`},L={S:`s`,MIN:`m`,H:`h`,D:`D`,W:`W`,M:`M`,Y:`Y`},Re={MIN:1,H:60,D:1440,W:10080,M:43200,Y:525600}})))()}function z(e){return ne(e)?.label??Ve[e]??e}function B(e){let t=`style-${e}`;if(d(t))return t;let n=ne(e)?.icon;if(n)return u(t,n),t}var ze,Be,Ve,He;function Ue(){return(Ue=e((()=>{re(),ie(),be(),w(),D(),te(),fe(),M(),Ee(),R(),_(),ze=`vela-topbar`,Be=`
.vela-widget-topbar {
    display: flex;
    align-items: center;
    gap: var(--vela-space-1);
    padding: var(--vela-space-1) var(--vela-space-2);
    border-bottom: 1px solid var(--vela-border-soft);
    color: var(--vela-fg);
    font-size: var(--vela-font-size-md);
    flex: none;
}
.vela-widget-symbol, .vela-widget-tf, .vela-widget-style, .vela-widget-indicators, .vela-widget-action-left {
    all: unset;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 9px;
    border-radius: 4px;
    cursor: pointer;
    color: var(--vela-fg-muted);
    font-size: 13px;
    font-weight: 550;
    white-space: nowrap;
}
.vela-widget-symbol {
    color: var(--vela-fg-bright);
    font-size: 15px;
    font-weight: 600;
    letter-spacing: 0.3px;
    padding: 0 10px;
    gap: 7px;
}
.vela-widget-tf, .vela-widget-style, .vela-widget-indicators, .vela-widget-action-left {
    color: var(--vela-fg-bright);
}
.vela-widget-symbol:hover, .vela-widget-tf:hover, .vela-widget-style:hover, .vela-widget-indicators:hover, .vela-widget-action-left:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
/* Timeframe cluster: duration-sorted favorite chips, highlight in place, caret
   opening the full dropdown. With no favorites the caret is the merged trigger
   (label + chevron). An unstarred current value sits as an extra chip by the caret. */
.vela-widget-tf-group { display: inline-flex; align-items: center; gap: 2px; }
.vela-widget-tf-chips { display: inline-flex; align-items: center; gap: 2px; }
.vela-widget-tf-chips:empty { display: none; }
.vela-widget-tf[data-current='1'] { background: var(--vela-hover-strong); color: var(--vela-fg-bright); }
.vela-widget-tf-caret {
    all: unset;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 30px;
    border-radius: 4px;
    cursor: pointer;
    color: var(--vela-fg-muted);
}
.vela-widget-tf-caret:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
/* The merged trigger is a plain button (hover feedback only) — the highlight
   background marks the CURRENT chip among favorites, and a lone trigger with a
   permanent highlight would read as stuck-pressed. */
.vela-widget-tf-caret[data-solo='1'] {
    width: auto;
    padding: 0 6px 0 9px;
    gap: 4px;
    color: var(--vela-fg-bright);
    font-size: 13px;
    font-weight: 550;
    white-space: nowrap;
}
.vela-widget-topbar .vela-widget-tf-caret .vela-icon { font-size: 14px; width: 14px; height: 14px; }
.vela-widget-topbar .vela-icon { color: inherit; font-size: 16px; width: 16px; height: 16px; }
/* Width is set in syncHairlines() to exactly one device pixel — a CSS 1px at
   fractional DPR (1.25, 1.5…) straddles two physical pixels and siblings end
   up looking like different thicknesses depending on subpixel placement. */
.vela-sep { height: 22px; margin: 0 2px; flex: none; background: var(--vela-border-strong); }
.vela-alerts-badge {
    position: absolute;
    top: 2px;
    right: 2px;
    min-width: 13px;
    height: 13px;
    padding: 0 3px;
    border-radius: 7px;
    background: var(--vela-accent);
    color: var(--vela-fg-on-fill);
    font-size: 9px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
}
/* The right side of the bar — whatever the composition puts there rides this one
   auto-margin push (the flow-actions host used to carry it; composition can omit it). */
.vela-topbar-right { margin-left: auto; display: inline-flex; align-items: center; gap: var(--vela-space-1); }
.vela-widget-actions { display: inline-flex; gap: var(--vela-space-1); }
/* Left-aligned contributed actions — the primary-chrome cluster after the dropdowns. */
.vela-widget-actions-left { display: inline-flex; align-items: center; gap: var(--vela-space-1); }
/* One PINNED contributed action's slot (a composition entry naming the action's id). */
.vela-widget-action-pin { display: inline-flex; align-items: center; }
/* The side-panel toggles, one per docked panel — a group so the dock can rebuild them
   without disturbing the tools around it. */
.vela-widget-panels { display: inline-flex; align-items: center; gap: var(--vela-space-1); }
.vela-widget-tool {
    all: unset;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 30px;
    border-radius: 4px;
    cursor: pointer;
    color: var(--vela-fg-muted);
    font-size: 14px;
}
.vela-widget-tool:hover:not(:disabled) { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-widget-tool:disabled { opacity: 0.35; cursor: default; }
.vela-widget-tool[data-active='1'] { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-widget-action {
    all: unset;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border-radius: var(--vela-radius-sm);
    cursor: pointer;
    color: var(--vela-fg);
}
.vela-widget-action:hover { background: var(--vela-hover); }
`,Ve={candles:`Candles`,bars:`Bars`,line:`Line`,area:`Area`,baseline:`Baseline`},He=class{el;symbolEl;tfChipsHost;tfCaret;tfFavs;styleButton;layoutButton=null;layoutPicker=null;layoutId=null;tfMenu;styleMenu;tooltips=[];actionsHost;leftActionsHost;leftActionsSep;panelsHost;undoBtn;redoBtn;alertsBtn;panelBtns=new Map;panelTooltips=[];host;alertsBadge;comp;pinned=new Map;flowingOverrides=new Set;actionTooltips=[];warnedIconless=new Set;opts;timeframe;priceStyle;onHairlineSync=()=>{if(this.hairlineRaf)return;let e=this.el.ownerDocument.defaultView;this.hairlineRaf=e?.requestAnimationFrame(()=>{this.hairlineRaf=0,this.syncHairlines()})??0};hairlineRo=null;hairlineRaf=0;constructor(e,t){this.opts=t,this.host=e,this.timeframe=t.timeframe,this.priceStyle=t.priceStyle,this.comp=Ae(t.composition);let n=e=>je(this.comp,e),r=e.ownerDocument;O(ze,Be,r),this.el=r.createElement(`div`),this.el.className=`vela-widget-topbar`,this.symbolEl=r.createElement(`button`),this.symbolEl.className=`vela-widget-symbol`,this.symbolEl.textContent=f(t.symbol).ticker,t.onSymbolClick&&this.symbolEl.addEventListener(`click`,t.onSymbolClick),this.tfFavs=[...t.timeframeFavorites??[]],this.tfChipsHost=r.createElement(`span`),this.tfChipsHost.className=`vela-widget-tf-chips`,this.tfCaret=r.createElement(`button`),this.tfCaret.className=`vela-widget-tf-caret`,this.tfCaret.appendChild(S(`chevron-down`,r)),this.tfCaret.setAttribute(`aria-label`,`Timeframes`);let i=r.createElement(`span`);i.className=`vela-widget-tf-group`,i.append(this.tfChipsHost,this.tfCaret),this.styleButton=r.createElement(`button`),this.styleButton.className=`vela-widget-style`,this.renderStyleButton(r);let a=null;t.onIndicatorsClick&&!A(`indicators`)&&(a=r.createElement(`button`),a.className=`vela-widget-indicators`,a.append(S(`indicators`,r),r.createTextNode(`Indicators`)),a.addEventListener(`click`,t.onIndicatorsClick)),this.actionsHost=r.createElement(`span`),this.actionsHost.className=`vela-widget-actions`,this.leftActionsHost=r.createElement(`span`),this.leftActionsHost.className=`vela-widget-actions-left`,this.panelsHost=r.createElement(`span`),this.panelsHost.className=`vela-widget-panels`;let o=(e,t,n,r)=>this.toolButton(e,t,n,r,this.tooltips);n(`undo-redo`)?(this.undoBtn=o(`vela-widget-undo`,`undo`,`Undo`,t.onUndoClick),this.redoBtn=o(`vela-widget-redo`,`redo`,`Redo`,t.onRedoClick)):(this.undoBtn=r.createElement(`button`),this.redoBtn=r.createElement(`button`)),this.setHistoryState(!1,!1);let s=n(`screenshot`)&&!A(`screenshot`)?o(`vela-widget-screenshot`,`camera`,`Download screenshot`,t.onScreenshotClick):null;this.alertsBtn=n(`alerts`)?o(`vela-widget-alerts`,`bell`,`Alerts`):r.createElement(`button`),this.alertsBtn.style.position=`relative`,t.onAlertsClick&&this.alertsBtn.addEventListener(`click`,()=>t.onAlertsClick(this.alertsBtn)),this.alertsBadge=r.createElement(`span`),this.alertsBadge.className=`vela-alerts-badge`,this.alertsBadge.style.display=`none`,this.alertsBtn.appendChild(this.alertsBadge),t.layout&&n(`layout`)&&(this.layoutId=t.layout.current,this.layoutButton=r.createElement(`button`),this.layoutButton.className=`vela-widget-style`,this.renderLayoutButton(r));let c=()=>{let e=r.createElement(`span`);return e.className=`vela-sep`,e};this.leftActionsSep=c(),this.leftActionsSep.hidden=!0;let l=new Set([`symbol`,`timeframes`,`style`,`layout`,`indicators`]),u=(e,t)=>{let n=r.createElement(`span`);return n.className=`vela-widget-action-pin`,this.pinned.set(e,{host:n,left:t}),[n]},d=(e,n)=>{let r=A(e);return r?!(n?t.composition?.left!=null:t.composition?.right!=null)&&r.order!==void 0?(this.flowingOverrides.add(e),[]):u(e,n):null},p=(e,t)=>{switch(e){case`symbol`:return[this.symbolEl];case`timeframes`:return[i];case`style`:return[this.styleButton];case`layout`:return this.layoutButton?[this.layoutButton]:[];case`indicators`:return d(e,t)??(a?[a]:[]);case`actions`:return t?[this.leftActionsHost,this.leftActionsSep]:[this.actionsHost];case`undo-redo`:return[this.undoBtn,this.redoBtn];case`alerts`:return[this.alertsBtn];case`panels`:return[this.panelsHost];case`screenshot`:return d(e,t)??(s?[s]:[]);default:return u(e,t)}},m=(e,t)=>{let n=[];for(let[r,i]of e.entries()){let a=p(i,t);a.length!==0&&(n.push(...a),l.has(i)&&r<e.length-1&&n.push(c()))}return n},h=r.createElement(`span`);if(h.className=`vela-topbar-right`,h.append(...m(this.comp.right,!1)),this.el.append(...m(this.comp.left,!0),h),e.appendChild(this.el),this.renderTfChips(),this.onHairlineSync(),this.hairlineRo=new ResizeObserver(this.onHairlineSync),this.hairlineRo.observe(this.el),r.defaultView?.addEventListener(`resize`,this.onHairlineSync),this.renderActions(),this.tooltips.push(new T(this.tfCaret,{content:`Timeframe`,triggerId:`vela-topbar-tf`,host:e})),this.tooltips.push(new T(this.styleButton,{content:`Chart style`,triggerId:`vela-topbar-style`,host:e})),this.layoutButton&&t.layout){this.tooltips.push(new T(this.layoutButton,{content:`Layout`,triggerId:`vela-topbar-layout`,host:e}));let n=t.layout;this.layoutPicker=new he({trigger:this.layoutButton,host:e,shape:()=>n.shape(),presets:()=>n.presets().map(e=>({...e,checked:e.id===this.layoutId})),onSelectGrid:(e,t)=>n.onSelectGrid(e,t),onSelectPreset:e=>n.onSelectPreset(e),syncs:()=>n.syncs(),onToggleSync:e=>n.onToggleSync(e)})}this.tfMenu=new C({trigger:this.tfCaret,triggerId:`vela-topbar-tf`,host:e,items:this.tfItems(),onSelect:e=>t.onTimeframe(e),onFavorite:(e,n)=>t.onTimeframeFavorite?.(e,n),minWidth:`84px`}),this.styleMenu=new C({trigger:this.styleButton,triggerId:`vela-topbar-style`,host:e,items:this.styleItems(),onSelect:e=>t.onPriceStyle(e),iconBadges:!0})}setSymbol(e){this.symbolEl.textContent=f(e).ticker}setTimeframe(e){this.timeframe=e,this.tfMenu.setItems(this.tfItems()),this.renderTfChips()}setTimeframeFavorites(e){this.tfFavs=[...e],this.renderTfChips(),this.tfMenu.setItems(this.tfItems())}renderTfChips(){let e=this.el.ownerDocument;this.tfChipsHost.replaceChildren();let t=this.opts.onTimeframeFavorite===void 0?[]:Ie(this.tfFavs),n=t.includes(this.timeframe)||t.length===0?t:[...t,this.timeframe];for(let t of n){let n=e.createElement(`button`);n.className=`vela-widget-tf`;let r=F(t);n.textContent=r,t===this.timeframe?(n.dataset.current=`1`,n.setAttribute(`aria-current`,`true`)):(n.setAttribute(`aria-label`,`Switch timeframe to ${r}`),n.addEventListener(`click`,()=>this.opts.onTimeframe(t))),this.tfChipsHost.appendChild(n)}this.tfCaret.replaceChildren(),t.length===0?(this.tfCaret.dataset.solo=`1`,this.tfCaret.append(e.createTextNode(F(this.timeframe)),S(`chevron-down`,e)),this.tfCaret.setAttribute(`aria-label`,`Timeframe — ${F(this.timeframe)}`)):(delete this.tfCaret.dataset.solo,this.tfCaret.appendChild(S(`chevron-down`,e)),this.tfCaret.setAttribute(`aria-label`,`Timeframes`)),this.onHairlineSync()}setPriceStyle(e){this.priceStyle=e,this.renderStyleButton(this.styleButton.ownerDocument),this.styleMenu.setItems(this.styleItems())}setLayout(e){this.layoutButton&&(this.layoutId=e,this.renderLayoutButton(this.layoutButton.ownerDocument),this.layoutPicker?.refresh())}renderLayoutButton(e){if(!this.layoutButton)return;this.layoutButton.replaceChildren();let t=this.opts.layout?.glyph?.();if(t||d(`layout`)){let n=S(`layout`,e);t&&(n.innerHTML=t),this.layoutButton.appendChild(n)}else this.layoutButton.appendChild(e.createTextNode(this.layoutId??``));this.layoutButton.setAttribute(`aria-label`,`Layout — ${this.layoutId??``}`)}renderStyleButton(e){this.styleButton.replaceChildren();let t=B(this.priceStyle);t?this.styleButton.appendChild(S(t,e)):this.styleButton.appendChild(e.createTextNode(z(this.priceStyle))),this.styleButton.setAttribute(`aria-label`,`Chart style — ${z(this.priceStyle)}`)}renderActions(){let e=this.opts.getContext?.();this.actionsHost.replaceChildren(),this.leftActionsHost.replaceChildren();for(let e of this.pinned.values())e.host.replaceChildren();for(let e of this.actionTooltips)e.destroy();this.actionTooltips=[];let t=this.actionsHost.ownerDocument,n=this.comp.left.includes(`actions`),r=this.comp.right.includes(`actions`),i=new Set(j);for(let a of xe(`topbar`,e)){let e=this.pinned.get(a.id);if(!e&&i.has(a.id)&&!this.flowingOverrides.has(a.id))continue;let o=e?e.left:a.align===`left`;if(!e&&!(o?n:r))continue;let s=a.iconOnly===!0&&!!a.icon;a.iconOnly===!0&&!a.icon&&!this.warnedIconless.has(a.id)&&(this.warnedIconless.add(a.id),console.warn(`[vela] widget action "${a.id}": iconOnly needs an \`icon\` — rendering the label instead.`));let c=t.createElement(`button`);c.className=o?`vela-widget-action-left`:s?`vela-widget-tool`:`vela-widget-action`,a.icon&&c.appendChild(S(a.icon,t)),s?(c.setAttribute(`aria-label`,a.label),this.actionTooltips.push(new T(c,{content:a.label,triggerId:`vela-action-${a.id}`,host:this.host}))):c.appendChild(t.createTextNode(a.label)),c.addEventListener(`click`,()=>{let e=this.opts.getContext?.();e&&a.run(e)}),(e?e.host:o?this.leftActionsHost:this.actionsHost).appendChild(c)}this.leftActionsSep.hidden=this.leftActionsHost.childElementCount===0,this.onHairlineSync()}setIndicatorCount(e){}setHistoryState(e,t){this.undoBtn.disabled=!e,this.redoBtn.disabled=!t}setAlertCount(e){this.alertsBadge.textContent=e>9?`9+`:String(e),this.alertsBadge.style.display=e>0?``:`none`}setPanelButtons(e,t){for(let e of this.panelTooltips)e.destroy();this.panelTooltips=[],this.panelBtns.clear(),this.panelsHost.replaceChildren();for(let n of e){let e=this.toolButton(`vela-widget-panel-${n.id}`,n.icon,n.title,()=>t(n.id),this.panelTooltips);this.panelBtns.set(n.id,e),this.panelsHost.appendChild(e)}}setPanelActive(e,t){let n=this.panelBtns.get(e);n&&(n.dataset.active=t?`1`:``)}destroy(){this.hairlineRo?.disconnect();let e=this.el.ownerDocument.defaultView;e?.removeEventListener(`resize`,this.onHairlineSync),this.hairlineRaf&&e?.cancelAnimationFrame(this.hairlineRaf),this.tfMenu.destroy(),this.styleMenu.destroy(),this.layoutPicker?.destroy();for(let e of[...this.tooltips,...this.panelTooltips,...this.actionTooltips])e.destroy();this.el.remove()}toolButton(e,t,n,r,i){let a=this.el.ownerDocument,o=a.createElement(`button`);return o.className=`vela-widget-tool ${e}`,o.appendChild(S(t,a)),o.setAttribute(`aria-label`,n),i.push(new T(o,{content:n,triggerId:`vela-tool-${e}`,host:this.host})),r&&o.addEventListener(`click`,r),o}syncHairlines(){let e=this.el.ownerDocument.defaultView;if(!e)return;let t=e.devicePixelRatio||1;for(let e of this.el.querySelectorAll(`.vela-sep`)){e.style.width=`${1/t}px`,e.style.transform=``;let n=e.getBoundingClientRect().left,r=Math.round(n*t)/t-n;r&&(e.style.transform=`translateX(${r}px)`)}}tfItems(){let e=this.opts.onTimeframeFavorite!==void 0;return this.opts.timeframes.map(t=>({id:t,label:F(t),checked:t===this.timeframe,...e?{favorite:this.tfFavs.includes(t)}:{}}))}styleItems(){return De().map((e,t)=>({id:e,label:z(e),icon:B(e),checked:e===this.priceStyle,separatorBefore:t===Te.length}))}}})))()}function We(e){return(e||`?`).replace(/[^A-Za-z0-9]/g,``).slice(0,2).toUpperCase()||`?`}function V(e,t,n,i,a){let o=e.createElement(`span`);o.className=i;let s=()=>{o.replaceChildren(),o.style.background=r(n),o.textContent=We(t||n)};if(!a||H.has(a))return s(),o;let c=e.createElement(`img`);return c.alt=``,c.crossOrigin=`anonymous`,c.src=a,c.style.cssText=`width:100%;height:100%;border-radius:50%;display:block;object-fit:cover;`,c.addEventListener(`error`,()=>{H.add(a),s()},{once:!0}),o.appendChild(c),o}var H;function U(){return(U=e((()=>{i(),H=new Set})))()}function Ge(e,t=200,n=640){let r=Number.isFinite(t)&&t>0?t:200,i=Number.isFinite(n)?Math.max(n,r):1/0;return Number.isFinite(e)?Math.round(Math.min(Math.max(e,r),i)):r}var Ke,qe,Je;function Ye(){return(Ye=e((()=>{D(),w(),le(),se(),Ke=`vela-widget-sidepanel`,qe=`
.vela-panel[hidden] { display: none !important; }
.vela-panel {
    position: relative;
    width: var(--vela-panel-w, 280px);
    flex: none;
    border-left: 1px solid var(--vela-border);
    display: flex;
    flex-direction: column;
    color: var(--vela-fg);
    font-size: 13px;
    box-sizing: border-box;
    background: var(--vela-bg);
}
.vela-panel-header {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 8px 10px 14px;
    border-bottom: 1px solid var(--vela-border);
    font-size: 14px;
    font-weight: 600;
    color: var(--vela-fg-bright);
}
.vela-panel-title { flex: none; }
.vela-panel-title:empty { display: none; }
/* The contributed slot claims the space between title and close; its children lay out
   inline and the close button stays pinned right. */
.vela-panel-header-slot { flex: 1 1 auto; min-width: 0; display: flex; align-items: center; gap: 6px; }
.vela-panel-close {
    all: unset;
    cursor: pointer;
    width: 26px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    color: var(--vela-fg-muted);
    font-size: 16px;
}
.vela-panel-close .vela-icon { width: 16px; height: 16px; }
.vela-panel-close:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
/* The pin: same footprint as the close button it sits beside; filled + bright once pinned. */
.vela-panel-pin {
    all: unset;
    cursor: pointer;
    width: 26px;
    height: 26px;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    color: var(--vela-fg-muted);
}
.vela-panel-pin .vela-icon { width: 15px; height: 15px; }
.vela-panel-pin:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-panel-pin[data-on='1'] { color: var(--vela-fg-bright); }
.vela-panel-max {
    all: unset;
    cursor: pointer;
    width: 26px;
    height: 26px;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    color: var(--vela-fg-muted);
}
.vela-panel-max .vela-icon { width: 15px; height: 15px; }
.vela-panel-max:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
/* MAXIMIZED: the panel covers the whole dock host — every chart of the shell — whatever
   its placement; the width handle and the pin have nothing to do meanwhile. */
.vela-panel[data-maximized] {
    position: absolute;
    inset: 0;
    width: auto;
    max-width: none;
    z-index: 26;
    border-left: none;
}
.vela-panel[data-maximized] .vela-panel-resizer,
.vela-panel[data-maximized] .vela-panel-pin { display: none; }
.vela-panel-body { flex: 1; overflow: auto; padding: 8px; }
.vela-panel-body::-webkit-scrollbar { width: 8px; }
.vela-panel-body::-webkit-scrollbar-thumb { background: var(--vela-scroll); border-radius: 4px; border: 2px solid transparent; background-clip: padding-box; }
/* Straddles the panel's inner border so the whole seam is grabbable; it paints only under the
   pointer — a permanently visible bar would read as a second border. */
.vela-panel-resizer {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -3px;
    width: 7px;
    cursor: col-resize;
    touch-action: none;
    z-index: 1;
}
.vela-panel-resizer::after {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 3px;
    width: 1px;
    background: transparent;
}
/* The same hover ink as the workspace grid splitters and the canvas pane separators, so
   every draggable seam in the shell reads as one family. */
.vela-panel-resizer:hover::after,
.vela-panel-resizer[data-dragging]::after { background: var(--vela-separator-hover-line); }
/* An OVERLAY panel floats over the chart's right edge instead of taking a column: the
   chart keeps its width and layout (the dock host is position:relative — the anchoring the
   mobile rule below relies on too). Same z-order as that mobile overlay, above the chart's
   own DOM overlays; the shadow separates it from the plot it covers. */
.vela-panel[data-overlay] {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    max-width: 100%;
    z-index: 25;
    box-shadow: var(--vela-shadow);
}
/* Mobile: a 280px column would crush a phone-width chart — the panel overlays the
   chart area instead (its flex parent is position:relative), full-bleed, closed by
   the same header ✕. Width dragging is a pointer affordance; off on mobile. */
[data-layout='mobile'] .vela-panel {
    position: absolute;
    inset: 0;
    width: auto;
    z-index: 25;
    border-left: none;
}
[data-layout='mobile'] .vela-panel-resizer { display: none; }
[data-layout='mobile'] .vela-panel-max { display: none; }
`,Je=class{el;onOpenChange=null;onWidthChange=null;onPlacementChange=null;body;heading;slot;declaredWidth;minWidth;maxWidth;widthPx;floatable;overlayOn;pin=null;maxButton=null;maximizedOn=!1;closing=!1;isOpen=!1;exit=null;constructor(e,t,n,r={}){let i=e.ownerDocument;O(Ke,qe,i),this.minWidth=r.resizable?r.minWidth??200:1,this.maxWidth=r.resizable?r.maxWidth??640:1/0,this.declaredWidth=Ge(r.width??280,this.minWidth,this.maxWidth),this.widthPx=this.declaredWidth,this.el=i.createElement(`div`),this.el.className=`vela-panel ${n}`,this.el.hidden=!0,this.floatable=r.overlay===!0,this.overlayOn=this.floatable,this.overlayOn&&(this.el.dataset.overlay=`1`),this.el.style.setProperty(`--vela-panel-w`,`${this.widthPx}px`);let a=i.createElement(`div`);a.className=`vela-panel-header`,this.heading=i.createElement(`span`),this.heading.className=`vela-panel-title`,this.heading.textContent=t,this.slot=i.createElement(`div`),this.slot.className=`vela-panel-header-slot`;let o=i.createElement(`button`);o.className=`vela-panel-close`,o.appendChild(S(`close`,i)),o.title=`Close`,o.addEventListener(`click`,()=>this.toggle(!1)),this.floatable&&(this.pin=i.createElement(`button`),this.pin.className=`vela-panel-pin`,this.pin.addEventListener(`click`,()=>{this.setOverlay(!this.overlayOn),this.onPlacementChange?.(this.overlayOn)}),this.refreshPin()),r.maximizable&&(this.maxButton=i.createElement(`button`),this.maxButton.className=`vela-panel-max`,this.maxButton.addEventListener(`click`,()=>this.setMaximized(!this.maximizedOn)),this.refreshMaxButton()),a.append(this.heading,this.slot,...this.pin?[this.pin]:[],...this.maxButton?[this.maxButton]:[],o),this.body=i.createElement(`div`),this.body.className=`vela-panel-body`,this.el.append(a,this.body),r.resizable&&this.mountResizer(i),e.appendChild(this.el)}get open(){return this.isOpen}toggle(e=!this.isOpen,t=!1){if(e===this.isOpen)!e&&t&&this.exit?.finish();else if(e||!this.closing){if(e||(this.closing=!0,E(this.el,!1,`panel`),this.closing=!1),this.isOpen=e,e)this.exit&&(this.exit.cancel(),this.exit=null,this.setMaximized(!1)),this.el.hidden=!1;else{let e=()=>{this.exit=null,this.el.hidden=!0,this.setMaximized(!1)};t?e():this.exit=oe(this.el,e)}this.onOpenChange?.(e),e&&this.isOpen&&E(this.el,!0,`panel`)}}get maximized(){return this.maximizedOn}setMaximized(e){this.maxButton&&e!==this.maximizedOn&&(this.maximizedOn=e,e?this.el.dataset.maximized=`1`:delete this.el.dataset.maximized,this.refreshMaxButton())}refreshMaxButton(){if(!this.maxButton)return;let e=this.maxButton.ownerDocument;this.maxButton.replaceChildren(S(this.maximizedOn?`restore`:`maximize`,e)),this.maxButton.title=this.maximizedOn?`Restore`:`Maximize`,this.maxButton.setAttribute(`aria-label`,this.maxButton.title),this.maxButton.setAttribute(`aria-pressed`,this.maximizedOn?`true`:`false`)}get content(){return this.body}get headerSlot(){return this.slot}setTitle(e){this.heading.textContent=e}get width(){return this.widthPx}setWidth(e){let t=Ge(e,this.minWidth,this.maxWidth);t!==this.widthPx&&(this.widthPx=t,this.el.style.setProperty(`--vela-panel-w`,`${t}px`))}get overlay(){return this.overlayOn}setOverlay(e){this.floatable&&e!==this.overlayOn&&(this.overlayOn=e,e?this.el.dataset.overlay=`1`:delete this.el.dataset.overlay,this.refreshPin())}refreshPin(){if(!this.pin)return;let e=!this.overlayOn,t=this.pin.ownerDocument;this.pin.replaceChildren(S(e?`pin-filled`:`pin`,t)),this.pin.dataset.on=e?`1`:`0`,this.pin.title=e?`Unpin — float over the chart`:`Pin beside the chart`,this.pin.setAttribute(`aria-label`,this.pin.title),this.pin.setAttribute(`aria-pressed`,e?`true`:`false`)}destroy(){this.open&&E(this.el,!1,`panel`),this.exit?.finish(),this.el.remove()}mountResizer(e){let t=e.createElement(`div`);t.className=`vela-panel-resizer`,t.setAttribute(`role`,`separator`),t.setAttribute(`aria-orientation`,`vertical`);let n=0,r=0,i=!1,a=e=>{i&&(i=!1,delete t.dataset.dragging,t.releasePointerCapture(e.pointerId),this.widthPx!==r&&this.onWidthChange?.(this.widthPx))};t.addEventListener(`pointerdown`,e=>{e.button===0&&(i=!0,n=e.clientX,r=this.widthPx,t.dataset.dragging=`1`,t.setPointerCapture(e.pointerId),e.preventDefault())}),t.addEventListener(`pointermove`,e=>{i&&(this.setWidth(r+(n-e.clientX)),e.preventDefault())}),t.addEventListener(`pointerup`,a),t.addEventListener(`pointercancel`,a),t.addEventListener(`dblclick`,()=>{let e=this.widthPx;this.setWidth(this.declaredWidth),this.widthPx!==e&&this.onWidthChange?.(this.widthPx)}),this.el.appendChild(t)}}})))()}function Xe(e){let t=new Set,n=[];for(let r of e){let e=`${(r.prefix??r.provider??``).toLowerCase()}:${r.ticker.toUpperCase()}`;t.has(e)||(t.add(e),n.push(r))}return n}function Ze(e){let t=new Set,n=[];for(let r of e)m(r)?(t.add(g(r)),n.push(r)):(r.group==null||!t.has(g(r)))&&n.push(r);return n}function Qe(e,t){let n=e.match(/^\s*([^\s:]+)\s*[:\s]\s*(.*)$/);if(n){let e=n[1].toLowerCase(),r=t.includes(e)?e:$e(t.filter(t=>t.startsWith(e)));if(r)return{scope:r,term:n[2].trim()}}return{scope:null,term:e.trim()}}function $e(e){return e.length===1?e[0]:null}function et(e,t,n=100,r=W){let{scope:i,term:a}=Qe(t,[...new Set(e.flatMap(e=>[G(e)?.toLowerCase(),e.provider?.toLowerCase()]).filter(e=>!!e))]),o=i?e.filter(e=>G(e)?.toLowerCase()===i||e.provider?.toLowerCase()===i):e,s=a.toUpperCase();if(!s){if(i)return[...o].sort((e,t)=>e.ticker.localeCompare(t.ticker)).slice(0,n);if(r===!1)return o.slice(0,n);let e=new Map(o.map(e=>[e.ticker.toUpperCase(),e])),t=r.map(t=>e.get(t)).filter(e=>e!==void 0),a=o.filter(e=>!r.includes(e.ticker.toUpperCase()));return[...t,...a].slice(0,n)}let c=a.toLowerCase(),l=[],u=[],d=[],f=[];for(let e of o){let t=e.ticker.toUpperCase();if(t.startsWith(s)?l.push(e):t.includes(s)?u.push(e):(e.description??``).toUpperCase().includes(s)?d.push(e):!i&&(G(e)?.toLowerCase().includes(c)||e.provider?.toLowerCase().includes(c))&&f.push(e),l.length>=n)break}return[...l,...u,...d,...f].slice(0,n)}var W,G,tt,nt,K,rt;function it(){return(it=e((()=>{y(),D(),w(),U(),fe(),W=[`BTCUSDT`,`ETHUSDT`,`SOLUSDT`,`BNBUSDT`,`XRPUSDT`,`DOGEUSDT`,`ADAUSDT`,`LINKUSDT`],G=e=>e.prefix??e.provider,tt=`vela-widget-symbolpicker`,nt=`
/* The dialog body is flush (a flex column): search + market tabs are a fixed head
   and the result list is the ONLY scroller, in both layouts. A sticky head over a
   scrolling padded body is not an option — browsers pin sticky boxes to the
   scroller's content box, so the head lands one padding below the top and covers
   the first row. */
.vela-sp-head { flex: none; padding: var(--vela-space-4) var(--vela-space-4) 0; }
.vela-sp-searchrow {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border);
    border-radius: 8px;
}
.vela-sp-searchrow:focus-within { border-color: var(--vela-border-strong); }
.vela-sp-searchrow .vela-icon { color: var(--vela-fg-muted); }
.vela-sp-input {
    flex: 1;
    background: transparent;
    color: var(--vela-fg);
    border: none;
    font-size: 14px;
    outline: none;
    text-transform: uppercase;
}
.vela-sp-input::placeholder { text-transform: none; }
.vela-sp-tabs { display: flex; gap: 14px; margin: 12px 2px 0; border-bottom: 1px solid var(--vela-border); padding-bottom: 8px; }
/* Mobile (fullscreen dialog): the asset-class strip scrolls sideways instead of
   overflowing the body, and the result list stops capping itself — it fills the
   rest of the screen. The bottom inset (+ safe area) is the kit's: every mobile
   dialog body carries it, flush or not, so the list adds none of its own. */
[data-layout='mobile'] .vela-sp-tabs { overflow-x: auto; scrollbar-width: none; gap: 6px; }
[data-layout='mobile'] .vela-sp-tabs::-webkit-scrollbar { display: none; }
[data-layout='mobile'] .vela-sp-tab { flex: none; padding: 7px 10px; }
[data-layout='mobile'] .vela-sp-list { flex: 1 1 auto; max-height: none; margin-bottom: 0; }
.vela-sp-tab {
    all: unset;
    padding: 3px 10px;
    border-radius: 5px;
    cursor: pointer;
    color: var(--vela-fg-muted);
    font-size: 13px;
    font-weight: 600;
}
.vela-sp-tab:hover { color: var(--vela-fg); }
.vela-sp-tab[data-active] { background: var(--vela-selected-bg); color: var(--vela-selected-fg); }
.vela-sp-list {
    min-height: 0;
    margin: var(--vela-space-2) var(--vela-space-4) var(--vela-space-4);
    max-height: 46vh;
    overflow: auto;
}
.vela-sp-list::-webkit-scrollbar { width: 8px; }
.vela-sp-list::-webkit-scrollbar-thumb {
    background: var(--vela-scroll);
    border-radius: 4px;
    border: 2px solid transparent;
    background-clip: padding-box;
}
.vela-sp-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 7px 10px;
    border-radius: 8px;
    cursor: pointer;
}
.vela-sp-row:hover, .vela-sp-row[data-highlighted] { background: var(--vela-hover); }
.vela-sp-avatar {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--vela-fg-on-fill);
    font-size: var(--vela-font-size-md);
    font-weight: 700;
}
.vela-sp-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.vela-sp-ticker { font-weight: 700; color: var(--vela-fg-bright); font-size: 14px; text-transform: uppercase; }
.vela-sp-desc { color: var(--vela-fg-muted); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-sp-badge {
    flex: none;
    padding: 2px 8px;
    border-radius: 4px;
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border);
    color: var(--vela-fg-muted);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
}
/* Provider brand marks — fixed by the venue, deliberately outside the theme palette. */
.vela-sp-badge[data-p='binance'] { color: #f0b90b; } /* palette-exempt: venue brand mark */
.vela-sp-badge[data-p='hyperliquid'] { color: #50d2c1; } /* palette-exempt: venue brand mark */
.vela-sp-empty { padding: var(--vela-space-3); color: var(--vela-fg-muted); text-align: center; }
/* Grouped listings (futures roots): the chevron unfolds members inline, indented. */
.vela-sp-expander {
    all: unset;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 5px;
    cursor: pointer;
    color: var(--vela-fg-muted);
}
.vela-sp-expander:hover { background: var(--vela-surface-elev); color: var(--vela-fg); }
.vela-sp-row[data-member] { padding-left: 34px; }
`,K=100,rt=class{opts;dialog;input;list;source=()=>[];rows=[];highlighted=0;seed=``;activeTab=`All`;tabs;visible=K;exhausted=!1;expanded=new Set;ranked=null;ranking=!1;constructor(e){this.opts=e;let t=(e.host??document.body).ownerDocument;O(tt,nt,t),this.input=t.createElement(`input`),this.input.className=`vela-sp-input`,this.input.placeholder=`Search symbol…`,this.input.setAttribute(`spellcheck`,`false`);let n=t.createElement(`div`);n.className=`vela-sp-searchrow`,n.append(S(`search`,t),this.input),this.tabs=t.createElement(`div`),this.tabs.className=`vela-sp-tabs`;let r=t.createElement(`div`);r.className=`vela-sp-head`;for(let e of[`All`,`Stocks`,`ETFs`,`Crypto`,`Futures`,`Forex`,`Commodities`]){let n=t.createElement(`button`);n.className=`vela-sp-tab`,n.textContent=e,e===this.activeTab&&(n.dataset.active=`1`),n.addEventListener(`click`,()=>{this.activeTab=e;for(let e of this.tabs.children)delete e.dataset.active;n.dataset.active=`1`,this.refresh()}),this.tabs.appendChild(n)}r.append(n,this.tabs),this.list=t.createElement(`div`),this.list.className=`vela-sp-list`,this.list.addEventListener(`scroll`,()=>{this.exhausted||this.list.scrollTop+this.list.clientHeight<this.list.scrollHeight-200||(this.visible+=K,this.grow())}),this.dialog=new x({title:`Symbol Search`,host:e.host,closeOnInteractOutside:!0,flush:!0,content:e=>e.append(r,this.list),onOpenChange:t=>{t?(this.input.value=this.seed.toUpperCase(),this.seed=``,this.refresh(),setTimeout(()=>{this.input.focus(),this.input.setSelectionRange(this.input.value.length,this.input.value.length)},0)):this.input.blur(),e.onOpenChange?.(t)}}),this.input.addEventListener(`input`,()=>{let e=this.input.value.toUpperCase();if(this.input.value!==e){let t=this.input.selectionStart,n=this.input.selectionEnd;this.input.value=e,t!=null&&n!=null&&this.input.setSelectionRange(t,n)}this.refresh()}),this.input.addEventListener(`keydown`,e=>{if(e.key===`ArrowDown`)this.moveHighlight(1);else if(e.key===`ArrowUp`)this.moveHighlight(-1);else if(e.key===`Enter`){let e=this.rows[this.highlighted];e&&this.pick(e);return}else return;e.preventDefault()}),this.list.addEventListener(`click`,e=>{let t=e.target,n=t.closest(`.vela-sp-row`);if(!n)return;let r=this.rows[Number(n.dataset.i)];r&&(t.closest(`.vela-sp-expander`)?this.toggleExpand(r):this.pick(r))})}setSource(e){this.source=e}open(e=``){this.seed=e,this.dialog.show()}get isOpen(){return this.dialog.open}type(e){this.isOpen?(this.input.value=(this.input.value+e).toUpperCase(),this.refresh()):this.open(e)}close(){this.dialog.hide()}destroy(){this.dialog.destroy()}pick(e){let t=m(e)?p(this.pool(),e)??e:e;this.select(t.ticker,t.prefix??t.provider,this.opts.onSelect)}toggleExpand(e){let t=g(e);this.expanded.delete(t)||this.expanded.add(t);let n=this.list.scrollTop,r=this.rows[this.highlighted];this.rows=this.computeRows(),this.list.replaceChildren(),this.rows.forEach((e,t)=>this.list.appendChild(this.rowEl(e,t)));let i=r?this.rows.indexOf(r):-1;this.highlighted=i>=0?i:Math.min(this.highlighted,Math.max(0,this.rows.length-1)),this.renderHighlight(),this.list.scrollTop=n}select(e,t,n){this.close(),n(t?`${t}:${e}`:e)}moveHighlight(e){this.rows.length&&(this.highlighted=Math.min(this.rows.length-1,Math.max(0,this.highlighted+e)),this.renderHighlight())}renderHighlight(){[...this.list.children].forEach((e,t)=>{t===this.highlighted?(e.dataset.highlighted=`1`,e.scrollIntoView({block:`nearest`})):delete e.dataset.highlighted})}pool(){let e=this.source(),t=ve();if(!t)return e;let n=`${e.length}:${e[0]?.ticker??``}:${e[e.length-1]?.ticker??``}`;return this.ranked?.key!==n&&!this.ranking&&(this.ranking=!0,Promise.resolve([...e]).then(e=>t(e)).then(e=>{this.ranked={key:n,result:Xe(e)}}).catch(t=>{console.warn(`[vela] symbol ranking failed — pool order kept:`,t),this.ranked={key:n,result:[...e]}}).finally(()=>{this.ranking=!1,this.refresh()})),this.ranked?.result??e}computeRows(){let e={Crypto:[`crypto`],Stocks:[`stock`],ETFs:[`etf`],Futures:[`futures`,`root`],Forex:[`forex`],Commodities:[`commodity`]},t=this.pool(),n=et(this.activeTab===`All`?t:t.filter(t=>e[this.activeTab]?.includes((t.type??``).toLowerCase())||this.activeTab===`Crypto`&&(t.type??``).toLowerCase()===`futures`),this.input.value,this.visible,!ve()&&W);this.exhausted=n.length<this.visible;let r=Ze(n);if(!this.expanded.size)return r;let i=e=>`${(e.prefix??e.provider??``).toLowerCase()}:${e.ticker.toUpperCase()}`,a=new Set(r.map(i)),o=[];for(let e of r)if(o.push(e),m(e)&&this.expanded.has(g(e)))for(let n of h(t,e))a.has(i(n))||(a.add(i(n)),o.push(n));return o}refresh(){let e=this.list.ownerDocument;if(this.visible=K,this.rows=this.computeRows(),this.highlighted=0,this.list.replaceChildren(),!this.rows.length){let t=e.createElement(`div`);t.className=`vela-sp-empty`,t.textContent=this.input.value?`No symbols match.`:`No symbols indexed (provider still loading?).`,this.list.appendChild(t)}else this.rows.forEach((e,t)=>this.list.appendChild(this.rowEl(e,t))),this.renderHighlight()}grow(){let e=this.rows.length;this.rows=this.computeRows(),this.rows.slice(e).forEach((t,n)=>this.list.appendChild(this.rowEl(t,e+n)))}rowEl(e,t){let n=this.list.ownerDocument,r=n.createElement(`div`);r.className=`vela-sp-row`,r.dataset.i=String(t),r.dataset.ticker=e.ticker;let i=e.prefix??e.provider;i&&(r.dataset.venue=i);let a=V(n,ee(e),e.ticker,`vela-sp-avatar`,this.opts.iconFor?.(e)),o=n.createElement(`span`);o.className=`vela-sp-main`;let s=n.createElement(`span`);s.className=`vela-sp-ticker`,s.textContent=e.ticker;let c=n.createElement(`span`);if(c.className=`vela-sp-desc`,c.textContent=e.description??e.type??``,o.append(s,c),r.append(a,o),m(e)){r.dataset.group=`1`;let t=n.createElement(`button`);t.className=`vela-sp-expander`,t.setAttribute(`aria-label`,`Show contracts`),t.appendChild(S(this.expanded.has(g(e))?`chevron-down`:`chevron-right`,n)),r.appendChild(t)}else e.group!=null&&this.expanded.has(g(e))&&(r.dataset.member=`1`);if(i){let t=n.createElement(`span`);t.className=`vela-sp-badge`,t.dataset.p=e.provider??i,t.textContent=i,r.appendChild(t)}return r}}})))()}var at,ot,st;function ct(){return(ct=e((()=>{y(),D(),R(),at=`vela-widget-tfquick`,ot=`
.vela-tq-input {
    display: block;
    margin: 0 auto;
    width: 220px;
    box-sizing: border-box;
    height: 40px;
    background: var(--vela-surface-elev);
    color: var(--vela-fg);
    border: 1px solid var(--vela-border);
    border-radius: 8px;
    padding: 0 12px;
    font-size: 18px;
    text-align: center;
    outline: none;
}
.vela-tq-input:focus { border-color: var(--vela-border-strong); }
.vela-tq-hint { margin-top: var(--vela-space-2); text-align: center; color: var(--vela-fg-muted); min-height: 1.2em; }
.vela-tq-hint[data-invalid] { color: var(--vela-danger); }
`,st=class{dialog;input;hint;constructor(e){let t=(e.host??document.body).ownerDocument;O(at,ot,t),this.input=t.createElement(`input`),this.input.className=`vela-tq-input`,this.input.setAttribute(`spellcheck`,`false`),this.hint=t.createElement(`div`),this.hint.className=`vela-tq-hint`,this.dialog=new x({title:`Change timeframe`,host:e.host,draggable:!0,closeOnInteractOutside:!0,content:e=>e.append(this.input,this.hint),onOpenChange:t=>e.onOpenChange?.(t)}),this.input.addEventListener(`input`,()=>{let{selectionStart:e,selectionEnd:t}=this.input;this.input.value=this.input.value.toUpperCase(),this.input.setSelectionRange(e,t),this.renderHint()}),this.input.addEventListener(`keydown`,t=>{if(t.key!==`Enter`)return;let n=N(this.input.value);n.valid&&n.canonical!==void 0&&(this.close(),e.onApply(n.canonical))})}open(e=``){this.dialog.show(),this.input.value=e.toUpperCase(),this.renderHint(),setTimeout(()=>{this.input.focus(),this.input.setSelectionRange(this.input.value.length,this.input.value.length)},0)}get isOpen(){return this.dialog.open}type(e){this.isOpen?(this.input.value+=e.toUpperCase(),this.renderHint()):this.open(e)}close(){this.dialog.hide()}destroy(){this.dialog.destroy()}renderHint(){let e=this.input.value.trim(),t=N(e);e?t.valid?(this.hint.textContent=t.label??``,delete this.hint.dataset.invalid):(this.hint.textContent=`Not a timeframe`,this.hint.dataset.invalid=`1`):(this.hint.textContent=`e.g. 15, 4H, D, 3M`,delete this.hint.dataset.invalid)}}})))()}var lt,ut,dt;function ft(){return(ft=e((()=>{y(),D(),lt=`vela-widget-shortcuts`,ut=`
.vela-sh-cat {
    color: var(--vela-fg-muted);
    font-size: var(--vela-font-size-sm);
    text-transform: uppercase;
    letter-spacing: 0.06em;
    padding: var(--vela-space-2) 0 var(--vela-space-1);
}
.vela-sh-row { display: flex; align-items: center; gap: var(--vela-space-3); padding: 3px 0; }
.vela-sh-label { flex: 1; }
.vela-sh-keys { display: flex; gap: 4px; }
.vela-sh-key {
    background: var(--vela-surface-overlay);
    border: 1px solid var(--vela-border-soft);
    border-radius: var(--vela-radius-sm);
    padding: 1px 7px;
    font-size: var(--vela-font-size-sm);
    font-variant-numeric: tabular-nums;
}
.vela-sh-static { color: var(--vela-fg-muted); font-size: var(--vela-font-size-sm); margin-top: var(--vela-space-2); }
`,dt=class{dialog;list;keymap;constructor(e,t,n){this.keymap=e;let r=(t??document.body).ownerDocument;O(lt,ut,r),this.list=r.createElement(`div`),this.dialog=new x({title:`Keyboard shortcuts`,host:t,closeOnInteractOutside:!0,content:e=>e.appendChild(this.list),onOpenChange:e=>{e&&this.refresh(),n?.(e)}})}open(){this.dialog.show()}close(){this.dialog.hide()}destroy(){this.dialog.destroy()}refresh(){let e=this.list.ownerDocument;this.list.replaceChildren();let t=t=>{let n=e.createElement(`div`);n.className=`vela-sh-cat`,n.textContent=t,this.list.appendChild(n)},n=(t,n)=>{let r=e.createElement(`div`);r.className=`vela-sh-row`;let i=e.createElement(`span`);i.className=`vela-sh-label`,i.textContent=t;let a=e.createElement(`span`);a.className=`vela-sh-keys`;for(let t of n){let n=e.createElement(`span`);n.className=`vela-sh-key`,n.textContent=t,a.appendChild(n)}r.append(i,a),this.list.appendChild(r)},r=new Map;for(let e of this.keymap.bindings()){let t=r.get(e.category)??[];t.push(e),r.set(e.category,t)}for(let[e,i]of r){t(e);for(let e of i)n(e.label,e.display)}t(`Mouse`),n(`Scroll through history`,[`Shift+Scroll`]),n(`Measure from the press point`,[`Shift+Click`]),n(`Delete the drawing under the cursor`,[`Middle-click`]);let i=e.createElement(`div`);i.className=`vela-sh-static`,i.textContent=`Typing a letter or 0 opens the symbol search; typing a digit from 1 to 9 opens the timeframe entry.`,this.list.appendChild(i)}}})))()}var pt,mt,ht;function gt(){return(gt=e((()=>{D(),pt=`vela-widget-toast`,mt=`
.vela-toast {
    position: absolute;
    left: 50%;
    bottom: 34px;
    transform: translateX(-50%);
    z-index: 30;
    display: none;
    align-items: center;
    gap: 8px;
    max-width: 70%;
    padding: 6px 14px;
    border-radius: 999px;
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border);
    color: var(--vela-fg);
    font-size: var(--vela-font-size-md);
    box-shadow: var(--vela-shadow);
    pointer-events: none;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
}
.vela-toast[data-open] { display: inline-flex; }
.vela-toast[data-type='error'] { color: var(--vela-down); border-color: var(--vela-down); }
.vela-toast[data-type='success'] { color: var(--vela-up); }
`,ht=class{el;timer=null;constructor(e){O(pt,mt,e.ownerDocument),this.el=e.ownerDocument.createElement(`div`),this.el.className=`vela-toast`,e.appendChild(this.el)}show(e,t=`info`,n=3e3){this.el.textContent=e,this.el.dataset.type=t,this.el.dataset.open=`1`,this.timer&&clearTimeout(this.timer),this.timer=n>0?setTimeout(()=>this.hide(),n):null}hide(){delete this.el.dataset.open,this.timer&&clearTimeout(this.timer),this.timer=null}destroy(){this.hide(),this.el.remove()}}})))()}function _t(e){let t=new Map(e.bindings().map(e=>[e.id,e.display[0]])),n={};for(let[e,r]of vt){let i=t.get(r);i&&(n[e]=i)}return n}var vt;function yt(){return(yt=e((()=>{vt=[[`trendline`,`drawings.trendline`],[`hline`,`drawings.hline-cursor`],[`vline`,`drawings.vline-cursor`]]})))()}var bt,xt,St;function Ct(){return(Ct=e((()=>{v(),D(),R(),bt=`vela-widget-tf-drawer`,xt=`
.vela-tfd-heading {
    padding: 4px 2px 8px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.4px;
    text-transform: uppercase;
    color: var(--vela-fg-bright);
}
.vela-tfd-heading + .vela-tfd-ranges,
.vela-tfd-heading + .vela-tfd-grid { padding-top: 0; }
.vela-tfd-ranges {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
    /* Sideways-scrolling strip: keep its touches native scroll (the drawer body is pan-y). */
    touch-action: pan-x;
    padding: 0 2px 14px;
}
.vela-tfd-ranges::-webkit-scrollbar { display: none; }
.vela-tfd-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(64px, 1fr));
    gap: 6px;
    padding-bottom: 4px;
}
.vela-tfd-chip {
    all: unset;
    min-height: 40px;
    padding: 0 14px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    border: 1px solid var(--vela-border);
    border-radius: 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--vela-fg);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-tfd-chip:active { background: var(--vela-hover); }
.vela-tfd-chip[data-active='1'] {
    color: var(--vela-fg-bright);
    border-color: var(--vela-fg-bright);
    background: var(--vela-hover);
}
`,St=class{opts;drawer;rangeChips=new Map;tfChips=new Map;constructor(e){this.opts=e;let t=e.host.ownerDocument;O(bt,xt,t),this.drawer=new b({host:e.host,onOpenChange:e.onOpenChange});let n=t.createElement(`div`);n.className=`vela-tfd-heading`,n.textContent=`Date Range`;let r=t.createElement(`div`);r.className=`vela-tfd-ranges`;for(let n of e.ranges){let i=t.createElement(`button`);i.className=`vela-tfd-chip`,i.textContent=n.id,i.addEventListener(`click`,()=>{e.onRange(n),this.drawer.hide()}),this.rangeChips.set(n.id,i),r.appendChild(i)}let i=t.createElement(`div`);i.className=`vela-tfd-heading`,i.textContent=`Timeframes`;let a=t.createElement(`div`);a.className=`vela-tfd-grid`;for(let n of e.timeframes){let r=t.createElement(`button`);r.className=`vela-tfd-chip`,r.textContent=F(n),r.addEventListener(`click`,()=>{e.onTimeframe(n),this.drawer.hide()}),this.tfChips.set(n,r),a.appendChild(r)}this.drawer.body.append(n,r,i,a)}open(){let e=this.opts.currentTimeframe(),t=this.opts.activeRange();for(let[e,n]of this.rangeChips)t!==null&&e===t?n.dataset.active=`1`:delete n.dataset.active;for(let[n,r]of this.tfChips)t===null&&n===e?r.dataset.active=`1`:delete r.dataset.active;this.drawer.show()}close(){this.drawer.hide()}destroy(){this.drawer.destroy()}}})))()}var wt,Tt,Et;function Dt(){return(Dt=e((()=>{v(),w(),D(),s(),wt=`vela-widget-timezone-drawer`,Tt=`
.vela-tzd-list { padding: 2px 0 4px; }
.vela-tzd-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 0 2px;
    border-radius: 8px;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-tzd-row:active { background: var(--vela-hover); }
.vela-tzd-row-label { flex: 1 1 auto; min-width: 0; font-size: 14px; color: var(--vela-fg-bright); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-tzd-row .vela-icon { flex: none; color: var(--vela-fg-bright); }
`,Et=class{opts;drawer;constructor(e){this.opts=e,O(wt,Tt,e.host.ownerDocument),this.drawer=new b({host:e.host,title:`Time zone`,onOpenChange:e.onOpenChange})}open(){this.render(),this.drawer.show()}close(){this.drawer.hide()}destroy(){this.drawer.destroy()}render(){let e=this.drawer.body.ownerDocument;this.drawer.body.replaceChildren();let t=e.createElement(`div`);t.className=`vela-tzd-list`;for(let n of a(this.opts.timezone())){let r=e.createElement(`div`);r.className=`vela-tzd-row`;let i=e.createElement(`span`);i.className=`vela-tzd-row-label`,i.textContent=n.label,r.appendChild(i),n.checked&&r.appendChild(S(`check`,e)),r.addEventListener(`click`,()=>{this.opts.onTimezone(n.value),this.drawer.hide()}),t.appendChild(r)}this.drawer.body.appendChild(t)}}})))()}var Ot,kt,At;function jt(){return(jt=e((()=>{v(),w(),D(),we(),Ot=`vela-widget-price-scale-drawer`,kt=`
.vela-psd-list { padding: 2px 0 4px; }
.vela-psd-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 0 2px;
    border-radius: 8px;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-psd-row:active { background: var(--vela-hover); }
.vela-psd-row[data-sep='1'] { margin-top: 6px; padding-top: 6px; border-top: 1px solid var(--vela-border); border-radius: 0 0 8px 8px; }
.vela-psd-row-label { flex: 1 1 auto; min-width: 0; font-size: 14px; color: var(--vela-fg-bright); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-psd-row .vela-icon { flex: none; color: var(--vela-fg-bright); }
.vela-psd-section {
    padding: 12px 2px 4px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.4px;
    text-transform: uppercase;
    color: var(--vela-fg-muted);
}
`,At=class{opts;drawer;pane=null;constructor(e){this.opts=e,O(Ot,kt,e.host.ownerDocument),this.drawer=new b({host:e.host,title:`Price scale`,onOpenChange:e.onOpenChange})}open(){let e=this.opts.chart()?.renderer.get(`paneScales`);this.pane=Array.isArray(e)?k(e,this.opts.pressY()):null,this.render(),this.drawer.show()}close(){this.drawer.hide()}destroy(){this.drawer.destroy()}flag(e){return!!this.opts.chart()?.renderer.get(e)}render(){let e=this.opts.chart(),t=this.drawer.body.ownerDocument;if(this.drawer.body.replaceChildren(),!e)return;let n=this.pane,r=Ce({auto:e.renderer.get(`autoScale`)!==!1,invert:n?n.invert:this.flag(`invertScale`),choice:me(n??{mode:String(e.renderer.get(`scaleMode`)??`price`),log:this.flag(`logScale`)}),axisLabels:this.flag(`axisLabels`),priceLabel:this.flag(`priceLabel`),countdown:this.flag(`countdown`),priceLine:this.flag(`currentPriceLine`)}),i=t.createElement(`div`);i.className=`vela-psd-list`;let a=(e,n)=>{let r=t.createElement(`div`);r.className=`vela-psd-row`,n.sep&&(r.dataset.sep=`1`);let a=t.createElement(`span`);a.className=`vela-psd-row-label`,a.textContent=e,r.appendChild(a),n.checked&&r.appendChild(S(`check`,t)),r.addEventListener(`click`,n.onClick),i.appendChild(r)},o=e=>{let n=t.createElement(`div`);n.className=`vela-psd-section`,n.textContent=e,i.appendChild(n)};for(let t of r)if(t.id===`labels`&&t.submenu){o(`Labels`);for(let n of t.submenu)a(n.label,{checked:n.checked,onClick:()=>{let t=n.id.slice(7);e.renderer.set(t,!this.flag(t)),this.render()}})}else if(t.id===`levels`&&t.submenu){o(`Levels`);for(let n of t.submenu)a(n.label,{checked:n.checked,onClick:()=>{let t=n.id.slice(7);e.renderer.set(t,!this.flag(t)),this.render()}})}else t.id.startsWith(`settings`)?a(t.label,{sep:!0,onClick:()=>{e.renderer.openSettings(ue(t.id)),this.drawer.hide()}}):t.id===`auto`?a(t.label,{checked:t.checked,onClick:()=>{e.renderer.set(`autoScale`,e.renderer.get(`autoScale`)===!1),this.render()}}):t.id===`invert`?a(t.label,{checked:t.checked,onClick:()=>{let[t,r]=pe(!(n?n.invert:this.flag(`invertScale`)),n);e.renderer.set(t,r);let i=e.renderer.get(`paneScales`);this.pane=Array.isArray(i)?k(i,this.opts.pressY()):n,this.render()}}):t.id.startsWith(`scale:`)&&a(t.label,{checked:t.checked,sep:t.separatorBefore,onClick:()=>{for(let[r,i]of de(t.id.slice(6),n))e.renderer.set(r,i);let r=e.renderer.get(`paneScales`);this.pane=Array.isArray(r)?k(r,this.opts.pressY()):n,this.render()}});this.drawer.body.appendChild(i)}}})))()}function Mt(e){return{get(t){try{return localStorage.getItem(e??t)}catch{return null}},set(t,n){try{localStorage.setItem(e??t,n)}catch{}},remove(t){try{localStorage.removeItem(e??t)}catch{}}}}function Nt(){return(Nt=e((()=>{})))()}function Pt(e,t=!1){return{avatar:e.logo,symbol:e.name,meta:e.name,market:e.market,ohlc:e.ohlc&&!t,change:e.change&&!t,eye:t}}function Ft(e,t){return t===`value`?[{key:`close`,label:``}]:e===`full`?[{key:`open`,label:`O`},{key:`high`,label:`H`},{key:`low`,label:`L`},{key:`close`,label:`C`}]:[{key:`close`,label:e===`compact`?`C`:``}]}function It(e,t){return[{id:`part:logo`,label:`Symbol logo`,checked:e.logo},{id:`part:name`,label:`Symbol name`,checked:e.name},{id:`part:market`,label:`Market status`,checked:e.market},{id:`part:ohlc`,label:`OHLC values`,checked:e.ohlc},{id:`part:change`,label:`Bar change values`,checked:e.change},{id:`chart`,label:t?`Hide chart`:`Show chart`,separatorBefore:!0}]}var Lt;function Rt(){return(Rt=e((()=>{Lt=[{stacked:!1,level:`full`},{stacked:!0,level:`full`},{stacked:!0,level:`compact`},{stacked:!0,level:`minimal`}]})))()}function zt(e){return e.replace(/[-_/]?(USDT|USDC|USD1|USDS|BUSD|USD|EUR|PERP)$/i,``)||e}function Bt(e,t){let n=e.getConfig(),r=e=>typeof e==`string`?e:null;switch(t){case`bars`:return[r(n?.bars?.upColor),r(n?.bars?.downColor),null,`ohlc`];case`line`:{let e=r(n?.line?.color);return[e,e,null,`value`]}case`area`:{let e=r(n?.area?.lineColor);return[e,e,null,`value`]}case`baseline`:return[r(n?.baseline?.topLineColor),r(n?.baseline?.bottomLineColor),t=>{let n=Number(e.get(`baselinePrice`));return Number.isFinite(n)?t.close>=n:t.close>=t.open},`value`];default:return[r(n?.candles?.upColor),r(n?.candles?.downColor),null,`ohlc`]}}var Vt,Ht,q,Ut,Wt,J,Gt;function Kt(){return(Kt=e((()=>{D(),ie(),ae(),re(),Rt(),i(),l(),R(),U(),_(),Oe(),Vt=`vela-widget-statusline`,Ht=`
.vela-statusline {
    position: absolute;
    top: var(--vela-space-2);
    /* Track the indicator legend's left edge: the renderer publishes its toolbar gutter
     * on the mount container, and the legend sits 10px into the plot to its right —
     * so the two columns stay aligned whether the toolbar is docked (44px), collapsed
     * (16px), or absent entirely (a workspace cell: 0). */
    left: calc(var(--vela-toolbar-gutter, 0px) + 10px);
    z-index: 10;
    display: flex;
    align-items: baseline;
    gap: var(--vela-space-2);
    /* The chip never grows past the plot: fit() measures overflow against this width to
     * walk the layout ladder (stack, then shed values), so overflow:hidden only guards
     * the transient between a resize and the next measure. */
    max-width: calc(100% - var(--vela-toolbar-gutter, 0px) - var(--vela-scale-gutter, 0px) - 24px);
    overflow: hidden;
    color: var(--vela-fg);
    font-size: var(--vela-font-size-md);
    /* Same chip treatment as the indicator legend rows (InputsUI): a translucent wash of
     * the chart background when idle — enough to keep the readout legible when candles
     * reach it — and the solid chart background on hover. Symmetric 7px padding with a
     * compensating negative margin (mirroring the legend rows) keeps the avatar's left
     * edge on the legend column's left edge (both at left:10px) while the chip itself
     * extends 7px further left, so both columns' chips share the same left edge. */
    pointer-events: auto;
    background: color-mix(in srgb, var(--vela-bg) 60%, transparent);
    border-radius: 4px;
    padding: 2px 7px;
    margin-left: -7px;
}
/* Hovering opens the chip the same way a legend row opens: solid chart background
 * plus the same inset neutral outline the indicator rows wear (InputsUI's
 * setRowHighlighted) — the two columns read as one family. */
.vela-statusline:hover { background: var(--vela-bg); box-shadow: inset 0 0 0 1px var(--vela-border); }
/* Chart hidden (the price series' eye — renderer 'candleVisible'): the line dims to
 * the same 0.5 wash a hidden indicator's legend row wears. */
.vela-statusline.vela-sl-chart-hidden { opacity: 0.5; }
/* Two rows inside the chip — the identity (logo / symbol / meta / market badge) and the
 * value readout (O/H/L/C + change, or the show-chart eye). In the widest layout they sit
 * side by side on one line; the STACKED layouts (fit() decides, see the ladder in
 * statusline-model) turn the chip into a column so the values drop under the symbol. */
.vela-statusline .vela-sl-row {
    display: flex;
    align-items: baseline;
    gap: var(--vela-space-2);
    white-space: nowrap;
}
.vela-statusline.vela-sl-stacked {
    flex-direction: column;
    align-items: flex-start;
    /* The same air between the two rows as between the values row and the legend row
     * that follows the chip (see the stacked legend shift below). */
    row-gap: var(--vela-space-1);
}
/* Stacked, the identity row may shrink (the meta carries the ellipsis) — the values row
 * never does, so its overflow is what fit() measures to keep descending the ladder. */
.vela-statusline.vela-sl-stacked .vela-sl-identity { max-width: 100%; }
.vela-statusline.vela-sl-stacked .vela-sl-meta {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
}
.vela-statusline .vela-sl-avatar {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    flex: none;
    align-self: center;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--vela-fg-on-fill);
    font-size: 10px;
    font-weight: 700;
}
.vela-statusline .vela-sl-symbol { font-weight: 600; font-size: var(--vela-font-size-lg); }
.vela-statusline .vela-sl-meta { color: var(--vela-fg-muted); font-size: var(--vela-font-size-md); font-weight: 600; }
/* The meta opens with "· " — sit its dot one space-width after the ticker, as far as the
 * venue sits after it, not a full row gap away. */
.vela-statusline .vela-sl-symbol + .vela-sl-meta { margin-left: calc(var(--vela-space-1) - var(--vela-space-2)); }
/* Market status badge — a kit callout bubble (icon-only 16px circle, label on hover
 * via the kit tooltip); the session tint is applied per status in setMarketStatus. While
 * the chart replays past bars it wears the replay badge instead (the inverse chip). */
.vela-statusline .vela-sl-market { align-self: center; display: inline-flex; }
.vela-statusline .vela-sl-market > [hidden] { display: none !important; }
.vela-statusline .vela-sl-replay-badge, .vela-statusline .vela-sl-replay-badge svg { display: block; width: 16px; height: 16px; }
/* Tabular figures: every digit has one advance, so a readout whose text changes only in
 * its digits keeps its width — render() skips the ladder for those (see widthKey). */
.vela-statusline .vela-sl-values { font-variant-numeric: tabular-nums; }
.vela-statusline .vela-sl-ohlc { display: flex; gap: var(--vela-space-1); color: var(--vela-fg-muted); }
.vela-statusline .vela-sl-ohlc b { color: var(--vela-fg); font-weight: 500; }
/* The change value wears the SAME ink as the OHLC values (set inline per render) —
 * these are the pre-ink fallbacks only. */
.vela-statusline .vela-sl-change[data-dir='up'] { color: var(--vela-up); }
.vela-statusline .vela-sl-change[data-dir='down'] { color: var(--vela-down); }
/* The show-chart eye — out only while the chart is hidden (syncParts drives display),
 * replacing the value readout it took away. Same footprint as a legend action button. */
.vela-statusline .vela-sl-eye {
    align-self: center;
    align-items: center;
    justify-content: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: none;
    border-radius: 3px;
    background: none;
    color: var(--vela-fg-muted);
    cursor: pointer;
    line-height: 0;
    flex: none;
}
.vela-statusline .vela-sl-eye:hover { color: var(--vela-fg); background: color-mix(in srgb, var(--vela-fg) 12%, transparent); }
/* Stack the TOP pane's legend below the status line (lower study panes stay put).
 * The renderer marks whichever legend sits at the plot's top edge — the price pane
 * normally, or a maximized study pane filling the plot — so the legend never merges
 * with the status line whichever pane owns the top. The renderer sets the legend's
 * inline top — shift with a transform, don't fight it. Scoped to hosts that actually
 * CARRY a status line (the marker class set by the Statusline constructor) — the
 * stylesheet is document-global, so a bare attribute selector here would shift every
 * chart on the page, including statusline-less ones. */
.vela-has-statusline [${ke}] { transform: translateY(26px); }
/* A stacked chip is two lines tall — the legend shifts one more line. fit() flags the
 * host whenever the ladder lands on a stacked layout. */
.vela-has-statusline.vela-sl-stacked-host [${ke}] { transform: translateY(40px); }
/* Mobile: the same ladder at the phone's type scale — the width alone decides how much
 * of the readout fits, exactly as on a narrow desktop chart. */
[data-layout='mobile'] .vela-statusline { font-size: var(--vela-font-size-sm); }
[data-layout='mobile'] .vela-statusline .vela-sl-symbol { font-size: var(--vela-font-size-md); }
`,q={open:`Market Open`,pre:`Pre-Market`,post:`Post-Market`,extended:`Extended Hours`,closed:`Market Closed`,holiday:`Market Holiday`},Ut=`Replay Mode`,Wt=`<svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><circle cx="8" cy="8" r="8" style="fill: var(--vela-selected-bg)"/><path d="M11.7 4.75v6.5L7.2 8zM7.2 4.75v6.5L2.7 8z" style="fill: var(--vela-selected-fg); stroke: var(--vela-selected-fg); stroke-width: 0.8; stroke-linejoin: round"/></svg>`,J={open:`var(--vela-up)`,pre:t,post:n,extended:n,closed:o,holiday:o},Gt=class{host;iconFor;el;ohlcEl;changeEl;symbolEl;marketEl;marketBubble;replayBadge;marketTip;eyeEl;eyeTip;avatarEl;metaEl;parts={logo:!0,name:!0,market:!0,ohlc:!0,change:!0};marketStatus=`open`;replaying=!1;menu=null;menuHooks=null;chartHidden=!1;lastBar=null;hoverBar=null;unsubs=[];upColor=null;downColor=null;isUp=null;readout=`ohlc`;fitMode=!1;fitRO=null;identityRow;valuesRow;layout={stacked:!1,level:`full`};fitKey=null;onFontsLoaded=()=>this.fit();constructor(e,t,n){this.host=e,this.iconFor=n;let r=e.ownerDocument;O(Vt,Ht,r),e.classList.add(`vela-has-statusline`),this.el=r.createElement(`div`),this.el.className=`vela-statusline`,this.el.dataset.velaScreenshot=`1`;let i=f(t).ticker;this.avatarEl=V(r,zt(i),i,`vela-sl-avatar`,this.iconFor?.(t)),this.symbolEl=r.createElement(`span`),this.symbolEl.className=`vela-sl-symbol`,this.symbolEl.textContent=i,this.metaEl=r.createElement(`span`),this.metaEl.className=`vela-sl-meta`,this.marketBubble=new ce({icon:`market-open`,background:`color-mix(in srgb, ${J.open} 20%, transparent)`,color:J.open,label:q.open,host:e}),this.replayBadge=r.createElement(`span`),this.replayBadge.className=`vela-sl-replay-badge`,this.replayBadge.innerHTML=Wt,this.replayBadge.hidden=!0,this.marketEl=r.createElement(`span`),this.marketEl.className=`vela-sl-market`,this.marketEl.append(this.marketBubble.el,this.replayBadge),this.ohlcEl=r.createElement(`span`),this.ohlcEl.className=`vela-sl-ohlc`,this.changeEl=r.createElement(`span`),this.changeEl.className=`vela-sl-change`,this.eyeEl=r.createElement(`button`),this.eyeEl.type=`button`,this.eyeEl.className=`vela-sl-eye`,this.eyeEl.innerHTML=c(`eye-off`,14),this.eyeEl.setAttribute(`aria-label`,`Show chart`),this.eyeEl.style.display=`none`,this.eyeEl.addEventListener(`click`,e=>{e.stopPropagation(),this.menuHooks?.setChartVisible(!0),this.setChartHidden(!1)}),this.identityRow=r.createElement(`span`),this.identityRow.className=`vela-sl-row vela-sl-identity`,this.identityRow.append(this.avatarEl,this.symbolEl,this.metaEl,this.marketEl),this.valuesRow=r.createElement(`span`),this.valuesRow.className=`vela-sl-row vela-sl-values`,this.valuesRow.append(this.ohlcEl,this.changeEl,this.eyeEl),this.el.append(this.identityRow,this.valuesRow),e.appendChild(this.el),typeof ResizeObserver<`u`&&(this.fitRO=new ResizeObserver(()=>this.fit()),this.fitRO.observe(e)),r.fonts?.addEventListener(`loadingdone`,this.onFontsLoaded),this.marketTip=new T(this.marketEl,{content:q.open,placement:`bottom`}),this.eyeTip=new T(this.eyeEl,{content:`Show chart`,placement:`bottom`}),this.setMarketStatus(`open`),this.render()}setSymbol(e){let t=f(e).ticker;this.symbolEl.textContent=t;let n=V(this.el.ownerDocument,zt(t),t,`vela-sl-avatar`,this.iconFor?.(e));this.avatarEl.replaceWith(n),this.avatarEl=n,this.syncParts(),this.fit()}setFitMode(e){e!==this.fitMode&&(this.fitMode=e,this.fit())}syncParts(){let e=Pt(this.parts,this.chartHidden);this.avatarEl.style.display=e.avatar?``:`none`,this.symbolEl.style.display=e.symbol?``:`none`,this.metaEl.style.display=e.meta?``:`none`,this.marketEl.style.display=e.market?``:`none`,this.ohlcEl.style.display=e.ohlc?``:`none`,this.changeEl.style.display=e.change?``:`none`,this.eyeEl.style.display=e.eye?`inline-flex`:`none`,this.valuesRow.style.display=e.ohlc||e.change||e.eye?``:`none`}applyLayout(e){this.layout=e,this.el.classList.toggle(`vela-sl-stacked`,e.stacked),this.host.classList.toggle(`vela-sl-stacked-host`,e.stacked),this.renderValues()}fit(){this.fitKey=this.widthKey(),this.syncParts();let e=Pt(this.parts,this.chartHidden),t=()=>this.el.scrollWidth>this.el.clientWidth,n=e.ohlc||e.change;for(let e of Lt)if(this.applyLayout(e),!n||!t())break;if(!this.fitMode)return;let r=[[this.valuesRow,n],[this.metaEl,e.meta],[this.marketEl,e.market]];for(let[e,n]of r){if(!t())break;n&&(e.style.display=`none`)}this.valuesRow.style.display===`none`&&this.applyLayout({...this.layout,stacked:!1})}setDirectionColors(e,t,n=null,r=`ohlc`){this.upColor=e,this.downColor=t,this.isUp=n,this.readout=r,this.render()}setMeta(e,t){this.metaEl.textContent=`${t?`· ${t.toUpperCase()} `:``}· ${F(e)}`,this.fit()}setMarketStatus(e){this.marketStatus=e,this.dressBadge()}setReplaying(e){e!==this.replaying&&(this.replaying=e,this.dressBadge())}dressBadge(){if(this.marketBubble.el.hidden=this.replaying,this.replayBadge.hidden=!this.replaying,this.replaying){this.marketEl.dataset.status=`replay`,this.marketTip.setContent(Ut);return}let e=this.marketStatus;this.marketEl.dataset.status=e;let t=J[e];this.marketBubble.set({icon:`market-${e}`,background:`color-mix(in srgb, ${t} 20%, transparent)`,color:t,label:q[e]}),this.marketTip.setContent(q[e])}setPartVisible(e,t){this.parts[e]=t,this.syncParts(),this.fit()}partVisible(e){return this.parts[e]}setChartHidden(e){e!==this.chartHidden&&(this.chartHidden=e,this.el.classList.toggle(`vela-sl-chart-hidden`,e),this.syncParts(),this.fit())}attachMenu(e){this.menuHooks=e,!this.menu&&(this.menu=new C({host:this.host,items:[],placement:`bottom-start`,checkmarks:!0,onSelect:e=>this.runMenuItem(e)}),this.el.addEventListener(`contextmenu`,this.onContextMenu))}onContextMenu=e=>{if(!this.menu||!this.menuHooks)return;e.preventDefault(),e.stopPropagation();let t=this.menuHooks.chartVisible();this.setChartHidden(!t),this.menu.setItems(It(this.parts,t)),this.menu.openAt(e.clientX,e.clientY)};runMenuItem(e){let t=this.menuHooks;if(t){if(e.startsWith(`part:`)){let n=e.slice(5);t.setPart(n,!this.parts[n])}else if(e===`chart`){let e=!t.chartVisible();t.setChartVisible(e),this.setChartHidden(!e)}}}onChart(e){this.detach(),this.lastBar=null,this.hoverBar=null,this.unsubs.push(e.on(`bar`,e=>{this.lastBar=e,this.hoverBar||this.render()}),e.on(`replay:start`,()=>{this.lastBar=null,this.setReplaying(!0),this.render()}),e.on(`replay:end`,()=>{this.lastBar=null,this.setReplaying(!1),this.render()}),e.renderer.onCrosshairMove(e=>{this.hoverBar=e.ohlc,this.render()})),this.setReplaying(e.replay.state.active),this.render()}destroy(){this.detach(),this.fitRO?.disconnect(),this.fitRO=null,this.el.ownerDocument.fonts?.removeEventListener(`loadingdone`,this.onFontsLoaded),this.el.removeEventListener(`contextmenu`,this.onContextMenu),this.menu?.destroy(),this.menu=null,this.marketTip.destroy(),this.eyeTip.destroy(),this.marketBubble.destroy(),this.host.classList.remove(`vela-has-statusline`,`vela-sl-stacked-host`),this.el.remove()}detach(){for(let e of this.unsubs)e();this.unsubs=[]}render(){this.menuHooks&&this.setChartHidden(!this.menuHooks.chartVisible()),this.widthKey()===this.fitKey?this.renderValues():this.fit()}widthKey(){let e=this.hoverBar??this.lastBar;if(!e)return this.readout;let t=ye(e.close),n=e.close-e.open,r=[e.open,e.high,e.low,e.close,n].map(e=>e.toFixed(t));return r.push((n/e.open*100).toFixed(2)),`${this.readout} ${r.join(` `)}`.replace(/\d/g,`0`)}renderValues(){let e=this.hoverBar??this.lastBar;if(!e){this.ohlcEl.replaceChildren(),this.changeEl.textContent=``;return}let t=ye(e.close),n=this.el.ownerDocument,r=this.isUp?this.isUp(e):e.close>=e.open,i=r?this.upColor??`var(--vela-up)`:this.downColor??`var(--vela-down)`,a=(e,r)=>{let a=n.createElement(`span`);e&&a.append(`${e} `);let o=n.createElement(`b`);return o.textContent=_e(r,t),o.style.color=i,a.appendChild(o),a},{level:o}=this.layout;this.ohlcEl.replaceChildren(...Ft(o,this.readout).map(t=>a(t.label,e[t.key]))),this.changeEl.textContent=o===`minimal`?ge(e.open,e.close):Se(e.open,e.close),this.changeEl.dataset.dir=r?`up`:`down`,this.changeEl.style.color=i}}})))()}function qt(e,t=!1){if(typeof e!=`string`)return null;let n=/^(\d{2})(\d{2})-(\d{2})(\d{2})$/.exec(e);if(!n)return null;let r=Number(n[1])*60+Number(n[2]),i=Number(n[3])*60+Number(n[4]);return i>1440||r>=1440||r>=i&&!t?null:{start:r,end:i}}function Jt(e){let t=e?.session;if(typeof t!=`string`||t===``||t===`24x7`)return null;let n=qt(t);if(!n)return null;let r=e?.timezone,i=typeof r==`string`&&r!==``?r:`Etc/UTC`,a=qt(e?.session_extended,!0);return a&&a.start>=a.end?a.start>=n.end&&a.end>=n.end?{regular:n,extended:a,overnight:!0,timezone:i}:{regular:n,extended:{start:0,end:1440},overnight:!1,timezone:i}:{regular:n,extended:a&&a.start<=n.start&&a.end>=n.end?a:{start:0,end:1440},overnight:!1,timezone:i}}function Yt(e){let t=Z.get(e);if(t!==void 0)return t;let n=null;try{n=new Intl.DateTimeFormat(`en-US`,{timeZone:e,hourCycle:`h23`,weekday:`short`,year:`numeric`,month:`2-digit`,day:`2-digit`,hour:`2-digit`,minute:`2-digit`})}catch{n=null}return Z.set(e,n),n}function Xt(e,t){let n=e.formatToParts(t),r=e=>n.find(t=>t.type===e)?.value??``;return{weekday:r(`weekday`),year:Number(r(`year`)),month:Number(r(`month`)),day:Number(r(`day`)),hour:Number(r(`hour`))%24,minute:Number(r(`minute`))}}function Zt(e){let t=[...e].sort((e,t)=>e[0]-t[0]),n=[];for(let[e,r]of t){if(r<=e)continue;let t=n[n.length-1];t&&e<=t[1]?t[1]=Math.max(t[1],r):n.push([e,r])}return n}function Qt(e,t,n){let r=[],i=[],a=[],o=Yt(e.timezone);if(!o||!Number.isFinite(t)||!Number.isFinite(n))return{pre:r,post:i,extended:a};let s=new Set;for(let c=t-Y;c<n+Y;c+=Y){let t=Xt(o,c),n=t.year*1e4+t.month*100+t.day;if(!Number.isFinite(n)||s.has(n))continue;s.add(n);let l=t.weekday===`Sun`;if(t.weekday===`Sat`||l&&!e.overnight)continue;let u=Date.UTC(t.year,t.month-1,t.day),d=u+720*X,f=Xt(o,d),p=Date.UTC(f.year,f.month-1,f.day,f.hour,f.minute)-d,m=e=>u+e*X-p;e.overnight?(l||(a.push([m(0),m(e.regular.start)]),e.regular.end<e.extended.end&&a.push([m(e.regular.end),m(e.extended.end)])),t.weekday!==`Fri`&&a.push([m(e.extended.start),m(1440)])):(e.extended.start<e.regular.start&&r.push([m(e.extended.start),m(e.regular.start)]),e.regular.end<e.extended.end&&i.push([m(e.regular.end),m(e.extended.end)]))}return{pre:r,post:i,extended:Zt(a)}}var Y,X,Z,$t,en;function Q(){return(Q=e((()=>{R(),Y=864e5,X=6e4,Z=new Map,$t=2*Y,en=class{onZones;epoch=0;spec=null;ready=!1;session=`regular`;intraday=!1;covered=null;lastRange=null;constructor(e){this.onZones=e}track(e,t,n){let r=++this.epoch;this.ready=!1,this.spec=null,this.covered=null,this.session=n.session;let i=P(n.timeframe);this.intraday=Number.isFinite(i)&&i<Y,this.lastRange=n.range,e.symbolInfo(t).catch(()=>void 0).then(e=>{r===this.epoch&&(this.ready=!0,this.spec=Jt(e),this.emit(this.lastRange??n.range,!0))})}updateRange(e){this.lastRange=e,this.ready&&this.emit(e,!1)}stop(){this.epoch+=1,this.ready=!1,this.spec=null,this.covered=null,this.lastRange=null}emit(e,t){if(!this.spec){t&&this.onZones(null);return}if(this.session!==`extended`||!this.intraday){t&&this.onZones({pre:[],post:[],extended:[]});return}let n=Math.min(e.from,e.to),r=Math.max(e.from,e.to);if(!Number.isFinite(n)||!Number.isFinite(r)||!t&&this.covered&&n>=this.covered.from&&r<=this.covered.to)return;let i=Math.max(r-n,$t),a={from:n-i,to:r+i};this.covered=a,this.onZones(Qt(this.spec,a.from,a.to))}}})))()}function tn(e,t){return t<=0?$:Math.max(nn,Math.min($,Math.floor($*e*rn/t)))}var $,nn,rn,an,on,sn;function cn(){return(cn=e((()=>{D(),w(),R(),_(),$=36,nn=12,rn=.9,an=`vela-widget-watermark`,on=`
.vela-watermark {
    position: absolute;
    /* Insets follow the renderer-published gutters AND the price-pane vertical
     * bounds (mount container), so the mark centers on the PRICE PANE — never
     * the study panes below, the drawings toolbar, or the price scale. */
    top: var(--vela-price-pane-top, 0px);
    bottom: var(--vela-price-pane-bottom, 0px);
    left: var(--vela-toolbar-gutter, 0px);
    right: var(--vela-scale-gutter, 0px);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    pointer-events: none;
    z-index: 1;
    color: var(--vela-fg);
    opacity: 0.05;
    font-size: ${$}px;
    font-weight: 700;
    letter-spacing: 0.04em;
    user-select: none;
    white-space: nowrap;
}
.vela-watermark-replay {
    display: inline-flex;
    align-items: center;
    gap: 0.25em;
    margin-top: 0.1em;
    font-size: 0.8em;
}
.vela-watermark [hidden] { display: none !important; }
`,sn=class{el;text;replayLine;resizeObserver=null;shown=!0;replayShown=!0;replaying=!1;loading=!0;constructor(e,t,n){O(an,on,e.ownerDocument),this.el=e.ownerDocument.createElement(`div`),this.el.className=`vela-watermark`,this.el.dataset.velaScreenshot=`under`,this.text=e.ownerDocument.createElement(`span`),this.replayLine=e.ownerDocument.createElement(`span`),this.replayLine.className=`vela-watermark-replay`,this.replayLine.append(S(`replay`,e.ownerDocument),e.ownerDocument.createTextNode(`Replay`)),this.el.append(this.text,this.replayLine),e.appendChild(this.el),typeof ResizeObserver<`u`&&(this.resizeObserver=new ResizeObserver(()=>this.fit()),this.resizeObserver.observe(this.el)),this.update(t,n),this.sync()}setVisible(e){this.shown=e,this.sync()}setReplayVisible(e){this.replayShown=e,this.sync()}setReplaying(e){this.replaying=e,this.sync()}setLoading(e){this.loading=e,this.sync()}sync(){let e=this.replayShown&&this.replaying;this.text.hidden=!this.shown,this.replayLine.hidden=!e,this.el.style.display=(this.shown||e)&&!this.loading?``:`none`}update(e,t){this.text.textContent=e?`${f(e).ticker} · ${F(t)}`:``,this.fit()}fit(){if(this.el.clientWidth<=0||!this.text.textContent)return;this.el.style.fontSize=`${$}px`;let e=tn(this.el.clientWidth,this.text.getBoundingClientRect().width);e!==$&&(this.el.style.fontSize=`${e}px`)}destroy(){this.resizeObserver?.disconnect(),this.el.remove()}}})))()}export{V as A,Ae as B,st as C,Je as D,it as E,R as F,F as I,P as L,Ue as M,B as N,Ye as O,z as P,j as R,ft as S,rt as T,je as V,yt as _,Jt as a,gt as b,Bt as c,At as d,jt as f,Ct as g,St as h,Q as i,He as j,U as k,Nt as l,Dt as m,cn as n,Gt as o,Et as p,en as r,Kt as s,sn as t,Mt as u,_t as v,ct as w,dt as x,ht as y,M as z};