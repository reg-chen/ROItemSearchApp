import {createNativeHost} from './adapters/native-host.js';
import {normalizeLocale,translate} from './presentation/strings.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import './views/appearance.js';
const root=document.getElementById('native-tool-root'),tauri=globalThis.__TAURI__;
let locale='zh-TW';try{locale=normalizeLocale(localStorage.getItem('ro-desktop-locale-v1'));}catch{}
const t=(key,params)=>translate(locale,key,params);
function el(tag,props={},children=[]){
 const n=document.createElement(tag);
 for(const [k,v] of Object.entries(props)){
  if(k==='text')n.textContent=v;else if(k==='class')n.className=v;
  else if(k.startsWith('on'))n.addEventListener(k.slice(2),v);
  else if(k==='disabled')n.disabled=v;else if(v!==null&&v!==undefined)n.setAttribute(k,v);
 }
 n.append(...children);return n;
}
const button=(text,fn,disabled=false)=>el('button',{type:'button',text,onclick:fn,disabled});
const validId=id=>/^[1-9][0-9]{0,9}$/.test(id)&&Number(id)<=4294967295;
if(typeof tauri?.core?.invoke==='function'){
 const host=createNativeHost(tauri.core.invoke),adapter=host.monsterWindow;
 let context=null,searchRevision=0,detailRevision=0,lookupRevision=0,queryTimer,loaded=null,pending=false,lookupBusy=false;
 const status=el('p',{class:'notice','aria-live':'polite'});
 const query=el('input',{type:'search',placeholder:t('monster.windowSearch'),'aria-label':t('monster.windowSearch')});
 const id=el('input',{type:'text',inputmode:'numeric',placeholder:t('monster.apiId'),'aria-label':t('monster.apiId')});
 const keys=el('input',{type:'password',autocomplete:'off',placeholder:t('monster.apiKey'),'aria-label':t('monster.apiKey')});
 const cached=el('select',{'aria-label':t('monster.windowCache')});
 const counts=el('span',{class:'muted','aria-live':'polite'});
 const results=el('div',{class:'monster-results'});
 const details=el('div',{class:'monster-results'});
 const detailHeading=el('strong',{text:t('monster.windowLocations')});
 const snapshot=el('div',{class:'monster-snapshot'});
 const heading=el('strong',{text:t('monster.windowDetails')});
 const apply=button(t('monster.windowApply'),()=>submit(loaded?.id),true);
 const link=button(t('workspace.divinePride'),()=>adapter.link(context.token,id.value.trim()).catch(showError),true);
 const queryButton=button(t('monster.apiQuery'),()=>lookup(false),true);
 const freshButton=button(t('monster.apiFresh'),()=>lookup(true),true);
 const clear=button(t('catalog.clearTarget'),()=>submit(null),true);
 const showError=error=>{status.textContent=error.message??String(error);};
 const resetSelection=(value='')=>{
   id.value=value;loaded=null;++lookupRevision;snapshot.replaceChildren();heading.textContent=t('monster.windowDetails');
   refreshControls();
 };
 function refreshControls(){
   const ok=validId(id.value.trim())&&!!context&&!pending;
   queryButton.disabled=!ok||lookupBusy;freshButton.disabled=!ok||lookupBusy;link.disabled=!ok;
   apply.disabled=!ok||!loaded||loaded.id!==id.value.trim();clear.disabled=!context?.scope.targetId||pending;
 }
 async function refreshPresets(){
   const token=context?.token;if(!token)return;
   try{
     const rows=await adapter.presets(token);if(token!==context?.token)return;
     cached.replaceChildren(el('option',{value:'',text:t('monster.windowCache')}),...rows.map(r=>el('option',{value:r.id,text:r.name+' (#'+r.id+')'})));
   }catch(error){showError(error);}
 }
 async function search(){
   const token=context?.token,ticket=++searchRevision,keyword=query.value.trim();if(!token)return;
   try{
     const data=await adapter.search(token,keyword);if(ticket!==searchRevision||token!==context?.token)return;
     counts.textContent=t('monster.windowResultCount',{count:data.rows.length})+(data.navigation?'':' · '+t('monster.windowNavigationMissing'));
     results.replaceChildren(table([t('monster.windowType'),t('monster.windowName'),t('monster.windowIdentity')],data.rows.map(r=>({cells:[t('monster.windowKind.'+r.kind),r.name,r.id],select:()=>selectHit(r),activate:()=>activateHit(r)}))));
   }catch(error){if(ticket===searchRevision)showError(error);}
 }
 function table(headers,rows){
   return el('table',{class:'monster-table'},[
     el('thead',{},[el('tr',{},headers.map(label=>el('th',{text:label})))]),
     el('tbody',{},rows.map(row=>el('tr',{tabindex:0,onclick:e=>{for(const r of e.currentTarget.parentElement.children)r.classList.remove('selected');e.currentTarget.classList.add('selected');row.select?.();},ondblclick:()=>row.activate?.(),onkeydown:e=>{if(e.key==='Enter'){e.preventDefault();row.activate?.();}}},row.cells.map(value=>el('td',{text:String(value??'—')})))))
   ]);
 }
 async function selectHit(hit){
   resetSelection(hit.kind==='monster'?hit.id:'');
   const token=context?.token,ticket=++detailRevision;if(!token)return;
   detailHeading.textContent=hit.name+' ('+hit.id+')';
   try{
     const rows=await adapter.locations(token,hit.kind,hit.id);
     if(ticket!==detailRevision||token!==context?.token)return;
     const map=hit.kind==='map';
     details.replaceChildren(table([t('monster.windowName'),t('monster.windowIdentity'),'Lv.',t('monster.windowCount'),t('monster.windowType')],rows.map(r=>{
       const entry=map?{kind:'monster',id:String(r.monsterId),name:r.monsterName}:{kind:'map',id:r.mapCode,name:r.mapName};
       return {cells:[entry.name,entry.id,r.level,r.count||'—',r.mvp?'MVP':t('target.normal')],select:()=>{if(map)resetSelection(entry.id);},activate:()=>activateHit(entry)};
     })));
   }catch(error){if(ticket===detailRevision)showError(error);}
 }
 async function activateHit(hit){await selectHit(hit);if(hit.kind==='monster'&&id.value.trim()===hit.id)void lookup(false);}
 function showSnapshot(result){
   const m=result.monster;heading.textContent=m.name+' #'+m.monster_id;
   const groups={size_id:['small','medium','large'],element_id:['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'],race_id:['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'],class_id:['normal','boss']};
   const labels={monster_id:'monster.apiId',name:'monster.windowName',level:'monster.windowLevel',size_id:'workspace.size',element_id:'workspace.element',element_lv:'workspace.elementLevel',race_id:'workspace.race',class_id:'workspace.class',def_before:'workspace.defc',def_after:'workspace.def',mdef_before:'workspace.mdefc',mdef_after:'workspace.mdef',res:'workspace.res',mres:'workspace.mres',monster_LUK:'workspace.luk',monster_f_atk:'monster.windowFAtk',monster_c_atk:'monster.windowCAtk',monster_f_matk:'monster.windowFMatk',monster_c_matk:'monster.windowCMatk'};
   const rows=Object.entries(labels).map(([key,label])=>({cells:[t(label),groups[key]?.[m[key]]?t('target.'+groups[key][m[key]]):key==='monster_LUK'?m[key]/10:m[key]]}));
   snapshot.replaceChildren(el('p',{text:t('monster.apiSource.'+result.source)+(result.fetchedAt?' · '+new Date(result.fetchedAt*1000).toLocaleString():'')}),table([t('monster.windowField'),t('monster.windowValue')],rows));
 }
 async function lookup(fresh){
   const token=context?.token,selected=id.value.trim();
   if(!token||!validId(selected)||pending||lookupBusy)return;
   const ticket=++lookupRevision;lookupBusy=true;loaded=null;refreshControls();status.textContent=t('monster.snapshotLoading');snapshot.replaceChildren();heading.textContent=t('monster.windowDetails');
   try{
     const result=await adapter.lookup(token,selected,fresh);
     if(ticket!==lookupRevision||token!==context?.token||id.value.trim()!==selected)return;
     if(String(result.monster.monster_id)!==selected)throw Error('Monster identity mismatch');
     loaded={id:selected,result};showSnapshot(result);status.textContent=t('monster.apiReady');
     void refreshPresets();
   }catch(error){if(ticket===lookupRevision&&token===context?.token)showError(error);}
   finally{if(token===context?.token){lookupBusy=false;refreshControls();}}
 }
 async function submit(value){
   if(!context||pending||value!==null&&(!loaded||value!==loaded.id||value!==id.value.trim()))return;
   pending=true;refreshControls();
   try{await adapter.submit(context.token,value);}catch(error){pending=false;refreshControls();showError(error);}
 }
 const keySet=button(t('monster.apiKeySet'),async()=>{const key=keys.value;keys.value='';try{await host.divinePride.key(key);status.textContent=t('monster.apiKeyReady');}catch(error){showError(error);}});
 const keyClear=button(t('monster.apiKeyClear'),async()=>{keys.value='';try{await host.divinePride.key(null);status.textContent=t('monster.apiKeyCleared');}catch(error){showError(error);}});
 const keyConfig=button(t('monster.apiConfig'),async()=>{try{if(await host.divinePride.config())status.textContent=t('monster.apiKeyReady');}catch(error){showError(error);}});
 query.addEventListener('input',()=>{clearTimeout(queryTimer);++searchRevision;queryTimer=setTimeout(search,180);});
 query.addEventListener('keydown',e=>{if(e.key==='Enter'){clearTimeout(queryTimer);void search();}});
 id.addEventListener('input',()=>resetSelection(id.value));
 id.addEventListener('keydown',e=>{if(e.key==='Enter')void lookup(false);});
 cached.addEventListener('change',()=>{if(cached.value)void selectHit({kind:'monster',id:cached.value,name:cached.selectedOptions[0].text});});
 const row=(...children)=>el('div',{class:'monster-controls'},children);
 root.replaceChildren(el('section',{class:'native-tool-surface'},[
   el('header',{class:'analysis-head'},[el('strong',{text:t('workspace.monsterSearch')}),button(t('tool.close'),()=>adapter.close().catch(showError))]),
   el('div',{class:'analysis-body monster-body'},[
     row(query,counts),
     el('div',{class:'monster-navigation'},[
       el('section',{},[el('strong',{text:t('monster.windowResults')}),results]),
       el('section',{},[detailHeading,details])
     ]),
     row(cached,button(t('monster.windowRefresh'),refreshPresets)),
     row(id,queryButton,freshButton,apply,clear,link),
     row(keys,keySet,keyClear,keyConfig),
     status,heading,snapshot
   ])
 ]));
 async function update(){
   try{
     const next=await adapter.context();if(context?.token===next.token)return;
     context=next;pending=false;lookupBusy=false;++searchRevision;++detailRevision;clearTimeout(queryTimer);query.value='';results.replaceChildren();details.replaceChildren();status.textContent='';resetSelection(next.scope.targetId??'');counts.textContent='';
     if(next.scope.targetId){
       const selected={kind:'monster',id:next.scope.targetId,name:next.scope.currentSnapshot?.name??'#'+next.scope.targetId};
       const selecting=selectHit(selected),revision=lookupRevision;
       void selecting.then(()=>{if(context?.token===next.token&&lookupRevision===revision&&id.value.trim()===selected.id&&next.scope.currentSnapshot&&!loaded&&!snapshot.children.length)showSnapshot({monster:next.scope.currentSnapshot,source:'project'});});
     }
     void refreshPresets();void search();
   }catch(error){showError(error);}
 }
 await tauri.event.listen('ro-monster-context',()=>void update());
 await tauri.event.listen('ro-monster-rejected',()=>{pending=false;loaded=null;refreshControls();status.textContent=t('q.scopeMismatch');});
 await update();await afterFirstPaint();await adapter.ready(windowBackground(),locale).catch(showError);
}else root.textContent=t('tool.corePending');
