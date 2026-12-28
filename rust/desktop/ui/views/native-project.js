import {captureEquipmentScroll,restoreEquipmentScroll} from '../presentation/panel-scroll.js';
import {hasPreservation,snapshotMatches,slotPreservation,effectiveEnhancement,enhancementRequest} from '../state/native-project.js';
const text=value=>String(value??'');
const label=(t,key)=>{const result=t(key);return result===key?key.split('.').at(-1):result;};
function table(element,t,keys,rows){
  return element('div',{class:'analysis-table-wrap'},[element('table',{class:'analysis-table'},[
    element('thead',{},[element('tr',{},keys.map(key=>element('th',{text:t(key)})))]),
    element('tbody',{},rows.map(row=>element('tr',{},row.map(value=>element('td',{text:text(value)})))))
  ])]);
}
const itemId=row=>row.itemId??row.item;
export const migrationReasonLabel=(t,value)=>{const key='native.category.'+value,result=t(key);return result===key?text(value):result;};
export function preservationSummary(project,{element,t,button}){
  if(!hasPreservation(project))return [];
  return [element('div',{class:'notice'},[
    element('strong',{text:t('native.preservation')}),
    element('p',{text:t(snapshotMatches(project)?'native.preservationSnapshot':'native.preservationStale')}),
    ...(project.nativeMetadata?.requiresReview?[element('p',{class:'migration-warning',text:t('native.requiresReview')})]:[]),
    button(t('native.preservationDetails'),()=>openPreservation(project,{element,t,button}))
  ])];
}
export function slotPreservationView(project,slot,{element,t}){
  const data=slotPreservation(project,slot),rows=[];
  for(const row of (Array.isArray(project.draft.slotEnchants)?[]:data.hostless))rows.push(element('li',{text:t('native.hostlessRow',{socket:row.socket+1,id:itemId(row)})}));
  for(const row of data.empty)rows.push(element('li',{text:t('native.emptyRow',{refine:row.refine,grade:row.grade})}));
  for(const row of data.dormant)rows.push(element('li',{text:t('native.dormantRow',{socket:row.socket+1,id:itemId(row)??row.sourceName??'?',reason:migrationReasonLabel(t,row.reason)})}));
  for(const row of data.confirmed)rows.push(element('li',{text:t('native.confirmedRow',{socket:row.socket+1,id:row.itemId,ledger:row.ledgerId,status:migrationReasonLabel(t,row.programStatus)})}));
  for(const row of data.unverified)rows.push(element('li',{text:t('native.unverifiedRow',{id:itemId(row)??row.sourceName??'?',reason:migrationReasonLabel(t,row.reason)})}));
  return rows.length?[element('div',{class:'notice'},[element('strong',{text:t('native.preservedSlot')}),element('ul',{class:'migration-list'},rows)])]:[];
}
function appendRows(body,title,rows,element,t,keys){
  if(rows.length)body.append(element('h3',{text:t(title)}),table(element,t,keys,rows));
}
function slotName(t,row){return label(t,'slot.'+row.slot);}
export function preservationDetails(data,snapshotCurrent,{element,t}){
  const body=element('div',{class:'analysis-body'},[element('p',{class:'notice',text:t(snapshotCurrent?'native.preservationSnapshot':'native.preservationStale')}),...(data.requiresReview?[element('p',{class:'migration-warning',text:t('native.requiresReview')})]:[])]);
  appendRows(body,'native.dormant', (data.dormantAttachments??[]).map(row=>[slotName(t,row),row.socket+1,itemId(row),row.sourceName,(row.candidates??[]).join(', '),row.intendedHost,migrationReasonLabel(t,row.reason)]),element,t,['native.slot','native.socket','native.itemId','native.sourceName','native.candidates','native.intendedHost','native.reason']);
  appendRows(body,'native.confirmedLegacy',(data.confirmedLegacyAttachments??[]).map(row=>[slotName(t,row),row.socket+1,row.hostId,row.itemId,row.ledgerId,migrationReasonLabel(t,row.programStatus),migrationReasonLabel(t,row.source)]),element,t,['native.slot','native.socket','native.intendedHost','native.itemId','native.ledgerId','native.programStatus','native.sourceEvidence']);
  appendRows(body,'native.occupied',(data.occupiedSlots??[]).map(row=>[slotName(t,row),label(t,'slot.'+row.hostSlot),row.hostId,row.sourceName??row.source,row.requestedRefine,grade(row.requestedGrade)]),element,t,['native.slot','native.primarySlot','native.intendedHost','native.sourceName','refine','grade']);
  appendRows(body,'native.hostless', (data.preservedSlotEnchants??[]).map(row=>[slotName(t,row),row.socket+1,itemId(row)]),element,t,['native.slot','native.socket','native.itemId']);
  appendRows(body,'native.emptySlot', (data.preservedEmptySlotMetadata??[]).map(row=>[slotName(t,row),row.refine,row.grade]),element,t,['native.slot','refine','grade']);
  appendRows(body,'native.unverified', (data.unverifiedEquipment??[]).map(row=>[slotName(t,row),itemId(row),row.sourceName,migrationReasonLabel(t,row.reason)]),element,t,['native.slot','native.itemId','native.sourceName','native.reason']);
  appendRows(body,'native.corrections', (data.migrationCorrections??[]).map(row=>[row.field,row.from,row.to,migrationReasonLabel(t,row.reason)]),element,t,['native.field','native.from','native.to','native.reason']);
  appendRows(body,'native.blockers',(data.migrationBlockers??[]).map(row=>[row.field,migrationReasonLabel(t,row.category),(row.candidates??[]).join(', '),row.detail]),element,t,['native.field','native.category','native.candidates','native.reason']);
  return body;
}
export function openPreservation(project,{element,t,button}){
  const data=project.nativeMetadata??{};
  const dialog=element('dialog',{class:'analysis-dialog','aria-label':t('native.preservationDetails')});
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  const body=preservationDetails(data,snapshotMatches(project),{element,t});
  dialog.append(element('header',{class:'analysis-head'},[element('h2',{text:t('native.preservationDetails')}),button(t('tool.close'),()=>dialog.close())]),body);
  document.body.append(dialog);dialog.showModal();
}

