import {applyEdit} from '../state/workspace.js';
import {applyMonsterSnapshot} from '../state/damage-inputs.js';
import {roRichText,renderRoRichText} from '../presentation/ro-rich-text.js';
// Original workspace search flow: click an equipment/socket field, filter typed
// catalog rows, inspect one selected result, then explicitly apply. All item
// eligibility is still decided by the native Core catalog.
import {clearSearch,matchingContext,runCatalogChoices,learnedLevel,canApplySearchRow,applyCatalogSelection} from '../state/catalog-search.js';

export function workspaceSearchView({element,t,button,project,slot,session,ready,invoke,onChanged,isCurrent,onSelected,active=true,clearField,onForce=()=>{},loadSource,loadMonster,divinePride}){
 const out=[],row=(label,control)=>element('div',{class:'native-form-row search-form-row'},[element('label',{text:label}),control]);
 const status=element('span',{class:'edit-target',text:active?t('workspace.currentPart',{part:t('slot.'+slot),kind:t('catalog.'+session.kind)+(['card','enchant','attachment'].includes(session.kind)?' '+(session.socket+1):'')}):t('workspace.unlocked')});
 const apply=button(t('workspace.apply'),()=>choose(),true);
 out.push(element('div',{class:'native-edit-row'},[status,...(active?[button(t('clear'),clearField),apply]:[])]));
 const searchInput=element('input',{type:'search','aria-label':t('searchHint'),placeholder:t('searchHint'),value:session.query,disabled:!ready});
 const searchControls=element('div',{class:'native-inline search-entry'},[searchInput]);
 if(['equipment','card','enchant','attachment'].includes(session.kind)){
   searchControls.append(element('label',{class:'check'},[element('input',{type:'checkbox',checked:session.includeOther,onchange:e=>{session.includeOther=e.target.checked;onForce(session.includeOther);reset();}}),document.createTextNode(t('workspace.searchAll'))]));
 }
 out.push(row(t('workspace.keyword'),searchControls));
 const candidates=element('select',{'aria-label':t('workspace.matches')});
 const pages=element('div',{class:'native-inline page-controls'});
 out.push(row(t('workspace.matches'),candidates));
 const desc=element('div',{class:'native-textbox workspace-description',tabindex:0});
 const sets=element('div',{class:'native-textbox set-description',id:'selected-set-list',tabindex:0});
 const state=element('p',{class:'search-status','aria-live':'polite'});
 const specific=element('div',{class:'native-inline search-specific'});
 const dpLink=button(t('workspace.divinePride'),async()=>{
   const item=session.kind==='monster'&&resolvedMonster?{kind:'monster',id:resolvedMonster.id}:currentRow();if(!item||!divinePride||!isCurrent(project))return;
   try{await divinePride.open(item.kind??session.kind,item.id);}
   catch(error){state.textContent=error.message;}
 },true);
 let resolvedMonster=null,querying=false;
 const monsterId=element('input',{type:'text',inputmode:'numeric','aria-label':t('monster.apiId'),placeholder:t('monster.apiId')});
 const keyInput=element('input',{type:'password',autocomplete:'off','aria-label':t('monster.apiKey'),placeholder:t('monster.apiKey')});
 const keySet=button(t('monster.apiKeySet'),async()=>{
   if(!divinePride)return;
   const key=keyInput.value;keyInput.value='';
   try{await divinePride.key(key);state.textContent=t('monster.apiKeyReady');}catch(error){state.textContent=error.message;}
 },!divinePride);
 const keyClear=button(t('monster.apiKeyClear'),async()=>{if(!divinePride)return;keyInput.value='';try{await divinePride.key(null);state.textContent=t('monster.apiKeyCleared');}catch(error){state.textContent=error.message;}},!divinePride);
 const keyConfig=button(t('monster.apiConfig'),async()=>{if(!divinePride)return;try{if(await divinePride.config())state.textContent=t('monster.apiKeyReady');}catch(error){state.textContent=error.message;}},!divinePride);
 const lookup=async(fresh)=>{
   const id=monsterId.value.trim(),ticket=session.revision,before=JSON.stringify(project.draft);
   if(!divinePride||querying)return;
   if(!/^([1-9][0-9]{0,9})$/.test(id)||Number(id)>4294967295){state.textContent=t('monster.apiInvalidId');return;}
   resolvedMonster=null;querying=true;apply.disabled=true;state.textContent=t('monster.snapshotLoading');
   try{
     const result=await divinePride.lookup(id,fresh);
     if(!isCurrent(project)||!searchInput.isConnected||ticket!==session.revision||monsterId.value.trim()!==id||JSON.stringify(project.draft)!==before)return;
     resolvedMonster={id,result,before,ticket};apply.disabled=false;dpLink.disabled=false;
     const m=result.monster;
     desc.replaceChildren(element('strong',{text:m.name+' #'+id}),element('p',{text:t('monster.apiSource.'+result.source)+(result.fetchedAt?' · '+new Date(result.fetchedAt*1000).toLocaleString():'')}),element('p',{text:'Lv. '+m.level+' · DEF '+m.def_before+'/'+m.def_after+' · MDEF '+m.mdef_before+'/'+m.mdef_after+' · RES '+m.res+' · MRES '+m.mres}));
     state.textContent=t('monster.apiReady');
   }catch(error){if(searchInput.isConnected&&ticket===session.revision)state.textContent=error.message;}
   finally{querying=false;if(!resolvedMonster)apply.disabled=monsterId.value.trim()!==currentRow()?.id||!eligibleRow();}
 };
 monsterId.addEventListener('input',()=>{resolvedMonster=null;apply.disabled=monsterId.value.trim()!==currentRow()?.id||!eligibleRow();dpLink.disabled=monsterId.value.trim()!==currentRow()?.id||!divinePride;});
 const dpControls=element('div',{class:'native-inline dp-controls'},[monsterId,button(t('monster.apiQuery'),()=>lookup(false),!divinePride),button(t('monster.apiFresh'),()=>lookup(true),!divinePride)]);
 const dpKeys=element('div',{class:'native-inline dp-controls'},[keyInput,keySet,keyClear,keyConfig]);
 out.push(element('div',{class:'native-form-row search-form-row search-external-row'},[element('span',{'aria-hidden':'true'}),element('div',{class:'native-inline workspace-external'},[dpLink,button(t('workspace.translate'),()=>{},true)])]),specific,desc,element('div',{class:'native-section-label',text:t('workspace.setList')}),sets,state);
 if(session.kind==='monster')out.splice(3,0,dpControls,dpKeys);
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
       monster=divinePride?(await divinePride.lookup(selected.id,false)).monster:await loadMonster(selected.id);
       if(!isCurrent(project)||!searchInput.isConnected||ticket!==session.revision||currentRow()!==selected||JSON.stringify(project.draft)!==before)return;
     }catch(error){if(searchInput.isConnected&&ticket===session.revision&&currentRow()===selected){state.textContent=t('monster.snapshotUnavailable')+': '+error.message;apply.disabled=false;}return;}
   }
   try{if(applyCatalogSelection(project,slot,session,selected,level??selected.level,monster)){onSelected(selected);onChanged();}}
   catch(error){state.textContent=error.message;apply.disabled=false;}
 }
 function drawDetail(){
   const item=currentRow();
   resolvedMonster=null;
   dpLink.disabled=!divinePride||!item||!['equipment','card','enchant','attachment','pet','rune','monster','item'].includes(item.kind??session.kind);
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
       const r=data?.items?.[0];if(r){desc.replaceChildren(element('strong',{text:(r.name??'#'+id)+' #'+id}),element('p',{class:'native-pre'},[roRichText(r.description)]),element('p',{class:'muted',text:t('catalog.rejected')}));}
     }).catch(()=>{});}
     onSelected(null);return;
   }
   onSelected(item);
   const ticket=session.revision,key=keyOf(item);
   if(loadSource&&['equipment','card','enchant','pet','unknown'].includes(item.kind))loadSource(item.id).then(data=>{if(!desc.isConnected||ticket!==session.revision||candidates.value!==key)return;const source=data?.items?.[0];if(source){const sourceRow={...item,description:source.description??[]};onSelected(sourceRow);renderRoRichText(desc.querySelector('.native-pre'),sourceRow.description);}}).catch(()=>{});
   desc.append(element('strong',{text:item.name+'  #'+item.id}),element('p',{class:'native-pre'},[roRichText(item.description)]));
   // Rune descriptions are source text, not per-slot eligibility claims.
   // Build legality is still checked by the Core when applied.
   if(item.kind!=='rune'||item.eligible!=null||item.reason||!item.description?.length)desc.append(element('p',{class:'muted',text:t(item.eligible===true?'catalog.verified':item.eligible===false?'catalog.rejected':'catalog.unverified')+(item.reason?' · '+item.reason:'')}));
   if(session.kind==='monster')specific.append(element('p',{class:'muted',text:t('monster.localSource')}));
   if(session.kind==='skill'){
     const learned=learnedLevel(project,item.id);
     if(Number.isInteger(learned)&&learned>0&&learned!==item.level)specific.append(button(t('catalog.selectLearned',{level:learned}),()=>choose(learned),!canApplySearchRow(project,session.request,item,learned)));
   }
 }
 function draw(){
   const data=session.page,valid=data&&session.request&&matchingContext(project,slot,session,session.request);
   const old=session.selectedId;
   const fragment=document.createDocumentFragment();fragment.append(element('option',{value:'',text:t('workspace.chooseResult')}));if(valid)for(const r of data.rows)fragment.append(element('option',{value:keyOf(r),text:r.name+' (#'+r.id+')'}));candidates.replaceChildren(fragment);
   if(valid&&data.rows.length){const selected=data.rows.find(x=>x.id===old&&(!session.selectedKind||session.selectedKind===x.kind))??data.rows.find(x=>x.id===old)??(old?null:data.rows[0]);candidates.value=selected?keyOf(selected):'';}
   candidates.disabled=!valid||!data.rows.length;
   pages.replaceChildren();
   if(valid){pages.append(element('span',{text:t('catalog.count',{total:data.total,from:data.total?1:0,to:data.total})}));}
   state.textContent=!ready?t('catalog.pending'):session.loading?t('catalog.loading'):session.error?session.error:valid&&!data.rows.length?t('catalog.noMatches'):'';
   if(valid)drawDetail();
 }
 let timeout;
 const submit=async(offset=0)=>{
   if(!ready)return;
   clearTimeout(timeout);session.offset=offset;
   const op=runCatalogChoices(project,slot,session,invoke);const selected=session.selectedId,selectedKind=session.selectedKind;draw();session.selectedId=selected;session.selectedKind=selectedKind;
   await op;if(isCurrent(project)&&searchInput.isConnected)draw();
 };
 function reset(){clearSearch(session);session.selectedId=null;draw();if(ready)submit();}
 searchInput.addEventListener('input',()=>{session.query=searchInput.value;session.preferredId=null;session.selectedId=null;session.selectedKind=null;clearSearch(session);draw();clearTimeout(timeout);timeout=setTimeout(()=>{if(searchInput.isConnected)submit();},120);});
 searchInput.addEventListener('keydown',e=>{if(e.key==='Enter'){e.preventDefault();submit();}});
 candidates.addEventListener('change',drawDetail);
 candidates.addEventListener('dblclick',()=>choose());
 if(session.kind==='enchant'){
   const only=element('label',{class:'check'},[element('input',{type:'checkbox',checked:session.slotOnly||!project.draft.equipment[slot]?.itemId,disabled:!project.draft.equipment[slot]?.itemId,onchange:e=>{session.slotOnly=e.target.checked;reset();}}),document.createTextNode(t('catalog.slotOnly'))]);out.splice(2,0,only);
 }
 draw();
 if(ready&&!session.loading&&!session.page&&!session.error&&active)queueMicrotask(()=>{if(searchInput.isConnected)submit();});
 return out;
}
