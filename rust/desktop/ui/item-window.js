import {createDisplayNameResolver} from './state/display-names.js';
import {createNativeHost} from './adapters/native-host.js';
import {normalizeLocale,translate} from './presentation/strings.js';
import {renderRoRichText} from './presentation/ro-rich-text.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import {installScopedSelection} from './presentation/scoped-selection.js';
import './views/appearance.js';
const root=document.getElementById('item-reference-root'),tauri=globalThis.__TAURI__;
let locale='zh-TW';try{locale=normalizeLocale(localStorage.getItem('ro-desktop-locale-v1'));}catch{}
document.documentElement.lang=locale;
const t=(key,params)=>translate(locale,key,params);
const el=(tag,props={},children=[])=>{
 const node=document.createElement(tag);
 for(const [key,value] of Object.entries(props)){
  if(key==='text')node.textContent=value;
  else if(key==='class')node.className=value;
  else if(key.startsWith('on'))node.addEventListener(key.slice(2),value);
  else if(key==='disabled')node.disabled=value;
  else node.setAttribute(key,value);
 }
 node.append(...children);return node;
};
installScopedSelection();
if(typeof tauri?.core?.invoke==='function'){
 const host=createNativeHost(tauri.core.invoke),api=host.itemReference,names=createDisplayNameResolver();
 let request=0,detailRequest=0,relatedRequest=0,contextRequest=0,offset=0,category=null,equipGroup=null,slot=null,weaponClass=null,selected=null,timer=null,queued=null,searching=false;
 const status=el('p',{class:'item-reference-feedback','aria-live':'polite'});
 const query=el('input',{type:'search',placeholder:t('itemLookup.search'),'aria-label':t('itemLookup.search'),maxlength:'170',oninput:()=>{clearTimeout(timer);request++;queued=null;clearDetail();rows.disabled=true;previous.disabled=true;next.disabled=true;status.textContent=t('itemLookup.loading');timer=setTimeout(()=>search(0),180);}});
 const categories=[null,'equipment','costume','shadow','card','enchant','pet','consumable','unknown'];
 const subtypes=el('div',{class:'item-reference-subtypes'});
 const categoryButtons=categories.map(value=>el('button',{type:'button',text:t('itemLookup.'+(value??'all')),...(value==='consumable'?{title:t('itemLookup.consumableHint')}:{}),'aria-pressed':String(value===category),onclick:()=>{
  if(category===value)return;clearTimeout(timer);category=value;equipGroup=null;slot=null;weaponClass=null;paintCategory();void search(0);
 }}));
 const headGroups=['upper_middle','middle_lower','upper_lower','upper_middle_lower'];
 const slotGroups={armor:[10,11,12,...headGroups,2,3,5,6,'accessory_all',7,8],card:['upper_middle_lower',2,4,3,5,6,'accessory_all',7,8],costume:[41,42,43,...headGroups,44],shadow:[30,31,32,33,'accessory_all',34,35]};
 // Costume browsing is already scoped to costumes; retain the qualified
 // global slot labels for the main equipment editor.
 const costumeLabels={41:'slot.10',42:'slot.11',43:'slot.12',44:'itemLookup.part.costume_garment'};
 const partLabel=(active,id)=>typeof id==='number'?t(active==='costume'?(costumeLabels[id]??'slot.'+id):'slot.'+id):t('itemLookup.part.'+(active==='card'&&id==='upper_middle_lower'?'headgear_all':active==='shadow'&&id==='accessory_all'?'shadow_accessory_all':id));
 const weaponTypes=[1,2,3,4,5,6,7,8,10,23,11,12,13,14,15,16,17,18,19,20,21,22];
 const activeCategory=()=>category==='equipment'?(equipGroup??category):category;
 const paintCategory=()=>{
  categoryButtons.forEach((button,i)=>button.setAttribute('aria-pressed',String(categories[i]===category)));
  const controls=[];
  if(category==='equipment'){
   const groups=[null,'weapon','armor'];
   controls.push(el('div',{class:'lookup-category-buttons','aria-label':t('itemLookup.equipment')},groups.map(value=>el('button',{type:'button',text:t('itemLookup.'+(value??'all')),'aria-pressed':String(equipGroup===value),onclick:()=>{
    if(equipGroup===value)return;equipGroup=value;slot=null;weaponClass=null;paintCategory();void search(0);
   }}))));
  }
  const active=activeCategory();
  if(active==='weapon'){
   const select=el('select',{'aria-label':t('itemLookup.weaponType'),onchange:()=>{
    const v=select.value;weaponClass=v&&v!=='projectile'?Number(v):null;slot=v==='projectile'?110:null;void search(0);
   }},[el('option',{value:'',text:t('itemLookup.allWeapons')}),...weaponTypes.map(id=>el('option',{value:id,text:t('itemLookup.weapon.'+id)})),el('option',{value:'projectile',text:t('slot.110')})]);
   select.value=slot===110?'projectile':weaponClass==null?'':String(weaponClass);controls.push(select);
  }else if(slotGroups[active]){
   const select=el('select',{'aria-label':t('itemLookup.part'),onchange:()=>{slot=select.value?(/^\d+$/.test(select.value)?Number(select.value):select.value):null;void search(0);}},[el('option',{value:'',text:t('itemLookup.allParts')}),...slotGroups[active].map(id=>el('option',{value:id,text:partLabel(active,id)}))]);
   select.value=slot==null?'':String(slot);controls.push(select);
  }
  subtypes.replaceChildren(...controls);subtypes.hidden=!controls.length;
 };
 const rows=el('select' ,{class:'item-reference-results',size:'15','aria-label':t('itemLookup.results'),onchange:()=>show(rows.value)});
 const count=el('span',{class:'muted','aria-live':'polite'});
 const previous=el('button',{type:'button',text:t('itemLookup.previous'),disabled:true,onclick:()=>search(Math.max(0,offset-100))});
 const next=el('button',{type:'button',text:t('itemLookup.next'),disabled:true,onclick:()=>search(offset+100)});
 const title=el('strong',{class:'item-reference-name',text:t('itemLookup.select')});
 const description=el('div',{class:'native-pre item-reference-description',role:'region','aria-label':t('itemLookup.description'),'data-selectable-output':''});
 const detailStatus=el('p',{class:'item-reference-feedback','aria-live':'polite'});
 const relatedRows=el('div',{class:'item-reference-related-rows'});
 const relatedCount=el('span',{class:'muted','aria-live':'polite'});
 const relatedPrevious=el('button',{type:'button',text:t('itemLookup.previous'),disabled:true,onclick:()=>loadRelated(selected,Math.max(0,relatedOffset-100))});
 const relatedNext=el('button',{type:'button',text:t('itemLookup.next'),disabled:true,onclick:()=>loadRelated(selected,relatedOffset+100)});
 const relatedStatus=el('p',{class:'item-reference-feedback','aria-live':'polite'});
 let relatedOffset=0;
 const related=el('section',{class:'item-reference-related','aria-label':t('itemLookup.related')},[el('strong',{text:t('itemLookup.related')}),relatedStatus,relatedRows,el('div',{class:'item-reference-actions'},[relatedPrevious,relatedCount,relatedNext])]);
 related.hidden=true;
 const external=el('button',{type:'button',text:t('itemLookup.external'),disabled:true,onclick:async()=>{const id=selected;if(!id)return;try{await host.database.open({kind:'item',id,scope:'itemReference'});}catch(error){if(selected===id)detailStatus.textContent=t('itemLookup.failed',{message:error.message});}}});
 root.append(el('section',{class:'item-reference-list lookup-pane'},[el('div',{class:'lookup-category-buttons','aria-label':t('itemLookup.categories')},categoryButtons),subtypes,query,rows,el('div',{class:'item-reference-actions'},[previous,count,next]),status]),el('section',{class:'item-reference-detail lookup-pane'},[external,el('div',{class:'native-textbox item-reference-output','data-selectable-output':''},[title,description,detailStatus]),related]));
 function clearDetail(message=t('itemLookup.select')){
  detailRequest++;relatedRequest++;related.hidden=true;relatedRows.replaceChildren();relatedCount.textContent='';relatedStatus.textContent='';selected=null;external.disabled=true;title.textContent=message;description.replaceChildren();detailStatus.textContent='';
 }
 async function show(id){
  clearDetail(t('itemLookup.loading'));
  if(!id){clearDetail();return;}
  const ticket=detailRequest;
  try{
   const item=await api.detail(id);
   if(ticket!==detailRequest)return;
   if(!item?.name||item.id!==id)throw Error(t('itemLookup.missing'));
   selected=id;title.textContent=names.from('item',id,item.name,{includeId:true,idStyle:'hash'});external.disabled=false;
   renderRoRichText(description,item.description?.length?item.description:t('itemLookup.noDescription'));
   if(item.truncated)detailStatus.textContent=t('itemLookup.truncated');
   void loadRelated(id,0);
  }catch(error){if(ticket===detailRequest){clearDetail(t('itemLookup.missing'));detailStatus.textContent=t('itemLookup.failed',{message:error.message});}}
 }
 async function loadRelated(id,start){
  if(!id||selected!==id)return;
  const ticket=++relatedRequest;
  related.hidden=false;relatedStatus.textContent=t('itemLookup.loading');relatedRows.replaceChildren();
  relatedPrevious.disabled=true;relatedNext.disabled=true;
  try{
   const result=await api.related(id,start);
   if(ticket!==relatedRequest||selected!==id)return;
   relatedOffset=result.offset;
   if(!result.rows.length)relatedStatus.textContent=t('itemLookup.noRelated');
   else relatedStatus.textContent='';
   relatedCount.textContent=t('itemLookup.count',{start:result.rows.length?result.offset+1:0,end:result.offset+result.rows.length,total:result.total});
   relatedPrevious.disabled=result.offset===0;relatedNext.disabled=result.offset+result.rows.length>=result.total;
   relatedRows.replaceChildren(...result.rows.map(edge=>el('button',{type:'button',class:'item-reference-related-link',onclick:async()=>{
    if(selected!==id||ticket!==relatedRequest)return;
    try{await api.relatedOpen(id,edge.kind,edge.targetId,edge.routeId);}
    catch(error){if(selected===id&&ticket===relatedRequest)relatedStatus.textContent=t('itemLookup.relatedFailed',{message:error.message});}
   }},[el('strong',{text:t('itemLookup.kind.'+edge.kind)+' · '+edge.roles.map(role=>t('itemLookup.role.'+role)).join(' / ')}),el('span',{text:[names.from('item',edge.targetId,edge.targetLabel,{includeId:true,idStyle:'parenthesizedHash'}),edge.routeLabel].filter(Boolean).join(' · ')})])));
  }catch(error){if(ticket===relatedRequest&&selected===id){relatedStatus.textContent=t('itemLookup.relatedFailed',{message:error.message});relatedCount.textContent='';}}
 }
 function search(start,desired=null){
  const ticket=++request;clearDetail();status.textContent=t('itemLookup.loading');rows.disabled=true;previous.disabled=true;next.disabled=true;
  queued={ticket,start,desired,text:query.value,category:activeCategory(),slot,weaponClass};return drain();
 }
 async function drain(){
  if(searching)return;
  searching=true;
  try{while(queued){
   const {ticket,start,desired,text,category,slot,weaponClass}=queued;queued=null;
   try{
    const result=await api.search(text,start,category,slot,weaponClass);
    if(ticket!==request)continue;
    offset=result.offset;rows.replaceChildren(...result.rows.map(row=>el('option',{value:row.id,text:names.from('item',row.id,row.name,{includeId:true,idStyle:'parenthesizedHash'})})));
    rows.selectedIndex=-1;rows.disabled=!result.rows.length;
    count.textContent=t('itemLookup.count',{start:result.rows.length?offset+1:0,end:offset+result.rows.length,total:result.total});
    previous.disabled=offset===0;next.disabled=!result.truncated;status.textContent=result.rows.length?'':t('itemLookup.empty');
    if(desired!==null){
     if(result.rows.some(r=>r.id===desired)){rows.value=desired;void show(desired);}
     else clearDetail(t('itemLookup.missing'));
    }
   }catch(error){if(ticket===request){rows.replaceChildren();count.textContent='';status.textContent=t('itemLookup.failed',{message:error.message});}}
  }}finally{searching=false;}
 }
 async function refresh(){
  const ticket=++contextRequest;names.clear();request++;queued=null;clearDetail();rows.disabled=true;previous.disabled=true;next.disabled=true;
  try{
   const id=await api.context();if(ticket!==contextRequest)return;
   clearTimeout(timer);category=null;equipGroup=null;slot=null;weaponClass=null;paintCategory();query.value=id??'';await search(0,id);
  }catch(error){if(ticket===contextRequest)status.textContent=t('itemLookup.failed',{message:error.message});}
 }
 // Register before reading initial context, so reused native windows cannot
 // miss a direct item selection while loading.
 await tauri.event.listen('ro-item-reference-context',refresh);
 // Paint controls promptly even if catalog query is still running.
 void refresh();
 await afterFirstPaint();await api.ready(windowBackground(),locale);
}else root.textContent=t('itemLookup.failed',{message:'Native host unavailable'});
