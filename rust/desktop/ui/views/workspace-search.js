// Original workspace search flow: click an equipment/socket field, filter typed
// catalog rows, inspect one selected result, then explicitly apply. All item
// eligibility is still decided by the native Core catalog.
import {applyEdit,replaceEquipmentItem,replaceEquipmentAttachment} from '../state/workspace.js';
import {SEARCH_KINDS,SEARCH_PAGE_SIZE,clearSearch,matchingContext,runCatalogSearch,learnedLevel,canApplySearchRow,applyCatalogSelection} from '../state/catalog-search.js';

export function workspaceSearchView({element,t,button,project,slot,session,ready,invoke,onChanged,isCurrent,onSelected,unlock,locked=true,clearField,onForce=()=>{}}){
 const out=[],row=(label,control)=>element('div',{class:'native-form-row'},[element('label',{text:label}),control]);
 const status=element('span',{class:'edit-target',text:locked?t('workspace.currentPart',{part:t('slot.'+slot),kind:t('catalog.'+session.kind)+(['card','enchant','attachment'].includes(session.kind)?' '+(session.socket+1):'')}):t('workspace.unlocked')});
 const apply=button(t('workspace.apply'),()=>choose(),true);
 out.push(element('div',{class:'native-edit-row'},[status,...(locked?[button(t('clear'),clearField),apply,button(t('workspace.unlock'),unlock)]:[])]));
 const searchInput=element('input',{type:'search','aria-label':t('searchHint'),placeholder:t('searchHint'),value:session.query,disabled:!ready});
 const searchButton=button(t('workspace.find'),()=>submit());
 const searchControls=element('div',{class:'native-inline'},[searchInput,searchButton]);
 if(['equipment','card','enchant','attachment'].includes(session.kind)){
   searchControls.append(element('label',{class:'check'},[element('input',{type:'checkbox',checked:session.includeOther,onchange:e=>{session.includeOther=e.target.checked;onForce(session.includeOther);reset();}}),document.createTextNode(t('workspace.searchAll'))]));
 }
 out.push(row(t('workspace.keyword'),searchControls));
 const candidates=element('select',{'aria-label':t('workspace.matches')});
 const pages=element('div',{class:'native-inline page-controls'});
 out.push(row(t('workspace.matches'),candidates),pages);
 const desc=element('div',{class:'native-textbox workspace-description',tabindex:0});
 const sets=element('div',{class:'native-textbox set-description',id:'selected-set-list',tabindex:0});
 const state=element('p',{class:'search-status','aria-live':'polite'});
 const specific=element('div',{class:'native-inline'});
 out.push(element('div',{class:'native-inline workspace-external'},[button(t('workspace.divinePride'),()=>{},true),button(t('workspace.translate'),()=>{},true)]),specific,desc,element('div',{class:'native-section-label',text:t('workspace.setList')}),sets,state);
 const currentRow=()=>session.page?.rows.find(r=>r.id===candidates.value);
 const eligibleRow=()=>{const r=currentRow();return r&&session.request&&canApplySearchRow(project,session.request,r,r.level);};
 function choose(level){
   const selected=currentRow();if(!selected||!isCurrent(project)||!locked)return;
   if(applyCatalogSelection(project,slot,session,selected,level??selected.level)){onSelected(selected);onChanged();}
 }
 function drawDetail(){
   const item=currentRow();
   session.selectedId=item?.id??null;
   specific.replaceChildren();
   desc.replaceChildren();
   sets.textContent='';
   apply.disabled=!locked||!eligibleRow();
   if(!item){onSelected(null);return;}
   onSelected(item);
   desc.append(element('strong',{text:item.name+'  #'+item.id}),element('p',{text:item.description.join('\n'),class:'native-pre'}),
     element('p',{class:'muted',text:t(item.eligible===true?'catalog.verified':item.eligible===false?'catalog.rejected':'catalog.unverified')+(item.reason?' · '+item.reason:'')}));
   if(session.kind==='skill'){
     const learned=learnedLevel(project,item.id);
     if(Number.isInteger(learned)&&learned>0&&learned!==item.level)specific.append(button(t('catalog.selectLearned',{level:learned}),()=>choose(learned),!canApplySearchRow(project,session.request,item,learned)));
   }
 }
 function draw(){
   const data=session.page,valid=data&&session.request&&matchingContext(project,slot,session,session.request);
   const old=session.selectedId;
   candidates.replaceChildren(element('option',{value:'',text:t('workspace.chooseResult')}),...(valid?data.rows.map(r=>element('option',{value:r.id,text:r.name+' (#'+r.id+')'})):[]));
   if(valid&&data.rows.length)candidates.value=data.rows.some(x=>x.id===old)?old:data.rows[0].id;
   candidates.disabled=!valid||!data.rows.length;
   pages.replaceChildren();
   if(valid){pages.append(element('span',{text:t('catalog.count',{total:data.total,from:data.total?data.offset+1:0,to:Math.min(data.offset+data.rows.length,data.total)})}),button('‹',()=>submit(Math.max(0,data.offset-SEARCH_PAGE_SIZE)),data.offset===0),button('›',()=>submit(data.offset+SEARCH_PAGE_SIZE),!data.truncated));}
   state.textContent=!ready?t('catalog.pending'):session.loading?t('catalog.loading'):session.error?session.error:valid&&!data.rows.length?t('catalog.noMatches'):'';
   drawDetail();
 }
 let timeout;
 const submit=async(offset=0)=>{
   if(!ready)return;
   clearTimeout(timeout);session.offset=offset;
   const op=runCatalogSearch(project,slot,session,invoke);draw();
   await op;if(isCurrent(project)&&searchInput.isConnected)draw();
 };
 function reset(){clearSearch(session);session.selectedId=null;draw();if(ready)submit();}
 searchInput.addEventListener('input',()=>{session.query=searchInput.value;session.preferredId=null;clearSearch(session);draw();clearTimeout(timeout);timeout=setTimeout(()=>{if(searchInput.isConnected)submit();},120);});
 searchInput.addEventListener('keydown',e=>{if(e.key==='Enter'){e.preventDefault();submit();}});
 candidates.addEventListener('change',drawDetail);
 candidates.addEventListener('dblclick',()=>choose());
 if(session.kind==='enchant'){
   const only=element('label',{class:'check'},[element('input',{type:'checkbox',checked:session.slotOnly||!project.draft.equipment[slot]?.itemId,disabled:!project.draft.equipment[slot]?.itemId,onchange:e=>{session.slotOnly=e.target.checked;reset();}}),document.createTextNode(t('catalog.slotOnly'))]);out.splice(2,0,only);
 }
 draw();
 if(ready&&!session.loading&&!session.page&&!session.error&&locked)queueMicrotask(()=>{if(searchInput.isConnected)submit();});
 return out;
}
