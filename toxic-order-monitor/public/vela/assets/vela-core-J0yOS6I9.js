import{t as e}from"./rolldown-runtime-B0lUwjiP.js";import{Ct as t,It as n,Pt as r,_t as i,ct as a,et as o,gt as s,ht as c,lt as l,mt as u,nt as d,st as f,tt as p}from"./vela-core-CCxVvCi8.js";import"./vela-core-C6T6qKL3.js";import{_ as m,b as h,c as ee,g,l as _,o as v,s as y,v as b,x,y as S}from"./vela-core-BmqaNV0P.js";import{a as C,c as te,i as w,n as T,o as ne,r as E,s as re,t as ie}from"./vela-core-DqqsOFKB.js";function ae(e,t=8){return`${e}::-webkit-scrollbar{width:${t}px;height:${t}px;}${e}::-webkit-scrollbar-thumb{background:var(--vela-scroll);border-radius:4px;border:2px solid transparent;background-clip:padding-box;}${e}::-webkit-scrollbar-track{background:transparent;}${e}::-webkit-scrollbar-button{display:none;width:0;height:0;}`}function D(e,t,n=document){if(typeof document>`u`)return;let r=n instanceof Document?n.head:n;if(n.getElementById?.(e)??r.querySelector(`#${CSS.escape(e)}`))return;let i=document.createElement(`style`);i.id=e,i.textContent=t,r.appendChild(i)}var oe,se;function O(){return(O=e((()=>{oe=`outline:none;transition:border-color .12s ease,box-shadow .12s ease;`,se=`border-color:var(--vela-focus);box-shadow:0 0 0 3px var(--vela-focus-soft);`})))()}function ce(e,t){let n=l(t);for(let t in n)e.style.setProperty(t,n[t])}function le(e,t,n){let r=n?.layout;ce(e,r?.background&&r.textColor?{...t,background:r.background,textColor:r.textColor}:t)}function ue(e,t){return e.closest(`.vela-ui`)??t??e}function de(e,t){D(fe,pe,e.getRootNode()),e.classList.add(`vela-ui`),t&&ce(e,t)}var fe,pe;function k(){return(k=e((()=>{a(),O(),fe=`vela-ui-tokens`,pe=`
.vela-ui, .vela-ui-layer {
${Object.entries(f).map(([e,t])=>`    ${e}: ${t};`).join(`
`)}
    font-family: var(--vela-font, -apple-system, system-ui, sans-serif);
    box-sizing: border-box;
    /* Chrome text (titles, buttons, menus, readouts) is UI, not copy — never selectable. */
    user-select: none;
    -webkit-user-select: none;
}
.vela-ui *, .vela-ui-layer * { box-sizing: border-box; }
/* Text ENTRY is the one exception: selection is part of editing. */
.vela-ui :is(input, textarea), .vela-ui-layer :is(input, textarea) { user-select: text; -webkit-user-select: text; }
/* iOS Safari zooms the page when a focused field is under 16px, and often
   keeps that zoom after the field blurs or a dialog closes. The shell's
   mobile size class is the honest gate — not a media query — so an embedded
   chart on a wide desktop still gets the rule when it is in the phone layout.
   Scoped to the kit root so a host page's own [data-layout] is never touched. */
.vela-ui[data-layout='mobile'] :is(input, textarea, select) { font-size: 16px; }
.vela-icon { display: inline-flex; align-items: center; flex: none; }
.vela-icon svg { display: block; }
`})))()}function A(e,t=document){let n=t.createElement(`span`);n.className=`vela-icon`,n.setAttribute(`aria-hidden`,`true`);let r=p(e);return r&&(n.innerHTML=r),n}function j(){return(j=e((()=>{d()})))()}function me(e,t,n){let r=new g(e,t),i=r.subscribe(n);return r.start(),n(r.service),{service:r.service,flush:()=>n(r.service),stop:()=>{i(),r.stop()}}}function he(e){return`${e}-${++ge}`}var ge;function M(){return(M=e((()=>{m(),h(),b(),ge=0})))()}function N(e,t,n,r=null){let i=e.ownerDocument.defaultView;i&&e.dispatchEvent(new i.CustomEvent(t?_e:ve,{bubbles:!0,composed:!0,detail:{kind:n,trigger:r}}))}var _e,ve;function P(){return(P=e((()=>{_e=`vela:surface-open`,ve=`vela:surface-close`})))()}function ye(e,t){let n=e.toLowerCase().split(`+`).map(e=>e.trim()).filter((e,t,n)=>e!==``||n[t-1]===``),r={ctrl:!1,meta:!1,alt:!1,shift:!1,key:``};for(let e of n){let n=e===``?`+`:e;n===`mod`?t?r.meta=!0:r.ctrl=!0:n===`ctrl`||n===`control`?r.ctrl=!0:n===`meta`||n===`cmd`||n===`command`?r.meta=!0:n===`alt`||n===`option`?r.alt=!0:n===`shift`?r.shift=!0:r.key=Ce[n]??n}return r}function be(e,t){return e.ctrlKey===t.ctrl&&e.metaKey===t.meta&&e.altKey===t.alt&&(t.key.length>1||/^[a-z0-9 ]$/.test(t.key)?e.shiftKey===t.shift:!0)&&e.key.toLowerCase()===t.key}function xe(e){let t=e.target;if(!t||typeof t!=`object`)return!1;let n=(t.tagName??``).toLowerCase();return n===`input`||n===`textarea`||n===`select`||t.isContentEditable===!0||(typeof t.getAttribute==`function`?t.getAttribute(`role`):null)===`textbox`}function Se(e,t){let n=ye(e,t),r=n.key===` `?`Space`:n.key.length===1?n.key.toUpperCase():n.key.charAt(0).toUpperCase()+n.key.slice(1);return t?(n.ctrl?F.ctrl:``)+(n.alt?F.alt:``)+(n.shift?F.shift:``)+(n.meta?F.meta:``)+r:[...[n.ctrl&&`Ctrl`,n.alt&&`Alt`,n.shift&&`Shift`,n.meta&&`Win`].filter(Boolean),r].join(`+`)}var Ce,F,we;function Te(){return(Te=e((()=>{Ce={esc:`escape`,space:` `,plus:`+`,minus:`-`,del:`delete`,return:`enter`,left:`arrowleft`,right:`arrowright`,up:`arrowup`,down:`arrowdown`},F={meta:`⌘`,ctrl:`⌃`,alt:`⌥`,shift:`⇧`},we=class{mac;baseScope;descriptors=new Map;rebinds=new Map;scopeStack=[];target=null;onKeydown=e=>{this.handleKeydown(e)};constructor(e={}){this.mac=e.platform===void 0?typeof navigator<`u`&&/mac|iphone|ipad/i.test(navigator.platform??``):e.platform===`mac`,this.baseScope=e.baseScope??`chart`}register(e){return this.descriptors.set(e.id,e),()=>{this.descriptors.get(e.id)===e&&this.descriptors.delete(e.id)}}unregister(e){this.descriptors.delete(e),this.rebinds.delete(e)}rebind(e,t){t===null?this.rebinds.delete(e):this.rebinds.set(e,Array.isArray(t)?[...t]:[t])}bindings(){return[...this.descriptors.values()].map(e=>{let t=this.activeKeys(e);return{id:e.id,label:e.label,category:e.category??`General`,scope:e.scope??this.baseScope,keys:t,display:t.map(e=>Se(e,this.mac))}})}pushScope(e){return this.scopeStack.push(e),()=>this.popScope(e)}popScope(e){let t=this.scopeStack.lastIndexOf(e);t>=0&&this.scopeStack.splice(t,1)}get activeScope(){return this.scopeStack[this.scopeStack.length-1]??this.baseScope}attach(e){this.detach(),this.target=e,e.addEventListener(`keydown`,this.onKeydown)}detach(){this.target?.removeEventListener(`keydown`,this.onKeydown),this.target=null}handleKeydown(e){let t=xe(e);for(let n of this.descriptors.values()){let r=n.scope??this.baseScope;if((r===`global`||r===this.activeScope)&&(!t||n.allowInInput)&&(!n.when||n.when())){for(let t of this.activeKeys(n))if(be(e,ye(t,this.mac)))return n.preventDefault!==!1&&(e.preventDefault?.(),e.stopPropagation?.()),n.run(e),!0}}return!1}destroy(){this.detach(),this.descriptors.clear(),this.rebinds.clear(),this.scopeStack.length=0}activeKeys(e){return this.rebinds.get(e.id)??(Array.isArray(e.keys)?e.keys:[e.keys])}}})))()}function Ee(e={}){return{machine:y,props:{id:he(`vela-tooltip`),openDelay:e.openDelay??0,closeDelay:e.closeDelay??0,interactive:e.interactive??!1,ids:e.triggerId?{trigger:e.triggerId}:void 0,positioning:{placement:e.placement??`top`}},connect:e=>ee(e,x)}}function De(){return(De=e((()=>{v(),_(),M()})))()}var Oe,ke;function Ae(){return(Ae=e((()=>{Oe=`vela-ui-tooltip`,ke=`
.vela-tooltip {
    background: var(--vela-bg);
    color: var(--vela-fg);
    border: 1px solid var(--vela-border-soft);
    border-radius: var(--vela-radius-md);
    box-shadow: var(--vela-shadow);
    font-size: var(--vela-font-size-md);
    line-height: 1.4;
    padding: var(--vela-space-1) var(--vela-space-2);
    max-width: 280px;
    pointer-events: none;
    z-index: var(--vela-z-tooltip);
}
.vela-tooltip[data-interactive] { pointer-events: auto; }
.vela-tooltip[data-state='open'] { animation: vela-tooltip-in 0.12s ease; }
@keyframes vela-tooltip-in {
    from { opacity: 0; transform: scale(0.97); }
    to { opacity: 1; transform: scale(1); }
}
`})))()}function je(e,t){return t??e.closest(`.vela-ui`)??e.ownerDocument.body}var Me;function Ne(){return(Ne=e((()=>{M(),O(),De(),Ae(),Me=class{positioner;content;handle;trigger;constructor(e,t){this.trigger=e;let n=e.ownerDocument;D(Oe,ke,n),this.positioner=n.createElement(`div`),this.positioner.className=`vela-ui-layer`,this.content=n.createElement(`div`),this.content.className=`vela-tooltip`,this.positioner.appendChild(this.content),je(e,t.host).appendChild(this.positioner),this.setContent(t.content);let r=Ee(t),i=String(r.props.id);t.triggerId&&(e.id=t.triggerId),this.handle=me(r.machine,r.props,t=>{let n=r.connect(t);S(e,n.getTriggerProps(),i),S(this.positioner,n.getPositionerProps(),i),S(this.content,n.getContentProps(),i)})}setContent(e){this.content.replaceChildren(typeof e==`function`?e():e)}destroy(){this.handle.stop(),this.positioner.remove(),this.trigger.removeAttribute(`data-scope`)}}})))()}function Pe(e){return e.flatMap(e=>e.getAnimations({subtree:!0}))}function Fe(e){return Number.isFinite(e.effect?.getComputedTiming().endTime??1/0)}function I(e,t,n={}){let r=Array.isArray(e)?e:[e];if(r.length===0||!r.every(e=>typeof e.getAnimations==`function`))return t(),null;let i=new Set(Pe(r));for(let e of r)e.setAttribute(L,``);let a=Pe(r).filter(e=>!i.has(e)&&Fe(e));if(a.length===0){for(let e of r)e.removeAttribute(L);return t(),null}let o=[...r,...n.inert??[]],s=o.map(e=>e.inert);for(let e of o)e.inert=!0;let c=!1,l=e=>{if(!c){c=!0,clearTimeout(u);for(let e of r)e.removeAttribute(L);o.forEach((e,t)=>{e.inert=s[t]}),e&&t()}},u=setTimeout(()=>l(!0),Ie),d=a.length,f=()=>{--d===0&&l(!0)};for(let e of a)e.finished.then(f,f);return{cancel:()=>l(!1),finish:()=>l(!0)}}var L,Ie;function R(){return(R=e((()=>{L=`data-closing`,Ie=1e3})))()}function Le(e){return{machine:ne,props:{id:e.id??he(`vela-menu`),ids:e.triggerId?{trigger:e.triggerId}:void 0,positioning:{placement:e.placement??`bottom-start`,...e.getAnchorRect?{getAnchorRect:()=>e.getAnchorRect()}:{}},onSelect:t=>e.onSelect?.(t.value),onOpenChange:t=>e.onOpenChange?.(t.open)},connect:e=>re(e,x)}}function Re(){return(Re=e((()=>{C(),te(),M()})))()}var ze,Be;function Ve(){return(Ve=e((()=>{ze=`vela-ui-menu`,Be=`
.vela-menu {
    /* The list is a <ul>: without this, block rows (the separator) paint a ::marker dot. */
    list-style: none;
    margin: 0;
    background: var(--vela-surface);
    color: var(--vela-fg);
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    box-shadow: var(--vela-shadow);
    padding: 6px;
    min-width: 180px;
    max-height: 60vh;
    overflow-y: auto;
    font-size: 13px;
    z-index: var(--vela-z-menu);
    outline: none;
}
.vela-menu[data-state='open'] { animation: vela-menu-in var(--vela-dur-fast) var(--vela-ease); }
@keyframes vela-menu-in {
    from { opacity: 0; transform: translateY(-3px); }
    to { opacity: 1; transform: translateY(0); }
}
.vela-menu-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border-radius: 4px;
    cursor: pointer;
    user-select: none;
    white-space: nowrap;
}
.vela-menu-item[data-highlighted] { background: var(--vela-hover); }
.vela-menu-item[data-disabled] { opacity: 0.4; cursor: default; }
.vela-menu-item .vela-icon { width: 16px; height: 16px; font-size: 16px; justify-content: center; color: var(--vela-fg-muted); }
.vela-menu-item .vela-menu-label { flex: 1 1 auto; }
.vela-menu-item .vela-menu-hint { color: var(--vela-fg-faint); font-size: var(--vela-font-size-sm); }
/* Active entry: the row surface carries the selection — a stronger background wash
   than the hover one, plus bright ink. Declared after the hover rule so a selected
   row stays visibly selected while highlighted. */
.vela-menu-item[data-checked] {
    background: var(--vela-hover-strong);
    color: var(--vela-fg-bright);
}
/* Checkmark mode (context/action menus): every row reserves the leading mark column so
   labels align; a checked row fills it with a ✓ and brightens its ink — the row surface
   stays free for the hover wash. */
.vela-menu-item .vela-menu-mark {
    width: 14px;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
}
.vela-menu-item .vela-menu-mark .vela-icon {
    width: 14px;
    height: 14px;
    font-size: 14px;
    color: var(--vela-fg-bright);
}
.vela-menu-item[data-checkmark] { color: var(--vela-fg-bright); }
/* Badge mode (iconBadges): the row icon sits in a rounded tile and the row grows to fit
   it. An icon-less row of the same level keeps an invisible slot, so labels align. */
.vela-menu[data-badges] > .vela-menu-item { padding: 5px 10px 5px 6px; }
.vela-menu-item .vela-menu-badge {
    width: 24px;
    height: 24px;
    padding: 3px;
    flex: none;
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: var(--vela-radius-md);
    background: var(--vela-hover);
    border: 1px solid var(--vela-border);
    color: var(--vela-fg-muted);
    transition: background var(--vela-dur-fast) var(--vela-ease), border-color var(--vela-dur-fast) var(--vela-ease), color var(--vela-dur-fast) var(--vela-ease);
}
.vela-menu-item .vela-menu-badge:empty { background: transparent; border-color: transparent; }
.vela-menu-item .vela-menu-badge .vela-icon { color: inherit; }
.vela-menu-item[data-highlighted] .vela-menu-badge:not(:empty) { color: var(--vela-fg-bright); }
/* The selected tile inverts: a bright fill under the surface-colored glyph. After the
   hover rule, so a selected row keeps its tile while highlighted. */
.vela-menu-item[data-checked] .vela-menu-badge:not(:empty),
.vela-menu-item[data-checkmark] .vela-menu-badge:not(:empty) {
    background: color-mix(in srgb, var(--vela-fg-bright) 83%, var(--vela-surface));
    border-color: color-mix(in srgb, var(--vela-fg-bright) 40%, transparent);
    color: var(--vela-surface);
}
/* Switch rows (boolean settings in a dropdown): a right-aligned toggle pill — the
   same control language as the settings dialog's toggles. */
.vela-menu-switch {
    order: 99;
    margin-left: auto;
    position: relative;
    flex: none;
    width: 34px;
    height: 18px;
    border-radius: 9px;
    background: var(--vela-surface-overlay);
    border: 1px solid var(--vela-border-soft);
    transition: background 0.16s ease, border-color 0.16s ease;
}
.vela-menu-switch::after {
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
.vela-menu-switch.on { background: var(--vela-accent-bright, var(--vela-accent)); border-color: var(--vela-accent-bright, var(--vela-accent)); }
.vela-menu-switch.on::after { transform: translateX(16px); background: var(--vela-bg); }
/* Favorite star (rows carrying \`favorite\`): reserved space always — it fades in on row
   hover instead of shifting the layout — and a starred row keeps its filled star visible.
   Same control language as the drawing toolbar's flyout stars. */
.vela-menu-item .vela-menu-star {
    order: 98;
    /* Pad the 16px icon slot into a bigger hit target without moving the row's layout. */
    margin: -3px -5px -3px 0;
    padding: 3px 5px;
    box-sizing: content-box;
    border-radius: var(--vela-radius-sm);
    opacity: 0;
    transition: opacity 0.1s ease, background 0.1s ease;
}
.vela-menu-item[data-highlighted] .vela-menu-star { opacity: 0.55; }
.vela-menu-item .vela-menu-star:hover { opacity: 1; background: var(--vela-hover-strong); }
.vela-menu-item .vela-menu-star.vela-fav { opacity: 0.95; color: var(--vela-highlight); }
.vela-menu-sep { height: 1px; margin: 4px 6px; background: var(--vela-border); }
/* Submenu trigger row: a right-aligned chevron, and it stays highlighted while its own
   list is open so the path you came down remains readable. */
.vela-menu-item .vela-menu-arrow {
    order: 99;
    margin-left: auto;
    width: 12px;
    flex: none;
    font-size: 11px;
    color: var(--vela-fg-faint);
}
.vela-menu-item[data-state='open'] { background: var(--vela-hover); }
`})))()}var He,Ue;function We(){return(We=e((()=>{M(),O(),k(),j(),P(),R(),Re(),Ve(),He=class e{list;handle;positioner;ctrl;mid;doc;host;onSelect;onFavorite;checkmarks;iconBadges;items=[];subs=new Map;pinnedAnchor=null;shown=!1;exit=null;opener;constructor(e,t){this.doc=e,this.host=t.host,this.onSelect=t.onSelect,this.onFavorite=t.onFavorite,this.checkmarks=t.checkmarks===!0,this.iconBadges=t.iconBadges===!0,this.positioner=e.createElement(`div`),this.positioner.className=`vela-ui-layer`,this.list=e.createElement(`ul`),this.list.className=`vela-menu`,t.minWidth&&(this.list.style.minWidth=t.minWidth),this.positioner.appendChild(this.list),this.host.appendChild(this.positioner);let n=t.trigger;this.opener=n??t.opener??null,this.ctrl=Le({items:[],id:t.id,placement:t.placement,onSelect:e=>this.onSelect(e),getAnchorRect:()=>this.pinnedAnchor,onOpenChange:e=>{if(e&&n){let e=n.getBoundingClientRect();this.pinnedAnchor={x:e.x,y:e.y,width:e.width,height:e.height}}else this.pinnedAnchor=null;t.onOpenChange?.(e)},triggerId:t.triggerId}),this.mid=String(this.ctrl.props.id),t.triggerId&&n&&(n.id=t.triggerId),this.handle=me(this.ctrl.machine,this.ctrl.props,e=>{let t=this.ctrl.connect(e),r=this.shown&&!t.open;r&&this.announce(!1),t.open&&this.exit&&(this.exit.cancel(),this.exit=null),n&&S(n,t.getTriggerProps(),this.mid),S(this.positioner,t.getPositionerProps(),this.mid),S(this.list,t.getContentProps(),this.mid),this.project(t),r&&this.holdExit(),t.open&&!this.shown&&this.announce(!0)})}holdExit(){this.list.hidden=!1,this.exit=I(this.list,()=>{this.exit=null,this.shown||(this.list.hidden=!0)})}get api(){return this.ctrl.connect(this.handle.service)}announce(e){this.shown=e,N(this.list,e,`menu`,this.opener)}setItems(e){this.items=e;for(let e of this.subs.values())e.destroy();this.subs.clear(),this.build();let t=this.api;for(let e of this.subs.values())t.setChild(e.handle.service),e.api.setParent(this.handle.service);this.handle.flush(),this.subs.size>0&&queueMicrotask(()=>this.handle.flush())}destroy(){for(let e of this.subs.values())e.destroy();this.subs.clear(),this.exit?.finish(),this.handle.stop(),this.shown&&this.announce(!1),this.positioner.remove()}byId(e){return this.items.find(t=>t.id===e)}project(e){for(let t of this.list.children){let n=t.dataset.veiId;if(!n)continue;let r=this.subs.get(n);if(r){S(t,e.getTriggerItemProps(r.api),this.mid);continue}let i=this.byId(n);S(t,e.getItemProps({value:n,disabled:i?.disabled,closeOnSelect:!i?.toggle&&void 0}),this.mid)}}build(){let t=this.doc;this.list.replaceChildren();let n=this.checkmarks&&this.items.some(e=>!(e.submenu&&e.submenu.length>0)&&!e.toggle&&e.checked!==void 0),r=this.items.some(e=>!!e.icon),i=this.iconBadges&&r;i?this.list.dataset.badges=`1`:delete this.list.dataset.badges;for(let a of this.items){if(a.separatorBefore){let e=t.createElement(`li`);e.className=`vela-menu-sep`,e.setAttribute(`role`,`separator`),this.list.appendChild(e)}let o=a.submenu!==void 0&&a.submenu.length>0,s=t.createElement(`li`);if(s.className=`vela-menu-item`,s.dataset.veiId=a.id,a.toggle&&(s.dataset.toggle=`1`),n){let e=t.createElement(`span`);e.className=`vela-menu-mark`,!o&&!a.toggle&&a.checked&&(e.appendChild(A(`check`,t)),s.dataset.checkmark=`1`),s.appendChild(e)}else!o&&!a.toggle&&a.checked&&(s.dataset.checked=`1`);if(i){let e=t.createElement(`span`);e.className=`vela-menu-badge`,a.icon&&e.appendChild(A(a.icon,t)),s.appendChild(e)}else a.icon?s.appendChild(A(a.icon,t)):r&&s.appendChild(A(``,t));let c=t.createElement(`span`);if(c.className=`vela-menu-label`,c.textContent=a.label,s.appendChild(c),a.hint){let e=t.createElement(`span`);e.className=`vela-menu-hint`,e.textContent=a.hint,s.appendChild(e)}if(a.favorite!==void 0&&this.onFavorite){let e=a.favorite,n=A(e?`star-filled`:`star`,t);n.classList.add(`vela-menu-star`),e&&n.classList.add(`vela-fav`),n.removeAttribute(`aria-hidden`),n.setAttribute(`role`,`button`),n.setAttribute(`aria-label`,e?`Remove from favorites`:`Add to favorites`),n.setAttribute(`aria-pressed`,e?`true`:`false`);for(let e of[`pointerdown`,`pointerup`,`mousedown`,`mouseup`])n.addEventListener(e,e=>e.stopPropagation());n.addEventListener(`click`,t=>{t.stopPropagation(),t.preventDefault(),this.onFavorite?.(a.id,!e)}),s.appendChild(n)}if(a.toggle){let e=t.createElement(`span`);e.className=`vela-menu-switch`+(a.checked?` on`:``),e.setAttribute(`aria-hidden`,`true`),s.appendChild(e)}if(o){s.dataset.branch=`1`;let n=A(`chevron-right`,t);n.classList.add(`vela-menu-arrow`),s.appendChild(n);let r=new e(t,{host:this.host,placement:`right-start`,opener:s,onSelect:this.onSelect,onFavorite:this.onFavorite,checkmarks:this.checkmarks,iconBadges:this.iconBadges,id:`${this.mid}--${a.id}`});r.setItems(a.submenu??[]),this.subs.set(a.id,r)}this.list.appendChild(s)}}},Ue=class{root;constructor(e){let t=e.trigger??e.host??document.body,n=t.ownerDocument;D(ze,Be,n);let r=ue(e.host??t,n.body);this.root=new He(n,{host:r,placement:e.placement,onSelect:t=>e.onSelect?.(t),onOpenChange:e.onOpenChange,trigger:e.trigger,triggerId:e.triggerId,id:e.id,minWidth:e.minWidth,onFavorite:e.onFavorite,checkmarks:e.checkmarks,iconBadges:e.iconBadges}),this.root.setItems(e.items)}get api(){return this.root.api}open(){this.api.setOpen(!0)}openAt(e,t){let n=this.api;n.setOpen(!0),n.reposition({getAnchorRect:()=>({x:e,y:t,width:0,height:0})})}close(){this.api.setOpen(!1)}setItems(e){this.root.setItems(e)}destroy(){this.root.destroy()}}})))()}function Ge(){return(Ge=e((()=>{We()})))()}function Ke(e,t){return{left:e.left+t,top:e.top+t,right:e.right-t,bottom:e.bottom-t,width:e.width-t*2,height:e.height-t*2}}function qe(e,t,n){return{left:n,top:n,right:e-n,bottom:t-n,width:e-n*2,height:t-n*2}}function Je(e,t){let n=Math.max(e.left,t.left),r=Math.max(e.top,t.top),i=Math.min(e.right,t.right),a=Math.min(e.bottom,t.bottom);return{left:n,top:r,right:i,bottom:a,width:i-n,height:a-r}}function Ye(e){let t=e.align===`end`?e.trigger.right-e.pop.width:e.align===`center`?e.trigger.left+e.trigger.width/2-e.pop.width/2:e.trigger.left,n=e.trigger.bottom+e.gap,r=e.trigger.top-e.pop.height-e.gap,i=n+e.pop.height<=e.clamp.bottom,a=r>=e.clamp.top,o=n;return!i&&(a||e.trigger.top-e.clamp.top>e.clamp.bottom-e.trigger.bottom)&&(o=Math.max(e.clamp.top,r)),t+e.pop.width>e.clamp.right&&(t=e.clamp.right-e.pop.width),t<e.clamp.left&&(t=e.clamp.left),o+e.pop.height>e.clamp.bottom&&(o=e.clamp.bottom-e.pop.height),o<e.clamp.top&&(o=e.clamp.top),{left:Math.round(t-e.originX),top:Math.round(o-e.originY)}}function Xe(e={}){return{gap:e.gap??4,align:e.align??`start`,matchWidth:e.matchWidth??!1,position:e.position??`fixed`,boundaryInset:e.boundaryInset??0,viewportInset:e.viewportInset??6,onClose:e.onClose}}var Ze,Qe;function $e(){return($e=e((()=>{Ze=`vela-ui-popover`,Qe=`
.vela-popover {
    position: fixed;
    z-index: var(--vela-z-popover);
    box-sizing: border-box;
    /* Never serve as a scroll anchor: the shell is portaled and re-placed between
       gestures, and anchoring against it jumps the scroller underneath. */
    overflow-anchor: none;
}
.vela-popover[data-position='absolute'] { position: absolute; }
.vela-popover[hidden] { display: none !important; }
`})))()}function z(){V?.hide()}function et(){return V!==null}function B(){return V?.trigger??null}function tt(e){e[it]=!0}function nt(e){return e[it]===!0}function rt(e){return{left:e.left,top:e.top,right:e.right,bottom:e.bottom,width:e.width,height:e.height}}var V,H,it,U;function at(){return(at=e((()=>{O(),k(),P(),R(),$e(),V=null,H=new Set,it=`__velaPopoverDismiss`,U=class{el;trigger;host;ctrl;boundary;theme;inheritsTokens;onOutside=null;onKey=null;onReflow=null;shown=!1;fadeMs;leaveTimer=null;exit=null;constructor(e){let t=e.trigger.ownerDocument;D(Ze,Qe,t),this.trigger=e.trigger,this.host=e.host??ue(e.trigger,t.body),this.inheritsTokens=!e.host&&this.host!==t.body,this.ctrl=Xe(e),this.boundary=e.boundary??`viewport`,this.theme=e.theme,this.fadeMs=Math.max(0,e.fadeMs??0),this.el=t.createElement(`div`),this.el.className=`vela-popover vela-ui-layer`+(e.className?` ${e.className}`:``),this.el.dataset.position=this.ctrl.position,e.zIndex!==void 0&&(this.el.style.zIndex=String(e.zIndex)),this.el.addEventListener(`pointerdown`,e=>e.stopPropagation()),e.content instanceof Node?this.el.appendChild(e.content):typeof e.content==`function`&&e.content(this.el)}get open(){return this.shown}get position(){return this.ctrl.position}get align(){return this.ctrl.align}show(){if(this.shown){this.place();return}V&&V!==this&&V.hide(),this.leaveTimer!==null&&(clearTimeout(this.leaveTimer),this.leaveTimer=null),this.exit?.cancel(),this.exit=null,H.delete(this);for(let e of[...H])e.trigger===this.trigger&&e.exit?.finish();de(this.el,this.inheritsTokens?void 0:this.theme),this.fadeMs>0&&(this.el.style.transition=`opacity ${this.fadeMs}ms ease`,this.el.style.opacity=`0`,this.el.style.pointerEvents=``),this.host.appendChild(this.el),this.shown=!0,V=this,this.place(),this.fadeMs>0&&(this.el.style.opacity=`1`);let e=e=>{let t=e.target;this.el.contains(t)||this.trigger.contains(t)||(tt(e),this.hide())},t=e=>{e.key===`Escape`&&(e.preventDefault(),e.stopPropagation(),this.hide())},n=()=>this.place();setTimeout(()=>{this.onOutside===e&&document.addEventListener(`pointerdown`,e,!0)},0),document.addEventListener(`keydown`,t,!0),window.addEventListener(`resize`,n,!0),document.addEventListener(`scroll`,n,!0),this.onOutside=e,this.onKey=t,this.onReflow=n,N(this.el,!0,`popover`,this.trigger)}hide(){this.shown&&(this.shown=!1,N(this.el,!1,`popover`,this.trigger),this.onOutside&&document.removeEventListener(`pointerdown`,this.onOutside,!0),this.onKey&&document.removeEventListener(`keydown`,this.onKey,!0),this.onReflow&&(window.removeEventListener(`resize`,this.onReflow,!0),document.removeEventListener(`scroll`,this.onReflow,!0)),this.onOutside=null,this.onKey=null,this.onReflow=null,this.fadeMs>0?(this.el.style.opacity=`0`,this.el.style.pointerEvents=`none`,this.leaveTimer=setTimeout(()=>{this.leaveTimer=null,this.el.remove()},this.fadeMs)):(this.exit=I(this.el,()=>{this.exit=null,H.delete(this),this.el.remove()}),this.exit&&H.add(this)),V===this&&(V=null),this.ctrl.onClose?.())}toggle(){this.shown?this.hide():this.show()}destroy(){this.hide(),this.exit?.finish()}reposition(){this.shown&&this.place()}clampRect(){let e=qe(window.innerWidth,window.innerHeight,this.ctrl.viewportInset),t=this.readBoundary();return t?Je(e,Ke(t,this.ctrl.boundaryInset)):e}readBoundary(){let e=this.boundary;if(e===`viewport`)return null;let t=typeof e==`function`?e():e.getBoundingClientRect();return t?rt(t):null}place(){let e=this.trigger.getBoundingClientRect();this.ctrl.matchWidth&&(this.el.style.minWidth=`${Math.round(Math.max(this.el.offsetWidth,e.width))}px`);let t=this.ctrl.position===`absolute`?this.host.getBoundingClientRect():{left:0,top:0},n=Ye({trigger:rt(e),pop:{width:this.el.offsetWidth,height:this.el.offsetHeight},gap:this.ctrl.gap,align:this.ctrl.align,clamp:this.clampRect(),originX:t.left,originY:t.top});this.el.style.left=`${n.left}px`,this.el.style.top=`${n.top}px`}}})))()}function W(){return(W=e((()=>{at()})))()}function ot(e={}){return{machine:T,props:{id:he(`vela-dialog`),modal:e.modal??!0,closeOnEscape:e.closeOnEscape??!0,closeOnInteractOutside:e.closeOnInteractOutside??!1,initialFocusEl:e.initialFocusEl,onOpenChange:t=>e.onOpenChange?.(t.open)},connect:e=>E(e,x)}}function st(){return(st=e((()=>{ie(),w(),M()})))()}var ct,lt;function ut(){return(ut=e((()=>{O(),ct=`vela-ui-dialog-5`,lt=`
.vela-dialog-backdrop {
    position: fixed;
    inset: 0;
    background: var(--vela-backdrop);
    z-index: var(--vela-z-dialog);
}
/* Non-dimming variant: still catches outside clicks, but the page stays readable. */
.vela-dialog-backdrop--clear { background: transparent; }
.vela-dialog-positioner {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 10vh;
    z-index: var(--vela-z-dialog);
}
.vela-dialog-backdrop[data-contained],
.vela-dialog-positioner[data-contained] { position: absolute; }
.vela-dialog-positioner[data-align='center'] {
    align-items: center;
    padding-top: 0;
}
.vela-dialog {
    background: var(--vela-surface);
    color: var(--vela-fg);
    border: 1px solid var(--vela-border-strong);
    border-radius: 10px;
    box-shadow: var(--vela-shadow-dialog);
    font-size: 13px;
    min-width: 300px;
    max-width: min(92vw, 560px);
    max-height: 70vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    outline: none;
}
.vela-dialog[data-state='open'] { animation: vela-dialog-in var(--vela-dur-med) var(--vela-ease); }
@keyframes vela-dialog-in {
    from { opacity: 0; transform: translateY(6px) scale(0.98); }
    to { opacity: 1; transform: translateY(0) scale(1); }
}
.vela-dialog-header {
    display: flex;
    align-items: center;
    padding: 9px 9px 9px 16px;
    border-bottom: 1px solid var(--vela-border);
    user-select: none;
}
.vela-dialog-title { flex: 1; font-size: 17px; font-weight: 600; letter-spacing: 0.2px; color: var(--vela-fg-bright); }
.vela-dialog-close {
    all: unset;
    cursor: pointer;
    width: 30px;
    height: 30px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    color: var(--vela-fg-muted);
    line-height: 1;
    font-size: 15px;
}
.vela-dialog-close:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-dialog-body { padding: var(--vela-space-4); overflow: auto; min-height: 0; flex: 1 1 auto; }
.vela-dialog-body[data-flush] { padding: 0; overflow: hidden; display: flex; flex-direction: column; }
.vela-dialog-footer { flex: 0 0 auto; }
.vela-dialog--settings {
    width: fit-content;
    min-width: min(560px, 94vw);
    max-width: min(720px, 94vw);
    max-height: 70vh;
    font-size: 13px;
    cursor: default;
}
.vela-dialog--form {
    width: fit-content;
    min-width: min(380px, 90%);
    max-width: min(640px, 94%);
    max-height: 82%;
    font-size: 14px;
}
/* Form dialogs (indicator inputs, drawing settings): the tab strip / body owns the
   line under the header, and the footer carries its own top delimiter. */
.vela-dialog--form .vela-dialog-header { align-items: flex-start; padding: 16px 20px 20px; border-bottom: none; }
.vela-dialog--form .vela-dialog-title { font-size: 20px; line-height: 28px; }
.vela-dialog--form .vela-dialog-footer {
    padding: 16px 20px;
    display: flex;
    justify-content: flex-end;
    gap: 12px;
    border-top: 1px solid var(--vela-border);
}
.vela-dialog-btn {
    cursor: pointer;
    height: 34px;
    padding: 0 11px;
    border-radius: 6px;
    border: 1px solid var(--vela-border-strong);
    background: transparent;
    color: var(--vela-fg);
    font-weight: 400;
    font-size: 14px;
    font-family: inherit;
    transition: background var(--vela-dur-fast) ease, color var(--vela-dur-fast) ease, opacity var(--vela-dur-fast) ease, border-color var(--vela-dur-fast) ease;
}
.vela-dialog-btn:hover { background: var(--vela-hover); color: var(--vela-fg-bright); border-color: var(--vela-fg-muted); }
.vela-dialog-btn-primary { border-color: var(--vela-selected-bg); background: var(--vela-selected-bg); color: var(--vela-selected-fg); }
.vela-dialog-btn-primary:hover { background: var(--vela-selected-bg); color: var(--vela-selected-fg); opacity: 0.85; border-color: var(--vela-selected-bg); }
${ae(`.vela-dialog-body`)}
/* Scrollers NESTED in a dialog (a flush body's grid, a tab pane) get the same thin
   overlay bars — the two-class selectors below stay overridable by more specific
   per-dialog sheets. */
${ae(`.vela-dialog *`)}
/* ── mobile chrome: dialogs fill the shell ─────────────────────────────────────────
   Inside a shell in the mobile size class ([data-layout='mobile'] on the widget root,
   which is position:relative) every kit dialog presents fullscreen: desktop cards are
   unusable at phone widths, and the shell's bounds — not the viewport — are the honest
   "screen" for an embedded chart. */
[data-layout='mobile'] .vela-dialog-backdrop { position: absolute; }
[data-layout='mobile'] .vela-dialog-positioner {
    position: absolute;
    padding: 0;
    align-items: stretch;
}
[data-layout='mobile'] .vela-dialog {
    width: 100%;
    min-width: 0;
    max-width: none;
    max-height: none;
    flex: 1 1 auto;
    border: none;
    border-radius: 0;
    transform: none !important; /* a desktop drag offset must not survive the flip */
}
[data-layout='mobile'] .vela-dialog-close { width: 40px; height: 40px; }
[data-layout='mobile'] .vela-dialog-body { padding-bottom: calc(var(--vela-space-4) + env(safe-area-inset-bottom, 0px)); }
`})))()}var dt;function ft(){return(ft=e((()=>{M(),O(),j(),W(),st(),ut(),P(),R(),dt=class{body;panel;titleEl;positioner;backdrop;footer;handle;ctrl;constructor(e={}){let t=(e.host??document.body).ownerDocument;D(ct,lt,t);let n=e.host??t.body;if(this.backdrop=t.createElement(`div`),this.backdrop.className=`vela-dialog-backdrop vela-ui-layer`,e.dimBackdrop!==!0&&this.backdrop.classList.add(`vela-dialog-backdrop--clear`),this.positioner=t.createElement(`div`),this.positioner.className=`vela-dialog-positioner vela-ui-layer`,e.contained&&(this.backdrop.dataset.contained=``,this.positioner.dataset.contained=``),this.positioner.dataset.align=e.align??`top`,this.panel=t.createElement(`div`),this.panel.className=`vela-dialog`,e.className)for(let t of e.className.split(/\s+/))t&&this.panel.classList.add(t);this.panel.tabIndex=-1,this.panel.addEventListener(`keydown`,e=>{e.key!==`Escape`&&e.stopPropagation()});let r=t.createElement(`div`);if(r.className=`vela-dialog-header`,e.draggable){r.style.cursor=`move`;let e=0,t=0,n=0,i=0,a=!1;r.addEventListener(`pointerdown`,o=>{o.target.closest(`.vela-dialog-close`)||(a=!0,e=o.clientX-n,t=o.clientY-i,r.setPointerCapture(o.pointerId))}),r.addEventListener(`pointermove`,r=>{a&&(n=r.clientX-e,i=r.clientY-t,this.panel.style.transform=`translate(${n}px, ${i}px)`)}),r.addEventListener(`pointerup`,()=>a=!1)}e.headerStart&&r.appendChild(e.headerStart);let i=t.createElement(`div`);i.className=`vela-dialog-title`,i.textContent=e.title??``,this.titleEl=i;let a=t.createElement(`button`);if(a.className=`vela-dialog-close`,a.appendChild(A(`close`,t)),r.append(i,a),this.body=t.createElement(`div`),this.body.className=`vela-dialog-body`,e.flush&&(this.body.dataset.flush=``),e.content instanceof Node?this.body.appendChild(e.content):typeof e.content==`function`&&e.content(this.body),this.panel.append(r,this.body),e.footer){let n=t.createElement(`div`);n.className=`vela-dialog-footer`,e.footer instanceof Node?n.appendChild(e.footer):e.footer(n),this.panel.appendChild(n),this.footer=n}else this.footer=null;if(this.positioner.appendChild(this.panel),n.append(this.backdrop,this.positioner),e.closeOnBackdrop){let e=e=>{(e.target===this.backdrop||e.target===this.positioner)&&(et()||nt(e)?z():this.hide())};this.backdrop.addEventListener(`pointerdown`,e),this.positioner.addEventListener(`pointerdown`,e)}this.ctrl=ot({...e,initialFocusEl:()=>this.positioner.closest(`[data-layout="mobile"]`)?this.panel:e.initialFocusEl?.()??null});let o=String(this.ctrl.props.id);this.handle=me(this.ctrl.machine,this.ctrl.props,e=>{let t=this.ctrl.connect(e),n=this.wasOpen&&!t.open;n&&this.announce(!1),S(this.backdrop,t.getBackdropProps(),o),S(this.positioner,t.getPositionerProps(),o),S(this.panel,t.getContentProps(),o),S(i,t.getTitleProps(),o),S(a,t.getCloseTriggerProps(),o),t.open?(this.exit?.cancel(),this.exit=null,this.setShown(!0)):n?this.holdExit():this.exit||this.setShown(!1),t.open&&!this.wasOpen&&this.announce(!0),this.wasOpen&&!t.open&&this.restoreOpener(),this.wasOpen=t.open})}opener=null;wasOpen=!1;exit=null;destroyed=!1;setShown(e){this.backdrop.style.display=e?``:`none`,this.positioner.style.display=e?``:`none`}holdExit(){let e=[this.panel,this.backdrop];for(let t of e)t.hidden=!1;this.exit=I(e,()=>{if(this.exit=null,this.destroyed)this.detach();else if(!this.open){for(let t of e)t.hidden=!0;this.setShown(!1)}},{inert:[this.positioner]})}detach(){this.backdrop.remove(),this.positioner.remove()}restoreOpener(){let e=this.opener;this.opener=null,e?.isConnected&&e.focus({preventScroll:!0})}announce(e){let t=this.opener===this.panel.ownerDocument.body?null:this.opener;N(this.panel,e,`dialog`,t)}get open(){return this.ctrl.connect(this.handle.service).open}show(){this.opener=this.panel.ownerDocument.activeElement,this.ctrl.connect(this.handle.service).setOpen(!0)}hide(){this.ctrl.connect(this.handle.service).setOpen(!1)}contains(e){return e==null?!1:this.panel.contains(e)||this.backdrop.contains(e)||this.positioner.contains(e)?!0:(e instanceof Element?e:e.parentElement)?.closest(`.vela-popover, .vela-menu`)!=null}destroy(){this.wasOpen&&!this.open&&this.handle.flush(),this.open&&this.hide(),this.handle.stop(),this.destroyed=!0,this.wasOpen&&(this.wasOpen=!1,this.announce(!1)),this.restoreOpener(),this.exit||this.detach()}}})))()}function pt(){return(pt=e((()=>{ft()})))()}function mt(e={}){return{machine:T,props:{id:he(`vela-drawer`),modal:!0,closeOnEscape:e.closeOnEscape??!0,closeOnInteractOutside:e.closeOnInteractOutside??!0,initialFocusEl:e.initialFocusEl,onOpenChange:t=>e.onOpenChange?.(t.open)},connect:e=>E(e,x)}}function ht(){return(ht=e((()=>{ie(),w(),M()})))()}var gt,_t;function vt(){return(vt=e((()=>{gt=`vela-ui-drawer`,_t=`
.vela-drawer-backdrop {
    position: fixed;
    inset: 0;
    background: var(--vela-backdrop);
    z-index: var(--vela-z-dialog);
}
.vela-drawer-positioner {
    position: fixed;
    inset: 0;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    z-index: var(--vela-z-dialog);
}
/* Inside a shell that declares a size class, the sheet scopes to the SHELL's bounds
   (the widget root is position:relative) instead of the whole viewport — an embedded
   chart must not curtain the host page. */
[data-layout] .vela-drawer-backdrop, [data-layout] .vela-drawer-positioner { position: absolute; }
.vela-drawer {
    background: var(--vela-surface);
    color: var(--vela-fg);
    border: 1px solid var(--vela-border-strong);
    border-bottom: none;
    border-radius: 14px 14px 0 0;
    box-shadow: var(--vela-shadow-dialog);
    font-size: 13px;
    width: 100%;
    max-height: 85%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    outline: none;
}
.vela-drawer[data-state='open'] { animation: vela-drawer-in var(--vela-dur-med) var(--vela-ease); }
@keyframes vela-drawer-in {
    from { transform: translateY(100%); }
    to { transform: translateY(0); }
}
/* The grab zone owns its touches (drag-to-dismiss), so the browser must not scroll it. */
.vela-drawer-grab {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 10px 0 6px;
    cursor: grab;
    touch-action: none;
    user-select: none;
}
.vela-drawer-grab::before {
    content: '';
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--vela-border-strong);
}
.vela-drawer-title {
    flex: none;
    padding: 0 16px 10px;
    font-size: 15px;
    font-weight: 600;
    letter-spacing: 0.2px;
    color: var(--vela-fg-bright);
    user-select: none;
}
.vela-drawer-title:empty { display: none; }
.vela-drawer-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    -webkit-overflow-scrolling: touch;
    /* Vertical pans stay native scrolling; horizontal moves reach the sheet's gesture
       recognizer as pointer events (tab swipes). Without this the browser claims a
       sideways touch as a scroll attempt and CANCELS the pointer stream, so swipes
       never registered on real touch devices. Sideways-scrolling strips inside the
       body opt back in with their own touch-action: pan-x. */
    touch-action: pan-y;
    padding: 0 var(--vela-space-3) calc(var(--vela-space-3) + env(safe-area-inset-bottom, 0px));
}
.vela-drawer-body::-webkit-scrollbar { width: 8px; }
.vela-drawer-body::-webkit-scrollbar-thumb {
    background: var(--vela-scroll);
    border-radius: 4px;
    border: 2px solid transparent;
    background-clip: padding-box;
}
`})))()}function yt(e,t,n){return Math.max(Math.abs(e),Math.abs(t))<wt?`pending`:Math.abs(t)>Math.abs(e)?t>0&&!n.scrolled?`drag`:`scroll`:n.canSwipe&&!n.hScrollable?`hswipe`:`scroll`}function bt(e,t){return e>=Math.min(Ct,t*St)}function xt(e,t){return Math.abs(e)<Tt||Math.abs(e)<=Math.abs(t)?null:e<0?`left`:`right`}var St,Ct,wt,Tt,Et;function Dt(){return(Dt=e((()=>{M(),O(),ht(),vt(),P(),R(),St=.33,Ct=96,wt=8,Tt=48,Et=class{body;backdrop;positioner;panel;titleEl;handle;ctrl;constructor(e={}){let t=(e.host??document.body).ownerDocument;D(gt,_t,t);let n=e.host??t.body;this.backdrop=t.createElement(`div`),this.backdrop.className=`vela-drawer-backdrop vela-ui-layer`,this.positioner=t.createElement(`div`),this.positioner.className=`vela-drawer-positioner vela-ui-layer`,this.panel=t.createElement(`div`),this.panel.className=`vela-drawer`,this.panel.tabIndex=-1;let r=t.createElement(`div`);r.className=`vela-drawer-grab`,this.titleEl=t.createElement(`div`),this.titleEl.className=`vela-drawer-title`,this.titleEl.textContent=e.title??``,this.body=t.createElement(`div`),this.body.className=`vela-drawer-body`,e.content instanceof Node?this.body.appendChild(e.content):typeof e.content==`function`&&e.content(this.body),this.panel.append(r,this.titleEl,this.body),this.positioner.appendChild(this.panel),n.append(this.backdrop,this.positioner),this.wireGestures(r,e.onSwipe),this.ctrl=mt({...e,initialFocusEl:()=>this.panel});let i=String(this.ctrl.props.id);this.handle=me(this.ctrl.machine,this.ctrl.props,e=>{let t=this.ctrl.connect(e),n=this.wasOpen&&!t.open;n&&this.announce(!1),S(this.backdrop,t.getBackdropProps(),i),S(this.positioner,t.getPositionerProps(),i),S(this.panel,t.getContentProps(),i),S(this.titleEl,t.getTitleProps(),i),t.open?(this.exit?.cancel(),this.exit=null,this.setShown(!0)):n?this.holdExit():this.exit||this.setShown(!1),t.open&&!this.wasOpen&&this.announce(!0),this.wasOpen&&!t.open&&this.restoreOpener(),this.wasOpen=t.open})}scrolledAncestor(e){let t=e instanceof Element?e:null;for(;t&&t!==this.panel;){if(t.scrollTop>0)return!0;t=t.parentElement}return!1}hScrollableAncestor(e){let t=e instanceof Element?e:null;for(;t&&t!==this.panel;){if(t.scrollWidth>t.clientWidth+1)return!0;t=t.parentElement}return!1}wireGestures(e,t){let n=0,r=0,i=0,a=0,o=`idle`,s=e=>{o=`drag`,r=e.clientY,this.panel.style.transition=`none`;try{this.panel.setPointerCapture(e.pointerId)}catch{}};this.panel.addEventListener(`pointerdown`,t=>{t.isPrimary!==!1&&(n=t.clientX,r=t.clientY,i=0,a=0,e.contains(t.target)?s(t):o=`pending`)}),this.panel.addEventListener(`pointermove`,e=>{if(o!==`idle`&&o!==`scroll`){if(i=e.clientX-n,a=e.clientY-r,o===`pending`){let n=yt(i,a,{canSwipe:!!t,scrolled:this.scrolledAncestor(e.target),hScrollable:this.hScrollableAncestor(e.target)});if(n===`pending`)return;n===`drag`?s(e):o=n}o===`drag`&&(a=Math.max(0,e.clientY-r),this.panel.style.transform=a>0?`translateY(${a}px)`:``)}}),this.panel.addEventListener(`touchmove`,e=>{if(o===`drag`||o===`hswipe`){e.preventDefault();return}if(o!==`pending`)return;let t=e.touches[0];if(!t)return;let i=t.clientX-n;t.clientY-r>Math.abs(i)&&!this.scrolledAncestor(e.target)&&e.preventDefault()},{passive:!1});let c=()=>{if(o===`idle`)return;let e=o;if(o=`idle`,e===`drag`)this.panel.style.transition=``,this.panel.style.transform=``,bt(a,this.panel.getBoundingClientRect().height)&&this.hide();else if(e===`hswipe`){let e=xt(i,a);e&&t?.(e)}};this.panel.addEventListener(`pointerup`,c),this.panel.addEventListener(`pointercancel`,c)}setTitle(e){this.titleEl.textContent=e}opener=null;wasOpen=!1;exit=null;destroyed=!1;setShown(e){this.backdrop.style.display=e?``:`none`,this.positioner.style.display=e?``:`none`}holdExit(){let e=[this.panel,this.backdrop];for(let t of e)t.hidden=!1;this.exit=I(e,()=>{if(this.exit=null,this.destroyed)this.detach();else if(!this.open){for(let t of e)t.hidden=!0;this.setShown(!1)}},{inert:[this.positioner]})}detach(){this.backdrop.remove(),this.positioner.remove()}restoreOpener(){let e=this.opener;this.opener=null,e?.isConnected&&e.focus({preventScroll:!0})}announce(e){let t=this.opener===this.panel.ownerDocument.body?null:this.opener;N(this.panel,e,`drawer`,t)}get open(){return this.ctrl.connect(this.handle.service).open}show(){this.opener=this.panel.ownerDocument.activeElement,this.ctrl.connect(this.handle.service).setOpen(!0)}hide(){this.ctrl.connect(this.handle.service).setOpen(!1)}destroy(){this.wasOpen&&!this.open&&this.handle.flush(),this.handle.stop(),this.destroyed=!0,this.wasOpen&&(this.wasOpen=!1,this.announce(!1)),this.restoreOpener(),this.exit||this.detach()}}})))()}function Ot(e={}){let t=e.checked??!1,n=e.disabled??!1;return{get checked(){return t},disabled:n,size:e.size??`md`,tone:e.tone??`bright`,setChecked(e){t=e},toggle(){return n||(t=!t,e.onChange?.(t)),t}}}var kt,At;function jt(){return(jt=e((()=>{kt=`vela-ui-switch`,At=`
.vela-switch {
    width: 20px;
    height: 20px;
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid var(--vela-border);
    border-radius: 5px;
    background: transparent;
    color: transparent;
    cursor: pointer;
    line-height: 0;
    transition: background 0.12s ease, border-color 0.12s ease, color 0.12s ease;
}
.vela-switch .vela-icon, .vela-switch svg { display: block; width: 12px; height: 12px; }
.vela-switch[data-size='sm'] .vela-icon, .vela-switch[data-size='sm'] svg { width: 11px; height: 11px; }
.vela-switch:hover { border-color: var(--vela-fg-muted); }
.vela-switch[data-checked] {
    background: var(--vela-fg-bright);
    border-color: var(--vela-fg-bright);
    color: var(--vela-bg);
}
.vela-switch[data-size='sm'] { width: 18px; height: 18px; border-color: var(--vela-border-strong); }
.vela-switch[data-size='sm']:hover { border-color: var(--vela-fg-muted); }
.vela-switch[data-size='sm'][data-checked] {
    background: var(--vela-selected-bg);
    border-color: var(--vela-selected-bg);
    color: var(--vela-selected-fg);
}
.vela-switch[data-tone='selected'][data-checked] {
    background: var(--vela-selected-bg);
    border-color: var(--vela-selected-bg);
    color: var(--vela-selected-fg);
}
.vela-switch[disabled] { opacity: 0.4; cursor: default; }
`})))()}var G;function Mt(){return(Mt=e((()=>{O(),j(),jt(),G=class{el;ctrl;constructor(e={}){D(kt,At,document),this.ctrl=Ot(e);let t=document.createElement(`button`);t.type=`button`,e.id&&(t.id=e.id),t.className=`vela-switch`,t.dataset.size=this.ctrl.size,t.dataset.tone=this.ctrl.tone,t.setAttribute(`role`,`switch`),this.ctrl.disabled&&(t.disabled=!0),t.appendChild(A(`check`,t.ownerDocument)),this.el=t,this.paint(),t.addEventListener(`pointerdown`,e=>{e.preventDefault(),t.focus({preventScroll:!0})}),t.addEventListener(`click`,()=>{this.ctrl.toggle(),this.paint()})}get checked(){return this.ctrl.checked}setChecked(e){this.ctrl.setChecked(e),this.paint()}paint(){let e=this.ctrl.checked;this.el.setAttribute(`aria-checked`,e?`true`:`false`),e?this.el.dataset.checked=``:delete this.el.dataset.checked}}})))()}function Nt(){return(Nt=e((()=>{Mt()})))()}function Pt(e){let t=e.options,n=e.value??t[0]?.value??``,r=e.size??`md`;return{options:t,get value(){return n},size:r,fill:e.fill??r!==`sm`,disabled:e.disabled??!1,setValue(e){n=e},labelOf(e){return t.find(t=>t.value===e)?.label??e},pick(r){n=r;let i=t.find(e=>e.value===r)?.label??r;return e.onChange?.(r,i),{value:r,label:i}}}}var Ft,It;function Lt(){return(Lt=e((()=>{Ft=`vela-ui-select-3`,It=`
.vela-select { position: relative; display: inline-block; min-width: 0; }
.vela-select[data-fill] { width: 100%; }
/* Closed trigger matches NumberInput / TextField (100px). Long labels ellipsis;
   the open list still sizes to the longest item. */
.vela-select:not([data-fill]) { width: 100px; flex: none; justify-self: start; }
.vela-select-trigger {
    display: flex;
    align-items: center;
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    height: 34px;
    padding: 0 26px 0 8px;
    background: transparent;
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    color: var(--vela-fg-bright);
    font-size: 14px;
    font-family: inherit;
    cursor: pointer;
    text-align: left;
    outline: none;
    transition: border-color 0.12s ease, box-shadow 0.12s ease;
}
.vela-select-trigger:hover { border-color: var(--vela-fg-muted); }
.vela-select-trigger:focus { border-color: var(--vela-focus); box-shadow: 0 0 0 3px var(--vela-focus-soft); }
.vela-select[data-size='sm'] .vela-select-trigger {
    height: 28px;
    background: var(--vela-surface-elev);
    border-radius: var(--vela-radius-sm);
    color: var(--vela-fg);
    font-size: 13px;
    box-shadow: none;
}
.vela-select[data-size='sm'] .vela-select-trigger:focus { box-shadow: none; border-color: var(--vela-fg-muted); }
.vela-select-label { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
/* Compact toolbar selects still hug the widest option (no 100px kit column). */
.vela-select[data-size='sm']:not([data-fill]) { width: auto; max-width: 200px; }
.vela-select-sizer { visibility: hidden; height: 0; overflow: hidden; font-size: 13px; }
.vela-select-sizer span { display: block; height: 0; white-space: nowrap; padding: 0 26px 0 8px; border-inline: 1px solid transparent; }
.vela-select-chevron {
    position: absolute;
    right: 8px;
    top: 50%;
    transform: translateY(-50%);
    pointer-events: none;
    display: flex;
    opacity: 0.55;
    line-height: 0;
    color: inherit;
}
.vela-select-chevron .vela-icon, .vela-select-chevron svg { width: 12px; height: 12px; display: block; }
.vela-select-list {
    width: max-content;
    background: var(--vela-bg);
    color: var(--vela-fg);
    border: none;
    border-radius: 6px;
    box-shadow: var(--vela-shadow);
    font: 14px var(--vela-font);
    padding: 4px;
    overflow: hidden;
}
.vela-select-list[data-size='sm'] { font-size: 13px; background: var(--vela-surface-overlay); }
.vela-select-items { width: max-content; min-width: 100%; max-height: none; overflow: hidden; }
.vela-select-list.is-scroll { display: flex; align-items: stretch; gap: 2px; }
.vela-select-list.is-scroll .vela-select-items {
    flex: 1 1 auto;
    min-width: min-content;
    max-height: 240px;
    overflow-y: auto;
    scrollbar-width: none;
}
.vela-select-list.is-scroll .vela-select-items::-webkit-scrollbar { display: none; width: 0; height: 0; }
.vela-select-rail { position: relative; flex: none; width: 3px; margin: 2px 1px 2px 0; pointer-events: none; }
.vela-select-thumb { width: 3px; border-radius: 2px; background: var(--vela-scroll); }
.vela-select-item {
    display: block;
    width: auto;
    min-width: 100%;
    white-space: nowrap;
    text-align: left;
    padding: 7px 10px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    cursor: pointer;
    font: inherit;
    font-weight: 400;
}
.vela-select-item:hover { background: var(--vela-hover); }
.vela-select-item[data-checked] { background: var(--vela-hover-strong); color: var(--vela-fg-bright); }
.vela-select-item[data-checked]:hover { background: var(--vela-hover-strong); }
`})))()}function Rt(e){D(Ft,It,e)}function zt(e,t){let n=e.clientHeight,r=e.scrollHeight;if(r<=n){t.style.height=`0`;return}let i=Math.max(20,n/r*n),a=e.scrollTop/(r-n)*(n-i);t.style.height=`${Math.round(i)}px`,t.style.transform=`translateY(${Math.round(a)}px`}function Bt(e,t,n,r){e.replaceChildren();let i=e.ownerDocument.createElement(`div`);i.className=`vela-select-items`;for(let a of t){let t=e.ownerDocument.createElement(`button`);t.type=`button`,t.className=`vela-select-item`,t.textContent=a.label,a.value===n&&(t.dataset.checked=`1`),t.addEventListener(`click`,e=>{e.stopPropagation(),r(a.value,a.label)}),i.appendChild(t)}e.appendChild(i)}function Vt(e){let t=e.querySelector(`.vela-select-items`);if(t){if(t.scrollHeight>240){e.classList.add(`is-scroll`);let n=e.ownerDocument.createElement(`div`);n.className=`vela-select-rail`;let r=e.ownerDocument.createElement(`div`);r.className=`vela-select-thumb`,n.appendChild(r),e.appendChild(n),t.addEventListener(`scroll`,()=>zt(t,r)),zt(t,r)}e.querySelector(`.vela-select-item[data-checked]`)?.scrollIntoView({block:`nearest`}),t.dispatchEvent(new Event(`scroll`))}}function Ht(e,t,n,r,i={}){return B()===e?(z(),null):Ut(e,t,n,r,i)}function Ut(e,t,n,r,i={}){Rt(e.ownerDocument),z();let a=new U({trigger:e,theme:i.theme,matchWidth:i.matchWidth??!0,boundary:i.boundary,boundaryInset:i.boundaryInset,gap:i.gap??4,align:i.align??`start`,host:i.host,position:i.position,zIndex:i.zIndex,className:`vela-select-list`,onClose:i.onClose,content:e=>{i.size&&(e.dataset.size=i.size),Bt(e,t,n,(e,t)=>{a.hide(),r(e,t)})}});return a.show(),Vt(a.el),a.reposition(),a}var Wt;function Gt(){return(Gt=e((()=>{O(),j(),W(),Lt(),Wt=class{el;trigger;labelEl;ctrl;listOpts;list=null;constructor(e){let t=e.list?.host?.ownerDocument??document;Rt(t),this.ctrl=Pt(e),this.listOpts={...e.list,theme:e.theme??e.list?.theme,size:this.ctrl.size};let n=t.createElement(`div`);n.className=`vela-select`,n.dataset.size=this.ctrl.size,this.ctrl.fill&&(n.dataset.fill=``);let r=t.createElement(`button`);r.type=`button`,e.id&&(r.id=e.id),r.className=`vela-select-trigger`,this.ctrl.disabled&&(r.disabled=!0);let i=t.createElement(`span`);i.className=`vela-select-label`,i.textContent=this.ctrl.labelOf(this.ctrl.value);let a=t.createElement(`span`);if(a.className=`vela-select-chevron`,a.appendChild(A(`chevron-down`,t)),r.append(i,a),n.appendChild(r),this.ctrl.size===`sm`){let e=t.createElement(`div`);e.className=`vela-select-sizer`,e.setAttribute(`aria-hidden`,`true`);for(let n of this.ctrl.options){let r=t.createElement(`span`);r.textContent=n.label,e.appendChild(r)}n.appendChild(e)}r.addEventListener(`pointerdown`,e=>{e.preventDefault(),r.focus({preventScroll:!0})}),r.addEventListener(`click`,e=>{e.stopPropagation(),this.toggle()}),this.el=n,this.trigger=r,this.labelEl=i}get value(){return this.ctrl.value}setValue(e){this.ctrl.setValue(e),this.labelEl.textContent=this.ctrl.labelOf(e)}toggle(){this.list=Ht(this.trigger,this.ctrl.options,this.ctrl.value,(e,t)=>{this.ctrl.pick(e),this.labelEl.textContent=t,this.list=null},{...this.listOpts,onClose:()=>{this.list=null,this.listOpts.onClose?.()}})}destroy(){this.list?.hide(),this.list=null}}})))()}function K(){return(K=e((()=>{Gt()})))()}function Kt(e,t){let n=e;return t.min!==void 0&&(n=Math.max(t.min,n)),t.max!==void 0&&(n=Math.min(t.max,n)),t.integer&&(n=Math.round(n)),n}function qt(e){let t=String(e),n=t.search(/[eE]/);if(n>=0){let e=t.slice(0,n).split(`.`)[1]?.length??0;return Math.max(0,Math.min(20,e-Number(t.slice(n+1))))}return t.split(`.`)[1]?.length??0}function Jt(e,t,n){let r=Math.min(20,Math.max(qt(t),qt(n)));return Number(e.toFixed(r))}function Yt(e){let t=e.value,n=e.integer??!1,r=e.commit??`blur`,i=e.clamp??r===`blur`,a=e.step??(n?1:.1),o=e.onChange,s=t=>i?Kt(t,{min:e.min,max:e.max,integer:n}):t,c=e=>{if(!Number.isFinite(e))return null;let n=s(e);return n!==t&&(t=n,o?.(n)),n};return{get value(){return t},min:e.min,max:e.max,step:a,integer:n,size:e.size??`md`,commit:r,steppers:e.steppers??r===`blur`,clamp:i,disabled:e.disabled??!1,apply:c,sync(e){let n=Number.isFinite(e)?s(e):t;return t=n,n},nudge(e){return c(Jt(t+e*a,t,a))}}}var Xt,Zt;function Qt(){return(Qt=e((()=>{Xt=`vela-ui-number-3`,Zt=`
.vela-num { position: relative; display: inline-block; min-width: 0; }
.vela-num[data-fill] { width: 100%; }
.vela-num:not([data-fill]) { width: 100px; flex: none; justify-self: start; }
.vela-num:not([data-fill])[data-compact] { width: 80px; }
.vela-num input {
    width: 100%;
    box-sizing: border-box;
    height: 34px;
    background: transparent;
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    color: var(--vela-fg-bright);
    padding: 0 8px;
    font-size: 14px;
    font-family: inherit;
    outline: none;
    transition: border-color 0.12s ease, box-shadow 0.12s ease;
    -moz-appearance: textfield;
    appearance: textfield;
    /* Selectable even under a user-select:none host (chart wrapper, .vela-ui). */
    user-select: text;
    -webkit-user-select: text;
}
.vela-num input::-webkit-inner-spin-button, .vela-num input::-webkit-outer-spin-button { -webkit-appearance: none; margin: 0; }
.vela-num input:hover { border-color: var(--vela-fg-muted); }
.vela-num input:focus { border-color: var(--vela-focus); box-shadow: 0 0 0 3px var(--vela-focus-soft); }
/* The stepper gutter exists only while the steppers do (hover) — an idle field keeps
   its full width so long values aren't cut under an invisible arrow column. */
.vela-num[data-steppers]:hover input { padding-right: 26px; }
.vela-num[data-size='sm'] { width: 64px; flex: none; }
.vela-num[data-size='sm'][data-compact] { width: 56px; }
.vela-num[data-size='sm'] input {
    height: 28px;
    background: var(--vela-surface-elev);
    border-radius: var(--vela-radius-sm);
    color: var(--vela-fg);
    font-size: 13px;
    box-shadow: none;
}
.vela-num[data-size='sm'] input:focus { box-shadow: none; }
.vela-num-step {
    position: absolute;
    right: 0;
    top: 0;
    bottom: 0;
    width: 22px;
    display: none;
    flex-direction: column;
    justify-content: center;
    box-sizing: border-box;
    padding: 2px 6px 2px 0;
    line-height: 0;
}
.vela-num[data-steppers]:hover .vela-num-step { display: flex; }
.vela-num-step button {
    flex: 1;
    width: 100%;
    min-height: 0;
    border: none;
    background: transparent;
    color: var(--vela-fg-muted);
    border-radius: 3px;
    padding: 0;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
}
.vela-num-step button:hover { background: var(--vela-hover); color: var(--vela-fg-bright); }
.vela-num-step .vela-icon, .vela-num-step svg { width: 12px; height: 12px; display: block; }
`})))()}var $t;function en(){return(en=e((()=>{O(),j(),Qt(),$t=class{el;input;ctrl;last;placeholderMode;emptyValue;constructor(e){let t=document;D(Xt,Zt,t),this.ctrl=Yt(e),this.placeholderMode=e.placeholder!==void 0,this.emptyValue=e.emptyValue??e.value,this.last=String(e.value);let n=t.createElement(`div`);n.className=`vela-num`,n.dataset.size=this.ctrl.size,(e.fill??this.ctrl.size!==`sm`)&&(n.dataset.fill=``),e.compact&&(n.dataset.compact=``),this.ctrl.steppers&&(n.dataset.steppers=``);let r=t.createElement(`input`);r.type=`number`,e.id&&(r.id=e.id),e.title&&(r.title=e.title),e.min!==void 0&&(r.min=String(e.min)),e.max!==void 0&&(r.max=String(e.max)),r.step=String(this.ctrl.step),this.ctrl.disabled&&(r.disabled=!0),this.placeholderMode?(r.placeholder=e.placeholder??``,r.value=e.value===this.emptyValue?``:String(e.value)):r.value=String(e.value);let i=e=>{let t=this.ctrl.apply(e);t===null?r.value=this.placeholderMode&&this.ctrl.value===this.emptyValue?``:this.last:(this.last=String(t),this.placeholderMode&&t===this.emptyValue?r.value=``:r.value=String(t))};this.placeholderMode?r.addEventListener(`change`,()=>{let e=r.value.trim()===``?this.emptyValue:Number(r.value);i(Number.isFinite(e)?e:this.emptyValue)}):this.ctrl.commit===`live`?r.addEventListener(`input`,()=>{let e=Number(r.value);Number.isFinite(e)&&this.ctrl.apply(e)}):(r.addEventListener(`blur`,()=>i(Number(r.value))),r.addEventListener(`keydown`,e=>{e.key===`Enter`&&(e.preventDefault(),r.blur())})),n.appendChild(r),this.ctrl.steppers&&n.appendChild(this.buildSteppers(t,e=>{let t=Number(r.value),n=Number.isFinite(t)?t:this.ctrl.value;i(Jt(n+e*this.ctrl.step,n,this.ctrl.step))})),this.el=n,this.input=r}get value(){return this.ctrl.value}setValue(e){let t=this.ctrl.sync(e);this.last=String(t),this.placeholderMode&&t===this.emptyValue?this.input.value=``:this.input.value=String(t)}buildSteppers(e,t){let n=e.createElement(`div`);n.className=`vela-num-step`;let r=(n,r,i)=>{let a=e.createElement(`button`);a.type=`button`,a.tabIndex=-1,a.setAttribute(`aria-label`,i),a.appendChild(A(r,e));let o=0,s=()=>t(n),c=()=>{o&&=(window.clearTimeout(o),0)};return a.addEventListener(`pointerdown`,e=>{e.preventDefault(),e.stopPropagation(),s(),o=window.setTimeout(function e(){s(),o=window.setTimeout(e,60)},400)}),a.addEventListener(`pointerup`,c),a.addEventListener(`pointerleave`,c),a.addEventListener(`pointercancel`,c),a};return n.append(r(1,`chevron-up`,`Increase`),r(-1,`chevron-down`,`Decrease`)),n}}})))()}function q(){return(q=e((()=>{en()})))()}function tn(e={}){let t=e.value??``,n=e.size??`md`;return{get value(){return t},size:n,fill:e.fill??n!==`sm`,disabled:e.disabled??!1,commit(n){return n===t?null:(t=n,e.onChange?.(n),n)},sync(e){t=e}}}var nn,rn;function an(){return(an=e((()=>{nn=`vela-ui-text-2`,rn=`
.vela-text {
    display: inline-block;
    min-width: 0;
}
.vela-text[data-fill] { width: 100%; }
.vela-text:not([data-fill]) { width: 100px; flex: none; justify-self: start; }
.vela-text-field {
    width: 100%;
    min-width: 0;
    box-sizing: border-box;
    height: 34px;
    background: transparent;
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    color: var(--vela-fg-bright);
    padding: 0 8px;
    font-size: 14px;
    font-family: inherit;
    outline: none;
    overflow: hidden;
    text-overflow: ellipsis;
    transition: border-color 0.12s ease, box-shadow 0.12s ease;
    /* Selectable even under a user-select:none host (chart wrapper, .vela-ui). */
    user-select: text;
    -webkit-user-select: text;
}
.vela-text-field:hover { border-color: var(--vela-fg-muted); }
.vela-text-field:focus { border-color: var(--vela-focus); box-shadow: 0 0 0 3px var(--vela-focus-soft); }
.vela-text[data-size='sm'] .vela-text-field {
    height: 28px;
    background: var(--vela-surface-elev);
    border-radius: var(--vela-radius-sm);
    color: var(--vela-fg);
    font-size: 13px;
}
`})))()}var on;function sn(){return(sn=e((()=>{O(),an(),on=class{el;input;ctrl;constructor(e={}){let t=document;D(nn,rn,t),this.ctrl=tn(e);let n=t.createElement(`div`);n.className=`vela-text`,n.dataset.size=this.ctrl.size,this.ctrl.fill&&(n.dataset.fill=``);let r=t.createElement(`input`);r.type=`text`,r.size=1,e.id&&(r.id=e.id),r.value=this.ctrl.value,r.className=`vela-text-field`,this.ctrl.disabled&&(r.disabled=!0),r.addEventListener(`blur`,()=>{this.ctrl.commit(r.value)}),r.addEventListener(`keydown`,e=>{e.key===`Enter`&&(e.preventDefault(),r.blur())}),n.appendChild(r),this.el=n,this.input=r}get value(){return this.ctrl.value}setValue(e){this.ctrl.sync(e),this.input.value=e}}})))()}function J(e){let t=String(e??``).trim(),n=/^#([0-9a-f]{6})([0-9a-f]{2})?$/i.exec(t);if(n)return{hex6:`#${n[1].toLowerCase()}`,alpha:n[2]?parseInt(n[2],16)/255:1};if(n=/^#([0-9a-f]{3})$/i.exec(t),n){let e=n[1].toLowerCase();return{hex6:`#${e[0]}${e[0]}${e[1]}${e[1]}${e[2]}${e[2]}`,alpha:1}}let r=/^rgba?\(([^)]+)\)/i.exec(t);if(r){let e=r[1].split(`,`).map(e=>e.trim()),t=e=>Math.max(0,Math.min(255,Math.round(e))).toString(16).padStart(2,`0`),n=e[3]==null?1:Math.max(0,Math.min(1,parseFloat(e[3])));return{hex6:`#${t(parseInt(e[0]??`0`,10))}${t(parseInt(e[1]??`0`,10))}${t(parseInt(e[2]??`0`,10))}`,alpha:n}}return{hex6:c,alpha:1}}function cn(e,t){let n=Math.max(0,Math.min(1,t));return n>=.999?e:`${e}${Math.round(n*255).toString(16).padStart(2,`0`)}`}function ln(e,t,n){let r=e=>{let t=parseInt(J(e).hex6.slice(1),16);return[t>>16&255,t>>8&255,t&255]},[i,a,o]=r(e),[s,c,l]=r(t),u=Math.max(0,Math.min(1,n)),d=e=>Math.round(e).toString(16).padStart(2,`0`);return`#${d(i*u+s*(1-u))}${d(a*u+c*(1-u))}${d(o*u+l*(1-u))}`}function un(e,t,n){let r=t/100,i=n/100,a=t=>(t+e/30)%12,o=r*Math.min(i,1-i),s=e=>i-o*Math.max(-1,Math.min(a(e)-3,Math.min(9-a(e),1))),c=e=>Math.round(e*255).toString(16).padStart(2,`0`);return`#${c(s(0))}${c(s(8))}${c(s(4))}`}function dn(){let e=[100,90,80,68,56,45,35,25,14,0].map(e=>un(0,0,e)),t=[4,28,50,96,140,174,200,224,270,322];return[e,...[[82,56],[58,84],[62,74],[66,62],[70,50],[64,39],[54,29]].map(([e,n])=>t.map(t=>un(t,e,n)))]}function fn(e){return`repeating-conic-gradient(#9aa0a6 0% 25%, #d3d6da 0% 50%) 0 0 / ${e}px ${e}px`}function Y(){return(Y=e((()=>{n()})))()}var pn,mn;function hn(){return(hn=e((()=>{pn=`vela-ui-color`,mn=`
.vela-color-field{width:24px;height:24px;padding:2px;border:1px solid var(--vela-border);border-radius:0;background:var(--vela-surface-sunken);cursor:pointer;display:inline-flex;flex:none;}
.vela-color-field:hover{border-color:var(--vela-fg-muted);}
.vela-color-field-swatch{display:block;width:100%;height:100%;border-radius:0;box-shadow:inset 0 0 0 1px rgba(0,0,0,0.25);}
.vela-color-field-circle{width:26px;height:26px;padding:3px;border:1px solid var(--vela-border-strong);border-radius:4px;background:transparent;overflow:hidden;}
.vela-color-field-circle .vela-color-field-swatch{border-radius:2px;box-shadow:none;}
.vela-color-field-pop{background:var(--vela-surface-overlay);border:1px solid var(--vela-border);border-radius:var(--vela-radius-lg);box-shadow:var(--vela-shadow);padding:10px;}
`})))()}function gn(e){let t=X.findIndex(t=>t.toLowerCase()===e.toLowerCase());t>=0&&X.splice(t,1),X.unshift(e),X.length>10&&(X.length=10)}function _n(e,t,n,r={}){let i=r.commit??`live`,a=J(e),o=a.hex6,s=a.alpha,c=document.createElement(`div`);c.style.cssText=`display:flex;flex-direction:column;gap:9px;width:236px;`;let l=document.createElement(`div`);l.style.cssText=`display:grid;grid-template-columns:repeat(10,1fr);gap:4px;`;let u=[];for(let e of yn)for(let t of e){let e=document.createElement(`button`);e.type=`button`,e.dataset.c=t,e.style.cssText=`width:100%;aspect-ratio:1;border-radius:4px;border:none;cursor:pointer;background:${t};padding:0;`,e.addEventListener(`click`,e=>{e.stopPropagation(),E(t)}),l.appendChild(e),u.push(e)}let d=()=>{for(let e of u){let n=(e.dataset.c??``).toLowerCase()===o.toLowerCase();e.style.outline=n?`2px solid ${t.textColor}`:`none`,e.style.outlineOffset=`2px`,e.style.zIndex=n?`1`:``,e.style.position=n?`relative`:``}},f=document.createElement(`div`);f.style.cssText=`display:flex;align-items:center;gap:5px;flex-wrap:wrap;border-top:1px solid var(--vela-border);padding-top:9px;`;let p=document.createElement(`div`);p.style.cssText=`display:contents;`;let m=document.createElement(`label`);m.style.cssText=`width:17px;height:17px;border-radius:var(--vela-radius-sm);border:1px dashed var(--vela-border-strong);cursor:pointer;display:flex;align-items:center;justify-content:center;color:${t.textColor};font:14px ${t.fontFamily};position:relative;`,m.textContent=`+`;let h=document.createElement(`input`);h.type=`color`,h.value=o,h.style.cssText=`position:absolute;inset:0;opacity:0;cursor:pointer;`,h.addEventListener(`input`,()=>ne(h.value)),h.addEventListener(`change`,()=>E(h.value,!0)),m.appendChild(h),f.append(p,m);let ee=()=>{p.replaceChildren();for(let e of X){let t=document.createElement(`button`);t.type=`button`,t.style.cssText=`width:17px;height:17px;border-radius:var(--vela-radius-sm);border:1px solid var(--vela-border);cursor:pointer;background:${e};padding:0;`,t.addEventListener(`click`,t=>{t.stopPropagation(),E(e)}),p.appendChild(t)}},g=document.createElement(`div`);g.textContent=`Opacity`,g.style.cssText=`font:11px ${t.fontFamily};color:var(--vela-fg-muted);`;let _=document.createElement(`div`);_.style.cssText=`display:flex;align-items:center;gap:10px;`;let v=document.createElement(`div`);v.style.cssText=`flex:1;position:relative;height:13px;border-radius:7px;cursor:pointer;`;let y=document.createElement(`div`);y.style.cssText=`position:absolute;top:50%;width:15px;height:15px;border-radius:50%;background:var(--vela-selected-bg);box-shadow:0 1px 3px rgba(0,0,0,0.55);transform:translate(-50%,-50%);pointer-events:none;`,v.appendChild(y);let b=document.createElement(`input`);b.type=`text`,b.inputMode=`numeric`,b.title=`Opacity (%)`,b.style.cssText=`width:46px;box-sizing:border-box;text-align:center;font:var(--vela-font-size-md) ${t.fontFamily};color:var(--vela-fg);background:transparent;border:1px solid var(--vela-border);border-radius:5px;padding:3px 4px;outline:none;`,b.addEventListener(`focus`,()=>{b.style.borderColor=`var(--vela-border-strong)`,b.select()}),_.append(v,b);let x=()=>{v.style.background=`linear-gradient(to right, ${o}00, ${o}ff), ${bn}`,y.style.left=`${s*100}%`,b.value=`${Math.round(s*100)}%`},S=()=>{b.style.borderColor=`var(--vela-border)`;let e=parseFloat(b.value.replace(`%`,``));if(Number.isFinite(e)){let t=Math.max(0,Math.min(100,e))/100;if(Math.round(t*100)!==Math.round(s*100)){s=t,x(),T();return}}x()};b.addEventListener(`change`,S),b.addEventListener(`blur`,()=>{b.style.borderColor=`var(--vela-border)`,x()}),b.addEventListener(`keydown`,e=>{e.key!==`Escape`&&(e.stopPropagation(),e.key===`Enter`&&(e.preventDefault(),S(),b.blur()))});let C=!1,te=e=>{let t=v.getBoundingClientRect();s=Math.max(0,Math.min(1,(e-t.left)/t.width)),x(),i===`live`&&T()},w=()=>{C&&(C=!1,i===`release`&&T())};v.addEventListener(`pointerdown`,e=>{e.stopPropagation(),C=!0,v.setPointerCapture(e.pointerId),te(e.clientX)}),v.addEventListener(`pointermove`,e=>{C&&te(e.clientX)}),v.addEventListener(`pointerup`,w),v.addEventListener(`pointercancel`,w);function T(){n(cn(o,s))}function ne(e){o=J(e).hex6,d(),x(),T()}function E(e,t=!1){ne(e),gn(o),h.value=o,t&&ee()}return ee(),d(),x(),c.append(l,f,g,_),c}function vn(e,t,n,r){return new Sn({theme:e,getVal:t,onVal:n,shape:r?.shape,id:r?.id,popover:r?.popover,commit:r?.commit}).el}var yn,bn,xn,X,Sn;function Cn(){return(Cn=e((()=>{n(),O(),W(),Y(),hn(),yn=dn(),bn=fn(10),xn=fn(8),X=[u,i,s,r,t],Sn=class{el;swatch;getVal;onVal;theme;popoverOpts;commit;constructor(e){D(pn,mn,document),this.theme=e.theme,this.getVal=e.getVal,this.onVal=e.onVal,this.popoverOpts=e.popover,this.commit=e.commit;let t=document.createElement(`button`);t.type=`button`,e.id&&(t.id=e.id),t.className=e.shape===`circle`?`vela-color-field vela-color-field-circle`:`vela-color-field`;let n=document.createElement(`span`);n.className=`vela-color-field-swatch`,t.appendChild(n),this.el=t,this.swatch=n,this.paint(),t.addEventListener(`vela-sync`,()=>this.paint()),t.addEventListener(`pointerdown`,e=>{e.preventDefault(),t.focus({preventScroll:!0})}),t.addEventListener(`click`,e=>{e.stopPropagation(),this.toggle()})}paint(){let e=this.getVal();this.swatch.style.background=`linear-gradient(${e}, ${e}), ${xn}`}toggle(){B()===this.el?z():new U({trigger:this.el,theme:this.theme,align:this.popoverOpts?.align??`end`,gap:this.popoverOpts?.gap??6,host:this.popoverOpts?.host,position:this.popoverOpts?.position,boundary:this.popoverOpts?.boundary,zIndex:this.popoverOpts?.zIndex,className:`vela-color-field-pop`,content:_n(this.getVal(),this.theme,e=>{this.onVal(e),this.paint()},{commit:this.commit})}).show()}}})))()}function wn(){return(wn=e((()=>{Cn(),Y()})))()}function Tn(e={}){let t=e.value??``;return{get value(){return t},size:e.size??`md`,rows:e.rows??3,disabled:e.disabled??!1,commit(n){return n===t?null:(t=n,e.onChange?.(n),n)},sync(e){t=e}}}var En,Dn;function On(){return(On=e((()=>{En=`vela-ui-textarea`,Dn=`
.vela-textarea { display: block; width: 100%; min-width: 0; }
.vela-textarea-field {
    display: block;
    width: 100%;
    box-sizing: border-box;
    min-height: 64px;
    background: transparent;
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    color: var(--vela-fg-bright);
    padding: 8px;
    font-size: 14px;
    font-family: inherit;
    line-height: 1.4;
    resize: vertical;
    outline: none;
    transition: border-color 0.12s ease, box-shadow 0.12s ease;
    /* Selectable even under a user-select:none host (chart wrapper, .vela-ui). */
    user-select: text;
    -webkit-user-select: text;
}
.vela-textarea-field:hover { border-color: var(--vela-fg-muted); }
.vela-textarea-field:focus { border-color: var(--vela-focus); box-shadow: 0 0 0 3px var(--vela-focus-soft); }
.vela-textarea-field::placeholder { color: currentColor; opacity: 0.4; }
.vela-textarea[data-autogrow] .vela-textarea-field { resize: none; overflow-y: hidden; min-height: 46px; }
.vela-textarea[data-size='sm'] .vela-textarea-field {
    font-size: 13px;
    min-height: 46px;
    padding: 6px 9px;
    line-height: 18px;
}
`})))()}var kn;function An(){return(An=e((()=>{O(),On(),kn=class{el;input;ctrl;autoGrow;maxLines;constructor(e={}){let t=document;D(En,Dn,t),this.ctrl=Tn(e),this.autoGrow=e.autoGrow===!0,this.maxLines=e.maxLines??4;let n=t.createElement(`div`);n.className=`vela-textarea`,n.dataset.size=this.ctrl.size,this.autoGrow&&(n.dataset.autogrow=``);let r=t.createElement(`textarea`);r.className=`vela-textarea-field`,e.id&&(r.id=e.id),e.placeholder&&(r.placeholder=e.placeholder),r.rows=this.ctrl.rows,r.value=this.ctrl.value,this.ctrl.disabled&&(r.disabled=!0),r.addEventListener(`blur`,()=>{this.ctrl.commit(r.value)}),this.autoGrow&&r.addEventListener(`input`,()=>this.grow()),n.appendChild(r),this.el=n,this.input=r,this.autoGrow&&this.grow()}get value(){return this.ctrl.value}setValue(e){this.ctrl.sync(e),this.input.value=e,this.autoGrow&&this.grow()}grow(){let e=this.input,t=parseFloat(getComputedStyle(e).lineHeight)||18,n=e.clientHeight-(e.offsetHeight?t*(e.rows||1):0),r=t*this.maxLines+(Number.isFinite(n)&&n>0?n:12);e.style.height=`auto`,e.style.height=`${Math.min(e.scrollHeight,r)}px`,e.style.overflowY=e.scrollHeight>r?`auto`:`hidden`}}})))()}function jn(e){let t=e.value;return{options:e.options,get value(){return t},setValue(e){t=e},optionOf(t){return e.options.find(e=>e.value===t)},pick(n){return t=n,e.onChange?.(n),n}}}function Mn(e){return`<svg width="22" height="14" viewBox="0 0 22 14" fill="none"><line x1="2" y1="7" x2="20" y2="7" stroke="currentColor" stroke-width="${e}" stroke-linecap="round"/></svg>`}function Nn(){return Pn.map(e=>({value:e,label:`${e}px`,glyph:Mn(e)}))}var Pn;function Fn(){return(Fn=e((()=>{Pn=[1,2,3,4,5]})))()}var In,Ln;function Rn(){return(Rn=e((()=>{In=`vela-ui-glyph-select`,Ln=`
.vela-glyph-select {
    height: 34px;
    padding: 0 26px 0 8px;
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    background: transparent;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    flex: none;
    justify-self: start;
    color: var(--vela-fg-bright);
    font-size: 14px;
    font-family: inherit;
    outline: none;
    position: relative;
    transition: border-color 0.12s ease, box-shadow 0.12s ease;
}
.vela-glyph-select:hover { border-color: var(--vela-fg-muted); }
.vela-glyph-select:focus { border-color: var(--vela-focus); box-shadow: 0 0 0 3px var(--vela-focus-soft); }
.vela-glyph-select-caret {
    position: absolute;
    right: 8px;
    top: 50%;
    transform: translateY(-50%);
    display: flex;
    opacity: 0.55;
    color: inherit;
    line-height: 0;
    pointer-events: none;
}
.vela-glyph-select-pop {
    background: var(--vela-bg);
    border: none;
    border-radius: 6px;
    box-shadow: var(--vela-shadow);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 1px;
    color: var(--vela-fg);
    font: 14px var(--vela-font);
}
.vela-glyph-select-item {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 96px;
    padding: 7px 10px;
    border: none;
    border-radius: 4px;
    background: transparent;
    color: inherit;
    cursor: pointer;
    text-align: left;
    font: inherit;
}
.vela-glyph-select-item:hover { background: var(--vela-hover); }
.vela-glyph-select-item[data-active='1'] { background: var(--vela-hover-strong); color: var(--vela-fg-bright); }
`})))()}function zn(e,t,n){return new Vn({theme:e,options:Nn(),value:t(),get:t,onChange:n}).el}function Bn(){z()}var Vn;function Hn(){return(Hn=e((()=>{O(),j(),W(),Fn(),Rn(),Vn=class{el;ctrl;theme;get;constructor(e){D(In,Ln,document),this.ctrl=jn(e),this.theme=e.theme,this.get=e.get??(()=>this.ctrl.value);let t=document.createElement(`button`);t.type=`button`,t.className=`vela-glyph-select`,e.title&&(t.title=e.title),this.el=t,this.paint(),t.addEventListener(`pointerdown`,e=>{e.preventDefault(),t.focus({preventScroll:!0})}),t.addEventListener(`click`,e=>{e.stopPropagation(),this.toggle()}),t.addEventListener(`vela-sync`,()=>{this.ctrl.setValue(this.get()),this.paint()})}setValue(e){this.ctrl.setValue(e),this.paint()}paint(){let e=this.get(),t=this.ctrl.optionOf(e),n=document.createElement(`span`);n.style.display=`flex`,n.innerHTML=t?.glyph??``;let r=document.createElement(`span`);r.className=`vela-glyph-select-caret`,r.appendChild(A(`chevron-down`,this.el.ownerDocument)),this.el.replaceChildren(n,r)}toggle(){if(B()===this.el){z();return}let e=this.get(),t=new U({trigger:this.el,theme:this.theme,align:`end`,gap:6,className:`vela-glyph-select-pop`,content:n=>{n.style.font=`var(--vela-font-size-md) ${this.theme.fontFamily}`;for(let r of this.ctrl.options){let i=document.createElement(`button`);i.type=`button`,i.className=`vela-glyph-select-item`,i.dataset.active=r.value===e?`1`:`0`,i.innerHTML=`<span style="display:flex;flex:none;">${r.glyph}</span><span style="flex:1;font-variant-numeric:tabular-nums;">${r.label}</span>`,i.addEventListener(`click`,e=>{e.stopPropagation(),t.hide(),this.ctrl.pick(r.value),this.paint()}),n.appendChild(i)}}});t.show()}}})))()}function Un(){return(Un=e((()=>{Hn()})))()}function Wn(e,t){return e===`inputs`?t?`minmax(0,1fr) auto`:`max-content 1fr`:t?`minmax(0,1fr) max-content`:`max-content max-content`}function Z(){return(Z=e((()=>{})))()}var Gn,Kn;function qn(){return(qn=e((()=>{Z(),Gn=`vela-ui-field`,Kn=`
.vela-field-grid {
    display: grid;
    align-items: center;
    align-content: start;
    column-gap: 16px;
    row-gap: 16px;
}
.vela-field-grid[data-variant='inputs'] { grid-template-columns: max-content 1fr; }
.vela-field-grid[data-variant='inputs'][data-mobile] { grid-template-columns: minmax(0,1fr) auto; }
.vela-field-grid[data-variant='settings'] {
    grid-template-columns: max-content max-content;
    column-gap: 12px;
}
.vela-field-grid[data-variant='settings'][data-mobile] { grid-template-columns: minmax(0,1fr) max-content; }
.vela-field-row { display: contents; }
.vela-field-span { grid-column: 1 / -1; }
.vela-field-label {
    opacity: 0.9;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 14px;
}
.vela-field-label[data-size='sm'] { font-size: inherit; opacity: 0.85; }
/* Titles are fully inert: spans, not label[for] — native labels propagate :hover and
   clicks onto their control, and both belong to the input alone. */
.vela-field-cell { display: flex; align-items: center; gap: 8px; justify-self: start; }
.vela-field-bool { display: flex; align-items: center; gap: 8px; min-height: 22px; }
.vela-field-stacked { display: flex; flex-direction: column; gap: 8px; }
.vela-field-stacked-head { display: flex; align-items: center; justify-content: center; gap: 8px; }
.vela-field-inline { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
.vela-field-inline-item { display: flex; align-items: center; gap: 8px; }
.vela-field-toggle-label { display: flex; align-items: center; gap: 8px; }
.vela-field-section {
    grid-column: 1 / -1;
    margin: 24px 0 0;
    padding-bottom: 8px;
    font-size: var(--vela-font-size-sm);
    font-weight: 700;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--vela-fg-muted);
}
.vela-field-section[data-variant='inputs'] {
    margin: 0;
    padding: 20px 0 8px;
    font-size: 11px;
    font-weight: 600;
}
.vela-field-section[data-variant='inputs'][data-first] { padding-top: 4px; }
.vela-field-sep { grid-column: 1 / -1; height: 14px; }
.vela-field-dim { opacity: 0.4 !important; pointer-events: none !important; }
`})))()}function Jn(e=document){D(Gn,Kn,e)}function Yn(e={}){Jn();let t=document.createElement(`div`);t.className=`vela-field-grid`;let n=e.variant??`inputs`;return t.dataset.variant=n,e.mobile&&(t.dataset.mobile=``),t.style.gridTemplateColumns=Wn(n,e.mobile===!0),t}function Xn(e,t={}){Jn();let n=document.createElement(`div`);return n.className=`vela-field-section`,t.variant&&(n.dataset.variant=t.variant),t.first&&(n.dataset.first=``),n.textContent=e,n}function Zn(){Jn();let e=document.createElement(`div`);return e.className=`vela-field-sep`,e}function Q(e,t){let n=document.createElement(`span`);n.className=`vela-field-label`,t.size&&(n.dataset.size=t.size),n.textContent=e;let r=t.id;return r&&(n.id=`${r}--title`,queueMicrotask(()=>{n.ownerDocument.getElementById(r)?.setAttribute(`aria-labelledby`,n.id)})),n}function Qn(e){return e?Array.isArray(e)?e:[e]:[]}function $n(e,t){if(t)for(let n of t.split(/\s+/))n&&e.classList.add(n)}function er(e,t){for(let n of e)n.dataset.sdSelfGated!==`1`&&n.classList.toggle(`vela-field-dim`,!t)}function tr(e){Jn();let t=e.labelSize;if(e.inline){let n=document.createElement(`div`);n.className=`vela-field-span vela-field-inline`;for(let r of e.inline){let e=document.createElement(`div`);if(e.className=`vela-field-inline-item`,r.toggleFirst&&(e.style.flexDirection=`row-reverse`),r.label&&e.appendChild(Q(r.label,{id:r.id,size:t})),r.fit)e.appendChild(r.control);else{let t=document.createElement(`div`);t.style.width=`100px`,t.appendChild(r.control),e.appendChild(t)}n.appendChild(e)}return e.info&&n.appendChild(e.info),$n(n,e.className),n}if(e.bool){let n=document.createElement(`div`);n.className=`vela-field-span vela-field-bool`;let r=new G({id:e.toggle?.id??e.id,checked:e.toggle?.checked??!1,size:`md`,tone:`bright`,onChange:t=>e.toggle?.onChange(t)});if(n.append(r.el,Q(e.label,{id:e.toggle?.id??e.id,size:t})),e.info&&n.appendChild(e.info),e.toggle?.get){let t=e.toggle.get;n.addEventListener(`vela-sync`,()=>{r.setChecked(t())})}return $n(n,e.className),n}if(e.stacked){let n=document.createElement(`div`);n.className=`vela-field-span vela-field-stacked`;let r=document.createElement(`div`);r.className=`vela-field-stacked-head`,r.appendChild(Q(e.label,{id:e.id,size:t})),e.info&&r.appendChild(e.info),n.appendChild(r);for(let t of Qn(e.control))n.appendChild(t);return $n(n,e.className),n}let n=document.createElement(`div`);n.className=`vela-field-row`;let r=Qn(e.control);if(e.toggle){let i=document.createElement(`div`);i.className=`vela-field-toggle-label`;let a=new G({id:e.toggle.id??e.id,checked:e.toggle.checked,size:`md`,tone:`bright`,onChange:t=>{e.toggle.onChange(t),r.length>0&&er(r,t)}});if(i.append(a.el,Q(e.label,{id:e.toggle.id??e.id,size:t})),n.appendChild(i),r.length>0&&er(r,e.toggle.checked),e.toggle.get){let t=e.toggle.get;n.addEventListener(`vela-sync`,()=>{let e=t();a.setChecked(e),r.length>0&&er(r,e)})}}else n.appendChild(Q(e.label,{id:e.id,size:t}));let i=document.createElement(`div`);if(i.className=`vela-field-cell`,e.controlWidth!=null&&r.length===1&&!e.fit){let t=document.createElement(`div`);t.style.width=`${e.controlWidth}px`,t.appendChild(r[0]),i.appendChild(t)}else for(let e of r)i.appendChild(e);return e.info&&i.appendChild(e.info),n.appendChild(i),$n(n,e.className),n}function nr(e){if(e.kind===`number`){let t=new $t({id:e.id,value:e.value,min:e.min,max:e.max,step:e.step,integer:e.integer,size:`md`,fill:e.fill,compact:e.compact,commit:e.commit,steppers:e.steppers,clamp:e.clamp,placeholder:e.placeholder,emptyValue:e.emptyValue,title:e.title,onChange:e.onChange});if(e.sync){let n=e.sync;t.el.addEventListener(`vela-sync`,()=>{t.setValue(n())})}return{el:t.el,setValue:e=>t.setValue(Number(e))}}if(e.kind===`select`){let t=new Wt({id:e.id,options:e.options,value:e.value,size:`md`,fill:e.fill,theme:e.theme,list:e.list,onChange:e.onChange});if(e.title&&(t.el.title=e.title),e.sync){let n=e.sync;t.el.addEventListener(`vela-sync`,()=>{t.setValue(n())})}return{el:t.el,setValue:e=>t.setValue(String(e))}}if(e.kind===`switch`){let t=new G({id:e.id,checked:e.checked,size:`md`,tone:`bright`,onChange:e.onChange});if(e.sync){let n=e.sync;t.el.addEventListener(`vela-sync`,()=>{t.setChecked(n())})}return{el:t.el,setValue:e=>t.setChecked(!!e)}}if(e.kind===`color`){let t=vn(e.theme,e.get,e.onChange,{shape:`circle`,id:e.id,popover:e.popover,commit:e.commit});return e.title&&(t.title=e.title),{el:t}}if(e.kind===`text`){let t=new on({id:e.id,value:e.value,size:`md`,fill:e.fill,onChange:e.onChange});if(e.placeholder&&(t.input.placeholder=e.placeholder),e.sync){let n=e.sync;t.el.addEventListener(`vela-sync`,()=>{t.setValue(n())})}return{el:t.el,setValue:e=>t.setValue(String(e))}}if(e.kind===`textarea`){let t=new kn({id:e.id,value:e.value,rows:e.rows,autoGrow:e.autoGrow,maxLines:e.maxLines,placeholder:e.placeholder,onChange:e.onChange});if(e.sync){let n=e.sync;t.el.addEventListener(`vela-sync`,()=>{t.setValue(n())})}return{el:t.el,setValue:e=>t.setValue(String(e))}}let t=zn(e.theme,e.get,e.onChange);return e.title&&(t.title=e.title),{el:t}}function rr(){return(rr=e((()=>{O(),Nt(),K(),q(),sn(),An(),wn(),Un(),Z(),qn()})))()}function ir(){return(ir=e((()=>{rr(),Z()})))()}function ar(e){return e.close!==!1}function or(e){let t=[];for(let n of e){if(n.type===`text`){t.push({type:`text`,text:n.text});continue}let e=t[t.length-1];e&&e.type===`buttons`?e.buttons.push(n):t.push({type:`buttons`,buttons:[n]})}return t}var sr,cr;function lr(){return(lr=e((()=>{sr=`vela-ui-callout-bubble`,cr=`
.vela-callout {
    display: inline-grid;
    place-items: center;
    border-radius: 50%;
    flex: none;
    line-height: 0;
    box-sizing: border-box;
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
}
.vela-callout[role='button'] { cursor: pointer; }
.vela-callout svg { display: block; }
/* The deployed panel — carries the kit's elevated-card look itself (the popover
   shell is bare positioning chrome). */
.vela-callout-panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    max-width: 280px;
    box-sizing: border-box;
    background: var(--vela-surface-elev);
    border: 1px solid var(--vela-border-strong);
    border-radius: 6px;
    box-shadow: var(--vela-shadow);
    color: var(--vela-fg);
    font: var(--vela-font-size-md) var(--vela-font);
}
.vela-callout-title { font-weight: 600; color: var(--vela-fg-bright); }
.vela-callout-text { color: var(--vela-fg-muted); line-height: 1.45; white-space: pre-line; }
.vela-callout-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.vela-callout-btn {
    cursor: pointer;
    height: 26px;
    padding: 0 10px;
    border-radius: 5px;
    border: 1px solid var(--vela-border);
    background: transparent;
    color: var(--vela-fg);
    font-size: var(--vela-font-size-md);
    font-family: inherit;
    transition: background var(--vela-dur-fast) ease, color var(--vela-dur-fast) ease, opacity var(--vela-dur-fast) ease, border-color var(--vela-dur-fast) ease;
}
.vela-callout-btn:hover { background: var(--vela-hover); color: var(--vela-fg-bright); border-color: var(--vela-fg-muted); }
.vela-callout-btn-primary { border-color: var(--vela-selected-bg); background: var(--vela-selected-bg); color: var(--vela-selected-fg); }
.vela-callout-btn-primary:hover { background: var(--vela-selected-bg); color: var(--vela-selected-fg); opacity: 0.85; border-color: var(--vela-selected-bg); }
`})))()}var ur;function dr(){return(dr=e((()=>{d(),O(),W(),lr(),ur=class{el;spec;size;host;theme;boundary;pop=null;constructor(e){this.spec={icon:e.icon,background:e.background,label:e.label},e.color!==void 0&&(this.spec.color=e.color),e.panel!==void 0&&(this.spec.panel=e.panel),this.size=e.size??16,this.host=e.host,this.theme=e.theme,this.boundary=e.boundary;let t=(e.host??document.body).ownerDocument;D(sr,cr,t),this.el=t.createElement(`span`),this.el.className=`vela-callout`,this.el.style.width=`${this.size}px`,this.el.style.height=`${this.size}px`,this.el.addEventListener(`click`,e=>{this.spec.panel&&(e.stopPropagation(),this.toggle())}),this.el.addEventListener(`dblclick`,e=>{this.spec.panel&&e.stopPropagation()}),this.el.addEventListener(`keydown`,e=>{!this.spec.panel||e.key!==`Enter`&&e.key!==` `||(e.preventDefault(),this.toggle())}),this.dress()}set(e){this.spec={...this.spec,...e},`panel`in e&&this.pop?.hide(),this.dress()}get open(){return this.pop?.open??!1}hidePanel(){this.pop?.hide()}destroy(){this.pop?.destroy(),this.pop=null,this.el.remove()}dress(){let e=this.spec.panel!==void 0;this.el.style.background=this.spec.background,this.el.style.color=this.spec.color??``,this.el.innerHTML=o(this.spec.icon,this.size-4),this.el.setAttribute(`aria-label`,this.spec.label),e?(this.el.setAttribute(`role`,`button`),this.el.tabIndex=0):(this.el.removeAttribute(`role`),this.el.removeAttribute(`tabindex`))}toggle(){if(this.pop?.open){this.pop.hide();return}let e=this.spec.panel;e&&(this.pop?.destroy(),this.pop=new U({trigger:this.el,gap:6,content:t=>this.buildPanel(t,e),...this.host?{host:this.host}:{},...this.theme?{theme:this.theme()}:{},...this.boundary?{boundary:this.boundary}:{}}),this.pop.show())}buildPanel(e,t){let n=e.ownerDocument,r=n.createElement(`div`);if(r.className=`vela-callout-panel`,t.title){let e=n.createElement(`div`);e.className=`vela-callout-title`,e.textContent=t.title,r.appendChild(e)}for(let e of or(t.items)){if(e.type===`text`){let t=n.createElement(`div`);t.className=`vela-callout-text`,t.textContent=e.text,r.appendChild(t);continue}let t=n.createElement(`div`);t.className=`vela-callout-actions`;for(let r of e.buttons){let e=n.createElement(`button`);e.type=`button`,e.className=`vela-callout-btn`+(r.primary?` vela-callout-btn-primary`:``),e.textContent=r.label,e.addEventListener(`click`,()=>{r.run(),ar(r)&&this.pop?.hide()}),t.appendChild(e)}r.appendChild(t)}e.appendChild(r)}}})))()}function fr(){return(fr=e((()=>{dr(),lr()})))()}function $(e){return`${e.getFullYear()}-${String(e.getMonth()+1).padStart(2,`0`)}-${String(e.getDate()).padStart(2,`0`)}`}function pr(e){let t=/^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(e.trim());if(!t)return null;let n=Number(t[1]),r=Number(t[2]),i=Number(t[3]),a=new Date(n,r-1,i);return a.getFullYear()!==n||a.getMonth()!==r-1||a.getDate()!==i?null:$(a)}function mr(e){let t=e?pr(e):null;if(!t)return null;let[n,r,i]=t.split(`-`).map(Number);return new Date(n,r-1,i)}function hr(e={}){let t=e.today??new Date,n=mr(e.value),r=n?.getFullYear()??t.getFullYear(),i=n?.getMonth()??t.getMonth(),a=`date`,o=()=>Math.floor(r/10)*10;return{get panel(){return a},get year(){return r},get month(){return i},get value(){return n?$(n):null},header(){return{month:gr[i]??``,monthVisible:a===`date`,year:a===`year`?`${o()}-${o()+9}`:String(r),yearDisabled:a===`year`}},navLabels(){return a===`date`?{prev:`Previous month`,next:`Next month`}:a===`month`?{prev:`Previous year`,next:`Next year`}:{prev:`Previous decade`,next:`Next decade`}},cells(){let e=[];if(a===`date`){let a=new Date(r,i,1).getDay(),o=new Date(r,i+1,0).getDate(),s=$(t),c=n?$(n):``;for(let t=0;t<a;t++)e.push({label:``,value:``,checked:!1,today:!1,blank:!0});for(let t=1;t<=o;t++){let n=`${r}-${String(i+1).padStart(2,`0`)}-${String(t).padStart(2,`0`)}`;e.push({label:String(t),value:n,checked:n===c,today:n===s})}return e}if(a===`month`){for(let i=0;i<12;i++)e.push({label:_r[i]??``,value:i,checked:n?.getFullYear()===r&&n.getMonth()===i,today:t.getFullYear()===r&&t.getMonth()===i});return e}let s=o();for(let r=s-1;r<=s+10;r++)e.push({label:String(r),value:r,checked:n?.getFullYear()===r,today:t.getFullYear()===r,outside:r<s||r>s+9});return e},step(e){a===`date`?(i+=e,i<0&&(i=11,--r),i>11&&(i=0,r+=1)):r+=a===`month`?e:e*10},showMonths(){a=`month`},showYears(){a=`year`},choose(e){return e.blank?null:a===`date`?(n=mr(String(e.value)),n?$(n):null):a===`month`?(i=Number(e.value),a=`date`,null):(r=Number(e.value),a=`month`,null)},setValue(e){n=mr(e),n&&(r=n.getFullYear(),i=n.getMonth()),a=`date`}}}var gr,_r,vr;function yr(){return(yr=e((()=>{gr=[`January`,`February`,`March`,`April`,`May`,`June`,`July`,`August`,`September`,`October`,`November`,`December`],_r=[`Jan`,`Feb`,`Mar`,`Apr`,`May`,`Jun`,`Jul`,`Aug`,`Sep`,`Oct`,`Nov`,`Dec`],vr=[`Su`,`Mo`,`Tu`,`We`,`Th`,`Fr`,`Sa`]})))()}var br,xr;function Sr(){return(Sr=e((()=>{br=`vela-date-picker-styles`,xr=`
.vela-date-picker{color:var(--vela-fg);font:14px var(--vela-font);user-select:none;}
.vela-date-picker [hidden]{display:none !important;}
.vela-date-picker-head{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:8px;}
.vela-date-picker-title{flex:1;display:flex;align-items:center;justify-content:center;gap:2px;min-width:0;}
.vela-date-picker-switch{border:none;background:transparent;color:var(--vela-fg-bright);font:inherit;font-weight:600;font-size:14px;padding:2px 6px;border-radius:4px;cursor:pointer;}
.vela-date-picker-switch:not(:disabled):hover{background:var(--vela-hover);}
.vela-date-picker-switch:disabled{cursor:default;}
.vela-date-picker-nav{width:24px;height:24px;border:none;background:transparent;color:var(--vela-fg-muted);border-radius:4px;padding:0;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;font-size:14px;}
.vela-date-picker-nav:hover{background:var(--vela-hover);color:var(--vela-fg-bright);}
.vela-date-picker-week,.vela-date-picker-grid{display:grid;grid-template-columns:repeat(7,28px);gap:2px;}
.vela-date-picker-week{margin-bottom:4px;color:var(--vela-fg-muted);font-size:11px;text-align:center;}
.vela-date-picker-week span{line-height:20px;}
.vela-date-picker-blank{width:28px;height:28px;}
.vela-date-picker-day{width:28px;height:28px;border:none;background:transparent;color:inherit;border-radius:4px;padding:0;cursor:pointer;font:inherit;font-size:14px;}
.vela-date-picker-day:hover{background:var(--vela-hover);}
.vela-date-picker-day[data-checked]{background:var(--vela-hover-strong);color:var(--vela-fg-bright);}
.vela-date-picker-day[data-today]:not([data-checked]){box-shadow:inset 0 0 0 1px var(--vela-border-strong);}
.vela-date-picker-cells{display:grid;grid-template-columns:repeat(3,1fr);gap:4px;width:calc(7 * 28px + 6 * 2px);}
.vela-date-picker-cell{height:36px;border:none;background:transparent;color:inherit;border-radius:4px;padding:0 4px;cursor:pointer;font:inherit;font-size:14px;}
.vela-date-picker-cell:hover{background:var(--vela-hover);}
.vela-date-picker-cell[data-checked]{background:var(--vela-hover-strong);color:var(--vela-fg-bright);}
.vela-date-picker-cell[data-today]:not([data-checked]){box-shadow:inset 0 0 0 1px var(--vela-border-strong);}
.vela-date-picker-cell[data-outside]{opacity:0.45;}
`})))()}var Cr;function wr(){return(wr=e((()=>{O(),j(),yr(),Sr(),Cr=class{opts;el;ctrl;prev;next;monthBtn;yearBtn;week;grid;constructor(e={}){this.opts=e;let t=document;D(br,xr,t),this.ctrl=hr(e);let n=e=>{let n=t.createElement(`button`);return n.type=`button`,n.className=e,n};this.prev=n(`vela-date-picker-nav`),this.prev.append(A(`chevron-left`,t)),this.next=n(`vela-date-picker-nav`),this.next.append(A(`chevron-right`,t)),this.monthBtn=n(`vela-date-picker-switch`),this.monthBtn.setAttribute(`aria-label`,`Choose month`),this.yearBtn=n(`vela-date-picker-switch`),this.yearBtn.setAttribute(`aria-label`,`Choose year`);let r=t.createElement(`div`);r.className=`vela-date-picker-title`,r.append(this.monthBtn,this.yearBtn);let i=t.createElement(`div`);i.className=`vela-date-picker-head`,i.append(this.prev,r,this.next),this.week=t.createElement(`div`),this.week.className=`vela-date-picker-week`;for(let e of vr){let n=t.createElement(`span`);n.textContent=e,this.week.appendChild(n)}this.grid=t.createElement(`div`);let a=(e,t)=>e.addEventListener(`click`,e=>{e.stopPropagation(),t(),this.paint()});a(this.prev,()=>this.ctrl.step(-1)),a(this.next,()=>this.ctrl.step(1)),a(this.monthBtn,()=>this.ctrl.showMonths()),a(this.yearBtn,()=>this.ctrl.showYears()),this.el=t.createElement(`div`),this.el.className=`vela-date-picker`,this.el.append(i,this.week,this.grid),this.paint()}get value(){return this.ctrl.value}setValue(e){this.ctrl.setValue(e),this.paint()}paint(){let e=this.el.ownerDocument,t=this.ctrl.header();this.monthBtn.hidden=!t.monthVisible,this.monthBtn.textContent=t.month,this.yearBtn.textContent=t.year,this.yearBtn.disabled=t.yearDisabled;let n=this.ctrl.navLabels();this.prev.setAttribute(`aria-label`,n.prev),this.next.setAttribute(`aria-label`,n.next);let r=this.ctrl.panel===`date`;this.week.hidden=!r,this.grid.className=r?`vela-date-picker-grid`:`vela-date-picker-cells`,this.grid.replaceChildren(...this.ctrl.cells().map(t=>this.cellEl(e,t,r)))}cellEl(e,t,n){if(t.blank){let t=e.createElement(`span`);return t.className=`vela-date-picker-blank`,t}let r=e.createElement(`button`);return r.type=`button`,r.className=n?`vela-date-picker-day`:`vela-date-picker-cell`,r.textContent=t.label,t.checked&&(r.dataset.checked=`1`),t.today&&(r.dataset.today=`1`),t.outside&&(r.dataset.outside=`1`),r.addEventListener(`click`,e=>{e.stopPropagation();let n=this.ctrl.choose(t);n?this.opts.onPick?.(n):this.paint()}),r}}})))()}function Tr(){return(Tr=e((()=>{wr(),yr()})))()}function Er(){return(Er=e((()=>{O(),k(),j(),Ge(),pt(),W(),Nt(),K(),q(),wn(),ir(),Un(),fr(),Tr()})))()}function Dr(e){let t=e.toLowerCase();return Nr.has(t)?`drop`:Mr.has(t)?`keep`:`unwrap`}function Or(e,t){let n=t.toLowerCase();return n.startsWith(`on`)||n===`style`?!1:n===`title`?!0:Pr[e.toLowerCase()]?.has(n)??!1}function kr(e,t=!1){let n=``;for(let t of e)t.charCodeAt(0)>32&&(n+=t);let r=/^([a-z][a-z0-9+.-]*):/i.exec(n),i=r?r[1].toLowerCase():null;return i!==null&&Fr.has(i)||t&&i!==`http`&&i!==`https`?null:n}function Ar(e,t){let n=t.createElement(`template`);n.innerHTML=e;let r=t.createDocumentFragment();return jr(n.content,r,t),r}function jr(e,t,n){for(let r of Array.from(e.childNodes)){if(r.nodeType===Lr){t.appendChild(n.createTextNode(r.textContent??``));continue}if(r.nodeType!==Ir)continue;let e=r,i=e.tagName.toLowerCase(),a=Dr(i);if(a===`drop`)continue;if(a===`unwrap`){jr(e,t,n);continue}let o=n.createElement(i);for(let t of Array.from(e.attributes)){let e=t.name.toLowerCase();if(!Or(i,e))continue;let n=t.value;if(e===`href`||e===`src`){let t=kr(n,e===`src`);if(t===null)continue;n=t}o.setAttribute(e,n)}i===`a`&&(o.setAttribute(`target`,`_blank`),o.setAttribute(`rel`,`noopener noreferrer`)),jr(e,o,n),t.appendChild(o)}}var Mr,Nr,Pr,Fr,Ir,Lr;function Rr(){return(Rr=e((()=>{Mr=new Set(`a.abbr.b.blockquote.br.code.dd.del.div.dl.dt.em.h1.h2.h3.h4.h5.h6.hr.i.img.ins.kbd.li.mark.ol.p.pre.q.s.small.span.strong.sub.sup.table.tbody.td.tfoot.th.thead.tr.u.ul`.split(`.`)),Nr=new Set(`script.style.iframe.frame.frameset.object.embed.applet.form.input.textarea.button.select.option.link.meta.base.svg.math.template.noscript.audio.video.canvas.dialog.head.title`.split(`.`)),Pr={a:new Set([`href`]),img:new Set([`src`,`alt`,`width`,`height`]),td:new Set([`colspan`,`rowspan`]),th:new Set([`colspan`,`rowspan`]),ol:new Set([`start`])},Fr=new Set([`javascript`,`vbscript`,`data`,`file`,`blob`]),Ir=1,Lr=3})))()}export{Ge as $,_n as A,Ht as B,Z as C,kn as D,Hn as E,q as F,ft as G,Dt as H,$t as I,z as J,W as K,en as L,ln as M,Y as N,An as O,J as P,B as Q,K as R,Wn as S,Bn as T,pt as U,Et as V,dt as W,at as X,nt as Y,et as Z,Yn as _,se as _t,Cr as a,Ne as at,Zn as b,ae as bt,pr as c,xe as ct,dr as d,A as dt,Ue as et,cr as f,j as ft,nr as g,oe as gt,ir as h,k as ht,Tr as i,Me as it,Cn as j,wn as k,fr as l,N as lt,lr as m,de as mt,Ar as n,I as nt,wr as o,we as ot,sr as p,le as pt,U as q,Er as r,R as rt,yr as s,Te as st,Rr as t,We as tt,ur as u,P as ut,tr as v,O as vt,Un as w,rr as x,Xn as y,D as yt,Gt as z};