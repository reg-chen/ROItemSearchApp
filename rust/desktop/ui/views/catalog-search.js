import {applyEdit} from '../state/workspace.js';
import {SEARCH_KINDS,SEARCH_PAGE_SIZE,clearSearch,matchingContext,runCatalogSearch,learnedLevel,canApplySearchRow,applyCatalogSelection} from '../state/catalog-search.js';
export function catalogSearchView({element,t,button,project,slot,session,ready,invoke,onRender,onChanged,isCurrent}){
 const out=[element('h2',{text:t('search')})],kind=element('select',{'aria-label':t('catalog.kind'),onchange:e=>{session.kind=e.target.value;clearSearch(session);onRender();}},SEARCH_KINDS.map(id=>element('option',{value:id,text:t('catalog.'+id)})));
 kind.value=session.kind;
 out.push(element('label',{class:'field'},[element('span',{text:t('catalog.kind')}),kind]));
 if(['equipment','card','enchant','rune','pet'].includes(session.kind))out.push(element('div',{class:'row'},[element('span',{class:'muted',text:t('selectedSlot')}),element('strong',{text:t('slot.'+slot)})]));
 if(['card','enchant'].includes(session.kind)){
   const socket=element('select',{'aria-label':t('catalog.socket'),onchange:e=>{session.socket=Number(e.target.value);clearSearch(session);onRender();}},[0,1,2,3].map(n=>element('option',{value:n,text:String(n+1)})));
   socket.value=String(session.socket);
   out.push(element('label',{class:'field'},[element('span',{text:t('catalog.socket')}),socket]));
 }
 if(session.kind==='enchant')out.push(element('label',{class:'check'},[element('input',{type:'checkbox',checked:session.slotOnly||!project.draft.equipment[slot]?.itemId,disabled:!project.draft.equipment[slot]?.itemId,onchange:e=>{session.slotOnly=e.target.checked;clearSearch(session);onRender();}}),element('span',{text:t('catalog.slotOnly')})]));
 if(['equipment','card','enchant'].includes(session.kind)&&project.draft.jobId)out.push(element('label',{class:'check'},[
   element('input',{type:'checkbox',checked:session.includeOther,onchange:e=>{session.includeOther=e.target.checked;clearSearch(session);onRender();}}),
   element('span',{text:t('catalog.includeOther')})
 ]));
 if(session.kind==='monster')out.push(element('p',{class:'muted',text:t('catalog.currentTarget',{id:project.draft.targetId??'—'})}),
  element('p',{class:'muted',text:t('catalog.monsterBoundary')}),button(t('catalog.clearTarget'),()=>{if(applyEdit(project,d=>d.targetId=null))onChanged();},!project.draft.targetId));
 if(session.kind==='skill')out.push(element('p',{class:'muted',text:t('catalog.currentSkill',{id:project.draft.attackSkill??'—',level:project.draft.attackLevel??'—'})}));
 const submit=async(offset=0)=>{
   session.offset=offset;
   const operation=runCatalogSearch(project,slot,session,invoke);
   onRender();
   await operation;
   if(isCurrent(project))onRender();
 };
 const result=element('section',{class:'catalog-results','aria-live':'polite'});
 const form=element('form',{class:'search',onsubmit:e=>{e.preventDefault();if(ready&&!session.loading)submit();}},[
   element('input',{type:'search','aria-label':t('searchHint'),placeholder:t('searchHint'),value:session.query,disabled:!ready,oninput:e=>{session.query=e.target.value;clearSearch(session);result.replaceChildren(element('p',{class:'muted',text:t('catalog.submitQuery')}));form.querySelector('button').disabled=!ready;}}),
   element('button',{type:'submit',text:t('search'),disabled:!ready||session.loading})
 ]);
 out.push(form,element('h3',{text:t('result')}),result);
 if(!ready){result.append(element('p',{class:'notice',text:t('catalog.pending')}));return out;}
 if(session.loading){result.append(element('p',{class:'muted',text:t('catalog.loading')}));return out;}
 if(session.error){result.append(element('p',{class:'notice',text:session.error}));return out;}
 if(!session.page||!session.request||!matchingContext(project,slot,session,session.request)){
   result.append(element('div',{class:'empty',text:t('searchEmpty')}));return out;
 }
 const {rows,total,offset}=session.page;
 result.append(element('p',{class:'muted',text:t('catalog.count',{total,from:total?offset+1:0,to:Math.min(offset+rows.length,total)})}));
 const apply=(row,level)=>{
   if(!isCurrent(project))return;
   if(applyCatalogSelection(project,slot,session,row,level))onChanged();
 };
 for(const row of rows){
  const level=row.level,learned=session.kind==='skill'?learnedLevel(project,row.id):null;
  const eligible=canApplySearchRow(project,session.request,row,level);
  const card=element('div',{class:'card catalog-row'},[
    element('div',{class:'row'},[element('strong',{text:row.name}),element('small',{class:'muted',text:'#'+row.id})]),
    ...(session.kind==='skill'&&level!=null?[element('p',{class:'muted',text:t('catalog.maxLevel',{level})})]:[]),
    element('p',{class:'muted',text:t(row.eligible===true?'catalog.verified':row.eligible===false?'catalog.rejected':'catalog.unverified')+(row.reason?' · '+row.reason:'')}),
    ...(row.description?.length?[element('details',{},[element('summary',{text:t('catalog.description')}),element('p',{class:'query-description',text:row.description.join('\n')})])]:[]),
    element('div',{class:'analysis-controls'},[
      button(t(session.kind==='skill'?'catalog.selectSkill':session.kind==='monster'?'catalog.selectMonster':'catalog.select'),()=>apply(row,level),!eligible),
      ...(Number.isInteger(learned)&&learned>0&&learned!==level?[button(t('catalog.selectLearned',{level:learned}),()=>apply(row,learned),!canApplySearchRow(project,session.request,row,learned))]:[])
    ])
  ]);
  result.append(card);
 }
 if(!rows.length)result.append(element('p',{class:'empty',text:t('catalog.noMatches')}));
 result.append(element('div',{class:'analysis-controls'},[
   button(t('catalog.previous'),()=>submit(Math.max(0,offset-SEARCH_PAGE_SIZE)),offset===0),
   button(t('catalog.next'),()=>submit(offset+SEARCH_PAGE_SIZE),!session.page.truncated)
 ]));
 return out;
}