const grade=value=>value==null?'':['N','D','C','B','A'][value]??String(value);
export function effectiveEnhancementView(project,slot,{element,t,preview}){
 const row=effectiveEnhancement(project,slot);
 if(!row)return [];
 const node=element('p',{class:'muted enhancement-status','aria-live':'polite','data-enhancement-slot':slot});
 let lastRequest=null;
 const update=value=>{
  if(value.pending)return;
  const panel=node.closest('.panel-body'),anchor=captureEquipmentScroll(panel);
  if(value.effectiveRefine===value.requestedRefine&&value.effectiveGrade===value.requestedGrade)node.textContent='';
  else node.textContent=t('native.enhancementEffective',{requested:'+'+value.requestedRefine+' / '+grade(value.requestedGrade),effective:'+'+value.effectiveRefine+' / '+grade(value.effectiveGrade)});
  node.hidden=!node.textContent;node.setAttribute('aria-busy','false');
  restoreEquipmentScroll(panel,anchor);
 };
 node.hidden=true;
 node.refreshEnhancement=()=>{
  const request=enhancementRequest(project,slot),expected=JSON.stringify(request);
  if(expected===lastRequest)return;
  lastRequest=expected;
  if(!request){const panel=node.closest('.panel-body'),anchor=captureEquipmentScroll(panel);node.textContent='';node.hidden=true;restoreEquipmentScroll(panel,anchor);return;}
  const current=effectiveEnhancement(project,slot);
  if(current&&!current.pending)update(current);
  if(!preview)return;
  node.setAttribute('aria-busy','true');
  const promise=preview(project,slot);
  if(promise)promise.then(value=>{
   if(node.isConnected&&expected===JSON.stringify(enhancementRequest(project,slot)))update(value);
  }).catch(error=>{
   if(node.isConnected&&expected===JSON.stringify(enhancementRequest(project,slot))){
     const panel=node.closest('.panel-body'),anchor=captureEquipmentScroll(panel);
     node.textContent=t('native.enhancementUnavailable',{reason:error.message??String(error)});
     node.hidden=false;node.setAttribute('aria-busy','false');
     restoreEquipmentScroll(panel,anchor);
   }
  });
 };
 node.refreshEnhancement();
 return [node];
}

export function activeSlotEnchantView(project,slot,{element,t,button,onSearch,onRemove}){
 const rows=(project.draft.slotEnchants??[]).filter(row=>row.slot===slot);
 return [element('div',{class:'slot-enchant-editor'},[
   element('div',{class:'row'},[element('strong',{text:t('catalog.slotOnly')}),button(t('catalog.searchSlotEnchant'),onSearch)]),
   ...rows.map(row=>element('div',{class:'row'},[element('span',{text:t('native.hostlessRow',{socket:row.socket+1,id:row.itemId})}),button(t('catalog.removeSlotEnchant'),()=>onRemove(row.socket))]))
 ])];
}
