import {createDisplayNameResolver} from './state/display-names.js';
import {manualTarget,OPTIONAL_TARGET_FIELDS,validManualTarget,lookupTargetDraft,lookupTargetSubmission,TARGET_CATEGORIES} from './state/monster-window.js';
import {confirmMessage} from './presentation/confirmation.js';
import {installScopedSelection} from './presentation/scoped-selection.js';
import {itemReference} from './views/item-reference.js';
import {sourceProvider,monsterSourceText} from './views/monster-source.js';
import {installTitleTooltips} from './views/effect-tooltip.js';
import {createNativeHost} from './adapters/native-host.js';
import {normalizeLocale,translate} from './presentation/strings.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import './views/appearance.js';
installTitleTooltips();
installScopedSelection();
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
 const host=createNativeHost(tauri.core.invoke),adapter=host.monsterWindow,names=createDisplayNameResolver();
 let context=null,searchRevision=0,detailRevision=0,lookupRevision=0,queryTimer,loaded=null,pending=false,lookupBusy=false,editorCandidate=null,editorDetach=false,editorLegacyLuck=null,presetRows=[],inlineDraft=null,dropRevision=0,dropBusy=false,dropResult=null;
 const status=el('p',{class:'notice','aria-live':'polite'});
 const query=el('input',{type:'search',placeholder:t('monster.windowSearch'),'aria-label':t('monster.windowSearch')});
 const id=el('input',{type:'text',inputmode:'numeric',placeholder:t('monster.apiId'),'aria-label':t('monster.apiId')});
 const cached=el('select',{'aria-label':t('monster.windowCache')});
 const counts=el('span',{class:'muted','aria-live':'polite'});
 const results=el('div',{class:'monster-results'});
 const details=el('div',{class:'monster-results'});
 const detailHeading=el('strong',{text:t('monster.windowLocations')});
 const snapshot=el('div',{class:'monster-snapshot','data-selectable-output':''});
 const heading=el('strong',{text:t('monster.windowDetails')});
 const dropPane=el('section',{class:'monster-drop-pane',hidden:''});
 const dropButton=button(t('monster.drops'),()=>loadDrops(false),true);
 const apply=button(t('monster.windowApply'),()=>{const request=lookupTargetSubmission(inlineDraft);if(request)void submit(request.id,request.manual,request.detach);},true);
 const link=button(t('workspace.databaseLink'),()=>host.database.open({kind:'monster',id:id.value.trim(),provider:sourceProvider(loaded?.result?.source),scope:'monsterWindow',token:context.token}).catch(showError),true);
 const queryButton=button(t('monster.apiQuery'),()=>lookup(false),true);
 const freshButton=button(t('monster.apiFresh'),()=>lookup(true),true);
 const load=button(t('monster.editorLoad'),()=>loadIntoEditor(),true);
 function loadIntoEditor(){
   if(!inlineDraft){restoreEditor();showTab('edit');return;}
   const m=loaded?.result?.monster??loaded?.result?.partial??context.scope.currentSnapshot;
   fillEditor(inlineDraft.values,m?names.from('monster',m.monster_id,m.name,{includeId:true,idStyle:'hash'})+(inlineDraft.detach?' · '+t('monster.manual'):''):t('monster.manual'),inlineDraft.candidate,inlineDraft.detach);
   showTab('edit');
 }
 const clear=button(t('catalog.clearTarget'),()=>submit(null),true);
 const showError=error=>{const message=error.message??String(error);status.textContent=/(Divine Pride|RagnaPlace) API key (not configured|invalid or unauthorized)/.test(message)?t('monster.globalKeyRequired')+' · '+message:message;};
 const resetSelection=(value='')=>{
   id.value=value;loaded=null;inlineDraft=null;++dropRevision;dropResult=null;dropBusy=false;dropPane.hidden=true;dropPane.replaceChildren();if(editorCandidate!==null||editorDetach)restoreEditor();++lookupRevision;snapshot.replaceChildren();heading.textContent=t('monster.windowDetails');
   refreshControls();
 };
 function refreshControls(){
   const ok=validId(id.value.trim())&&!!context&&!pending;
   queryButton.disabled=!ok||lookupBusy||dropBusy;freshButton.disabled=!ok||lookupBusy||dropBusy;link.disabled=!ok;dropButton.disabled=!ok||lookupBusy||dropBusy;
   apply.disabled=!ok||lookupBusy||!lookupTargetSubmission(inlineDraft);load.disabled=!ok||lookupBusy||!inlineDraft;editorApply.disabled=pending;clear.disabled=!context?.scope.targetId||pending;
 }
 async function refreshPresets(){
   const token=context?.token;if(!token)return;
   try{
     const rows=await adapter.presets(token);if(token!==context?.token)return;
     presetRows=rows;cached.replaceChildren(el('option',{value:'',text:t('monster.windowCache')}),...rows.map(r=>el('option',{value:r.id,text:names.from('monster',r.id,r.name,{includeId:true,idStyle:'parenthesizedHash'})})));if(query.value.trim())void search();
   }catch(error){showError(error);}
 }
 async function search(){
   const token=context?.token,ticket=++searchRevision,keyword=query.value.trim();if(!token)return;
   try{
     const data=await adapter.search(token,keyword);if(ticket!==searchRevision||token!==context?.token)return;
     const rows=[...data.rows],seen=new Set(rows.filter(r=>r.kind==='monster').map(r=>String(r.id))),q=keyword.toLowerCase();
     if(q)for(const hit of presetRows){if(rows.length>=160)break;if(!seen.has(String(hit.id))&&(hit.name.toLowerCase().includes(q)||String(hit.id).includes(q))){rows.push(hit);seen.add(String(hit.id));}}
     counts.textContent=t('monster.windowResultCount',{count:rows.length})+(data.navigation?'':' · '+t('monster.windowNavigationMissing'));
     results.replaceChildren(table([t('monster.windowType'),t('monster.windowName'),t('monster.windowIdentity')],rows.map(r=>({cells:[t('monster.windowKind.'+r.kind),names.from(r.kind,r.id,r.name),r.id],select:()=>selectHit(r),activate:()=>activateHit(r)}))));
   }catch(error){if(ticket===searchRevision)showError(error);}
 }
 function table(headers,rows){
   return el('table',{class:'monster-table'},[
     el('thead',{},[el('tr',{},headers.map(label=>el('th',{text:label})))]),
     el('tbody',{},rows.map(row=>el('tr',row.select||row.activate?{tabindex:0,onclick:e=>{for(const r of e.currentTarget.parentElement.children)r.classList.remove('selected');e.currentTarget.classList.add('selected');row.select?.();},ondblclick:()=>row.activate?.(),onkeydown:e=>{if(e.key==='Enter'){e.preventDefault();row.activate?.();}}}:{},row.cells.map(value=>typeof value==='object'&&value?.nodeType?el('td',{},[value]):el('td',{text:String(value??'—')})))))
   ]);
 }
 async function selectHit(hit){
   resetSelection(hit.kind==='monster'?hit.id:'');
   const token=context?.token,ticket=++detailRevision;if(!token)return;
   detailHeading.textContent=names.from(hit.kind,hit.id,hit.name,{includeId:true});
   try{
     const rows=await adapter.locations(token,hit.kind,hit.id);
     if(ticket!==detailRevision||token!==context?.token)return;
     const map=hit.kind==='map';
     details.replaceChildren(table([t('monster.windowName'),t('monster.windowIdentity'),'Lv.',t('monster.windowCount'),t('monster.windowType')],rows.map(r=>{
       const entry=map?{kind:'monster',id:String(r.monsterId),name:r.monsterName}:{kind:'map',id:r.mapCode,name:r.mapName};
       return {cells:[names.from(entry.kind,entry.id,entry.name),entry.id,r.level,r.count||'—',r.mvp?'MVP':t('target.normal')],select:()=>{if(map)resetSelection(entry.id);},activate:()=>activateHit(entry)};
     })));
   }catch(error){if(ticket===detailRevision)showError(error);}
 }
 async function activateHit(hit){await selectHit(hit);if(hit.kind==='monster'&&id.value.trim()===hit.id)void lookup(false);}
 function inlineValue(key,label){
   const draft=inlineDraft,container=el('div',{class:'monster-inline-field','data-target-field':key});
   const options=TARGET_CATEGORIES[key];
   const display=()=>draft.values[key]==null?'—':options?t('target.'+options[draft.values[key]]):String(draft.values[key]);
   function showValue(){
     const trigger=el('button',{type:'button',class:'monster-inline-value','aria-label':t(label)+': '+display(),text:display(),onclick:edit});
     container.replaceChildren(trigger);return trigger;
   }
   function edit(event){
     event?.stopPropagation();
     if(pending||lookupBusy||draft!==inlineDraft)return;
     const original=draft.values[key],originalLegacyLuck=draft.values.monster_luk,input=targetControl(key,label);
     input.value=String(original??'');
     function update(){
       if(draft!==inlineDraft)return;
       draft.values[key]=input.value.trim()===''?null:input.validity.valid?Number(input.value):NaN;
       if(key==='enemy_luck')draft.values.monster_luk=draft.values[key]??originalLegacyLuck;
       status.textContent=t(draft.detach?'monster.editorPartial':'monster.editorSource');
       refreshControls();
     }
     input.addEventListener('input',update);input.addEventListener('change',update);
     input.addEventListener('click',e=>e.stopPropagation());
     input.addEventListener('keydown',e=>{
       if(e.key==='Escape'){e.preventDefault();e.stopPropagation();draft.values[key]=original;if(key==='enemy_luck')draft.values.monster_luk=originalLegacyLuck;refreshControls();showValue().focus({preventScroll:true});}
       if(e.key==='Enter'){e.preventDefault();e.stopPropagation();update();if(input.validity.valid||input.value==='')showValue().focus({preventScroll:true});}
     });
     input.addEventListener('blur',()=>{if(container.contains(input)&&(input.validity.valid||input.value===''))showValue();});
     container.replaceChildren(input);input.focus({preventScroll:true});if(input.tagName==='INPUT')input.select();
   }
   showValue();return container;
 }
 function showSnapshot(result){
   const m=result.monster??result.partial;heading.textContent=names.from('monster',m.monster_id,m.name,{includeId:true,idStyle:'hash'});
   const sourceManual=result.source==='project'?context.scope.manual??manualTarget():null;
   inlineDraft=lookupTargetDraft(result,context.scope.manual?.monster_attack_element??0,sourceManual);
   const labels={monster_id:'monster.apiId',name:'monster.windowName',level:'monster.windowLevel',size_id:'workspace.size',element_id:'workspace.element',element_lv:'monster.windowElementLevel',race_id:'workspace.race',class_id:'workspace.class',def_before:'workspace.defc',def_after:'workspace.def',mdef_before:'workspace.mdefc',mdef_after:'workspace.mdef',res:'workspace.res',mres:'workspace.mres',monster_LUK:'monster.rawLuck',monster_f_atk:'monster.windowFAtk',...(m.monster_base_atk!=null?{monster_base_atk:'monster.windowBaseAtk'}:{}),monster_c_atk:'monster.windowCAtk',monster_f_matk:'monster.windowFMatk',...(m.monster_base_matk!=null?{monster_base_matk:'monster.windowBaseMatk'}:{}),monster_c_matk:'monster.windowCMatk',agility:'AGI',flee:'FLEE'};
   if(result.partial){delete labels.agility;Object.assign(labels,{str:'STR',agi:'AGI',vit:'VIT',int:'INT',dex:'DEX',hit:'HIT',flee:'FLEE'});}
   const editable={size_id:'size',element_id:'element',element_lv:'element_lv',race_id:'race',class_id:'class',def_before:'defc',def_after:'def',mdef_before:'mdefc',mdef_after:'mdef',res:'res',mres:'mres',monster_LUK:'enemy_luck',flee:'enemy_flee'};
   const rows=Object.entries(labels).map(([key,label])=>({cells:[t(label),editable[key]?inlineValue(editable[key],label):m[key]??'—']}));
   snapshot.replaceChildren(el('p',{text:monsterSourceText(result,t)}),table([t('monster.windowField'),t('monster.windowValue')],rows));refreshControls();
 }
 function paintDrops(data){
   const report=data.report, provider=report.provider==='ragnaplace'?'RagnaPlace':'Divine Pride';
   const source=button(provider+' · '+t('monster.dropSource.'+data.source),()=>host.database.open({kind:'monster',id:String(report.monsterId),provider:report.provider,scope:'monsterWindow',token:context.token}).catch(showError));
   const refresh=button(t('monster.dropRefresh'),()=>loadDrops(true),dropBusy);
   const groups=report.rows.map(r=>{
     const label=names.from('item',r.itemId,r.name,{includeId:true,idStyle:'parenthesizedHash'});
     const item=itemReference({element:el,t,id:r.itemId,open:host.itemReference.open,onError:showError,content:el('span',{text:label})});
     const chance=r.chancePercent==null?'—':new Intl.NumberFormat(locale,{maximumFractionDigits:8}).format(r.chancePercent)+'%';
     const amount=r.minQuantity==null&&r.maxQuantity==null?'—':r.minQuantity===r.maxQuantity?String(r.minQuantity):String(r.minQuantity??'—')+' ~ '+String(r.maxQuantity??'—');
     const kind=t('monster.dropKind.'+r.kind)+(r.mapName||r.mapCode?' · '+(r.mapName??r.mapCode)+(r.mapCode&&r.mapName?' ('+r.mapCode+')':''):'');
     return {cells:[item,chance,amount,kind]};
   });
   dropPane.replaceChildren(el('div',{class:'monster-controls'},[el('strong',{text:t('monster.dropCount',{count:groups.length})}),source,refresh]),
     ...(data.saveError?[el('p',{class:'notice',text:t('monster.saveError')+'：'+data.saveError})]:[]),
     ...(report.unresolved?[el('p',{class:'muted',text:t('monster.dropUnresolved',{count:report.unresolved})})]:[]),
     ...(!report.ordinaryReported||!report.mvpReported||!report.mapReported?[el('p',{class:'muted',text:t('monster.dropPartial')})]:[]),
     ...(groups.length?[el('div',{class:'monster-drop-table'},[table([t('monster.dropItem'),t('monster.dropChance'),t('monster.dropQuantity'),t('monster.dropType')],groups)])]:[el('p',{class:'muted',text:t('monster.dropEmpty')})])
   );
   dropPane.hidden=false;
 }
 async function loadDrops(fresh){
   const token=context?.token,selected=id.value.trim();
   if(!token||!validId(selected)||dropBusy||lookupBusy||pending)return;
   if(fresh&&!await confirmMessage(t,t('monster.dropConfirm'),{title:t('monster.dropRefresh'),anchor:null}))return;
   if(token!==context?.token||selected!==id.value.trim()||dropBusy)return;
   const ticket=++dropRevision;dropBusy=true;refreshControls();
   dropPane.hidden=false;dropPane.replaceChildren(el('p',{class:'muted',text:t('monster.dropLoading')}));
   try{
     const data=await adapter.drops(token,selected,fresh);
     if(ticket!==dropRevision||token!==context?.token||selected!==id.value.trim())return;
     if(String(data.report?.monsterId)!==selected)throw Error('Monster drop identity mismatch');
     dropResult=data;dropBusy=false;paintDrops(data);
   }catch(error){
     if(ticket===dropRevision){dropBusy=false;dropPane.replaceChildren(el('p',{class:'notice',text:error.message??String(error)}));if(dropResult)paintDrops(dropResult);showError(error);}
   }finally{if(ticket===dropRevision){dropBusy=false;refreshControls();}}
 }
 async function lookup(fresh){
   const token=context?.token,selected=id.value.trim();
   if(!token||!validId(selected)||pending||lookupBusy)return;
   const ticket=++lookupRevision;lookupBusy=true;loaded=null;inlineDraft=null;if(editorCandidate!==null||editorDetach){restoreEditor();}refreshControls();status.textContent=t('monster.snapshotLoading');snapshot.replaceChildren();heading.textContent=t('monster.windowDetails');
   try{
     const result=await adapter.lookup(token,selected,fresh);
     if(ticket!==lookupRevision||token!==context?.token||id.value.trim()!==selected)return;
     if(String((result.monster??result.partial)?.monster_id)!==selected)throw Error('Monster identity mismatch');
     loaded={id:selected,result};showSnapshot(result);
     status.textContent=result.partial?t('monster.editorPartial'):t('monster.apiReady');
     if(result.saveStatus==='confirm'){
       const accepted=await confirmMessage(t,t('monster.confirmSave',{id:selected}),{title:t('monster.saveTitle'),anchor:null});
       if(ticket!==lookupRevision||token!==context?.token)return;
       try{await adapter.save(token,result.saveToken,accepted);}catch(error){showError(error);}
     }else if(result.saveStatus==='error')status.textContent=t('monster.saveError')+'：'+result.saveError;
     void refreshPresets();
   }catch(error){if(ticket===lookupRevision&&token===context?.token)showError(error);}
   finally{if(token===context?.token){lookupBusy=false;refreshControls();}}
 }
 async function submit(value,manual=null,detach=false){
   if(!context||pending||value!==null&&(!loaded||value!==loaded.id||manual===null&&value!==id.value.trim()))return;
   pending=true;refreshControls();
   try{await adapter.submit(context.token,value,manual,detach);}catch(error){pending=false;refreshControls();showError(error);}
 }
 query.addEventListener('input',()=>{clearTimeout(queryTimer);++searchRevision;queryTimer=setTimeout(search,180);});
 query.addEventListener('keydown',e=>{if(e.key==='Enter'){clearTimeout(queryTimer);void search();}});
 id.addEventListener('input',()=>resetSelection(id.value));
 id.addEventListener('keydown',e=>{if(e.key==='Enter')void lookup(false);});
 cached.addEventListener('change',()=>{if(cached.value)void selectHit({kind:'monster',id:cached.value,name:names.label('monster',cached.value)});});
 const row=(...children)=>el('div',{class:'monster-controls'},children);
 // Keep one real native window with two tabs instead of a nested fake window.
 const inputs=new Map();
 const editorIdentity=el('strong',{text:t('monster.manual')});
 const editorApply=button(t('monster.windowApply'),()=>{
   const values=Object.fromEntries([...inputs].filter(([k,n])=>!(OPTIONAL_TARGET_FIELDS.includes(k)||k==='monster_luk')||n.value.trim()!=='').map(([k,n])=>[k,n.value.trim()===''?NaN:Number(n.value)]));
   values.monster_luk=values.enemy_luck??editorLegacyLuck;
   if(!validManualTarget(values)||[...inputs.values()].some(n=>!n.validity.valid)){status.textContent=t('monster.editorInvalid');return;}
   void submit(editorCandidate,values,editorDetach);
 });
 function targetControl(key,label){
   const values=TARGET_CATEGORIES[key]??(key==='monster_attack_element'?TARGET_CATEGORIES.element:null);
   const optional=OPTIONAL_TARGET_FIELDS.includes(key)||key==='monster_luk',min=key==='element_lv'?1:key==='enemy_required_cri'?100:0,max=key==='element_lv'?4:1000000,step=key==='monster_luk'||optional?'any':1;
   return values?el('select',{'aria-label':t(label)},[el('option',{value:'',text:'—'}),...values.map((name,id)=>el('option',{value:id,text:t('target.'+name)}))]):el('input',{type:'number',min,max,step,...(!optional?{required:''}:{}),'aria-label':t(label)});
 }
 function control(key,label){
   const input=targetControl(key,label);inputs.set(key,input);
   return el('label',{class:'field'},[el('span',{text:t(label)}),input]);
 }
 const group=(title,controls)=>el('section',{class:'enemy-editor-group'},[el('h3',{text:t(title)}),el('div',{class:'enemy-editor-grid'},controls)]);
 const editor=el('div',{class:'enemy-editor'},[
   el('div',{class:'enemy-editor-heading'},[el('span',{class:'muted',text:t('monster.editorIdentity')}),editorIdentity]),
   group('monster.editorAttributes',[
     control('size','workspace.size'),control('element','workspace.element'),
     control('element_lv','monster.windowElementLevel'),control('race','workspace.race'),control('class','workspace.class')
   ]),
   group('monster.editorDefense',[
     control('defc','workspace.defc'),control('def','workspace.def'),control('res','workspace.res'),
     control('mdefc','workspace.mdefc'),control('mdef','workspace.mdef'),control('mres','workspace.mres')
   ]),
   group('monster.editorCombat',[
     control('monster_attack_element','workspace.monster_attack_element'),
     control('enemy_flee','monster.optionalFlee'),control('enemy_luck','monster.rawLuck'),control('enemy_required_cri','monster.requiredCri')
   ]),
   row(button(t('monster.editorReset'),()=>restoreEditor()),editorApply)
 ]);
 function fillEditor(values,name,candidate=null,detach=false){
   editorCandidate=candidate;editorDetach=detach;editorLegacyLuck=values.monster_luk??null;editorIdentity.textContent=name;
   for(const [key,input] of inputs)input.value=String(values[key]??'');
 }
 function restoreEditor(){
   const scope=context?.scope;if(!scope)return;
   fillEditor(scope.manual??manualTarget(),scope.targetId?names.from('monster',scope.targetId,scope.currentSnapshot?.name):t('monster.manual'));
 }
 const lookupPanel=el('div',{class:'monster-body'},[
   row(query,counts),
   el('div',{class:'monster-navigation'},[
     el('section',{},[el('strong',{text:t('monster.windowResults')}),results]),
     el('section',{},[detailHeading,details])
   ]),
   row(cached,button(t('monster.windowRefresh'),refreshPresets)),
   row(id,queryButton,freshButton,dropButton,load,apply,clear,link),dropPane,heading,snapshot
 ]);
 const editorTab=button(t('monster.editor'),()=>showTab('edit'));
 const lookupTab=button(t('workspace.monsterSearch'),()=>showTab('lookup'));
 async function showTab(mode){
   const editing=mode==='edit';editor.hidden=!editing;lookupPanel.hidden=editing;
   editorTab.setAttribute('aria-pressed',String(editing));lookupTab.setAttribute('aria-pressed',String(!editing));
   status.textContent='';
   if(context)await adapter.mode(context.token,mode).catch(showError);
 }
 root.replaceChildren(el('section',{class:'native-tool-surface','aria-label':t('monster.editor')},[
   el('div',{class:'analysis-body monster-body'},[el('nav',{class:'enemy-editor-tabs'},[editorTab,lookupTab]),status,editor,lookupPanel])
 ]));
 async function update(){
   try{
     const next=await adapter.context();if(context?.token===next.token)return;
     context=next;names.clear();pending=false;lookupBusy=false;++searchRevision;++detailRevision;clearTimeout(queryTimer);query.value='';results.replaceChildren();details.replaceChildren();status.textContent='';resetSelection(next.scope.targetId??'');counts.textContent='';restoreEditor();await showTab(next.scope.mode==='edit'?'edit':'lookup');
     if(next.scope.targetId){
       const selected={kind:'monster',id:next.scope.targetId,name:names.from('monster',next.scope.targetId,next.scope.currentSnapshot?.name)};
       const selecting=selectHit(selected),revision=lookupRevision;
       void selecting.then(()=>{if(context?.token===next.token&&lookupRevision===revision&&id.value.trim()===selected.id&&next.scope.currentSnapshot&&!loaded&&!snapshot.children.length)showSnapshot({monster:next.scope.currentSnapshot,source:'project'});});
     }
     void refreshPresets();void search();
   }catch(error){showError(error);}
 }
 await tauri.event.listen('ro-monster-context',()=>void update());
 await tauri.event.listen('ro-monster-rejected',()=>{pending=false;loaded=null;inlineDraft=null;refreshControls();status.textContent=t('q.scopeMismatch');});
 await update();await afterFirstPaint();await adapter.ready(windowBackground(),locale).catch(showError);
}else root.textContent=t('tool.corePending');
