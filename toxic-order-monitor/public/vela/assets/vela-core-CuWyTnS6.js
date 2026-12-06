import{t as e}from"./rolldown-runtime-B0lUwjiP.js";import{$ as t,J as n,Q as r,W as i,Y as a,Z as o,nt as s,q as c,tt as l}from"./vela-core-CCxVvCi8.js";import{d as u,u as d}from"./vela-core-DEJXEpa2.js";import{$ as f,H as p,U as m,V as h,W as ee,at as te,dt as g,et as _,ft as v,it as ne,lt as re,nt as ie,rt as ae,ut as oe,vt as y,yt as b}from"./vela-core-J0yOS6I9.js";import{A as se,D as x,F as ce,I as le,O as S,R as ue,a as de,i as fe,k as pe,z as me}from"./vela-core-5UdxX91i.js";import{t as he,v as ge,y as _e}from"./vela-core-CviOEjwL.js";function ve(e){b(C,w,e);let t=e.createElement(`div`);t.className=`vela-lp-grid`;let n=[];for(let r=0;r<T;r+=1)for(let i=0;i<T;i+=1){let a=e.createElement(`button`);a.className=`vela-lp-sq`,a.dataset.r=String(r),a.dataset.c=String(i),a.setAttribute(`aria-label`,`${i+1} × ${r+1}`),n.push(a),t.appendChild(a)}return{el:t,squares:n}}function ye(e,t){for(let n of e)t!==null&&Number(n.dataset.r)<t.rows&&Number(n.dataset.c)<t.cols?n.dataset.on=`1`:delete n.dataset.on}var C,w,T,be;function E(){return(E=e((()=>{y(),te(),oe(),ae(),C=`vela-widget-layout-picker-v15`,w=`
.vela-lp-layer { position: absolute; z-index: var(--vela-z-menu); }
.vela-lp {
    background: var(--vela-surface);
    color: var(--vela-fg);
    border: 1px solid var(--vela-border-strong);
    border-radius: 8px;
    box-shadow: var(--vela-shadow);
    padding: 10px 12px 10px;
    font-size: 13px;
    user-select: none;
    transform-origin: top;
    animation: vela-lp-in var(--vela-dur-fast) var(--vela-ease);
}
@keyframes vela-lp-in {
    from { opacity: 0; transform: translateY(-4px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
}
.vela-lp-cols { display: flex; align-items: stretch; gap: 14px; }
.vela-lp-heading {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 1.2px;
    text-transform: uppercase;
    color: var(--vela-fg-faint);
    margin-bottom: 10px;
}
/* "?" help badge: hover it for the canvas explainer. */
.vela-lp-badge {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 1px solid var(--vela-border-strong);
    color: var(--vela-fg-muted);
    font-size: 9px;
    font-weight: 600;
    letter-spacing: 0;
    cursor: default;
    transition: color var(--vela-dur-fast) var(--vela-ease), border-color var(--vela-dur-fast) var(--vela-ease);
}
.vela-lp-badge:hover { color: var(--vela-fg-bright); border-color: var(--vela-fg-muted); }
.vela-lp-tip { display: flex; flex-direction: column; gap: 4px; max-width: 230px; white-space: normal; }
.vela-lp-vsep { width: 1px; flex: none; align-self: stretch; background: var(--vela-border-faint); }
.vela-lp-layout { width: 132px; display: flex; flex-direction: column; align-items: center; }
.vela-lp-layout > .vela-lp-heading,
.vela-lp-layout > .vela-lp-presets { align-self: stretch; }
.vela-lp-grid { display: grid; grid-template-columns: repeat(4, 24px); grid-auto-rows: 24px; gap: 4px; }
.vela-lp-sq {
    all: unset;
    box-sizing: border-box;
    border-radius: 4px;
    background: var(--vela-hover);
    border: 1px solid var(--vela-border-faint);
    cursor: pointer;
    transition: background var(--vela-dur-fast) var(--vela-ease), border-color var(--vela-dur-fast) var(--vela-ease);
}
.vela-lp-sq:hover { background: var(--vela-hover-strong); border-color: var(--vela-border-strong); }
/* Selected/previewed squares — the shared monochrome selection chip. */
.vela-lp-sq[data-on='1'] {
    background: var(--vela-selected-bg);
    border-color: var(--vela-selected-bg);
}
.vela-lp-presets { display: flex; flex-direction: column; gap: 2px; margin-top: 8px; }
.vela-lp-preset { all: unset; padding: 5px 8px; border-radius: 4px; cursor: pointer; color: var(--vela-fg-muted); font-size: 12px; white-space: nowrap; transition: transform 120ms var(--vela-ease); }
.vela-lp-preset:hover { background: var(--vela-hover); }
.vela-lp-preset:active { transform: scale(0.98); }
.vela-lp-preset[data-checked='1'] { background: var(--vela-hover-strong); color: var(--vela-fg-bright); }
.vela-lp-sync { display: flex; flex-direction: column; gap: 4px; min-width: 118px; }
.vela-lp-sync-row { all: unset; display: flex; align-items: center; gap: 14px; padding: 6px 8px; border-radius: 5px; cursor: pointer; }
.vela-lp-sync-row:hover { background: var(--vela-hover); }
.vela-lp-sync-row .vela-lp-label { flex: 1 1 auto; }
/* Toggle pill — same control language as the menu's switch rows, monochrome ON state. */
.vela-lp-switch {
    position: relative;
    flex: none;
    width: 34px;
    height: 18px;
    border-radius: 9px;
    background: var(--vela-hover);
    border: 1px solid var(--vela-border-soft);
    transition: background 0.16s ease, border-color 0.16s ease;
}
.vela-lp-switch::after {
    content: '';
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--vela-fg-muted);
    transition: transform 0.16s ease, background 0.16s ease;
}
.vela-lp-switch.on { background: var(--vela-selected-bg); border-color: var(--vela-selected-bg); }
.vela-lp-switch.on::after { transform: translateX(16px); background: var(--vela-selected-fg); }
`,T=4,be=class{opts;doc;layer;panel;squares=[];infoTip;presetsEl;syncEl;isOpen=!1;exit=null;hover=null;onDocPointerDown=e=>{let t=e.target;t&&(this.layer.contains(t)||this.opts.trigger.contains(t))||this.close()};onDocKeydown=e=>{e.key===`Escape`&&this.close()};constructor(e){this.opts=e,this.doc=e.host.ownerDocument,b(C,w,this.doc);let t=this.doc;this.layer=t.createElement(`div`),this.layer.className=`vela-ui-layer vela-lp-layer`,this.layer.style.display=`none`;let n=t.createElement(`div`);n.className=`vela-lp`,this.layer.appendChild(n),this.panel=n;let r=t.createElement(`div`);r.className=`vela-lp-cols`,n.appendChild(r);let i=t.createElement(`div`);i.className=`vela-lp-layout`;let a=t.createElement(`div`);a.className=`vela-lp-heading`;let o=t.createElement(`span`);o.textContent=`Layout`;let s=t.createElement(`span`);s.className=`vela-lp-badge`,s.textContent=`?`,a.append(o,s),i.appendChild(a),this.infoTip=new ne(s,{host:e.host,placement:`bottom`,content:()=>this.tipNode()});let{el:c,squares:l}=ve(t);this.squares.push(...l),i.appendChild(c),this.presetsEl=t.createElement(`div`),this.presetsEl.className=`vela-lp-presets`,i.appendChild(this.presetsEl),r.appendChild(i);let u=t.createElement(`div`);u.className=`vela-lp-vsep`,r.appendChild(u);let d=t.createElement(`div`),f=t.createElement(`div`);f.className=`vela-lp-heading`,f.textContent=`Sync`,d.appendChild(f),this.syncEl=t.createElement(`div`),this.syncEl.className=`vela-lp-sync`,d.appendChild(this.syncEl),r.appendChild(d),c.addEventListener(`pointerdown`,e=>{let t=this.squareAt(e);if(!t)return;e.preventDefault();let{r:n,c:r}=this.squarePos(t);this.close(),this.opts.onSelectGrid(n+1,r+1)}),c.addEventListener(`pointermove`,e=>{let t=this.squareAt(e);if(!t)return;let{r:n,c:r}=this.squarePos(t);(this.hover?.rows!==n+1||this.hover?.cols!==r+1)&&(this.hover={rows:n+1,cols:r+1},this.render())}),c.addEventListener(`pointerleave`,()=>{this.hover&&(this.hover=null,this.render())}),e.trigger.addEventListener(`click`,()=>this.toggle()),e.trigger.setAttribute(`aria-haspopup`,`true`),e.trigger.setAttribute(`aria-expanded`,`false`),e.host.appendChild(this.layer)}toggle(){this.isOpen?this.close():this.open()}open(){this.isOpen||(this.isOpen=!0,this.exit?.cancel(),this.exit=null,this.hover=null,this.refresh(),this.layer.style.display=``,this.position(),this.opts.trigger.setAttribute(`aria-expanded`,`true`),this.doc.addEventListener(`pointerdown`,this.onDocPointerDown,!0),this.doc.addEventListener(`keydown`,this.onDocKeydown,!0),this.opts.onOpenChange?.(!0),this.isOpen&&re(this.panel,!0,`popover`,this.opts.trigger))}close(){this.isOpen&&(this.isOpen=!1,re(this.panel,!1,`popover`,this.opts.trigger),this.exit=ie(this.panel,()=>{this.exit=null,this.isOpen||(this.layer.style.display=`none`)}),this.opts.trigger.setAttribute(`aria-expanded`,`false`),this.doc.removeEventListener(`pointerdown`,this.onDocPointerDown,!0),this.doc.removeEventListener(`keydown`,this.onDocKeydown,!0),this.opts.onOpenChange?.(!1))}refresh(){this.isOpen&&(this.renderPresets(),this.renderSyncs(),this.render())}destroy(){this.close(),this.exit?.finish(),this.infoTip.destroy(),this.layer.remove()}squareAt(e){let t=e.target?.closest?.(`.vela-lp-sq`);return t instanceof HTMLButtonElement?t:null}squarePos(e){return{r:Number(e.dataset.r),c:Number(e.dataset.c)}}tipNode(){let e=this.doc.createElement(`div`);return e.className=`vela-lp-tip`,e.textContent=`Click a square to apply that columns × rows layout.`,e}render(){ye(this.squares,this.hover??this.opts.shape())}renderPresets(){let e=this.doc;this.presetsEl.replaceChildren();let t=this.opts.presets();this.presetsEl.style.display=t.length>0?``:`none`;for(let n of t){let t=e.createElement(`button`);t.className=`vela-lp-preset`,t.textContent=n.label,n.checked&&(t.dataset.checked=`1`),t.addEventListener(`click`,()=>{this.close(),this.opts.onSelectPreset(n.id)}),this.presetsEl.appendChild(t)}}renderSyncs(){let e=this.doc;this.syncEl.replaceChildren();for(let t of this.opts.syncs()){let n=e.createElement(`button`);n.className=`vela-lp-sync-row`;let r=e.createElement(`span`);r.className=`vela-lp-label`,r.textContent=t.label;let i=e.createElement(`span`);i.className=`vela-lp-switch`+(t.checked?` on`:``),i.setAttribute(`aria-hidden`,`true`),n.setAttribute(`role`,`switch`),n.setAttribute(`aria-checked`,String(t.checked)),n.append(r,i),n.addEventListener(`click`,()=>{this.opts.onToggleSync(t.id),this.renderSyncs()}),this.syncEl.appendChild(n)}}position(){let e=this.opts.host.getBoundingClientRect(),t=this.opts.trigger.getBoundingClientRect(),n=t.left-e.left,r=t.bottom-e.top+8,i=this.layer.offsetWidth;n+i>e.width-8&&(n=Math.max(8,e.width-8-i)),this.layer.style.left=`${n}px`,this.layer.style.top=`${r}px`}}})))()}function xe(e){return e.mobile??(e.align===`left`?`bar`:`menu`)}function Se(){return[...k.values()]}function Ce(){return[...A.values()].sort((e,t)=>(e.order??100)-(t.order??100))}function we(e){if(Ne.has(e))return O.get(e)}function D(e,t){let n=[...O.values()].filter(t=>t.target===e);return n.sort((e,t)=>(e.order??0)-(t.order??0)),t?n.filter(e=>!e.when||e.when(t)):n}function Te(){return[...Pe.values()].sort((e,t)=>(e.order??0)-(t.order??0))}function Ee(e,t){return n=>{let r=()=>e.indicators().find(e=>e.id===n),i=e=>({id:e.id,title:e.title,...e.source===void 0?{}:{source:e.source}}),a=r();if(!a)return[];let o=i(a);return Te().filter(e=>!e.when||e.when(o)).map(e=>({id:e.id,icon:e.icon,tooltip:e.tooltip,run:()=>e.run(t(),i(r()??a))}))}}function De(){return[...Fe.values()].sort((e,t)=>(e.order??0)-(t.order??0))}function Oe(e,t){return n=>{let r=e.indicators().find(e=>e.id===n);if(!r)return[];let i={id:r.id,title:r.title,...r.source===void 0?{}:{source:r.source}},a=[];for(let e of De()){let n=e.callout(i);n&&a.push({id:e.id,icon:n.icon,background:n.background,...n.color===void 0?{}:{color:n.color},tooltip:n.tooltip,...n.content===void 0?{}:{content:{...n.content.title===void 0?{}:{title:n.content.title},items:n.content.items.map(e=>e.type===`text`?e:{type:`button`,label:e.label,...e.primary===void 0?{}:{primary:e.primary},...e.close===void 0?{}:{close:e.close},run:()=>e.run(t(),i)})}}})}return a}}function ke(e){return[...Ie.values()].filter(t=>t.scope===e)}function Ae(){return Le}function je(e){return{...Object.fromEntries(Re),...e}}var O,k,A,Me,Ne,Pe,Fe,Ie,Le,Re;function j(){return(j=e((()=>{me(),O=new Map,k=new Map,A=new Map,Me=[`indicators`,`screenshot`],Ne=new Set(Me),new Set(ue),Pe=new Map,Fe=new Map,Ie=new Map,Re=new Map})))()}var M,ze,Be,Ve;function He(){return(He=e((()=>{r(),f(),te(),v(),y(),i(),M=[{id:`1D`,tf:`1`,preset:`1D`,bars:1500},{id:`7D`,tf:`5`,preset:`1W`,bars:2100},{id:`1M`,tf:`30`,preset:`1M`,bars:1500},{id:`3M`,tf:`60`,preset:`3M`,bars:2200},{id:`6M`,tf:`240`,preset:`6M`,bars:1150},{id:`YTD`,tf:`D`,preset:`YTD`,bars:400},{id:`1Y`,tf:`D`,preset:`1Y`,bars:400},{id:`5Y`,tf:`W`,preset:`5Y`,bars:300},{id:`ALL`,tf:`W`,preset:`ALL`,bars:5e3}],ze=`vela-widget-bottombar`,Be=`
.vela-widget-bottombar {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 38px;
    padding: 0 8px;
    border-top: 1px solid var(--vela-border);
    color: var(--vela-fg-muted);
    font-size: 12px;
    flex: none;
}
.vela-bb-range {
    all: unset;
    height: 24px;
    display: inline-flex;
    align-items: center;
    padding: 0 9px;
    border-radius: 4px;
    font-weight: 600;
    cursor: pointer;
}
.vela-bb-range:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-bb-range[data-active='1'] { color: var(--vela-fg-bright); background: var(--vela-hover); }
.vela-bb-spacer { flex: 1 1 auto; }
.vela-bb-clock { font-variant-numeric: tabular-nums; color: var(--vela-fg-bright); font-weight: 600; }
.vela-bb-tz {
    all: unset;
    height: 26px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px;
    border-radius: 4px;
    font-weight: 600;
    color: var(--vela-fg-bright);
    cursor: pointer;
}
.vela-bb-tz:hover { background: var(--vela-hover); }
.vela-bb-session { display: inline-flex; border: 1px solid var(--vela-border-strong); border-radius: 4px; overflow: hidden; margin-left: 6px; }
.vela-bb-session-btn {
    all: unset;
    height: 24px;
    display: inline-flex;
    align-items: center;
    padding: 0 8px;
    color: var(--vela-fg-muted);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
}
.vela-bb-session-btn:disabled { cursor: not-allowed; opacity: 0.55; }
.vela-bb-session-btn:not(:disabled):hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-bb-session-btn.is-active { color: var(--vela-fg); background: var(--vela-surface-elev); }
.vela-bb-session-btn.is-active:disabled { opacity: 0.8; }
.vela-bb-settings {
    all: unset;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 26px;
    margin-left: 6px;
    border-radius: 4px;
    cursor: pointer;
    color: var(--vela-fg-muted);
    font-size: 14px;
}
.vela-bb-settings:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
`,Ve=class{el;clockEl;tzLabelEl;tzButton;tzMenu;settingsTip=null;rangeButtons=new Map;sessionButtons=new Map;sessionEl=null;timezone;exchangeTimezone;unsubClock;constructor(e,t){this.timezone=t.timezone,this.exchangeTimezone=t.exchangeTimezone;let n=e.ownerDocument;b(ze,Be,n),this.el=n.createElement(`div`),this.el.className=`vela-widget-bottombar`;for(let e of M){let r=n.createElement(`button`);r.className=`vela-bb-range`,r.textContent=e.id,r.addEventListener(`click`,()=>{this.setActiveRange(e.id),t.onRange(e)}),this.rangeButtons.set(e.id,r),this.el.appendChild(r)}let r=n.createElement(`span`);r.className=`vela-bb-spacer`,this.tzButton=n.createElement(`button`),this.tzButton.className=`vela-bb-tz`,this.tzButton.setAttribute(`aria-label`,`Time zone`),this.clockEl=n.createElement(`span`),this.clockEl.className=`vela-bb-clock`,this.tzLabelEl=n.createElement(`span`),this.tzLabelEl.textContent=a(this.displayZone),this.tzButton.append(this.clockEl,this.tzLabelEl);let i=n.createElement(`span`);i.className=`vela-bb-session`,this.sessionEl=i,i.style.display=`none`,i.title=`Session — regular (RTH) vs extended (ETH) hours`;for(let[e,r]of[[`regular`,`RTH`],[`extended`,`ETH`]]){let a=n.createElement(`button`);a.className=`vela-bb-session-btn`+(e===`regular`?` is-active`:``),a.textContent=r,a.disabled=!0,a.addEventListener(`click`,()=>{a.disabled||(this.setSession({session:e,enabled:!0}),t.onSession?.(e))}),this.sessionButtons.set(e,a),i.appendChild(a)}let s=n.createElement(`button`);s.className=`vela-bb-settings`,s.appendChild(g(`gear`,n)),s.setAttribute(`aria-label`,`Chart settings`),t.onSettingsClick&&s.addEventListener(`click`,t.onSettingsClick),this.settingsTip=new ne(s,{content:`Chart settings`,triggerId:`vela-bb-settings`,host:e}),this.el.append(r,this.tzButton,i,s),e.appendChild(this.el),this.tzMenu=new _({trigger:this.tzButton,triggerId:`vela-bb-tz`,host:e,placement:`top-end`,items:this.tzItems(),onSelect:e=>{this.setTimezone(e,this.exchangeTimezone),t.onTimezone(e)}}),this.tick(),this.unsubClock=(t.clock??new o).onTick(()=>this.tick())}setTimezone(e,t){if(e===this.timezone&&t===this.exchangeTimezone)return;let n=e!==this.timezone;this.timezone=e,this.exchangeTimezone=t,this.tzLabelEl.textContent=a(this.displayZone),n&&this.tzMenu.setItems(this.tzItems()),this.tick()}get displayZone(){return c(this.timezone,this.exchangeTimezone)}setActiveRange(e){for(let[t,n]of this.rangeButtons)e!==null&&t===e?n.dataset.active=`1`:delete n.dataset.active}setSession(e){this.sessionEl&&(this.sessionEl.style.display=e.enabled?``:`none`);for(let[t,n]of this.sessionButtons)n.disabled=!e.enabled,n.classList.toggle(`is-active`,t===(e.enabled?e.session:`regular`))}destroy(){this.unsubClock(),this.tzMenu.destroy(),this.settingsTip?.destroy(),this.el.remove()}tzItems(){return n(this.timezone).map(e=>({id:e.value,label:e.label,checked:e.checked}))}tick(){try{this.clockEl.textContent=new Intl.DateTimeFormat(`en-GB`,{hour:`2-digit`,minute:`2-digit`,second:`2-digit`,hour12:!1,timeZone:this.displayZone}).format(new Date)}catch{this.clockEl.textContent=``}}}})))()}function Ue(e){let t=ge(e);return t?{label:t.label,icon:t.icon}:{label:String(e||`drawing`).replace(/(^|\s)\S/g,e=>e.toUpperCase()),icon:null}}function We(e){let{label:t}=Ue(e.type),n=e.text?.value?.trim();return n?`${t} — ${n}`:t}function Ge(e,t){if(e.kind===`price`)return mt;let n=e.indicators.find(e=>!e.ownScale)??e.indicators[0];return n?Ke(n,t):`Pane ${e.order+1}`}function Ke(e,t){return e.title||t(e.id)||e.id}function qe(e,t){return e.shorttitle||Ke(e,t)}function N(e){return e.items.flatMap(e=>e.kind===`row`?[e.row]:[])}function Je(e,t){return e.kind===`price`||t.kind===`price`?e.kind===t.kind:e.kind===t.kind&&e.id===t.id}function Ye(e){return e.kind===`draw`?[{kind:`drawing`,id:e.drawing.id}]:e.members.map(e=>({kind:`drawing`,id:e.id}))}function P(e){return e.kind===`unit`?Ye(e.unit):[e.row.kind===`price`?{kind:`price`}:{kind:`indicator`,id:e.row.id}]}function Xe(e){return e.items.flatMap(P)}function Ze(e,t){let n=0;for(let r=0;r<Math.min(t,e.items.length);r+=1)n+=P(e.items[r]).length;return n}function Qe(e,t,n){let r=0;for(let i of e.items){if(i.kind===`unit`&&i.unit.kind===`group`&&i.unit.group.id===t)return r+Math.min(n,i.unit.members.length);r+=P(i).length}return r}function $e(e,t,n){let r=e=>t.some(t=>Je(t,e)),i=n;e.forEach((e,t)=>{t<n&&r(e)&&--i});let a=e.filter(e=>!r(e));return a.splice(Math.max(0,Math.min(i,a.length)),0,...t),a}function et(e,t){return e.length===t.length&&e.every((e,n)=>Je(e,t[n]))}function tt(e){let t=e.length,n=null,r=[],i=[];return e.forEach((e,a)=>{let o=t-a;e.kind===`price`?n=o:e.kind===`indicator`?r.push({id:e.id,z:o}):i.push({id:e.id,z:o})}),{candleZ:n,series:r,drawings:i}}function nt(e,t,n=[]){let r=[...e.map(e=>e.z),...n];return{top:Math.max(t,0,...r),bottom:Math.min(t,0,...r)}}function rt(e,t,n){return e.filter(e=>t===`price`?e.paneId===`price`||!n.has(e.paneId):e.paneId===t).slice().reverse()}function F(e,t){return e.find(e=>e.ids.includes(t))??null}function it(e){return{allHidden:e.length>0&&e.every(e=>e.visible===!1),allLocked:e.length>0&&e.every(e=>e.locked===!0)}}function I(e,t){return e.length>0&&e.every(e=>F(t,e)===null)}function at(e){let t=new Set(e.map(e=>e.name));for(let n=1;n<=e.length;n+=1){let e=`Group ${n}`;if(!t.has(e))return e}return`Group ${e.length+1}`}function ot(e,t){return e.map(e=>({...e,ids:e.ids.filter(t)})).filter(e=>e.ids.length>0)}function st(e,t){return ot(e,e=>t.has(e))}function ct(e,t){let n=new Set(t);return ot(e,e=>!n.has(e))}function L(e,t,n){let r=new Set(n);return e.map(e=>{let i=e.ids.filter(e=>!r.has(e));return{...e,ids:e.id===t?[...i,...n]:i}}).filter(e=>e.ids.length>0)}function lt(e,t){let n=[],r=new Set;for(let i of e){if(r.has(i.id))continue;let a=F(t,i.id);if(a){let t=e.filter(e=>a.ids.includes(e.id));for(let e of t)r.add(e.id);n.push({kind:`group`,group:a,members:t})}else r.add(i.id),n.push({kind:`draw`,drawing:i})}return n}function ut(e){return e.kind===`draw`?e.drawing.zIndex:e.members[0]?.zIndex??0}function dt(e,t,n){let r=()=>({kind:`price`,label:e.priceLabel,visible:e.priceVisible}),i=t=>({kind:`indicator`,id:t.id,label:qe(t,e.handleTitle),visible:e.indicatorVisible(t.id),ownScale:t.ownScale}),a=n.map(e=>({kind:`unit`,unit:e}));if(!e.stackable){let e=t.indicators.map(e=>({kind:`row`,row:i(e)}));return t.kind===`price`&&e.unshift({kind:`row`,row:r()}),[...a,...e]}let o=new Map(e.zOrder.map(e=>[e.id,e.z])),s=t.indicators.map(e=>({item:{kind:`row`,row:i(e)},z:o.get(e.id)??0}));if(t.kind===`price`&&s.push({item:{kind:`row`,row:r()},z:e.candleZ}),s.sort((e,t)=>t.z-e.z),!e.interleave)return[...a,...s.map(e=>e.item)];let c=[...s,...n.map(e=>({item:{kind:`unit`,unit:e},z:ut(e)}))];return c.sort((e,t)=>e.z===t.z?Number(e.item.kind===`unit`)-Number(t.item.kind===`unit`):t.z-e.z),c.map(e=>e.item)}function ft(e){let t=new Set(e.panes.map(e=>e.id));return e.panes.map(n=>({id:n.id,kind:n.kind,label:Ge(n,e.handleTitle),order:n.order,collapsed:n.collapsed,maximized:n.maximized,items:dt(e,n,lt(rt(e.drawings,n.id,t),e.groups))}))}function pt(e){return e.every(e=>e.items.every(e=>e.kind===`row`&&e.row.kind===`price`))}var R,mt;function ht(){return(ht=e((()=>{_e(),R=`price`,mt=`Main chart`})))()}function gt(e,t){for(let n=0;n<e.length;n+=1){let r=e[n].getBoundingClientRect();if(t<r.top+r.height/2)return n}return e.length}var _t,vt,yt,bt,xt,St;function Ct(){return(Ct=e((()=>{y(),v(),f(),pe(),d(),ht(),S(),_t=`vela-widget-objtree`,vt=`
/* One pane's block. The transparent border reserves the drop-target outline. */
.vela-ot-pane {
    border: 1px solid transparent;
    border-radius: 6px;
    margin: 2px 0;
}
.vela-ot-panehead { display: flex; align-items: center; gap: 2px; padding: 5px 6px; }
.vela-ot-panename {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--vela-fg-muted);
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
}
.vela-ot-panesep { height: 1px; background: var(--vela-border); margin: 6px 8px; }

.vela-ot-row {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 6px 6px;
    border-radius: 6px;
    cursor: default;
}
.vela-ot-row:hover { background: var(--vela-hover); }
.vela-ot-row > .vela-icon { color: var(--vela-fg-muted); width: 14px; height: 14px; font-size: 14px; justify-content: center; flex: none; }
/* Drawing glyphs come from the type registry at toolbar scale — bring them down to row size. */
.vela-ot-row > .vela-icon svg { width: 14px; height: 14px; }
.vela-ot-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-ot-row[data-hidden] .vela-ot-name,
.vela-ot-row[data-hidden] > .vela-icon { opacity: 0.45; }
/* Two different states, and both can be true at once: "picked" is what the panel has selected
   (the group/duplicate candidates), "selected" mirrors what the CHART has selected. */
.vela-ot-row[data-picked] { background: var(--vela-active); }
.vela-ot-row[data-picked] .vela-ot-name { color: var(--vela-fg-bright); }
.vela-ot-row[data-selected] { box-shadow: inset 2px 0 0 var(--vela-accent); }
.vela-ot-avatar {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--vela-fg-on-fill);
    font-size: 10px;
    font-weight: 700;
}
/* "scale": this indicator draws against its own price scale, not the pane's. */
.vela-ot-tag {
    flex: none;
    font-size: 9px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--vela-fg-muted);
    background: var(--vela-hover);
    border-radius: 3px;
    padding: 1px 4px;
}
/* One row's actions, kept in a tight cluster: they read as one control group, and the row's
   own wider gap stays between the label and them. */
.vela-ot-acts { display: flex; align-items: center; gap: 0; flex: none; }
.vela-ot-btn {
    all: unset;
    cursor: pointer;
    flex: none;
    width: 20px;
    height: 20px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 3px;
    color: var(--vela-fg-muted);
    font-size: 12px;
    visibility: hidden;
}
.vela-ot-row:hover .vela-ot-btn,
.vela-ot-panehead:hover .vela-ot-btn { visibility: visible; }
/* An engaged action stays out: hidden and locked are states, and a state the user can only
   see by hovering is a state they will not find. */
.vela-ot-row .vela-ot-btn[data-engaged] { visibility: visible; color: var(--vela-fg); }
.vela-ot-btn:hover:not(:disabled) { background: var(--vela-active); color: var(--vela-fg-bright); }
.vela-ot-btn:disabled { opacity: 0.35; cursor: default; }
.vela-ot-empty { padding: 20px 10px; text-align: center; color: var(--vela-fg-muted); font-size: 12px; }

/* ── drawing groups ── */
/* One top-level entry in a pane's drawing list: a lone drawing, or a whole group block. No
   border of its own — units stack flush, so consecutive highlighted rows read as one block; the
   drop-into-group outline is drawn inside the box instead (see the drag-and-drop rules). */
.vela-ot-unit { border-radius: 6px; }
/* Adjacent picked rows merge into one contiguous highlight: the shared edge loses its rounding. */
.vela-ot-unit:has(> .vela-ot-row[data-picked]) + .vela-ot-unit > .vela-ot-row[data-picked] { border-top-left-radius: 0; border-top-right-radius: 0; }
.vela-ot-unit:has(+ .vela-ot-unit > .vela-ot-row[data-picked]) > .vela-ot-row[data-picked] { border-bottom-left-radius: 0; border-bottom-right-radius: 0; }
.vela-ot-row[data-row-kind='group'] > .vela-icon { width: 12px; font-size: 11px; }
/* A member sits indented under its group's header. */
.vela-ot-subrow { padding-left: 26px; }
.vela-ot-rename {
    flex: 1;
    min-width: 0;
    padding: 1px 4px;
    border: 1px solid var(--vela-accent);
    border-radius: var(--vela-radius-sm);
    background: var(--vela-surface-elev);
    color: var(--vela-fg-bright);
    font: inherit;
}
/* The selection bar. Always there — the actions it holds are the panel's, not a row's, so they
   stay in place and simply go dim until a drawing is selected. It stays put at the top of the
   list while the list scrolls under it, so they never scroll out of reach. */
.vela-ot-selbar {
    position: sticky;
    top: -8px;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 2px;
    margin: -8px -8px 6px;
    padding: 6px 8px;
    border-bottom: 1px solid var(--vela-border);
    background: var(--vela-bg);
}
.vela-ot-selcount { flex: 1; min-width: 0; color: var(--vela-fg-muted); font-size: 11px; }
.vela-ot-selbar .vela-ot-btn { visibility: visible; width: 24px; height: 22px; }
.vela-ot-selbar .vela-ot-btn[data-icon='group'] .vela-icon { width: 16px; height: 16px; font-size: 16px; }

/* ── drag-and-drop ── */
.vela-ot-row[data-drag] { cursor: grab; }
.vela-ot .vela-panel-body[data-dragging] .vela-ot-row[data-drag] { cursor: grabbing; }
/* The row in flight fades: the ghost under the pointer is the thing being moved. */
.vela-ot-row[data-source] { opacity: 0.4; }
/* Buttons would only invite a click that a drag is about to swallow. */
.vela-ot .vela-panel-body[data-dragging] .vela-ot-btn { visibility: hidden; }

/* The band between two pane blocks: a hairline at rest, a bright bar when dropping there
   would open a new pane. Doubles as the plain separator when dragging isn't available. */
.vela-ot-gap { position: relative; height: 11px; border-radius: 3px; margin: 0 8px; }
.vela-ot-gap::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: 1px;
    background: var(--vela-border);
    transform: translateY(-50%);
}
.vela-ot-gap[data-drop] { height: 4px; background: var(--vela-fg-bright); }
.vela-ot-gap[data-drop]::before { display: none; }
/* A whole container accepts the drop: merging into a pane, or a pane with no drawings yet.
   The pane block's transparent border reserves the room for this outline; a group unit has no
   border to color, so it draws the same line as an inset outline (no layout footprint). */
.vela-ot [data-drop='target'] { border-color: var(--vela-fg-bright); background: var(--vela-hover); }
.vela-ot-unit[data-drop='target'] { outline: 1px solid var(--vela-fg-bright); outline-offset: -1px; }
/* Where a reorder would insert. */
.vela-ot [data-drop='before'] { box-shadow: inset 0 2px 0 var(--vela-fg-bright); }
.vela-ot [data-drop='after'] { box-shadow: inset 0 -2px 0 var(--vela-fg-bright); }

.vela-ot-ghost {
    position: fixed;
    z-index: 9999;
    pointer-events: none;
    max-width: 220px;
    padding: 3px 10px;
    border: 1px solid var(--vela-fg-bright);
    border-radius: var(--vela-radius-sm);
    background: var(--vela-surface-overlay);
    color: var(--vela-fg);
    box-shadow: var(--vela-shadow);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}
`,yt=[`indicator:added`,`indicator:removed`,`indicator:moved`,`indicator:visibility`,`pane:changed`,`drawing:created`,`drawing:edited`,`drawing:removed`],bt=4,xt=class{actions=new Map;seq=0;entry(e,t,n,r=!1){let i=this.next();return this.actions.set(i,n),{id:i,label:e,icon:t,separatorBefore:r}}submenu(e,t,n,r=!1){return{id:this.next(),label:e,icon:t,submenu:n,separatorBefore:r}}next(){return this.seq+=1,`ot${this.seq}`}},St=class extends x{iconFor;chart=null;selectedDrawings=new Set;symbolName=``;symbolRaw=``;groupsPerChart=new WeakMap;collapsed=new Set;picked=new Set;renaming=null;syncingSelection=!1;groupSeq=0;unsubs=[];get groups(){return(this.chart===null?void 0:this.groupsPerChart.get(this.chart))??[]}set groups(e){this.chart&&this.groupsPerChart.set(this.chart,e)}pass=null;menu=null;menuActions=new Map;drag=null;constructor(e,t){super(e,`Object tree`,`vela-ot`),this.iconFor=t,b(_t,vt,e.ownerDocument),this.body.addEventListener(`contextmenu`,e=>this.onContextMenu(e)),this.body.addEventListener(`pointerdown`,e=>this.onPointerDown(e))}toggle(e=!this.open,t=!1){super.toggle(e,t),e&&this.refresh()}setSymbol(e){this.symbolRaw=e,this.symbolName=u(e).ticker}onChart(e){this.detach(),this.chart=e;for(let t of yt)this.unsubs.push(e.on(t,()=>this.refresh()));this.unsubs.push(e.on(`drawing:selected`,({ids:e})=>{this.selectedDrawings=new Set(e),this.syncingSelection||(this.picked=new Set(e)),this.refresh()})),this.refresh()}destroy(){this.detach(),this.endDrag(!1),this.menu?.destroy(),this.menu=null,super.destroy()}detach(){for(let e of this.unsubs)e();this.unsubs=[],this.chart=null}snapshot(e,t){let n=e.renderer.supports(`seriesOrder`)&&e.renderer.supports(`candleZOrder`);return{panes:e.panes.list(),indicatorVisible:e=>t(e)?.visible!==!1,handleTitle:e=>t(e)?.title,stackable:n,interleave:n&&e.drawings.supported&&e.renderer.capabilities.drawingDepth===!0,zOrder:n?e.renderer.get(`seriesOrder`)??[]:[],candleZ:n&&Number(e.renderer.get(`candleZOrder`))||0,priceLabel:this.symbolName||`Price`,priceVisible:e.renderer.get(`candleVisible`)!==!1,drawings:e.drawings.supported?e.drawings.all():[],groups:this.groups}}refresh(){this.drag?.active!==!0&&this.renaming===null&&this.render()}render(){if(this.el.hidden||!this.chart)return;let e=this.chart;this.prune(e);let t=new Map(e.indicators().map(e=>[e.id,e])),n=this.snapshot(e,e=>t.get(e)),r=ft(n),i={chart:e,handle:e=>t.get(e),stackable:n.stackable,repanable:e.panes.supported,interleave:n.interleave,panes:r};this.pass=i,this.body.replaceChildren();let a=this.el.ownerDocument;this.body.appendChild(this.selectionBar(i)),r.forEach((e,t)=>{t>0&&this.body.appendChild(this.gapEl(i,r[t-1].id,e.id)),this.body.appendChild(this.paneBlock(i,e))});let o=r[r.length-1];if(o&&i.repanable&&this.body.appendChild(this.gapEl(i,o.id,void 0)),pt(r)){let e=a.createElement(`div`);e.className=`vela-ot-empty`,e.textContent=`Add an indicator or a drawing to populate the tree`,this.body.appendChild(e)}}selectionBar(e){let t=this.el.ownerDocument,n=t.createElement(`div`);n.className=`vela-ot-selbar`;let r=[...this.picked],i=I(r,this.groups);n.appendChild(this.btn({icon:`group`,title:r.length===0?`Group the selected drawings`:i?`Group ${r.length===1?`this drawing`:`these drawings`}`:`Already in a group`,disabled:!i,run:()=>this.makeGroup(r)})),n.appendChild(this.btn({icon:`clone`,title:r.length===0?`Duplicate the selected drawings`:`Duplicate`,disabled:r.length===0,run:()=>{for(let t of r)this.cloneInto(e,t);this.render()}}));let a=t.createElement(`span`);return a.className=`vela-ot-selcount`,a.textContent=r.length>1?`${r.length} selected`:``,n.appendChild(a),n}gapEl(e,t,n){let r=this.el.ownerDocument.createElement(`div`);return e.repanable?(r.className=`vela-ot-gap`,n!==void 0&&(r.dataset.before=n),t!==void 0&&(r.dataset.after=t),r):(r.className=`vela-ot-panesep`,r)}paneBlock(e,t){let n=this.el.ownerDocument,r=n.createElement(`div`);r.className=`vela-ot-pane`,r.dataset.pane=t.id,r.dataset.kind=t.kind,r.appendChild(this.paneHead(e,t));let i=n.createElement(`div`);i.className=`vela-ot-stack`;for(let n of t.items)i.appendChild(n.kind===`row`?this.rowEl(e,t,n.row):this.unitEl(e,t,n.unit));return r.appendChild(i),r}unitEl(e,t,n){let r=this.el.ownerDocument.createElement(`div`);if(r.className=`vela-ot-unit`,n.kind===`draw`)r.appendChild(this.drawRow(e,n.drawing));else if(r.dataset.group=n.group.id,r.appendChild(this.groupRow(e,t,n.group)),!this.collapsed.has(n.group.id))for(let t of n.members)r.appendChild(this.drawRow(e,t,!0));return r}paneHead(e,t){let n=this.el.ownerDocument,{chart:r}=e,i=n.createElement(`div`);i.className=`vela-ot-panehead`;let a=n.createElement(`span`);if(a.className=`vela-ot-panename`,a.textContent=t.label,a.title=t.label,i.appendChild(a),!r.panes.supported)return i;let o=n.createElement(`span`);o.className=`vela-ot-acts`,i.appendChild(o);let s=(e,t,n)=>{o.appendChild(this.btn({icon:e,title:t,run:n}))};return t.kind!==`price`&&(t.order>1&&s(`arrow-up`,`Move pane up`,()=>r.panes.move(t.id,`up`)),t.order<e.panes.length-1&&s(`arrow-down`,`Move pane down`,()=>r.panes.move(t.id,`down`)),s(t.collapsed?`expand`:`collapse`,t.collapsed?`Expand pane`:`Collapse pane`,()=>r.panes.collapse(t.id,!t.collapsed))),s(t.maximized?`restore`:`maximize`,t.maximized?`Restore panes`:`Maximize pane`,()=>r.panes.maximize(t.maximized?null:t.id)),i}rowEl(e,t,n){let r=this.el.ownerDocument,{chart:i}=e;if(n.kind===`price`){let a=this.symbolName.replace(/[-_/]?(USDT|USDC|USD1|USDS|BUSD|USD|EUR|PERP)$/i,``)||this.symbolName,o=se(r,a||`P`,this.symbolName||`Price`,`vela-ot-avatar`,this.symbolRaw?this.iconFor?.(this.symbolRaw):void 0),s=this.row(o,n.label,n.visible,[{icon:n.visible?`eye`:`eye-off`,title:n.visible?`Hide`:`Show`,engaged:!n.visible,run:()=>{i.renderer.set(`candleVisible`,!n.visible),this.refresh()}}]);return s.dataset.rowKind=`price`,s.dataset.pane=t.id,e.stackable&&(s.dataset.drag=`1`,s.title=`Drag to change what draws in front`),s}let a=e.handle(n.id),o=this.row(g(`indicators`,r),n.label,n.visible,[{icon:n.visible?`eye`:`eye-off`,title:n.visible?`Hide`:`Show`,engaged:!n.visible,run:()=>{a?.setVisible(!n.visible),this.refresh()}},{icon:`trash`,title:`Remove`,run:()=>{a?.remove(),this.refresh()}}],n.ownScale?`scale`:void 0);return o.dataset.rowKind=`indicator`,o.dataset.id=n.id,o.dataset.pane=t.id,(e.repanable||e.stackable)&&(o.dataset.drag=`1`,o.title=e.repanable?`Drag to another pane, or between panes for a new one`:`Drag to change what draws in front`),o}groupRow(e,t,n){let r=this.el.ownerDocument,i=this.collapsed.has(n.id),a=e.chart.drawings.all().filter(e=>n.ids.includes(e.id)),{allHidden:o,allLocked:s}=it(a),c=[...n.ids],l=this.row(g(i?`chevron-right`:`chevron-down`,r),n.name,!o,[{icon:s?`lock`:`unlock`,title:s?`Unlock all`:`Lock all`,engaged:s,run:()=>this.setMembers(e,c,{locked:!s})},{icon:o?`eye-off`:`eye`,title:o?`Show all`:`Hide all`,engaged:o,run:()=>this.setMembers(e,c,{visible:o})},{icon:`trash`,title:`Remove all`,run:()=>this.removeGroup(e,n.id,!0)}]);if(l.dataset.rowKind=`group`,l.dataset.id=n.id,l.dataset.pane=t.id,l.title=`${a.length} drawing${a.length===1?``:`s`} — drag to move them together`,this.renaming===n.id){let e=l.querySelector(`.vela-ot-name`),t=r.createElement(`input`);t.className=`vela-ot-rename`,t.value=n.name,e?.replaceWith(t),queueMicrotask(()=>{t.focus(),t.select()}),t.addEventListener(`keydown`,e=>{e.key===`Enter`?(e.preventDefault(),this.commitRename(n.id,t.value)):e.key===`Escape`?(this.renaming=null,this.render()):e.key===` `&&e.stopPropagation()}),t.addEventListener(`blur`,()=>this.commitRename(n.id,t.value))}else l.dataset.drag=`1`,l.addEventListener(`click`,()=>{i?this.collapsed.delete(n.id):this.collapsed.add(n.id),this.render()});return l}drawRow(e,t,n=!1){let r=this.el.ownerDocument,{chart:i}=e,a=Ue(t.type).icon,o;a?(o=r.createElement(`span`),o.className=`vela-icon`,o.setAttribute(`aria-hidden`,`true`),o.innerHTML=a):o=g(`pen`,r);let s=this.row(o,We(t),t.visible,[{icon:t.locked?`lock`:`unlock`,title:t.locked?`Unlock`:`Lock`,engaged:t.locked,run:()=>{i.drawings.lock(t.id,!t.locked),this.refresh()}},{icon:t.visible?`eye`:`eye-off`,title:t.visible?`Hide`:`Show`,engaged:!t.visible,run:()=>{i.drawings.show(t.id,!t.visible),this.refresh()}},{icon:`trash`,title:`Remove`,run:()=>{i.drawings.remove(t.id),this.refresh()}}]);return s.dataset.rowKind=`drawing`,s.dataset.id=t.id,s.dataset.pane=t.paneId,s.dataset.drag=`1`,s.title=`Drag to restack, or onto another pane to move it there`,n&&s.classList.add(`vela-ot-subrow`),this.selectedDrawings.has(t.id)&&(s.dataset.selected=`1`),this.picked.has(t.id)&&(s.dataset.picked=`1`),s.addEventListener(`click`,e=>this.onDrawClick(e,t.id)),s}onDrawClick(e,t){e.ctrlKey||e.metaKey?this.picked.has(t)?this.picked.delete(t):this.picked.add(t):this.picked.has(t)&&this.picked.size===1?this.picked.clear():(this.picked.clear(),this.picked.add(t)),this.selectOnChart([...this.picked]),this.render()}selectOnChart(e){let t=this.chart;if(t?.drawings.supported){this.syncingSelection=!0;try{t.drawings.select(e)}finally{this.syncingSelection=!1}}}row(e,t,n,r,i){let a=this.el.ownerDocument,o=a.createElement(`div`);o.className=`vela-ot-row`,n||(o.dataset.hidden=`1`);let s=a.createElement(`span`);if(s.className=`vela-ot-name`,s.textContent=t,s.title=t,o.append(e,s),i){let e=a.createElement(`span`);e.className=`vela-ot-tag`,e.textContent=i,e.title=`Draws against its own price scale`,o.appendChild(e)}let c=a.createElement(`span`);c.className=`vela-ot-acts`;for(let e of r)c.appendChild(this.btn(e));return o.appendChild(c),o}btn(e){let t=this.el.ownerDocument,n=t.createElement(`button`);return n.className=`vela-ot-btn`,n.dataset.icon=e.icon,e.engaged&&(n.dataset.engaged=`1`),e.disabled&&(n.disabled=!0),n.title=e.title,n.appendChild(g(e.icon,t)),n.addEventListener(`click`,t=>{t.stopPropagation(),e.disabled||e.run()}),n}makeGroup(e){I(e,this.groups)&&(this.groupSeq+=1,this.groups=[...this.groups,{id:`grp-${this.groupSeq}`,name:at(this.groups),ids:[...e]}],this.picked.clear(),this.render())}commitRename(e,t){if(this.renaming!==e)return;let n=t.trim();this.groups=this.groups.map(t=>t.id===e&&n!==``?{...t,name:n}:t),this.renaming=null,this.render()}removeGroup(e,t,n){let r=this.groups.find(e=>e.id===t);if(this.groups=this.groups.filter(e=>e.id!==t),this.collapsed.delete(t),n&&r){for(let e of r.ids)this.picked.delete(e);e.chart.drawings.removeMany(r.ids)}this.render()}setMembers(e,t,n){t.length!==0&&(e.chart.drawings.updateMany(t.map(e=>({id:e,patch:n}))),this.render())}cloneInto(e,t){let{chart:n}=e;if(!n.drawings.supported)return;let r=new Set(n.drawings.all().map(e=>e.id));n.drawings.clone(t);let i=n.drawings.all().find(e=>!r.has(e.id)),a=F(this.groups,t);a&&i&&(this.groups=L(this.groups,a.id,[i.id]))}onPointerDown(e){if(e.button!==0||this.drag)return;let t=e.target;if(t.closest(`.vela-ot-btn`))return;let n=t.closest(`.vela-ot-row[data-drag]`);if(!n||t.closest(`.vela-ot-rename`))return;let r=n.dataset.rowKind;if(r!==`price`&&r!==`indicator`&&r!==`drawing`&&r!==`group`)return;let i=this.el.ownerDocument.defaultView;if(!i)return;let a={kind:r,id:n.dataset.id??null,fromPane:n.dataset.pane??`price`,label:n.querySelector(`.vela-ot-name`)?.textContent??`object`,startX:e.clientX,startY:e.clientY,active:!1,ghost:null,drop:null,onMove:e=>this.onDragMove(e),onUp:()=>this.endDrag(!0),onCancel:()=>this.endDrag(!1)};this.drag=a,i.addEventListener(`pointermove`,a.onMove),i.addEventListener(`pointerup`,a.onUp),i.addEventListener(`pointercancel`,a.onCancel),e.preventDefault()}onDragMove(e){let t=this.drag;if(t){if(!t.active){if(Math.hypot(e.clientX-t.startX,e.clientY-t.startY)<bt)return;this.beginDrag(t)}t.ghost&&(t.ghost.style.left=`${e.clientX+12}px`,t.ghost.style.top=`${e.clientY+8}px`),t.drop=this.resolveDrop(t,e.clientX,e.clientY),this.paintDropHint(t.drop)}}beginDrag(e){e.active=!0,this.body.dataset.dragging=`1`;let t=this.sourceRow(e);t&&(t.dataset.source=`1`);let n=this.el.ownerDocument.createElement(`div`);n.className=`vela-ot-ghost`,n.textContent=e.label,this.uiHost().appendChild(n),e.ghost=n}sourceRow(e){for(let t of this.body.querySelectorAll(`.vela-ot-row`))if(t.dataset.rowKind===e.kind&&(e.id===null||t.dataset.id===e.id))return t;return null}resolveDrop(e,t,n){let r=this.pass;if(!r)return null;if(e.kind===`indicator`)for(let e of this.body.querySelectorAll(`.vela-ot-gap`)){let r=e.getBoundingClientRect();if(n>=r.top-4&&n<=r.bottom+4&&t>=r.left&&t<=r.right)return{kind:`newPane`,before:e.dataset.before,after:e.dataset.after,el:e}}for(let t of this.body.querySelectorAll(`.vela-ot-pane`)){let i=t.getBoundingClientRect();if(n<i.top||n>i.bottom)continue;let a=t.dataset.pane??`price`;if(e.kind===`price`&&t.dataset.kind!==`price`)return null;if(e.kind===`indicator`&&!r.stackable)return a===e.fromPane?null:{kind:`merge`,paneId:a,el:t};let o=[...t.querySelector(`:scope > .vela-ot-stack`)?.children??[]];if(e.kind===`drawing`)for(let e of o){let t=e.dataset.group;if(t===void 0)continue;let r=e.getBoundingClientRect();if(n<r.top||n>r.bottom)continue;let i=[...e.querySelectorAll(`:scope > .vela-ot-subrow`)];return{kind:`intoGroup`,paneId:a,groupId:t,memberSlot:gt(i,n),subrows:i,el:e}}let s=gt(o,n);if((e.kind===`drawing`||e.kind===`group`)&&!r.interleave){let e=r.panes.find(e=>e.id===a),t=e?e.items.findIndex(e=>e.kind===`row`):-1;t>=0&&(s=Math.min(s,t))}return{kind:`slot`,paneId:a,slot:s,els:o,el:t}}return null}paintDropHint(e){for(let e of this.body.querySelectorAll(`[data-drop]`))delete e.dataset.drop;if(!e)return;if(e.kind===`newPane`){e.el.dataset.drop=`gap`;return}if(e.kind===`merge`){e.el.dataset.drop=`target`;return}if(e.kind===`intoGroup`){e.el.dataset.drop=`target`;let t=e.subrows[e.memberSlot];t?t.dataset.drop=`before`:e.subrows.length>0&&(e.subrows[e.subrows.length-1].dataset.drop=`after`);return}let t=e.els[e.slot];e.els.length===0?e.el.dataset.drop=`target`:t?t.dataset.drop=`before`:e.els[e.els.length-1].dataset.drop=`after`}endDrag(e){let t=this.drag;if(this.drag=null,!t)return;let n=this.el.ownerDocument.defaultView;if(n?.removeEventListener(`pointermove`,t.onMove),n?.removeEventListener(`pointerup`,t.onUp),n?.removeEventListener(`pointercancel`,t.onCancel),!t.active)return;t.ghost?.remove(),delete this.body.dataset.dragging;let r=this.sourceRow(t);r&&delete r.dataset.source,this.paintDropHint(null),e&&t.drop&&this.applyDrop(t,t.drop),this.refresh()}applyDrop(e,t){let n=this.pass;if(!n)return;let{chart:r}=n;switch(t.kind){case`merge`:e.id!==null&&t.paneId!==e.fromPane&&r.panes.moveIndicator(e.id,t.paneId===`price`?`price`:{pane:t.paneId});return;case`newPane`:{let i=n.panes.find(t=>t.id===e.fromPane);if(i!==void 0&&i.kind!==`price`&&N(i).length<=1&&(t.before===e.fromPane||t.after===e.fromPane))return;e.id!==null&&r.panes.moveIndicator(e.id,{newPane:{before:t.before,after:t.after}});return}case`slot`:case`intoGroup`:this.applySlotDrop(n,e,t);return}}applySlotDrop(e,t,n){let{chart:r}=e,i=e.panes.find(e=>e.id===n.paneId);if(!i||(t.kind===`drawing`||t.kind===`group`)&&!r.drawings.supported)return;let a=t.kind===`price`?[{kind:`price`}]:t.kind===`indicator`?[{kind:`indicator`,id:t.id}]:this.draggedDrawings(e,t).map(e=>({kind:`drawing`,id:e}));if(a.length===0||t.kind!==`price`&&t.id===null)return;t.kind===`indicator`&&t.fromPane!==n.paneId&&r.panes.moveIndicator(t.id,n.paneId===`price`?`price`:{pane:n.paneId});let o=Xe(i),s=$e(o,a,n.kind===`intoGroup`?Qe(i,n.groupId,n.memberSlot):Ze(i,n.slot));t.kind===`drawing`&&(this.groups=n.kind===`intoGroup`?L(this.groups,n.groupId,[t.id]):ct(this.groups,[t.id]));let c=new Map(r.drawings.all().map(e=>[e.id,e])),l=new Set(a.flatMap(e=>e.kind===`drawing`?[e.id]:[])),u=[...l].some(e=>c.get(e)?.paneId!==n.paneId);(!et(o,s)||u)&&this.writeStack(e,n.paneId,s,l)}writeStack(e,t,n,r){let{chart:i}=e,a=new Map(i.drawings.all().map(e=>[e.id,e])),o=tt(n);if(e.stackable){o.candleZ!==null&&i.renderer.set(`candleZOrder`,o.candleZ);for(let e of o.series)i.renderer.set(`seriesOrder`,{id:e.id,z:e.z})}o.drawings.length>0&&i.drawings.updateMany(o.drawings.map(({id:e,z:n})=>({id:e,patch:{zIndex:n,...r.has(e)&&a.get(e)?.paneId!==t?{paneId:t}:{}}})))}restackGroup(e,t,n){let r=new Set(t.ids),i=e.chart.drawings.all().filter(e=>r.has(e.id)),a=i[0]?.paneId??`price`,o=e.panes.find(e=>e.id===a)??e.panes.find(e=>e.kind===`price`);if(!o||i.length===0)return;let s=i.map(e=>({kind:`drawing`,id:e.id})).reverse(),c=Xe(o),l=$e(c,s,n===`front`?0:c.length);et(c,l)||(this.writeStack(e,o.id,l,new Set),this.refresh())}draggedDrawings(e,t){if(t.id===null)return[];if(t.kind!==`group`)return[t.id];let n=this.groups.find(e=>e.id===t.id);if(!n)return[];let r=new Set(n.ids);return e.chart.drawings.all().filter(e=>r.has(e.id)).map(e=>e.id).reverse()}onContextMenu(e){let t=this.pass;if(!t)return;let n=e.target.closest(`.vela-ot-row`);if(!n)return;e.preventDefault();let r=new xt,i=this.itemsForRow(r,t,n);if(i.length===0)return;this.menuActions=r.actions;let a=this.ensureMenu();a.setItems(i),a.openAt(e.clientX,e.clientY)}itemsForRow(e,t,n){let r=n.dataset.pane??`price`,i=n.dataset.id;switch(n.dataset.rowKind){case`price`:return this.priceMenu(e,t);case`indicator`:{let n=i===void 0?void 0:this.findIndicatorRow(t,i);return n?this.indicatorMenu(e,t,n,r):[]}case`drawing`:{let n=i===void 0?void 0:t.chart.drawings.all().find(e=>e.id===i);return n?this.drawingMenu(e,t,n):[]}case`group`:{let n=i===void 0?void 0:this.groups.find(e=>e.id===i);return n?this.groupMenu(e,t,n):[]}default:return[]}}uiHost(){return this.el.closest(`.vela-ui`)??this.el}ensureMenu(){return this.menu||=new _({host:this.uiHost(),items:[],onSelect:e=>this.menuActions.get(e)?.()}),this.menu}findIndicatorRow(e,t){for(let n of e.panes)for(let e of N(n))if(e.kind===`indicator`&&e.id===t)return e}priceMenu(e,t){let{chart:n}=t,r=n.renderer.get(`candleVisible`)!==!1,i=[e.entry(r?`Hide`:`Show`,r?`eye-off`:`eye`,()=>{n.renderer.set(`candleVisible`,!r),this.refresh()})];return t.stackable&&(i.push(e.entry(`Bring to front`,`arrow-up`,()=>{n.renderer.set(`candleZOrder`,this.stackBounds(t,R).top+1),this.refresh()},!0)),i.push(e.entry(`Send to back`,`arrow-down`,()=>{n.renderer.set(`candleZOrder`,this.stackBounds(t,R).bottom-1),this.refresh()}))),i}stackBounds(e,t){let{chart:n}=e,r=e.interleave?n.drawings.all().filter(e=>e.paneId===t).map(e=>e.zIndex):[];return nt(n.renderer.get(`seriesOrder`)??[],Number(n.renderer.get(`candleZOrder`))||0,r)}indicatorMenu(e,t,n,r){let{chart:i}=t,a=t.handle(n.id),o=[e.entry(n.visible?`Hide`:`Show`,n.visible?`eye-off`:`eye`,()=>{a?.setVisible(!n.visible),this.refresh()})];if(i.renderer.supportsIndicatorSettings&&o.push(e.entry(`Indicator settings`,`gear`,()=>i.renderer.openIndicatorSettings(n.id))),i.panes.supported){let i=this.moveItems(e,t,n.id,r);i.length>0&&o.push(e.submenu(`Move to`,`move-vertical`,i))}return t.stackable&&(o.push(e.entry(`Bring to front`,`arrow-up`,()=>i.renderer.set(`seriesOrder`,{id:n.id,z:this.stackBounds(t,r).top+1}),!0)),o.push(e.entry(`Send to back`,`arrow-down`,()=>i.renderer.set(`seriesOrder`,{id:n.id,z:this.stackBounds(t,r).bottom-1})))),o.push(e.entry(`Remove`,`trash`,()=>{a?.remove(),this.refresh()},!0)),o}moveItems(e,t,n,r){let{chart:i}=t,a=[];for(let o of t.panes)o.id!==r&&a.push(e.entry(o.label,void 0,()=>i.panes.moveIndicator(n,o.kind===`price`?`price`:{pane:o.id})));let o=t.panes.find(e=>e.id===r);return o!==void 0&&o.kind!==`price`&&N(o).length<=1||(r!==`price`&&a.push(e.entry(`New pane above`,void 0,()=>i.panes.moveIndicator(n,{newPane:{before:r}}))),a.push(e.entry(`New pane below`,void 0,()=>i.panes.moveIndicator(n,{newPane:{after:r}})))),a}drawingMenu(e,t,n){let{chart:r}=t,i=[e.entry(n.visible?`Hide`:`Show`,n.visible?`eye-off`:`eye`,()=>{r.drawings.show(n.id,!n.visible),this.refresh()}),e.entry(n.locked?`Unlock`:`Lock`,n.locked?`unlock`:`lock`,()=>{r.drawings.lock(n.id,!n.locked),this.refresh()}),e.entry(`Duplicate`,`clone`,()=>{this.cloneInto(t,n.id),this.render()}),e.entry(`Bring to front`,`arrow-up`,()=>r.drawings.bringToFront(n.id),!0),e.entry(`Send to back`,`arrow-down`,()=>r.drawings.sendToBack(n.id))];return i.push(...this.groupingItems(e,n.id)),i.push(e.entry(`Remove`,`trash`,()=>r.drawings.remove(n.id),!0)),i}groupingItems(e,t){let n=[],r=F(this.groups,t),i=this.picked.has(t)&&this.picked.size>1?[...this.picked]:null;i&&I(i,this.groups)?n.push(e.entry(`Group selection (${i.length})`,`group`,()=>this.makeGroup(i),!0)):!i&&r===null&&n.push(e.entry(`New group`,`group`,()=>this.makeGroup([t]),!0));let a=this.groups.filter(e=>e.id!==r?.id);return!i&&a.length>0&&n.push(e.submenu(r===null?`Add to group`:`Move to group`,`folder-plus`,a.map(n=>e.entry(n.name,void 0,()=>{this.groups=L(this.groups,n.id,[t]),this.render()})),n.length===0)),r!==null&&n.push(e.entry(`Remove from ${r.name}`,`folder-minus`,()=>{this.groups=ct(this.groups,[t]),this.render()},n.length===0)),n}groupMenu(e,t,n){let r=[...n.ids],i=t.chart.drawings.all().filter(e=>n.ids.includes(e.id)),{allHidden:a,allLocked:o}=it(i),s=[e.entry(`Rename…`,`pen`,()=>{this.renaming=n.id,this.render()}),e.entry(a?`Show all`:`Hide all`,a?`eye`:`eye-off`,()=>this.setMembers(t,r,{visible:a}),!0),e.entry(o?`Unlock all`:`Lock all`,o?`unlock`:`lock`,()=>this.setMembers(t,r,{locked:!o})),e.entry(`Select all`,`group`,()=>{this.picked=new Set(r),this.selectOnChart(r),this.render()})];return i.length>0&&(s.push(e.entry(`Bring all to front`,`arrow-up`,()=>this.restackGroup(t,n,`front`))),s.push(e.entry(`Send all to back`,`arrow-down`,()=>this.restackGroup(t,n,`back`)))),s.push(e.entry(`Ungroup`,`ungroup`,()=>this.removeGroup(t,n.id,!1),!0)),s.push(e.entry(`Remove all`,`trash`,()=>this.removeGroup(t,n.id,!0))),s}prune(e){let t=new Set((e.drawings.supported?e.drawings.all():[]).map(e=>e.id));for(let e of[...this.picked])t.has(e)||this.picked.delete(e);this.groups.length===0?this.renaming=null:(this.groups=st(this.groups,t),this.renaming!==null&&!this.groups.some(e=>e.id===this.renaming)&&(this.renaming=null))}}})))()}function wt(e){let t=[];(e.date||e.time)&&t.push({title:`Time`,lines:[{label:`Date`,value:e.date||z,color:``},{label:`Time`,value:e.time||z,color:``}]});let{ohlc:n}=e;if(n){let e=n.up?`var(--vela-up)`:`var(--vela-down)`,r=[{label:`Open`,value:n.o,color:e},{label:`High`,value:n.h,color:e},{label:`Low`,value:n.l,color:e},{label:`Close`,value:n.c,color:e}];n.vol!==void 0&&r.push({label:`Volume`,value:n.vol,color:e}),t.push({title:`Price`,lines:r})}for(let n of e.groups)t.push({title:n.name,lines:n.rows.map(e=>({label:e.label,value:e.value,color:e.color}))});return t}var Tt,Et,Dt,z,Ot;function kt(){return(kt=e((()=>{y(),S(),Tt=`vela-widget-datawindow`,Et=`
.vela-dw-group {
    padding: 10px 8px 4px;
    margin-top: 4px;
    border-top: 1px solid var(--vela-border);
    color: var(--vela-fg-muted);
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
}
.vela-dw-group:first-child { border-top: none; margin-top: 0; padding-top: 8px; }
/* The readout is DATA, not chrome: selectable (an exception to the UI-wide
   user-select:none) so values can be copied out. The panel header stays chrome. */
.vela-dw-group, .vela-dw-row { user-select: text; -webkit-user-select: text; cursor: text; }
.vela-dw-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 4px 8px;
    border-radius: 4px;
}
.vela-dw-row:hover { background: var(--vela-hover); }
.vela-dw-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--vela-fg-bright); }
.vela-dw-value { margin-left: auto; font-variant-numeric: tabular-nums; white-space: nowrap; }
.vela-dw-empty { padding: 20px 10px; text-align: center; color: var(--vela-fg-muted); font-size: 12px; }
`,Dt=[`bar`,`context:changed`,`indicator:added`,`indicator:removed`,`indicator:visibility`,`indicator:moved`,`pane:changed`,`market:changed`,`history:complete`],z=`—`,Ot=class extends x{chart=null;unsubs=[];constructor(e){super(e,`Data window`,`vela-dw`),b(Tt,Et,e.ownerDocument)}toggle(e=!this.open,t=!1){super.toggle(e,t),e&&this.refresh()}onChart(e){this.detach(),this.chart=e;for(let t of Dt)this.unsubs.push(e.on(t,()=>this.refresh()));this.unsubs.push(e.renderer.onCrosshairMove(()=>this.refresh())),this.refresh()}destroy(){this.detach(),super.destroy()}detach(){for(let e of this.unsubs)e();this.unsubs=[],this.chart=null}refresh(){if(this.el.hidden||!this.chart)return;let e=this.el.ownerDocument,t=this.chart.renderer.dataWindowReadout();this.body.replaceChildren();let n=t?wt(t):[];if(n.length===0){let n=e.createElement(`div`);n.className=`vela-dw-empty`,n.textContent=t?`No data`:`This renderer provides no data readout.`,this.body.appendChild(n)}else for(let t of n){let n=e.createElement(`div`);n.className=`vela-dw-group`,n.textContent=t.title,this.body.appendChild(n);for(let n of t.lines){let t=e.createElement(`div`);t.className=`vela-dw-row`;let r=e.createElement(`span`);r.className=`vela-dw-label`,r.textContent=n.label;let i=e.createElement(`span`);i.className=`vela-dw-value`,i.textContent=n.value,n.color&&(i.style.color=n.color),t.append(r,i),this.body.appendChild(t)}}}}})))()}var At;function jt(){return(jt=e((()=>{j(),S(),At=class{host;deps;entries=[];widths=new Map;pinned=new Set;pendingOpen=null;chart=null;constructor(e,t){this.host=e,this.deps=t}addBuiltIn(e){this.add({...e,contributed:!1})}refresh(){let e=this.openId,t=Ce();for(let e of[...this.entries])e.contributed&&!t.includes(e.desc)&&this.drop(e);for(let e of t){if(this.entries.some(t=>t.desc===e))continue;let t=new x(this.host,e.title,`vela-panel-${e.id}`,{width:e.width,resizable:e.resizable,minWidth:e.minWidth,maxWidth:e.maxWidth,overlay:e.overlay,maximizable:e.maximizable}),n={id:e.id,title:e.title,icon:e.icon,order:e.order??100,panel:t,contributed:!0,desc:e};try{let r={slot:t.headerSlot,setTitle:e=>t.setTitle(e),get maximized(){return t.maximized},setMaximized:e=>t.setMaximized(e)};n.handle=e.mount(this.deps.context(),t.content,r)??void 0,this.chart&&n.handle?.onChart?.(this.chart)}catch(t){console.warn(`[vela] side panel "${e.id}" failed to mount`,t)}this.add(n)}e&&!this.openId&&this.toggle(e,!0),this.publish()}onChart(e){this.chart=e;for(let t of this.entries)t.onChart&&t.onChart(e),t.handle?.onChart?.(e)}toggle(e,t){this.entries.find(t=>t.id===e)?.panel.toggle(t)}get openId(){return this.entries.find(e=>e.panel.open)?.id??null}list(){return this.entries.map(e=>({id:e.id,title:e.title,icon:e.icon}))}getState(){let e={},t=this.openId;return t&&(e.open=t),this.widths.size>0&&(e.widths=Object.fromEntries(this.widths)),this.pinned.size>0&&(e.pinned=[...this.pinned]),e.open||e.widths||e.pinned?e:null}applyState(e){if(e){if(e.widths)for(let[t,n]of Object.entries(e.widths))this.widths.set(t,n),this.entries.find(e=>e.id===t)?.panel.setWidth(n);this.pinned=new Set(e.pinned??[]);for(let e of this.entries)e.panel.setOverlay(!this.pinned.has(e.id));for(let t of this.entries)t.panel.toggle(t.id===e.open,!0);this.pendingOpen=e.open&&!this.entries.some(t=>t.id===e.open)?e.open:null}}destroy(){for(let e of[...this.entries])e.contributed&&this.drop(e);this.entries.length=0}add(e){this.entries.push(e),this.entries.sort((e,t)=>e.order-t.order);let t=this.widths.get(e.id);t!==void 0&&e.panel.setWidth(t),this.pinned.has(e.id)&&e.panel.setOverlay(!1),e.panel.onOpenChange=t=>{if(t){for(let t of this.entries)t!==e&&t.panel.toggle(!1,!0);this.pendingOpen=null}this.deps.chrome.setPanelActive(e.id,t),t&&e.handle?.onOpen?.(),this.deps.changed?.()},e.panel.onWidthChange=t=>{this.widths.set(e.id,t),this.deps.changed?.()},e.panel.onPlacementChange=t=>{t?this.pinned.delete(e.id):this.pinned.add(e.id),this.deps.changed?.()},this.pendingOpen===e.id&&e.panel.toggle(!0),e.contributed||this.publish()}drop(e){let t=this.entries.indexOf(e);t>=0&&this.entries.splice(t,1);try{e.handle?.destroy?.()}catch(t){console.warn(`[vela] side panel "${e.id}" failed to release`,t)}e.panel.destroy()}publish(){let e=this.entries.map(e=>({id:e.id,title:e.title,icon:e.icon}));this.deps.chrome.setPanelButtons(e,e=>this.toggle(e));for(let e of this.entries)this.deps.chrome.setPanelActive(e.id,e.panel.open)}}})))()}var Mt,Nt,Pt;function Ft(){return(Ft=e((()=>{m(),y(),v(),Mt=`vela-widget-indpicker`,Nt=`
.vela-ip-searchrow {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 40px;
    padding: 0 12px;
    margin-bottom: var(--vela-space-2);
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border);
    border-radius: 8px;
}
.vela-ip-searchrow:focus-within { border-color: var(--vela-border-strong); }
.vela-ip-searchrow .vela-icon { color: var(--vela-fg-muted); }
.vela-ip-search { flex: 1; background: transparent; color: var(--vela-fg); border: none; font-size: 14px; outline: none; }
.vela-ip-list { max-height: 50vh; overflow: auto; min-width: 380px; }
/* Mobile (fullscreen dialog): no width floor — 380px would overflow a phone —
   and no height cap; the fullscreen body owns the scrolling. */
[data-layout='mobile'] .vela-ip-list { min-width: 0; max-height: none; }
.vela-ip-list::-webkit-scrollbar { width: 8px; }
.vela-ip-list::-webkit-scrollbar-thumb { background: var(--vela-scroll); border-radius: 4px; border: 2px solid transparent; background-clip: padding-box; }
.vela-ip-group {
    color: var(--vela-fg-muted);
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    padding: 10px 4px 4px;
    border-bottom: 1px solid var(--vela-border);
    margin-bottom: 2px;
}
.vela-ip-oncard {
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border);
    border-radius: 8px;
    padding: 6px 8px;
    margin-bottom: var(--vela-space-2);
}
.vela-ip-oncard .vela-ip-group { border-bottom: none; padding-top: 2px; }
.vela-ip-row {
    display: flex;
    align-items: center;
    gap: var(--vela-space-2);
    padding: 7px 6px;
    border-radius: var(--vela-radius-sm);
    cursor: pointer;
}
.vela-ip-row:hover { background: var(--vela-hover); }
.vela-ip-name { flex: 1; font-weight: 600; color: var(--vela-fg-bright); font-size: 13px; }
.vela-ip-badge {
    flex: none;
    padding: 1px 7px;
    border-radius: var(--vela-radius-sm);
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border);
    color: var(--vela-accent);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
}
.vela-ip-trash {
    all: unset;
    cursor: pointer;
    color: var(--vela-fg-muted);
    padding: 2px 4px;
    border-radius: var(--vela-radius-sm);
    font-size: var(--vela-font-size-md);
}
.vela-ip-trash:hover { color: var(--vela-down); background: var(--vela-hover); }
.vela-ip-empty { padding: var(--vela-space-3); color: var(--vela-fg-muted); text-align: center; }
`,Pt=class{dialog;list;search;opts;isOpen=!1;constructor(e){this.opts=e;let t=(e.host??document.body).ownerDocument;b(Mt,Nt,t),this.search=t.createElement(`input`),this.search.className=`vela-ip-search`,this.search.placeholder=`Search…`,this.search.spellcheck=!1,this.search.addEventListener(`input`,()=>this.refresh());let n=t.createElement(`div`);n.className=`vela-ip-searchrow`,n.append(g(`search`,t),this.search),this.list=t.createElement(`div`),this.list.className=`vela-ip-list`,this.dialog=new ee({title:`Indicators`,host:e.host,draggable:!0,closeOnInteractOutside:!0,content:e=>e.append(n,this.list),onOpenChange:t=>{this.isOpen=t,t&&(this.search.value=``,this.refresh(),this.search.closest(`[data-layout="mobile"]`)||setTimeout(()=>this.search.focus(),0)),e.onOpenChange?.(t)}}),this.list.addEventListener(`click`,e=>{let t=e.target.closest(`.vela-ip-trash`),n=e.target.closest(`.vela-ip-row`);n&&(t?this.opts.onRemove(Number(n.dataset.instance)):n.dataset.library!==void 0&&this.opts.onAdd(Number(n.dataset.library)),this.refresh())})}open(){this.dialog.show()}sync(){this.isOpen&&this.refresh()}close(){this.dialog.hide()}destroy(){this.dialog.destroy()}refresh(){let e=this.list.ownerDocument,t=this.search.value.trim().toLowerCase(),n=this.opts.library(),r=this.opts.onChart();this.list.replaceChildren();let i=e=>!t||e.name.toLowerCase().includes(t),a=(t,n)=>{let r=e.createElement(`div`);r.className=`vela-ip-row`,n.library!==void 0&&(r.dataset.library=String(n.library)),n.instance!==void 0&&(r.dataset.instance=String(n.instance)),t.native&&(r.dataset.native=`1`);let i=e.createElement(`span`);if(i.className=`vela-ip-name`,i.textContent=t.name,r.appendChild(i),t.beta){let t=e.createElement(`span`);t.className=`vela-ip-badge`,t.textContent=`beta`,r.appendChild(t)}if(n.instance!==void 0){let n=t.native?`vela`:t.language;if(n){let t=e.createElement(`span`);t.className=`vela-ip-badge`,t.textContent=n,r.appendChild(t)}let i=e.createElement(`button`);i.className=`vela-ip-trash`,i.appendChild(g(`trash`,e)),i.title=`Remove from chart`,r.appendChild(i)}return r},o=r.map((e,t)=>[e,t]).filter(([e])=>i(e));if(o.length){let t=e.createElement(`div`);t.className=`vela-ip-oncard`;let n=e.createElement(`div`);n.className=`vela-ip-group`,n.textContent=`On chart · ${o.length}`,t.appendChild(n);for(let[e,n]of o)t.appendChild(a(e,{instance:n}));this.list.appendChild(t)}let s=new Map;n.forEach((e,t)=>{if(!i(e))return;let n=e.category??`General`,r=s.get(n)??[];r.push([e,t]),s.set(n,r)});for(let[t,n]of s){let r=e.createElement(`div`);r.className=`vela-ip-group`,r.textContent=t,this.list.appendChild(r);for(let[e,t]of n)this.list.appendChild(a(e,{library:t}))}if(!o.length&&s.size===0){let t=e.createElement(`div`);t.className=`vela-ip-empty`,t.textContent=n.length?`No indicators match.`:`No indicators in the manifest.`,this.list.appendChild(t)}}}})))()}function It(e,t){let n=Math.max(B,(e.to-e.from)*t);return{from:e.to-n,to:e.to}}function Lt(e,t,n=zt,r=.0015){let i=Math.max(B,(t.to-t.from)*r),a=e.from+(t.from-e.from)*n,o=e.to+(t.to-e.to)*n,s=Math.abs(t.from-a)<=i&&Math.abs(t.to-o)<=i;return{cur:s?{...t}:{from:a,to:o},done:s}}function Rt(e){let t=e.renderer;return!t||!t.supports(`animZoom`)||!!t.get(`animZoom`)}var B,zt,V,H,Bt,U;function W(){return(W=e((()=>{B=6e4,zt=.25,V=.8,H=1.25,Bt=.2,U=class{chart;cur=null;target=null;raf=0;constructor(e){this.chart=e}zoom(e){this.to(t=>It(t,e))}stop(){this.raf&&cancelAnimationFrame(this.raf),this.raf=0,this.cur=null,this.target=null}to(e){let t=this.chart(),n=this.target??t?.getVisibleRange();if(!t||!n)return;let r=e(n);Rt(t)?(this.cur??={...n},this.target=r,this.raf||this.tick()):(this.stop(),t.setVisibleRange(r))}tick(){this.raf=requestAnimationFrame(()=>{let e=this.chart();if(!e||!this.cur||!this.target){this.stop();return}let{cur:t,done:n}=Lt(this.cur,this.target);this.cur=t,e.setVisibleRange(t),n?this.stop():this.tick()})}}})))()}function Vt(e,t,n){return e===`auto`?t<=0?`desktop`:t<640||n&&t<920?`mobile`:`desktop`:e}var Ht;function Ut(){return(Ut=e((()=>{Ht=class{el;option;mode;listeners=new Set;ro=null;mql=null;onMediaChange=()=>this.evaluate();constructor(e,t=`auto`){this.el=e,this.option=t;let n=e.ownerDocument.defaultView;n&&typeof n.matchMedia==`function`&&(this.mql=n.matchMedia(`(pointer: coarse)`),typeof this.mql.addEventListener==`function`&&this.mql.addEventListener(`change`,this.onMediaChange)),this.mode=Vt(t,e.getBoundingClientRect().width,this.mql?.matches??!1),e.dataset.layout=this.mode,t===`auto`&&n&&typeof n.ResizeObserver==`function`&&(this.ro=new n.ResizeObserver(()=>this.evaluate()),this.ro.observe(e))}get current(){return this.mode}onChange(e){return this.listeners.add(e),()=>this.listeners.delete(e)}destroy(){this.ro?.disconnect(),this.ro=null,this.mql&&typeof this.mql.removeEventListener==`function`&&this.mql.removeEventListener(`change`,this.onMediaChange),this.mql=null,this.listeners.clear()}evaluate(){let e=Vt(this.option,this.el.getBoundingClientRect().width,this.mql?.matches??!1);if(e!==this.mode){this.mode=e,this.el.dataset.layout=e;for(let t of[...this.listeners])t(e)}}}})))()}var Wt,Gt,Kt;function qt(){return(qt=e((()=>{v(),y(),d(),ce(),j(),me(),Wt=`vela-widget-mobilebar`,Gt=`
.vela-mobilebar {
    display: none;
    align-items: stretch;
    gap: 2px;
    padding: 4px 6px calc(4px + env(safe-area-inset-bottom, 0px));
    border-top: 1px solid var(--vela-border);
    color: var(--vela-fg-muted);
    flex: none;
}
[data-layout='mobile'] .vela-mobilebar { display: flex; }
[data-layout='mobile'] .vela-widget-topbar { display: none; }
[data-layout='mobile'] .vela-widget-bottombar { display: none; }
.vela-mb-item {
    all: unset;
    flex: 1 1 0;
    min-width: 0;
    min-height: 44px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border-radius: 6px;
    cursor: pointer;
    color: var(--vela-fg-bright);
    font-size: 13px;
    font-weight: 600;
    -webkit-tap-highlight-color: transparent;
}
.vela-mb-item[hidden] { display: none !important; }
.vela-mb-item:active { background: var(--vela-hover); }
.vela-mb-item .vela-icon { font-size: 18px; width: 18px; height: 18px; }
/* A lit stop (the maximize toggle while something is isolated): the inverse
   "selected" chip — white on the dark theme, dark on the light one. */
.vela-mb-item.vela-mb-on, .vela-mb-item.vela-mb-on:active { background: var(--vela-selected-bg); color: var(--vela-selected-fg); }
/* Left-aligned contributed actions get their own stops (the built-in indicators
   slot) — the wrapper is layout-transparent so each stop flexes like a sibling. */
.vela-mb-actions { display: contents; }
.vela-mb-symbol {
    flex: 1.6 1 0;
    font-size: 14px;
    letter-spacing: 0.3px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    display: block;
    line-height: 44px;
    text-align: center;
}
`,Kt=class{el;symbolEl;tfEl;maxEl;actionsHost;opts;constructor(e,t){this.opts=t;let n=e.ownerDocument;b(Wt,Gt,n),this.el=n.createElement(`div`),this.el.className=`vela-mobilebar`;let r=(e,t,r,i)=>{let a=n.createElement(`button`);return a.className=`vela-mb-item ${e}`,a.setAttribute(`aria-label`,t),i&&a.appendChild(g(i,n)),a.addEventListener(`click`,r),a};this.symbolEl=r(`vela-mb-symbol`,`Symbol search`,t.onSymbolClick),this.symbolEl.textContent=u(t.symbol).ticker,this.tfEl=r(`vela-mb-tf`,`Timeframe`,t.onTimeframeClick),this.tfEl.textContent=le(t.timeframe);let i=t.onIndicatorsClick,a=i?r(`vela-mb-indicators`,`Indicators`,i,`indicators`):null;this.actionsHost=n.createElement(`span`),this.actionsHost.className=`vela-mb-actions`;let o=t.onDrawingsClick,s=o?r(`vela-mb-drawings`,`Drawings`,o,`pen`):null,c=t.onMaximizeClick;this.maxEl=c?r(`vela-mb-maximize`,`Maximize chart`,c,`maximize`):null;let l=r(`vela-mb-more`,`More`,t.onMoreClick,`kebab`),d=r(`vela-mb-settings`,`Chart settings`,t.onSettingsClick,`gear`);this.el.append(this.symbolEl,this.tfEl,...a?[a]:[],this.actionsHost,...s?[s]:[],...this.maxEl?[this.maxEl]:[],l,d),e.appendChild(this.el),this.renderActions()}renderActions(){let e=this.opts.getContext?.();if(!e)return;let t=this.el.ownerDocument;this.actionsHost.replaceChildren();let n=new Set(ue);for(let r of D(`topbar`,e).filter(e=>xe(e)===`bar`&&!n.has(e.id))){let e=t.createElement(`button`);e.className=`vela-mb-item`,e.setAttribute(`aria-label`,r.label),r.icon?e.appendChild(g(r.icon,t)):e.appendChild(t.createTextNode(r.label)),e.addEventListener(`click`,()=>{let e=this.opts.getContext?.();e&&r.run(e)}),this.actionsHost.appendChild(e)}}setSymbol(e){this.symbolEl.textContent=u(e).ticker}setTimeframe(e){this.tfEl.textContent=le(e)}setMaximizeActive(e){this.maxEl&&(this.maxEl.classList.toggle(`vela-mb-on`,e),this.maxEl.setAttribute(`aria-label`,e?`Restore layout`:`Maximize chart`),this.maxEl.replaceChildren(g(e?`restore`:`maximize`,this.el.ownerDocument)))}setMaximizeVisible(e){this.maxEl&&(this.maxEl.hidden=!e)}destroy(){this.el.remove()}}})))()}var Jt,Yt,Xt;function Zt(){return(Zt=e((()=>{p(),v(),y(),Jt=`vela-widget-drawings-drawer`,Yt=`
/* Search + tabs stay pinned while the tool list scrolls underneath. */
.vela-dd-sticky {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--vela-surface);
    padding-top: 2px;
}
.vela-dd-search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    margin: 0 2px 8px;
    border: 1px solid var(--vela-border);
    border-radius: 8px;
    color: var(--vela-fg-muted);
    background: var(--vela-surface);
}
.vela-dd-search input {
    all: unset;
    flex: 1 1 auto;
    min-width: 0;
    font-size: 14px;
    color: var(--vela-fg-bright);
}
.vela-dd-tabs {
    display: flex;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
    /* The strip scrolls sideways itself — its touches are native scroll, not tab swipes
       (the drawer body is pan-y so everywhere ELSE a sideways move swipes the tabs). */
    touch-action: pan-x;
    padding: 0 2px 8px;
    border-bottom: 1px solid var(--vela-border);
    background: var(--vela-surface);
}
.vela-dd-tabs::-webkit-scrollbar { display: none; }
.vela-dd-tab {
    all: unset;
    flex: none;
    min-height: 36px;
    padding: 0 12px;
    display: inline-flex;
    align-items: center;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 600;
    color: var(--vela-fg-muted);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-dd-tab[data-active='1'] { color: var(--vela-fg-bright); background: var(--vela-hover); }
.vela-dd-list { padding: 6px 0 4px; }
.vela-dd-section {
    padding: 10px 2px 6px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.4px;
    text-transform: uppercase;
    color: var(--vela-fg-muted);
}
.vela-dd-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 44px;
    padding: 0 2px;
    border-radius: 8px;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-dd-row:active { background: var(--vela-hover); }
.vela-dd-row[data-active='1'] { background: var(--vela-hover); }
.vela-dd-row[data-active='1'] .vela-dd-label { color: var(--vela-accent); }
.vela-dd-glyph { flex: none; width: 24px; height: 24px; color: var(--vela-fg); }
.vela-dd-glyph svg { width: 24px; height: 24px; }
.vela-dd-label { flex: 1 1 auto; min-width: 0; font-size: 14px; color: var(--vela-fg-bright); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-dd-star {
    all: unset;
    flex: none;
    width: 40px;
    height: 40px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 8px;
    color: var(--vela-fg-muted);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-dd-star[data-on='1'] { color: var(--vela-highlight); }
.vela-dd-empty { padding: 18px 2px; color: var(--vela-fg-muted); font-size: 13px; }
`,Xt=class{opts;drawer;input;tabs;list;definition={groups:[]};activeGroup=``;constructor(e){this.opts=e;let t=e.host.ownerDocument;b(Jt,Yt,t),this.drawer=new h({host:e.host,title:`Drawings`,onOpenChange:e.onOpenChange,onSwipe:e=>this.stepGroup(e===`left`?1:-1)});let n=t.createElement(`div`);n.className=`vela-dd-sticky`;let r=t.createElement(`div`);r.className=`vela-dd-search`,r.appendChild(g(`search`,t)),this.input=t.createElement(`input`),this.input.type=`text`,this.input.placeholder=`Search tools…`,this.input.addEventListener(`input`,()=>this.renderList()),r.appendChild(this.input),this.tabs=t.createElement(`div`),this.tabs.className=`vela-dd-tabs`,n.append(r,this.tabs),this.list=t.createElement(`div`),this.list.className=`vela-dd-list`,this.drawer.body.append(n,this.list)}open(){this.definition=this.opts.toolbar(),this.definition.groups.some(e=>e.id===this.activeGroup)||(this.activeGroup=this.definition.groups[0]?.id??``),this.input.value=``,this.renderTabs(),this.renderList(),this.drawer.show()}close(){this.drawer.hide()}destroy(){this.drawer.destroy()}stepGroup(e){if(this.input.value.trim())return;let t=this.definition.groups,n=t[t.findIndex(e=>e.id===this.activeGroup)+e];n&&(this.activeGroup=n.id,this.renderTabs(),this.renderList(),this.tabs.querySelector(`[data-active="1"]`)?.scrollIntoView?.({block:`nearest`,inline:`nearest`}))}renderTabs(){let e=this.tabs.ownerDocument;this.tabs.replaceChildren();for(let t of this.definition.groups){let n=e.createElement(`button`);n.className=`vela-dd-tab`,n.textContent=t.label,t.id===this.activeGroup&&(n.dataset.active=`1`),n.addEventListener(`click`,()=>{this.activeGroup=t.id,this.input.value=``,this.renderTabs(),this.renderList()}),this.tabs.appendChild(n)}}renderList(){let e=this.list.ownerDocument;this.list.replaceChildren();let t=this.input.value.trim().toLowerCase(),n=this.opts.currentTool(),r=t=>{let n=e.createElement(`div`);n.className=`vela-dd-section`,n.textContent=t,this.list.appendChild(n)},i=t=>{let r=e.createElement(`div`);r.className=`vela-dd-row`,t.type===n&&(r.dataset.active=`1`);let i=e.createElement(`span`);i.className=`vela-dd-glyph`,i.innerHTML=t.icon;let a=e.createElement(`span`);a.className=`vela-dd-label`,a.textContent=t.label;let o=e.createElement(`button`);o.className=`vela-dd-star`;let s=t=>{o.replaceChildren(g(t?`star-filled`:`star`,e)),t?o.dataset.on=`1`:delete o.dataset.on};s(this.opts.isFavorite(t.type)),o.setAttribute(`aria-label`,`Favorite ${t.label}`),o.addEventListener(`click`,e=>{e.stopPropagation();let n=!this.opts.isFavorite(t.type);this.opts.onFavorite(t.type,n),s(n)}),r.append(i,a,o),r.addEventListener(`click`,()=>{this.opts.onSelect(t.type),this.drawer.hide()}),this.list.appendChild(r)};if(t){let n=!1;for(let e of this.definition.groups){let a=e.tools.filter(e=>e.label.toLowerCase().includes(t));if(a.length!==0){n=!0,r(e.label);for(let e of a)i(e)}}if(!n){let t=e.createElement(`div`);t.className=`vela-dd-empty`,t.textContent=`No tools match.`,this.list.appendChild(t)}return}let a=this.definition.groups.find(e=>e.id===this.activeGroup);if(a){if(a.sections&&a.sections.length>0)for(let e of a.sections){r(e.label);for(let t of e.tools)i(t)}else for(let e of a.tools)i(e)}}}})))()}var Qt,$t,en;function tn(){return(tn=e((()=>{p(),v(),y(),E(),Qt=`vela-widget-more-drawer`,$t=`
.vela-md-actions {
    display: flex;
    gap: 6px;
    padding: 2px 2px 10px;
    border-bottom: 1px solid var(--vela-border);
}
.vela-md-action {
    all: unset;
    flex: 1 1 0;
    min-height: 48px;
    display: inline-flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 4px;
    border-radius: 8px;
    font-size: 11px;
    color: var(--vela-fg);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-md-action:active { background: var(--vela-hover); }
.vela-md-action:disabled { opacity: 0.35; cursor: default; }
.vela-md-action .vela-icon { font-size: 17px; width: 17px; height: 17px; }
.vela-md-list { padding: 6px 0 4px; }
.vela-md-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 46px;
    padding: 0 2px;
    border-radius: 8px;
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
}
.vela-md-row:active { background: var(--vela-hover); }
.vela-md-row[data-checked='1'] { background: var(--vela-hover-strong); }
.vela-md-row .vela-icon { flex: none; font-size: 17px; width: 17px; height: 17px; color: var(--vela-fg-muted); }
.vela-md-row-label { flex: 1 1 auto; min-width: 0; font-size: 14px; color: var(--vela-fg-bright); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.vela-md-row-value { flex: none; font-size: 13px; color: var(--vela-fg-muted); }
.vela-md-back {
    all: unset;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 42px;
    padding: 0 2px;
    font-size: 14px;
    font-weight: 600;
    color: var(--vela-fg-bright);
    cursor: pointer;
    border-bottom: 1px solid var(--vela-border);
    width: 100%;
    box-sizing: border-box;
    -webkit-tap-highlight-color: transparent;
}
/* The layout sub-view's grid canvas, centered and touch-sized (the base .vela-lp-grid
   squares are popover-sized for a mouse). */
.vela-md-gridwrap { display: flex; justify-content: center; padding: 14px 0 10px; }
.vela-md-gridwrap .vela-lp-grid { grid-template-columns: repeat(4, 44px); grid-auto-rows: 44px; gap: 8px; }
.vela-md-section {
    padding: 12px 2px 4px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.4px;
    text-transform: uppercase;
    color: var(--vela-fg-muted);
}
.vela-md-empty { padding: 18px 2px; color: var(--vela-fg-muted); font-size: 13px; }
`,en=class{opts;drawer;view=`main`;constructor(e){this.opts=e,b(Qt,$t,e.host.ownerDocument),this.drawer=new h({host:e.host,onOpenChange:e.onOpenChange})}open(){this.view=`main`,this.render(),this.drawer.show()}close(){this.drawer.hide()}destroy(){this.drawer.destroy()}show(e){this.view=e,this.render()}render(){let e=this.drawer.body.ownerDocument;if(this.drawer.body.replaceChildren(),this.view!==`main`){let t=e.createElement(`button`);t.className=`vela-md-back`,t.appendChild(g(`chevron-left`,e)),t.appendChild(e.createTextNode(this.view===`style`?`Chart type`:this.view===`layout`?`Layout`:`Alerts`)),t.addEventListener(`click`,()=>this.show(`main`)),this.drawer.body.appendChild(t)}this.view===`main`?this.renderMain(e):this.view===`style`?this.renderStyle(e):this.view===`layout`?this.renderLayout(e):this.renderAlerts(e)}row(e,t,n){let r=e.createElement(`div`);if(r.className=`vela-md-row`,n.icon){let t=g(n.icon,e);n.glyph&&(t.innerHTML=n.glyph),r.appendChild(t)}let i=e.createElement(`span`);if(i.className=`vela-md-row-label`,i.textContent=t,r.appendChild(i),n.value){let t=e.createElement(`span`);t.className=`vela-md-row-value`,t.textContent=n.value,r.appendChild(t)}return n.checked&&(r.dataset.checked=`1`),n.chevron&&r.appendChild(g(`chevron-right`,e)),r.addEventListener(`click`,n.onClick),r}renderMain(e){let t=e.createElement(`div`);t.className=`vela-md-actions`;let n=(n,r,i,a)=>{let o=e.createElement(`button`);o.className=`vela-md-action`,o.disabled=!i,o.appendChild(g(n,e)),o.appendChild(e.createTextNode(r)),o.addEventListener(`click`,()=>{a(),this.drawer.hide()}),t.appendChild(o)};this.opts.onUndo&&n(`undo`,`Undo`,this.opts.canUndo(),this.opts.onUndo),this.opts.onRedo&&n(`redo`,`Redo`,this.opts.canRedo(),this.opts.onRedo),this.opts.onScreenshot&&n(`camera`,`Screenshot`,!0,this.opts.onScreenshot),t.childElementCount>0&&this.drawer.body.appendChild(t);let r=e.createElement(`div`);r.className=`vela-md-list`;let i=this.opts.priceStyles().find(e=>e.id===this.opts.priceStyle());if(r.appendChild(this.row(e,`Chart type`,{icon:`style-line`,value:i?.label,chevron:!0,onClick:()=>this.show(`style`)})),this.opts.layout){let t=this.opts.layout.shape(),n=t?`${t.cols} × ${t.rows}`:this.opts.layout.presets().find(e=>e.checked)?.label;r.appendChild(this.row(e,`Layout`,{icon:`layout`,glyph:this.opts.layout.glyph?.(),value:n,chevron:!0,onClick:()=>this.show(`layout`)}))}for(let t of this.opts.primaryActions?.()??[])r.appendChild(this.actionRow(e,t));for(let t of this.opts.panels())r.appendChild(this.row(e,t.title,{icon:t.icon,onClick:()=>{this.opts.onTogglePanel(t.id),this.drawer.hide()}}));if(this.opts.alerts){let t=this.opts.alerts().length;r.appendChild(this.row(e,`Alerts`,{icon:`bell`,value:t>0?String(t):void 0,chevron:!0,onClick:()=>this.show(`alerts`)}))}for(let t of this.opts.actions())r.appendChild(this.actionRow(e,t));this.drawer.body.appendChild(r)}actionRow(e,t){return this.row(e,t.label,{icon:t.icon,onClick:()=>{t.run(),this.drawer.hide()}})}renderStyle(e){let t=e.createElement(`div`);t.className=`vela-md-list`;let n=this.opts.priceStyle();for(let r of this.opts.priceStyles())t.appendChild(this.row(e,r.label,{icon:r.icon,checked:r.id===n,onClick:()=>{this.opts.onPriceStyle(r.id),this.drawer.hide()}}));this.drawer.body.appendChild(t)}renderLayout(e){let t=this.opts.layout;if(!t)return;let n=e.createElement(`div`);n.className=`vela-md-list`;let r=e.createElement(`div`);r.className=`vela-md-gridwrap`;let{el:i,squares:a}=ve(e);ye(a,t.shape()),i.addEventListener(`click`,e=>{let n=e.target?.closest?.(`.vela-lp-sq`);n instanceof HTMLButtonElement&&(t.onSelectGrid(Number(n.dataset.r)+1,Number(n.dataset.c)+1),this.drawer.hide())}),r.appendChild(i),n.appendChild(r);for(let r of t.presets())n.appendChild(this.row(e,r.label,{checked:r.checked,onClick:()=>{t.onSelectPreset(r.id),this.drawer.hide()}}));let o=t.syncs?.()??[];if(o.length>0){let r=e.createElement(`div`);r.className=`vela-md-section`,r.textContent=`Sync`,n.appendChild(r);for(let r of o)n.appendChild(this.row(e,r.label,{checked:r.checked,onClick:()=>{t.onToggleSync?.(r.id),this.render()}}))}this.drawer.body.appendChild(n)}renderAlerts(e){let t=this.opts.alerts?.()??[];if(t.length===0){let t=e.createElement(`div`);t.className=`vela-md-empty`,t.textContent=`No alerts yet.`,this.drawer.body.appendChild(t);return}let n=e.createElement(`div`);n.className=`vela-md-list`;for(let r of t)n.appendChild(this.row(e,`${r.title}: ${r.message}`,{value:new Date(r.time).toLocaleTimeString(),onClick:()=>void 0}));this.drawer.body.appendChild(n)}}})))()}function G(e,t,n){return{id:`settings:${pn[e]}`,label:t,...n?{icon:n}:{},separatorBefore:!0}}function nn(e){return e.slice(9)||void 0}function rn(e,t){return e.find(e=>t>=e.top&&t<e.top+e.height)??e[0]??null}function an(e){return e.log?`log`:e.mode===`percent`?`percent`:e.mode===`indexed`?`indexed`:`regular`}function on(e){return e===null||e.kind===`price`}function sn(e,t){let n=e===`percent`?`percent`:e===`indexed`?`indexed`:`price`,r=e===`log`;return on(t)?[[`scaleMode`,n],[`logScale`,r]]:[[`scaleMode`,{pane:t.id,mode:n}],[`logScale`,{pane:t.id,value:r}]]}function cn(e,t){return on(t)?[`invertScale`,e]:[`invertScale`,{pane:t.id,value:e}]}function ln(e){return[{id:`auto`,label:`Auto (fits data to screen)`,checked:e.auto},{id:`invert`,label:`Invert scale`,checked:e.invert},...mn.map(([t,n],r)=>({id:`scale:${t}`,label:n,checked:e.choice===t,separatorBefore:r===0})),{id:`labels`,label:`Labels`,separatorBefore:!0,submenu:[{id:`toggle:axisLabels`,label:`Price axis labels`,checked:e.axisLabels},{id:`toggle:priceLabel`,label:`Last price label`,checked:e.priceLabel},{id:`toggle:countdown`,label:`Countdown to bar close`,checked:e.countdown}]},{id:`levels`,label:`Levels`,submenu:[{id:`toggle:currentPriceLine`,label:`Last Price Line`,checked:e.priceLine}]},G(`price-axis`,`More settings…`)]}function un(e){return[{id:`timezone`,label:`Time zone`,submenu:n(e).map(e=>({id:`tz:${e.value}`,label:e.label,checked:e.checked}))},G(`time-axis`,`More settings…`)]}function dn(e){return[{id:`reset-view`,label:`Reset chart view`,icon:`reset`},{id:`remove-drawings`,label:`Remove drawings`,icon:`eraser`,disabled:e.drawings===0,separatorBefore:!0},{id:`remove-indicators`,label:`Remove indicators`,icon:`indicators`,disabled:e.indicators===0},G(`body`,`Settings…`,`gear`)]}function fn(e,t,n){let r=hn[e],i=[],a=0;for(let e of t)e.separatorBefore&&(a+=1),i.push({item:e,rank:r[e.id.startsWith(`settings`)?`settings`:e.id]??0,group:a});for(let{item:e,order:t}of n)i.push({item:e,rank:t??0,group:-1});return i.sort((e,t)=>e.rank-t.rank),i.map(({item:e,group:t},n)=>({...e,separatorBefore:n>0&&i[n-1].group!==t}))}var pn,mn,hn;function K(){return(K=e((()=>{i(),pn={body:`Canvas`,"price-axis":`Scales and lines`,"time-axis":`Scales and lines`},mn=[[`regular`,`Regular`],[`percent`,`Percent`],[`indexed`,`Indexed to 100`],[`log`,`Logarithmic`]],hn={body:{"reset-view":-30,"remove-drawings":-20,"remove-indicators":-10,settings:1e3},"price-axis":{auto:-80,invert:-70,"scale:regular":-60,"scale:percent":-50,"scale:indexed":-40,"scale:log":-30,labels:-20,levels:-10,settings:1e3},"time-axis":{timezone:-10,settings:1e3}}})))()}var gn,_n,vn;function yn(){return(yn=e((()=>{v(),y(),he(),gn=`vela-widget-drawing-pill`,_n=`
.vela-drawpill { display: none; }
[data-layout='mobile'] .vela-drawpill {
    position: absolute;
    left: 50%;
    bottom: 10px;
    transform: translateX(-50%);
    z-index: 7;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px;
    border: 1px solid var(--vela-border-strong);
    border-radius: 999px;
    background: var(--vela-surface);
    box-shadow: var(--vela-shadow-dialog);
    color: var(--vela-fg);
}
[data-layout='mobile'] .vela-drawpill[hidden] { display: none !important; }
.vela-drawpill-tool {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: 999px;
    background: var(--vela-hover);
    color: var(--vela-accent);
}
.vela-drawpill-tool svg { width: 22px; height: 22px; }
.vela-drawpill-btn {
    all: unset;
    width: 36px;
    height: 36px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    color: var(--vela-fg-muted);
    cursor: pointer;
    -webkit-tap-highlight-color: transparent;
    position: relative;
}
.vela-drawpill-btn:active { background: var(--vela-hover); }
.vela-drawpill-btn[data-on='1'] { color: var(--vela-accent); background: var(--vela-hover); }
.vela-drawpill-btn .vela-icon { font-size: 17px; width: 17px; height: 17px; }
.vela-drawpill-badge {
    position: absolute;
    top: 2px;
    right: 2px;
    font-size: 8px;
    font-weight: 700;
    color: var(--vela-accent);
}
`,vn=class{el;toolGlyph;magnetBtn;magnetBadge;stayBtn;eraserBtn;chart=null;constructor(e){let t=e.ownerDocument;b(gn,_n,t),this.el=t.createElement(`div`),this.el.className=`vela-drawpill`,this.el.hidden=!0,this.toolGlyph=t.createElement(`span`),this.toolGlyph.className=`vela-drawpill-tool`;let n=(e,n,r)=>{let i=t.createElement(`button`);return i.className=`vela-drawpill-btn`,i.setAttribute(`aria-label`,n),i.appendChild(g(e,t)),i.addEventListener(`click`,r),i};this.magnetBtn=n(`magnet`,`Magnet snap`,()=>{let e=[`off`,`weak`,`strong`],t=this.chart?.drawings.getSnapMode()??`off`;this.chart?.drawings.setSnapMode(e[(e.indexOf(t)+1)%e.length])}),this.magnetBadge=t.createElement(`span`),this.magnetBadge.className=`vela-drawpill-badge`,this.magnetBtn.appendChild(this.magnetBadge),this.stayBtn=n(l(`pen-lock`)?`pen-lock`:`pen`,`Stay in drawing mode`,()=>{this.chart?.drawings.setStayMode(!this.chart.drawings.getStayMode())}),this.eraserBtn=n(`eraser`,`Eraser`,()=>{this.chart?.drawings.setMode(this.chart.drawings.getMode()===`eraser`?null:`eraser`)});let r=n(`close`,`Exit drawing mode`,()=>{this.chart?.drawings.setTool(null),this.chart?.drawings.setMode(null)});this.el.append(this.toolGlyph,this.magnetBtn,this.stayBtn,this.eraserBtn,r),e.appendChild(this.el)}chartSubs=[];onChart(e){for(let e of this.chartSubs)e();this.chart=e,this.chartSubs=[e.on(`drawing:tool`,()=>this.sync()),e.on(`drawing:snap`,()=>this.sync()),e.on(`drawing:stay`,()=>this.sync()),e.on(`drawing:mode`,()=>this.sync())],this.sync()}sync(){let e=this.chart?.drawings;if(!e||!e.supported){this.el.hidden=!0;return}let t=e.getTool(),n=e.getMode()===`eraser`;if(this.el.hidden=t===null&&!n,this.el.hidden)return;this.toolGlyph.innerHTML=t===null?l(`eraser`)??``:ge(t)?.icon??``;let r=e.getSnapMode();this.magnetBtn.dataset.on=r===`off`?``:`1`,this.magnetBadge.textContent=r===`weak`?`W`:r===`strong`?`S`:``,this.stayBtn.dataset.on=e.getStayMode()?`1`:``,this.eraserBtn.dataset.on=n?`1`:``}destroy(){for(let e of this.chartSubs)e();this.chartSubs=[],this.el.remove()}}})))()}function bn(e){return Array.isArray(e)?e:e.indicators}async function xn(e,t=fetch){let n,r;if(typeof e==`function`)n=await e();else if(typeof e==`string`){r=e;let i=await t(e);if(!i.ok)throw Error(`indicator manifest ${e}: HTTP ${i.status}`);n=await i.json()}else n=e;let i=[];for(let e of bn(n))try{let n=e.script;if(n===void 0&&e.url!==void 0){let i=e.url;try{let t=typeof location<`u`?new URL(r??`.`,location.href):new URL(r??``);i=new URL(e.url,t).href}catch{}let a=await t(i);if(!a.ok)throw Error(`HTTP ${a.status}`);n=await a.text()}if(n===void 0)throw Error(`entry has neither script nor url`);i.push({name:e.name,script:n,language:e.language,enabled:e.enabled!==!1,category:e.category})}catch(t){console.warn(`[vela] indicator "${e.name}" skipped:`,t)}return i}function Sn(e){let t=[...e.present];return e.volumePending&&!t.some(e=>q(e)===`volume`)&&t.push(`volume`),{manifest:e.manifestSettled?[...e.instanceEntries]:[...e.pendingManifest??e.instanceEntries],natives:t}}var Cn,q;function wn(){return(wn=e((()=>{Cn=e=>typeof e==`string`?e:e.name,q=e=>typeof e==`string`?e:e.type})))()}function J(e){let t=Math.abs(e);return t>=1?2:t>=.01?4:6}function Tn(e,t){if(e==null||!Number.isFinite(e))return`—`;let n=t??J(e);return e.toLocaleString(`en-US`,{minimumFractionDigits:n,maximumFractionDigits:n})}function En(e,t){if(e==null||t==null||!Number.isFinite(e)||!Number.isFinite(t)||e===0)return``;let n=t-e,r=n/e*100,i=n>=0?`+`:``;return`${i}${Tn(n,J(t))} (${i}${r.toFixed(2)}%)`}function Dn(e,t){if(e==null||t==null||!Number.isFinite(e)||!Number.isFinite(t)||e===0)return``;let n=(t-e)/e*100;return`${n>=0?`+`:``}${n.toFixed(2)}%`}function On(){return(On=e((()=>{})))()}function kn(e,t){try{return new Intl.DateTimeFormat(`en-CA`,{timeZone:t}).format(e)}catch{return``}}function An(e,t){try{let n=new Intl.DateTimeFormat(`en-US`,{timeZone:t,weekday:`short`}).format(e);return n!==`Sat`&&n!==`Sun`}catch{return!1}}function jn(e,t,n,r=!1){let i=t=>t.find(([t,n])=>e>=t&&e<n);if(i(t.regular))return`open`;let a=i(t.extended);if(a)return r?`extended`:t.regular.some(([t])=>t>=e&&t<a[1])?`pre`:`post`;if(An(e,n)){let r=kn(e,n);if(r!==``&&!t.extended.some(([e])=>kn(e,n)===r))return`holiday`}return`closed`}function Mn(e,t){let n=null;for(let r of[t.regular,t.extended])for(let[t,i]of r)for(let r of[t,i])r>e&&(n==null||r<n)&&(n=r);return n}var Nn,Pn,Fn,Y,In,X;function Ln(){return(Ln=e((()=>{fe(),Nn=3456e5,Pn=864e6,Fn=15e3,Y=36e5,In=6e4,X=class{onStatus;epoch=0;timer=null;constructor(e){this.onStatus=e}track(e,t){let n=++this.epoch;this.clearTimer(),this.evaluate(n,e,t)}stop(){this.epoch+=1,this.clearTimer()}async evaluate(e,t,n){let r=t.resolve(n),i=r?t.providerInstance(r.provider):void 0,a=await t.symbolInfo(n).catch(()=>void 0);if(e!==this.epoch)return;let o=typeof a?.session==`string`&&a.session!==``&&a.session!==`24x7`;if(!i?.getCalendar||!o||!r){this.onStatus(`open`);return}let s=typeof a?.timezone==`string`&&a.timezone!==``?a.timezone:`Etc/UTC`,c=Date.now(),l={from:c-Nn,to:c+Pn},[u,d]=await Promise.all([i.getCalendar(r.ticker,{...l,session:`regular`}).catch(()=>null),i.getCalendar(r.ticker,{...l,session:`extended`}).catch(()=>null)]);if(e!==this.epoch)return;if(!u||!d){this.arm(e,t,n,In);return}let f={regular:u,extended:d},p=de(a)?.overnight===!0;this.onStatus(jn(c,f,s,p));let m=Mn(c,f),h=Math.min(m==null?Y:m-c,Y);this.arm(e,t,n,Math.max(h,Fn))}arm(e,t,n,r){this.clearTimer(),this.timer=setTimeout(()=>{this.timer=null,e===this.epoch&&this.evaluate(e,t,n)},r)}clearTimer(){this.timer!=null&&clearTimeout(this.timer),this.timer=null}}})))()}function Rn(e,t=0,n=0){return(e+t-n)/2}function zn(e,t,n,r,i=120,a={}){let o=Rn(n,a.toolbar??0,a.scale??0),s=r-Z-Bn/2;return Math.hypot(e-o,t-s)<=i}var Z,Bn,Vn,Hn,Un,Wn,Gn;function Kn(){return(Kn=e((()=>{s(),y(),W(),Z=34,Bn=24,Vn=`rgba(0,0,0,0.65)`,Hn=`calc((100% + var(--vela-toolbar-gutter, 0px) - var(--vela-scale-gutter, 0px)) / 2)`,Un=`vela-cell-controls`,Wn=`
.vela-cc-btn{display:inline-flex;align-items:center;justify-content:center;width:20px;height:20px;padding:0;border:none;border-radius:var(--vela-radius-sm);background:transparent;line-height:0;font-size:12px;color:var(--vela-fg-muted);cursor:pointer;}
.vela-cc-btn svg{display:block;}
.vela-cc-btn:hover{background:var(--vela-active);color:var(--vela-fg-bright);}
.vela-cc-on,.vela-cc-on:hover{background:var(--vela-selected-bg);color:var(--vela-selected-fg);}
.vela-cc-grip{cursor:grab;touch-action:none;}
.vela-cc-grip:active{cursor:grabbing;}
`,Gn=class{host;deps;root;glider;near=!1;dragging=!1;suspended=!1;constructor(e,t){this.host=e,this.deps=t,b(Un,Wn,e.ownerDocument),this.glider=new U(t.chart),this.root=e.ownerDocument.createElement(`div`),Object.assign(this.root.style,{position:`absolute`,left:Hn,bottom:`${Z}px`,transform:`translateX(-50%)`,zIndex:`6`,display:`none`,gap:`2px`,padding:`2px`,borderRadius:`var(--vela-radius-md)`,background:Vn,pointerEvents:`auto`}),this.host.addEventListener(`pointermove`,this.onHostMove),this.host.addEventListener(`pointerleave`,this.onHostLeave),this.host.appendChild(this.root),this.refresh()}refresh(){this.root.textContent=``;let e=this.deps.multiCell(),t=e&&this.deps.isMaximized();e&&!t&&this.root.appendChild(this.makeGrip()),this.root.appendChild(this.button(`minus`,`Zoom out`,()=>this.glider.zoom(H))),this.root.appendChild(this.button(`plus`,`Zoom in`,()=>this.glider.zoom(V))),e&&this.root.appendChild(this.button(t?`restore`:`maximize`,t?`Restore layout`:`Maximize chart`,()=>this.deps.toggleMaximize(),{selected:t})),this.root.appendChild(this.button(`reset`,`Reset chart`,()=>{this.glider.stop(),this.deps.reset()}))}button(e,n,r,i={}){let a=this.host.ownerDocument.createElement(`button`);return a.type=`button`,a.title=n,a.setAttribute(`aria-label`,n),a.className=i.selected===!0?`vela-cc-btn vela-cc-on`:`vela-cc-btn`,a.innerHTML=t(e),a.addEventListener(`click`,e=>{e.stopPropagation(),r()}),a}makeGrip(){let e=this.host.ownerDocument.createElement(`button`);return e.type=`button`,e.title=`Drag to move chart`,e.setAttribute(`aria-label`,`Drag to move chart`),e.className=`vela-cc-btn vela-cc-grip`,e.innerHTML=t(`grip`),e.addEventListener(`pointerdown`,t=>this.onGripDown(e,t)),e}onGripDown(e,t){if(t.button!==0&&t.pointerType===`mouse`)return;t.preventDefault(),t.stopPropagation();try{e.setPointerCapture(t.pointerId)}catch{}this.dragging=!0;let n=null,r=e=>{n=this.deps.dragTargetAt(e.clientX,e.clientY),this.deps.previewDrop(n)},i=t=>()=>{this.dragging=!1,this.deps.previewDrop(null),e.removeEventListener(`pointermove`,r),e.removeEventListener(`pointerup`,a),e.removeEventListener(`pointercancel`,o),t&&n!=null&&this.deps.dropOn(n)},a=i(!0),o=i(!1);e.addEventListener(`pointermove`,r),e.addEventListener(`pointerup`,a),e.addEventListener(`pointercancel`,o)}setSuspended(e){this.suspended=e,e&&this.setNear(!1)}hostGutters(){let e=this.host.ownerDocument.defaultView;if(!e)return{toolbar:0,scale:0};let t=e.getComputedStyle(this.host);return{toolbar:Number.parseFloat(t.getPropertyValue(`--vela-toolbar-gutter`))||0,scale:Number.parseFloat(t.getPropertyValue(`--vela-scale-gutter`))||0}}onHostMove=e=>{if(this.suspended||this.dragging)return;let t=this.host.getBoundingClientRect();this.setNear(zn(e.clientX-t.left,e.clientY-t.top,t.width,t.height,120,this.hostGutters()))};onHostLeave=()=>{this.dragging||this.setNear(!1)};setNear(e){e!==this.near&&(this.near=e,this.root.style.display=e?`flex`:`none`)}destroy(){this.glider.stop(),this.host.removeEventListener(`pointermove`,this.onHostMove),this.host.removeEventListener(`pointerleave`,this.onHostLeave),this.root.remove()}}})))()}var qn,Jn,Q,Yn;function Xn(){return(Xn=e((()=>{f(),j(),K(),i(),qn=60,Jn=26,Q={price:null,time:null,paneKind:null},Yn=class{cbs;menu;host;chart=null;offCrosshair=null;crosshair=Q;pointer=Q;lastZone=`body`;lastPane=null;onContextMenu=e=>{e.preventDefault(),this.chart&&(this.pointer=this.crosshair,this.lastZone=this.zoneOf(e),this.lastPane=this.lastZone===`price-axis`?this.paneAt(e):null,this.menu.setItems(this.itemsFor(this.lastZone)),this.menu.openAt(e.clientX,e.clientY))};constructor(e,t){this.cbs=t,this.host=e,this.menu=new _({host:e,items:[],placement:`bottom-start`,checkmarks:!0,iconBadges:!0,onSelect:e=>this.run(e)}),e.addEventListener(`contextmenu`,this.onContextMenu)}onChart(e){this.offCrosshair?.(),this.chart=e,this.crosshair=Q,this.offCrosshair=e.renderer.onCrosshairMove(e=>{this.crosshair={price:e.price,time:e.time,paneKind:e.paneKind??null}})}destroy(){this.offCrosshair?.(),this.offCrosshair=null,this.host.removeEventListener(`contextmenu`,this.onContextMenu),this.menu.destroy()}zoneOf(e){let t=this.host.getBoundingClientRect();return e.clientX-t.left>t.width-qn?`price-axis`:e.clientY-t.top>t.height-Jn?`time-axis`:`body`}paneAt(e){let t=this.chart?.renderer.get(`paneScales`);return Array.isArray(t)?rn(t,e.clientY-this.host.getBoundingClientRect().top):null}flag(e){return!!this.chart?.renderer.get(e)}context(){let e=this.cbs.getContext?.();if(e)return Object.create(Object.getPrototypeOf(e),{...Object.getOwnPropertyDescriptors(e),pointer:{value:this.pointer,enumerable:!0}})}contributed(e){return D(`context:${e}`,this.context()).map(e=>({item:{id:`action:${e.id}`,label:e.label,icon:e.icon},order:e.order}))}itemsFor(e){return fn(e,this.builtinItems(e),this.contributed(e))}builtinItems(e){if(e===`price-axis`){let e=this.lastPane;return ln({auto:this.chart?.renderer.get(`autoScale`)!==!1,invert:e?e.invert:this.flag(`invertScale`),choice:an(e??{mode:String(this.chart?.renderer.get(`scaleMode`)??`price`),log:this.flag(`logScale`)}),axisLabels:this.flag(`axisLabels`),priceLabel:this.flag(`priceLabel`),countdown:this.flag(`countdown`),priceLine:this.flag(`currentPriceLine`)})}if(e===`time-axis`)return un(this.cbs.timezone?.()??String(this.chart?.renderer.get(`timezone`)??`Etc/UTC`));let t=this.chart;return dn({drawings:t?.drawings.supported?t.drawings.all().length:0,indicators:t?.indicators().length??0})}run(e){let t=this.chart;if(t){if(e.startsWith(`action:`)){let t=this.context();t&&D(`context:${this.lastZone}`,t).find(t=>t.id===e.slice(7))?.run(t)}else if(e.startsWith(`toggle:`)){let n=e.slice(7);t.renderer.set(n,!this.flag(n))}else if(e.startsWith(`scale:`))for(let[n,r]of sn(e.slice(6),this.lastPane))t.renderer.set(n,r);else if(e.startsWith(`tz:`)){let n=e.slice(3);this.cbs.setTimezone?this.cbs.setTimezone(n):t.renderer.set(`timezone`,c(n,void 0))}else if(e===`auto`)t.renderer.set(`autoScale`,t.renderer.get(`autoScale`)===!1);else if(e===`invert`){let e=this.lastPane,[n,r]=cn(!(e?e.invert:this.flag(`invertScale`)),e);t.renderer.set(n,r)}else if(e.startsWith(`settings`))t.renderer.openSettings(nn(e));else if(e===`reset-view`)this.cbs.resetView();else if(e===`remove-drawings`){if(t.drawings.supported)for(let e of t.drawings.all())t.drawings.remove(e.id)}else if(e===`remove-indicators`)for(let e of t.indicators())e.remove()}}}})))()}var Zn;function $(){return($=e((()=>{Zn=class{getChart;undoStack=[];redoStack=[];listeners=new Set;unsubs=[];muted=!1;constructor(e=()=>null){this.getChart=e}push(e){this.muted||(this.undoStack.push(e),this.redoStack.length=0,this.notify())}undo(){let e=this.undoStack.pop();e&&(this.mutedRun(()=>e.undo()),this.redoStack.push(e),this.notify())}redo(){let e=this.redoStack.pop();e&&(this.mutedRun(()=>e.redo()),this.undoStack.push(e),this.notify())}silently(e){this.mutedRun(e)}get canUndo(){return this.undoStack.length>0}get canRedo(){return this.redoStack.length>0}onChange(e){return this.listeners.add(e),()=>this.listeners.delete(e)}onChart(e){for(let e of this.unsubs)e();this.unsubs=[e.on(`drawing:created`,()=>this.pushDrawingStep()),e.on(`drawing:edited`,()=>this.pushDrawingStep()),e.on(`drawing:removed`,()=>this.pushDrawingStep())]}destroy(){for(let e of this.unsubs)e();this.unsubs=[],this.listeners.clear()}pushDrawingStep(){this.push({undo:()=>this.getChart()?.drawings.undo(),redo:()=>this.getChart()?.drawings.redo()})}mutedRun(e){this.muted=!0;try{e()}finally{this.muted=!1}}notify(){for(let e of this.listeners)e()}}})))()}export{Ee as $,Xt as A,W as B,rn as C,nn as D,sn as E,Ut as F,Ot as G,Ft as H,U as I,Ct as J,kt as K,Bt as L,Kt as M,qt as N,en as O,Ht as P,j as Q,V as R,cn as S,an as T,At as U,Pt as V,jt as W,M as X,Ve as Y,He as Z,q as _,Gn as a,we as at,yn as b,Ln as c,be as ct,Dn as d,Oe as et,Tn as f,Cn as g,wn as h,Xn as i,Ae as it,Zt as j,tn as k,J as l,E as lt,Sn as m,$ as n,je as nt,Kn as o,D as ot,On as p,St as q,Yn as r,ke as rt,X as s,Se as st,Zn as t,xe as tt,En as u,xn as v,ln as w,K as x,vn as y,H as z};