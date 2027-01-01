import {formatDisplayName} from '../state/display-names.js';
import {sourceProvider,monsterSourceText} from './monster-source.js';
import {applyEdit} from '../state/workspace.js';
import {applyMonsterSnapshot} from '../state/damage-inputs.js';
import {roRichText,renderRoRichText} from '../presentation/ro-rich-text.js';
// Original workspace search flow: click an equipment/socket field, filter typed
// catalog rows, inspect one selected result, then explicitly apply. All item
// eligibility is still decided by the native Core catalog.
import {clearSearch,matchingContext,runCatalogChoices,learnedLevel,canApplySearchRow,applyCatalogSelection} from '../state/catalog-search.js';

export function workspaceSearchView({element,t,button,project,slot,session,ready,invoke,onChanged,isCurrent,onSelected,active=true,clearField,onForce=()=>{},loadSource,loadMonster,database}){
 const out=[],row=(label,control)=>element('div',{class:'native-form-row search-form-row'},[element('label',{text:label}),control]);
 const status=element('span',{class:'edit-target'});
 const apply=button(t('workspace.apply'),()=>choose(),true);
 const clear=button(t('clear'),clearField);
 out.push(element('div',{class:'native-edit-row'},[status,clear,apply]));
 const searchInput=element('input',{type:'search','aria-label':t('searchHint'),placeholder:t('searchHint'),value:session.query,disabled:!ready});
 const searchControls=element('div',{class:'native-inline search-entry'},[searchInput]);
 const forceInput=element('input',{type:'checkbox',checked:!!project.draft.force,onchange:e=>onForce(e.target.checked)});
 const forceControl=element('label',{class:'check search-conditional'},[forceInput,document.createTextNode(t('workspace.searchAll'))]);
 searchControls.append(forceControl);
 out.push(row(t('workspace.keyword'),searchControls));
 const onlyInput=element('input',{type:'checkbox',onchange:e=>{session.slotOnly=e.target.checked;reset();}});
 const only=element('label',{class:'check search-conditional'},[onlyInput,document.createTextNode(t('catalog.slotOnly'))]);
 out.push(only);
 const candidates=element('select',{'aria-label':t('workspace.matches')});
 out.push(row(t('workspace.matches'),candidates));
 const desc=element('div',{class:'native-textbox workspace-description',tabindex:0});
 const sets=element('div',{class:'native-textbox set-description',id:'selected-set-list',tabindex:0});
 const state=element('p',{class:'search-status','aria-live':'polite'});
 const specific=element('div',{class:'native-inline search-specific'});
 const dpLink=button(t('workspace.databaseLink'),async()=>{
   const item=session.kind==='monster'&&resolvedMonster?{kind:'monster',id:resolvedMonster.id}:currentRow();if(!item||!database||!isCurrent(project))return;
   try{await database.open({kind:item.kind??session.kind,id:item.id,provider:sourceProvider(resolvedMonster?.result?.source)});}
   catch(error){state.textContent=error.message;}
 },true);
 let resolvedMonster=null,queryingRevision=null;
 const monsterId=element('input',{type:'text',inputmode:'numeric','aria-label':t('monster.apiId'),placeholder:t('monster.apiId')});
 const lookup=async(fresh)=>{
   const id=monsterId.value.trim(),ticket=session.revision,before=JSON.stringify(project.draft);
   if(!database||queryingRevision===ticket)return;
   if(!/^([1-9][0-9]{0,9})$/.test(id)||Number(id)>4294967295){state.textContent=t('monster.apiInvalidId');return;}
   resolvedMonster=null;queryingRevision=ticket;apply.disabled=true;state.textContent=t('monster.snapshotLoading');
   try{
     const result=await database.lookup(id,fresh);
     if(!isCurrent(project)||!searchInput.isConnected||ticket!==session.revision||monsterId.value.trim()!==id||JSON.stringify(project.draft)!==before)return;
     resolvedMonster={id,result,before,ticket};apply.disabled=false;dpLink.disabled=false;
     const m=result.monster;
     desc.replaceChildren(element('strong',{text:m.name+' #'+id}),element('p',{text:monsterSourceText(result,t)}),element('p',{text:'Lv. '+m.level+' · DEF '+m.def_before+'/'+m.def_after+' · MDEF '+m.mdef_before+'/'+m.mdef_after+' · RES '+m.res+' · MRES '+m.mres}));
     state.textContent=t('monster.apiReady');
   }catch(error){if(searchInput.isConnected&&ticket===session.revision)state.textContent=error.message;}
   finally{if(queryingRevision===ticket)queryingRevision=null;if(ticket===session.revision&&!resolvedMonster)apply.disabled=monsterId.value.trim()!==currentRow()?.id||!eligibleRow();}
 };
 monsterId.addEventListener('input',()=>{resolvedMonster=null;apply.disabled=monsterId.value.trim()!==currentRow()?.id||!eligibleRow();dpLink.disabled=monsterId.value.trim()!==currentRow()?.id||!database;});
 const dpControls=element('div',{class:'native-inline dp-controls search-conditional'},[monsterId,button(t('monster.apiQuery'),()=>lookup(false),!database),button(t('monster.apiFresh'),()=>lookup(true),!database)]);
 out.push(element('div',{class:'native-form-row search-form-row search-external-row'},[element('span',{'aria-hidden':'true'}),element('div',{class:'native-inline workspace-external'},[dpLink,button(t('workspace.translate'),()=>{},true)])]),specific,desc,element('div',{class:'native-section-label',text:t('workspace.setList')}),sets,state);
 out.splice(4,0,dpControls);
 const keyOf=row=>row.id+'|'+(row.kind??session.kind);
 const currentRow=()=>session.page?.rows.find(r=>keyOf(r)===candidates.value);
 const eligibleRow=()=>{const r=currentRow();return r&&session.request&&canApplySearchRow(project,session.request,r,r.level);};
 async function choose(level){
   if(session.kind==='monster'&&resolvedMonster&&isCurrent(project)&&active){
     const {id,result,before,ticket}=resolvedMonster;
     if(ticket!==session.revision||monsterId.value.trim()!==id||JSON.stringify(project.draft)!==before)return;
     try{if(applyEdit(project,d=>applyMonsterSnapshot(d,id,result.monster))){onSelected({id,name:result.monster.name,kind:'monster'});onChanged();}}catch(error){state.textContent=error.message;}
     return;
   }
   const selected=currentRow();if(!selected||!isCurrent(project)||!active||(session.kind==='monster'&&monsterId.value.trim()!==selected.id))return;
   let monster=null;
   if(session.kind==='monster'){
     const ticket=session.revision,before=JSON.stringify(project.draft);
     if(!loadMonster){state.textContent=t('monster.snapshotUnavailable');return;}
     apply.disabled=true;state.textContent=t('monster.snapshotLoading');
     try{
       monster=database?(await database.lookup(selected.id,false)).monster:await loadMonster(selected.id);
       if(!isCurrent(project)||!searchInput.isConnected||ticket!==session.revision||currentRow()!==selected||JSON.stringify(project.draft)!==before)return;
     }catch(error){if(searchInput.isConnected&&ticket===session.revision&&currentRow()===selected){state.textContent=t('monster.snapshotUnavailable')+': '+error.message;apply.disabled=false;}return;}
   }
   try{const request=session.request;if(applyCatalogSelection(project,slot,session,selected,level??selected.level,monster)){onSelected(selected);onChanged(selected,request);}}
   catch(error){state.textContent=error.message;apply.disabled=false;}
 }
 function drawDetail(){
   const item=currentRow();
   resolvedMonster=null;
   dpLink.disabled=!database||!item||!['equipment','card','enchant','attachment','pet','rune','monster','item'].includes(item.kind??session.kind);
   if(session.kind==='monster'&&item)monsterId.value=item.id;
   session.selectedId=item?.id??null;
   session.selectedKind=item?.kind??null;
   specific.replaceChildren();
   desc.replaceChildren();
   sets.textContent='';
   apply.disabled=!active||!eligibleRow();
   if(!item){
     // Old/inactive attachment may remain in a project but must not become a
     // selectable eligible result. Display its actual source read-only.
     const id=session.preferredId;
     if(id&&!session.query&&loadSource){const ticket=session.revision;loadSource(id).then(data=>{
       if(!desc.isConnected||ticket!==session.revision||candidates.value)return;
       const r=data?.items?.[0];if(r){desc.replaceChildren(element('strong',{text:formatDisplayName(r.name,id,{includeId:true,idStyle:'hash'})}),element('p',{class:'native-pre'},[roRichText(r.description)]),element('p',{class:'muted',text:t('catalog.rejected')}));}
     }).catch(()=>{});}
     onSelected(null);return;
   }
   onSelected(item);
   const ticket=session.revision,key=keyOf(item);
   if(loadSource&&['equipment','card','enchant','pet','unknown'].includes(item.kind))loadSource(item.id).then(data=>{if(!desc.isConnected||ticket!==session.revision||candidates.value!==key)return;const source=data?.items?.[0];if(source){const sourceRow={...item,description:source.description??[]};onSelected(sourceRow);renderRoRichText(desc.querySelector('.native-pre'),sourceRow.description);}}).catch(()=>{});
   desc.append(element('strong',{text:item.name+'  #'+item.id}),element('p',{class:'native-pre'},[roRichText(item.description)]));
   // Rune descriptions are source text, not per-slot eligibility claims.
   // Build legality is still checked by the Core when applied.
   if(item.kind!=='rune'||item.eligible!=null||item.reason||!item.description?.length)desc.append(element('p',{class:'muted',text:[t(item.forced?'catalog.forced':item.eligible===true?'catalog.verified':item.eligible===false?'catalog.rejected':'catalog.unverified'),...new Set([item.reason,...(item.placementIssues??[]).map(issue=>issue.message??issue.code)].filter(Boolean))].join(' · ')}));
   if(session.kind==='monster')specific.append(element('p',{class:'muted',text:t('monster.localSource')}));
   if(session.kind==='skill'){
     const learned=learnedLevel(project,item.id);
     if(Number.isInteger(learned)&&learned>0&&learned!==item.level)specific.append(button(t('catalog.selectLearned',{level:learned}),()=>choose(learned),!canApplySearchRow(project,session.request,item,learned)));
   }
 }
 function draw(){
   const data=session.page,valid=data&&session.request&&matchingContext(project,slot,session,session.request);
   const old=session.selectedId;
   const fragment=document.createDocumentFragment();fragment.append(element('option',{value:'',text:t('workspace.chooseResult')}));if(valid)for(const r of data.rows)fragment.append(element('option',{value:keyOf(r),text:r.name+' (#'+r.id+')'+(r.forced?' · '+t('catalog.forcedShort'):'')}));candidates.replaceChildren(fragment);
   if(valid&&data.rows.length){const selected=data.rows.find(x=>x.id===old&&(!session.selectedKind||session.selectedKind===x.kind))??data.rows.find(x=>x.id===old)??(old?null:data.rows[0]);candidates.value=selected?keyOf(selected):'';}
   candidates.disabled=!valid||!data.rows.length;
   state.textContent=!ready?t('catalog.pending'):session.loading?t('catalog.loading'):session.error?session.error:valid?(data.rows.length?t('catalog.count',{total:data.total,from:1,to:data.total}):t('catalog.noMatches')):'';
   if(valid)drawDetail();else{desc.replaceChildren();specific.replaceChildren();sets.textContent='';apply.disabled=true;dpLink.disabled=true;if(active)onSelected(null);}
 }
 let timeout;
 const submit=async(offset=0)=>{
   if(!ready)return;
   clearTimeout(timeout);session.offset=offset;
   const op=runCatalogChoices(project,slot,session,invoke);const selected=session.selectedId,selectedKind=session.selectedKind;draw();session.selectedId=selected;session.selectedKind=selectedKind;
   const ticket=session.revision;await op;if(isCurrent(project)&&searchInput.isConnected&&ticket===session.revision)draw();
 };
 function reset(){clearSearch(session);session.selectedId=null;draw();if(ready)submit();}
 searchInput.addEventListener('input',()=>{session.query=searchInput.value;session.preferredId=null;session.selectedId=null;session.selectedKind=null;clearSearch(session);draw();clearTimeout(timeout);timeout=setTimeout(()=>{if(searchInput.isConnected)submit();},120);});
 searchInput.addEventListener('keydown',e=>{if(e.key==='Enter'){e.preventDefault();submit();}});
 candidates.addEventListener('change',drawDetail);
 candidates.addEventListener('dblclick',()=>choose());
 function paintScope(){
   clearTimeout(timeout);
   resolvedMonster=null;queryingRevision=null;monsterId.value='';
   status.textContent=active?t('workspace.currentPart',{part:t('slot.'+slot),kind:t('catalog.'+session.kind)+(['card','enchant','attachment'].includes(session.kind)?' '+(session.socket+1):'')}):t('workspace.unlocked');
   clear.hidden=apply.hidden=!active;
   clear.title=session.kind==='equipment'?t('workspace.clearEquipmentTip'):'';
   searchInput.value=session.query;
   forceControl.hidden=!['equipment','card','enchant','attachment'].includes(session.kind);
   forceInput.checked=!!project.draft.force;
   only.hidden=session.kind!=='enchant';
   onlyInput.disabled=!project.draft.equipment[slot]?.itemId;
   onlyInput.checked=session.slotOnly||onlyInput.disabled;
   dpControls.hidden=session.kind!=='monster';
   draw();
   if(ready&&!session.loading&&!session.page&&!session.error&&active){
     const ticket=session.revision;
     queueMicrotask(()=>{if(searchInput.isConnected&&ticket===session.revision)submit();});
   }
 }
 // A search scope switch is a state transition, not a replacement of the panel.
 // Reject reuse across project/catalog readiness changes; those are real mount
 // boundaries. Every asynchronous result is still guarded by session revision.
 searchInput.refreshSearchScope=next=>{
   if(next.project!==project||next.session!==session||next.ready!==ready)return false;
   slot=next.slot;active=next.active;paintScope();return true;
 };
 paintScope();
 return out;
}
