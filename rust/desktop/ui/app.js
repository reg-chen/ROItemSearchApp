import {setNativeSnapshot,enhancementPreviews,occupiedSlot} from './state/native-project.js';
import {preservationSummary,slotPreservationView,migrationReasonLabel,effectiveEnhancementView,activeSlotEnchantView} from './views/native-project.js';
import {searchSession,searchKindForSlot,clearSearch} from './state/catalog-search.js';
import {catalogSearchView} from './views/catalog-search.js';
import {skillChoices} from './state/skill-choices.js';
import {openSkillEditor} from './views/skill-editor.js';
import {createEquipmentTransport,unavailableEquipmentTransport} from './adapters/equipment-preset.js';
import {openEquipmentPreset} from './views/equipment-preset.js';
import {catalog} from './presentation/catalog.js';
import {DEFAULT_LOCALE,locales,normalizeLocale,translate} from './presentation/strings.js';
import {STAT_CODES,newWorkspace,current,applyEdit,undo,redo,addProject,addOpenedProject,closeProject,emptyEquipment,parseOfficialId,replaceEquipmentItem,replaceEquipmentAttachment} from './state/workspace.js';
import {COLUMN_IDS,defaultLayout,restoreLayout,tabColumn,moveTab,resizeDivider} from './state/layout.js';
import {analysisSession} from './state/analysis-drafts.js';
import {openAnalysisTool} from './views/analysis-tools.js';
import {openQueryTool} from './views/query-tools.js';
import {openReplayTool} from './views/replay-tool.js';
import {emptyReplayAdapter} from './state/replay-tool.js';
import {createQueryAdapter} from './adapters/query-tools.js';
import {unavailableQueryAdapter} from './state/query-tools.js';
import {appearanceControls} from './views/appearance.js';

const LOCALE_KEY='ro-desktop-locale-v1';
let locale=DEFAULT_LOCALE;
try{locale=normalizeLocale(localStorage.getItem(LOCALE_KEY));}catch{/* Optional browser preferences. */}
const t=(key,params)=>translate(locale,key,params);
const $=id=>document.getElementById(id);
const workspace=newWorkspace();
const analysisSessions=new Map(),searchSessions=new Map();
let nativeHost=null,nativeStatus=null,hostBusy=false,hostMessage='';
const enhancementCache=enhancementPreviews();
const treeCache=new Map();let customSkillRows=[];
function syncHostStatus(status){
  nativeStatus=status;treeCache.clear();enhancementCache.clear();for(const session of searchSessions.values())clearSearch(session);customSkillRows=[];
  if(status?.skillsReady)nativeHost.skills.rows().then(rows=>{customSkillRows=rows;renderPanels();}).catch(()=>{});
  setQueryTransport(status?.catalogReady?nativeHost.query:null);
  setReplayAdapter(status?.replayReady?nativeHost.replay:null);
  setEquipmentTransport(status?.equipmentReady?nativeHost.equipment:null);
}
export async function setNativeHost(host){
  nativeHost=host;
  try{syncHostStatus(await host.status());}
  catch(error){hostMessage=error.message;nativeStatus=null;}
  renderAll();
}
async function nativeOperation(action){
  if(hostBusy||!nativeHost)return;
  hostBusy=true;hostMessage='';$('workspace').inert=true;$('projects').inert=true;renderToolbar();renderStatus();
  try{await action();}
  catch(error){hostMessage=error.message??String(error);}
  finally{hostBusy=false;$('workspace').inert=false;$('projects').inert=false;renderAll();}
}
function selectCatalog(){return nativeOperation(async()=>{
  const status=await nativeHost.selectCatalog();
  if(status){syncHostStatus(status);hostMessage=t(status.legacyCatalogReady?'native.catalogReady':'native.catalogReadOnly');}
});}
function diagnoseNativeProject(){return nativeOperation(async()=>{
 const result=await nativeHost.diagnoseProject();if(!result)return;
 const dialog=element('dialog',{class:'analysis-dialog','aria-label':t('native.diagnose')});
 dialog.addEventListener('close',()=>{dialog.remove();nativeHost.closeProject(result.id).catch(()=>{});},{once:true});
 const rows=result.blockers??[],corrections=result.migrationCorrections??result.corrections??[];
 dialog.append(element('header',{class:'analysis-head'},[element('h2',{text:t('native.diagnose')}),button(t('tool.close'),()=>dialog.close())]),
  element('div',{class:'analysis-body'},[element('p',{class:'notice',text:t('native.diagnosticReadOnly',{count:rows.length})}),
   element('div',{class:'analysis-table-wrap'},[element('table',{class:'analysis-table'},[
    element('thead',{},[element('tr',{},['native.field','native.category','native.candidates','native.reason'].map(key=>element('th',{text:t(key)})))]),
    element('tbody',{},rows.map(row=>element('tr',{},[row.field,t('native.category.'+row.category)==='native.category.'+row.category?row.category:t('native.category.'+row.category),(row.candidates??[]).join(', '),row.detail].map(value=>element('td',{text:String(value??'')})))))
   ])]),...(corrections.length?[element('h3',{text:t('native.corrections')}),element('div',{class:'analysis-table-wrap'},[element('table',{class:'analysis-table'},[
    element('thead',{},[element('tr',{},['native.field','native.from','native.to','native.reason'].map(key=>element('th',{text:t(key)})))]),
    element('tbody',{},corrections.map(row=>element('tr',{},[row.field,row.from,row.to,migrationReasonLabel(t,row.reason)].map(value=>element('td',{text:String(value??'')})))))
   ])])]:[])]));
 document.body.append(dialog);dialog.showModal();
});}
function openNativeProject(){return nativeOperation(async()=>{
  const result=await nativeHost.openProject();
  if(result){
    try{const project=addOpenedProject(workspace,result.draft,result.name,result.id);setNativeSnapshot(project,result);hostMessage=t(result.requiresReview?'native.openedReview':result.playerConfigured===false?'native.openedBlank':'native.opened');}
    catch(error){await nativeHost.closeProject(result.id);throw error;}
  }
});}
function saveNativeProject(){return nativeOperation(async()=>{
  const project=current(workspace),draft=structuredClone(project.draft);
  const result=await nativeHost.saveProject(project.nativeId??null,draft);
  if(!result)return;
  if(!workspace.projects.includes(project)){await nativeHost.closeProject(result.id);return;}
  const previousId=project.nativeId, unchanged=JSON.stringify(draft)===JSON.stringify(project.draft);
  setNativeSnapshot(project,result,{keepDraft:!unchanged});
  if(previousId&&previousId!==result.id)await nativeHost.closeProject(previousId);
  hostMessage=unchanged?t(result.requiresReview?'native.savedReview':'native.saved'):t('native.savedSnapshot');
});}
function duplicateCurrent(){
  const source=current(workspace);
  if(!source.nativeId){addProject(workspace,true);renderAll();return;}
  return nativeOperation(async()=>{
    const draft=structuredClone(source.draft);
    const result=await nativeHost.duplicateProject(source.nativeId);
    try{const project=addOpenedProject(workspace,draft,result.name,result.id);setNativeSnapshot(project,result,{draft});}
    catch(error){await nativeHost.closeProject(result.id);throw error;}
  });
}
function closeCurrentProject(project){
  if(workspace.projects.length<=1)return;
  const close=()=>{if(closeProject(workspace,project.id)){analysisSessions.delete(project.id);searchSessions.delete(project.id);enhancementCache.release(project.id);}renderAll();};
  if(!project.nativeId){close();return;}
  return nativeOperation(async()=>{await nativeHost.closeProject(project.nativeId);close();});
}
let queryAdapter=unavailableQueryAdapter,replayAdapter=emptyReplayAdapter,equipmentAdapter=unavailableEquipmentTransport;
// Native desktop composition supplies the real Core transport; static preview leaves it absent.
export function setQueryTransport(transport){queryAdapter=transport?createQueryAdapter(transport):unavailableQueryAdapter;}
export function setReplayAdapter(adapter){replayAdapter=adapter??emptyReplayAdapter;}
export function setEquipmentTransport(transport){equipmentAdapter=transport?createEquipmentTransport(transport):unavailableEquipmentTransport;renderPanels();}
function openPreset(mode,slot){openEquipmentPreset(mode,{project:current(workspace),slot,element,t,button,adapter:equipmentAdapter,isActive:project=>current(workspace)===project,onChanged:()=>{hostMessage='';renderAll();}});}
function openTool(kind){const project=current(workspace);openAnalysisTool(kind,workspace,project,analysisSession(analysisSessions,project),{element,t,button});}
const LAYOUT_KEY='ro-desktop-layout-v1';
let layout=defaultLayout();
try{layout=restoreLayout(JSON.parse(localStorage.getItem(LAYOUT_KEY)));}catch{/* Preview also works if storage is unavailable. */}
const persistLayout=()=>{try{localStorage.setItem(LAYOUT_KEY,JSON.stringify({version:1,...layout}));}catch{/* Layout preferences only; no project data. */}};
const resultTabs=new Set(['current_effect','set_effect','total_effect','damage','defense']);
const scrollByTab=new Map();
let draggedTab=null;
let selectedSlot=10;
const expanded=new Set([10]);

function element(tag,props={},children=[]) {
  const node=document.createElement(tag);
  for(const [key,val] of Object.entries(props)) {
    if(key==='text') node.textContent=val;
    else if(key==='class') node.className=val;
    else if(key.startsWith('on')) node.addEventListener(key.slice(2),val);
    else if(key==='value') node.value=val;
    else if(key==='checked'||key==='disabled'||key==='open') node[key]=val;
    else node.setAttribute(key,val);
  }
  node.append(...children);
  return node;
}
const button=(label,action,disabled=false)=>element('button',{type:'button',text:label,onclick:action,disabled});
const title=key=>element('h2',{text:t(key)});
const heading=key=>element('h3',{text:t(key)});
function commit(edit,rerender=false) {
  if(applyEdit(current(workspace),edit)) {
    hostMessage='';
    if(rerender) renderPanels();
    renderToolbar();renderProjects();renderStatus();
  }
}
function numberField(label,value,onChange,min=0,max=999999999) {
  return element('label',{class:'field'},[
    element('span',{text:label}),
    element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{
      const x=e.target; if(x.validity.valid) onChange(x.value===''?null:Number(x.value));
    }})
  ]);
}
function idField(label,value,onChange) {
  return element('label',{class:'field'},[
    element('span',{text:label}),
    element('input',{type:'text',inputmode:'numeric',value:value??'',oninput:e=>e.target.setCustomValidity(''),onchange:e=>{
      try{onChange(parseOfficialId(e.target.value));}catch{e.target.setCustomValidity(t('invalidOfficialId')); e.target.reportValidity();}
    }})
  ]);
}
function check(label,checked,change,disabled=false){
  return element('label',{class:'check'},[element('input',{type:'checkbox',checked,disabled,onchange:e=>change(e.target.checked)}),document.createTextNode(label)]);
}
function notice(){
  return element('div',{class:'notice'},[element('strong',{text:t('pending')}),document.createTextNode(t('pendingDetail'))]);
}
function toolsMenu(){
  const menu=element('details',{class:'tools-menu'}),open=callback=>{menu.open=false;callback();};
  menu.inert=hostBusy;
  const entries=[
    ['skills.title',()=>openSkillEditor({element,t,button,adapter:nativeStatus?.skillsReady?nativeHost.skills:null,onChanged:()=>nativeHost.skills.rows().then(rows=>{customSkillRows=rows;renderPanels();}).catch(()=>{})})],
    ['replay.title',()=>openReplayTool({element,t,button,adapter:replayAdapter})],
    ...['enchant','lapine','reform','rune'].map(kind=>['q.'+kind,()=>openQueryTool(kind,{element,t,button,adapter:queryAdapter})]),
    ['tool.compare',()=>openTool('tool.compare')],
    ['tool.rotation',()=>openTool('tool.rotation')]
  ];
  menu.append(element('summary',{text:t('toolsMenu')}),element('div',{class:'tools-menu-list'},entries.map(([key,callback])=>button(t(key),()=>open(callback)))));
  return menu;
}
function renderToolbar(){
  const p=current(workspace);
  $('toolbar').replaceChildren(element('span',{class:'brand',text:t('title')}),
    button(t('new'),()=>{addProject(workspace);renderAll();},hostBusy),
    button(t('duplicate'),duplicateCurrent,hostBusy),
    button(t('undo'),()=>{if(undo(p)){hostMessage='';renderAll();}},!p.past.length||hostBusy),
    button(t('redo'),()=>{if(redo(p)){hostMessage='';renderAll();}},!p.future.length||hostBusy),
    button(t('open'),openNativeProject,!nativeStatus||hostBusy),
    ...(nativeHost?[button(t('native.diagnose'),diagnoseNativeProject,!nativeStatus?.legacyCatalogReady||hostBusy)]:[]),button(t('save'),saveNativeProject,!nativeStatus||hostBusy),
    ...(nativeHost?[button(t('native.catalog'),selectCatalog,hostBusy)]:[]),
    toolsMenu(),
    button(t('tool.compare'),()=>openTool('tool.compare'),hostBusy),
    button(t('tool.rotation'),()=>openTool('tool.rotation'),hostBusy),
    element('div',{class:'toolbar-end'},[
      element('span',{class:'badge',text:t(nativeStatus?'native.desktop':'preview')}),
      ...appearanceControls(element,t,button,renderToolbar),
      languageControl(),
      button(t('resetLayout'),()=>{layout=defaultLayout();persistLayout();resize();renderPanels();})
    ]));
}
function languageControl(){
  const select=element('select',{'aria-label':t('language'),onchange:e=>{locale=normalizeLocale(e.target.value);try{localStorage.setItem(LOCALE_KEY,locale);}catch{/* Optional browser preferences. */}renderAll();}},Object.entries(locales).map(([id,spec])=>element('option',{value:id,text:spec.name})));
  select.value=locale;return select;
}
function renderProjects(){
  $('projects').replaceChildren(...workspace.projects.map(p=>element('div',{class:'project'+(p.id===workspace.active?' active':'')},[
    button(t('projectLabel',{name:p.name}),()=>{workspace.active=p.id;hostMessage='';renderAll();}),
    element('button',{type:'button',class:'close',text:'×','aria-label':t('closeProjectLabel',{name:p.name}),disabled:workspace.projects.length<=1||hostBusy,onclick:()=>closeCurrentProject(p)})
  ])));
}
function character(){
  const d=current(workspace).draft;
  const statGroup=(codes)=>element('div',{class:'stats'},codes.map(code=>element('label',{class:'stat'},[
    element('span',{text:code}),element('input',{type:'number',min:0,max:999,step:1,value:d.stats[code],onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')commit(x=>x.stats[code]=Number(e.target.value));}}),
    element('output',{text:'—',title:t('total')})
  ])));
  const jobs=element('select',{'aria-label':t('job'),onchange:e=>commit(x=>x.jobId=Number(e.target.value),true)},catalog.jobs.map(id=>element('option',{value:id,text:id?t('job.'+id):t('selectJob')})));
  jobs.value=String(d.jobId);
  return [title('character'),element('label',{class:'field'},[element('span',{text:t('job')}),jobs]),
    element('div',{class:'grid2'},[numberField(t('baseLevel'),d.baseLevel,v=>commit(x=>x.baseLevel=v),1,999),numberField(t('jobLevel'),d.jobLevel,v=>commit(x=>x.jobLevel=v),1,999)]),
    check(t('includeJobBonus'),d.includeJobBonus,v=>commit(x=>x.includeJobBonus=v)),heading('basicStats'),statGroup(STAT_CODES.slice(0,6)),
    heading('traitStats'),statGroup(STAT_CODES.slice(6)),heading('pools'),
    element('div',{class:'grid2'},[numberField('MHP',d.mhp,v=>commit(x=>x.mhp=v)),numberField('MSP',d.msp,v=>commit(x=>x.msp=v))]),
    ...['hpPercent','spPercent'].map(key=>element('label',{class:'row'},[
      element('span',{text:key==='hpPercent'?'HP':'SP'}),
      element('input',{type:'range',min:0,max:100,value:d[key],oninput:e=>e.target.nextElementSibling.value=e.target.value+'%',onchange:e=>commit(x=>x[key]=Number(e.target.value))}),
      element('output',{text:d[key]+'%'})
    ])),element('p',{class:'muted',text:t('inputOnly')})];
}
function equipment(){
  const project=current(workspace),d=project.draft;
  const patch=(id,update,rerender=false)=>commit(x=>{x.equipment[id]??=emptyEquipment();update(x.equipment[id]);},rerender);
  const result=[title('equipment'),...preservationSummary(project,{element,t,button})];
  for(const group of new Set(catalog.slots.map(s=>s.group))){
    result.push(heading(group+'_group'));
    for(const {id,group:slotGroup} of catalog.slots.filter(s=>s.group===group)){
      const piece=d.equipment[id]??emptyEquipment(),occupied=occupiedSlot(project,id,enhancementCache);
      const openSlotEnchantSearch=()=>{
        selectedSlot=id;const session=searchSession(searchSessions,project);session.kind='enchant';session.slotOnly=true;
        clearSearch(session);const column=tabColumn(layout,'search');layout.active[column]='search';persistLayout();renderPanel(column);
      };
      const independent=()=>activeSlotEnchantView(project,id,{element,t,button,onSearch:openSlotEnchantSearch,onRemove:socket=>commit(x=>{x.slotEnchants=(x.slotEnchants??[]).filter(row=>row.slot!==id||row.socket!==socket);},true)});

      const detail=element('details',{class:'card'+(selectedSlot===id?' selected':''),open:expanded.has(id),ontoggle:e=>{
        if(e.target.open)expanded.add(id);else expanded.delete(id);
      }},[element('summary',{},[element('span',{text:t('slot.'+id)}),element('small',{text:occupied?t('native.occupiedBadge',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId}):piece.itemId?'#'+piece.itemId:t('empty')})])]);
      if(occupied&&!piece.itemId){
        detail.append(element('p',{class:'notice',text:t('native.occupiedDetail',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId})}),...slotPreservationView(project,id,{element,t}),...independent());
        result.push(detail);
        continue;
      }
      if(occupied)detail.append(element('p',{class:'notice',text:t('native.occupiedConflict',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId})}));
      detail.querySelector('summary').addEventListener('click',()=>{selectedSlot=id;const session=searchSession(searchSessions,project);session.kind=searchKindForSlot(id);session.slotOnly=false;clearSearch(session);const column=tabColumn(layout,'search');layout.active[column]='search';persistLayout();renderPanel(column);});
      const grade=element('select',{'aria-label':t('grade'),onchange:e=>patch(id,x=>x.grade=Number(e.target.value),true)},['N','D','C','B','A'].map((name,i)=>element('option',{value:i,text:name})));
      grade.value=String(piece.grade);
      detail.append(element('div',{class:'slot-grid'},[
        idField(t('itemId'),piece.itemId,v=>commit(x=>replaceEquipmentItem(x,id,v),true)),
        numberField(t('refine'),piece.refine,v=>{if(v!==null)patch(id,x=>x.refine=v,true);},0,20),
        element('label',{class:'field'},[element('span',{text:t('grade')}),grade])
      ]));
      const supportsPreset=slotGroup==='equipment'||slotGroup==='shadow'||slotGroup==='costume';
      if(supportsPreset)detail.append(...effectiveEnhancementView(project,id,{element,t,preview:nativeStatus?.equipmentReady?(p,slot)=>enhancementCache.get(p,slot,request=>nativeHost.equipment.preview(request),value=>{
        if(current(workspace)===p&&(value.occupiedSlots.length||p.nativeMetadata?.occupiedSlots?.some(row=>row.hostSlot===slot))){const column=tabColumn(layout,'equipment');if(layout.active[column]==='equipment')renderPanel(column);}
      }):null}));
      if(supportsPreset){
        detail.append(element('div',{class:'attach'},Array.from({length:4},(_,i)=>{
          const kind=piece.enchants[i]!==null?'enchants':'cards';
          const type=element('select',{'aria-label':t('attachmentLabel',{index:i+1})},[element('option',{value:'cards',text:t('card')}),element('option',{value:'enchants',text:t('enchant')})]);
          type.value=kind;
          const field=idField(t('attachmentLabel',{index:i+1}),piece[kind][i],v=>commit(x=>replaceEquipmentAttachment(x,id,i,type.value,v),true));
          type.addEventListener('change',()=>{const value=field.querySelector('input').value;try{const parsed=parseOfficialId(value);commit(x=>replaceEquipmentAttachment(x,id,i,type.value,parsed),true);}catch{/* Invalid input remains a draft field. */}});
          return element('div',{class:'attachment'},[type,field]);
        })));
      }
      detail.append(...slotPreservationView(project,id,{element,t}));
      if(slotGroup==='costume'||slotGroup==='shadow'||d.slotEnchants?.some(row=>row.slot===id))detail.append(...independent());
      const note=element('textarea',{'aria-label':t('preset.note'),rows:2,onchange:e=>patch(id,x=>x.note=e.target.value)});
      note.value=piece.note??'';
      detail.append(element('label',{class:'field'},[element('span',{text:t('preset.note')}),note]),
        element('div',{class:'preset-actions'},[
          ...(supportsPreset?[button(t('preset.import'),()=>openPreset('import',id)),
            button(t('preset.export'),()=>openPreset('export',id),!piece.itemId)]:[]),
          button(t('clear'),()=>commit(x=>delete x.equipment[id],true))
        ]));
      result.push(detail);
    }
  }
  return result;
}
function search(){
 const project=current(workspace),session=searchSession(searchSessions,project);
 return catalogSearchView({element,t,button,project,slot:selectedSlot,session,ready:!!nativeStatus?.catalogReady,
   invoke:request=>nativeHost.search(request),
   onRender:()=>{const column=tabColumn(layout,'search');if(layout.active[column]==='search')renderPanel(column);},
   onChanged:()=>{hostMessage='';renderAll();},
   isCurrent:p=>current(workspace)===p
 });
}
function damageSkillSelector(){
 const project=current(workspace),job=project.draft.jobId;
 if(nativeStatus?.catalogReady&&job&&!treeCache.has(job)){
  treeCache.set(job,{pending:true});
  const record=treeCache.get(job);
  nativeHost.jobTree(job).then(tree=>{if(treeCache.get(job)!==record)return;treeCache.set(job,{tree});renderPanels();}).catch(error=>{if(treeCache.get(job)!==record)return;treeCache.set(job,{error:error.message});renderPanels();});
 }
 const info=treeCache.get(job),rows=skillChoices(info?.tree,project.draft.skills,customSkillRows);
 const selected=(project.draft.attackSkill&&Number.isInteger(project.draft.attackLevel)?JSON.stringify([String(project.draft.attackSkill),project.draft.attackLevel]):undefined);
 const select=element('select',{'aria-label':t('skills.damageSelect'),onchange:e=>{const key=e.target.value;const pair=key?JSON.parse(key):[null,null];commit(draft=>{draft.attackSkill=pair[0];draft.attackLevel=pair[1];});}},[
  element('option',{value:'',text:t('skills.choose')}),
  ...rows.map(row=>element('option',{value:row.key,text:row.name+' #'+row.id+' Lv.'+row.level+' ('+row.sources.map(source=>t('skills.'+source)).join(' / ')+')'})),
  ...(selected&&!rows.some(row=>row.key===selected)?[element('option',{value:selected,text:t('skills.stale')+' '+selected})]:[])
 ]);
 select.value=selected??'';
 return [select,...(info?.error?[element('p',{class:'notice',text:info.error})]:[]),...(info?.tree?.gaps?.length?[element('p',{class:'notice',text:t('skills.treeGaps')})]:[])];
}
function results(key){
  const headings=key==='damage'?['totalDamage','singleDamage','hits','dps']:key==='total_effect'?['ATK','MATK','ASPD','CRI','DEF','MDEF','RES','MRES']:[];
  return [title(key),...(key==='damage'?[...damageSkillSelector(),button(t('tool.rotation'),()=>openTool('tool.rotation'))]:[]),...(headings.length?[element('div',{class:'metrics'},headings.map(k=>element('div',{class:'metric'},[element('span',{text:t(k)}),element('output',{text:'—'})])))]:[]),
    element('div',{class:'empty',text:t('noResult')}),notice()];
}
function moveAndRender(id,column,before=null){
  const selected=tabColumn(layout,id);
  if(!moveTab(layout,id,column,before))return;
  persistLayout();
  renderPanel(selected);
  if(column!==selected)renderPanel(column);
  $(column).querySelector('[data-tab-id="'+id+'"]')?.focus();
}
function tabButton(id,column,key){
  const node=element('button',{type:'button',role:'tab',draggable:'true','data-tab-id':id,
    id:'tab-'+id,'aria-controls':'panel-'+id,'aria-selected':String(id===key),text:t(id),
    title:t('moveTabHint'),onclick:()=>{layout.active[column]=id;persistLayout();renderPanel(column);$(column).querySelector('[data-tab-id="'+id+'"]')?.focus();}});
  node.addEventListener('dragstart',e=>{
    draggedTab=id;e.dataTransfer.effectAllowed='move';
    e.dataTransfer.setData('text/plain',id);
    node.classList.add('dragging');
  });
  node.addEventListener('dragend',()=>{draggedTab=null;clearDropHints();node.classList.remove('dragging');});
  // Keyboard users can move a focused tab to the preceding/following column,
  // or reorder in-place (Ctrl+Shift+Up/Down).
  node.addEventListener('keydown',e=>{
    if(!e.ctrlKey||!e.shiftKey||!e.key.startsWith('Arrow'))return;
    e.preventDefault();
    const i=COLUMN_IDS.indexOf(column),ids=layout.tabs[column],j=ids.indexOf(id);
    if(e.key==='ArrowLeft'&&i>0)moveAndRender(id,COLUMN_IDS[i-1]);
    else if(e.key==='ArrowRight'&&i<COLUMN_IDS.length-1)moveAndRender(id,COLUMN_IDS[i+1]);
    else if(e.key==='ArrowUp'&&j>0)moveAndRender(id,column,ids[j-1]);
    else if(e.key==='ArrowDown'&&j<ids.length-1)moveAndRender(id,column,ids[j+2]??null);
  });
  return node;
}
function clearDropHints(){
  for(const el of document.querySelectorAll('.drop-before,.drop-after,.drop-target'))el.classList.remove('drop-before','drop-after','drop-target');
}
function dropPosition(event,column){
  const target=event.target.closest('[data-tab-id]');
  if(!target)return {before:null,target:null,after:false};
  const id=target.dataset.tabId;
  const rect=target.getBoundingClientRect();
  const after=event.clientX>rect.left+rect.width/2;
  const ids=layout.tabs[column];
  return {before:after?ids[ids.indexOf(id)+1]??null:id,target,after};
}
function renderPanel(column){
  const key=layout.active[column];
  const oldBody=$(column).querySelector('.panel-body');
  if(oldBody?.dataset.tab)scrollByTab.set(oldBody.dataset.tab,oldBody.scrollTop);
  const content=key==='character'?character():key==='equipment'?equipment():key==='search'?search():resultTabs.has(key)?results(key):key?[title(key),notice()]:[element('div',{class:'empty',text:t('emptyColumn')})];
  const bar=element('div',{class:'tabs',role:'tablist','aria-label':t('workspaceTabs')},layout.tabs[column].map(id=>tabButton(id,column,key)));
  if(!key)bar.append(element('span',{class:'empty-tab-hint',text:t('dropTabHere')}));
  $(column).replaceChildren(bar,element('div',{class:'panel-body',role:'tabpanel','data-tab':key??'',id:key?'panel-'+key:'panel-empty-'+column,...(key?{'aria-labelledby':'tab-'+key}:{})},content));
  $(column).querySelector('.panel-body').scrollTop=scrollByTab.get(key)??0;
}
function renderPanels(){for(const column of COLUMN_IDS)renderPanel(column);}
for(const column of COLUMN_IDS){
  const pane=$(column);
  pane.addEventListener('dragover',e=>{
    if(!draggedTab)return;
    e.preventDefault();e.dataTransfer.dropEffect='move';
    clearDropHints();const {target,after}=dropPosition(e,column);
    if(target)target.classList.add(after?'drop-after':'drop-before');
    else pane.classList.add('drop-target');
  });
  pane.addEventListener('dragleave',e=>{if(!pane.contains(e.relatedTarget))clearDropHints();});
  pane.addEventListener('drop',e=>{
    if(!draggedTab)return;
    e.preventDefault();
    const id=draggedTab;draggedTab=null;clearDropHints();
    moveAndRender(id,column,dropPosition(e,column).before);
  });
}
function renderStatus(){
  const project=current(workspace);
  const n=Object.values(project.draft.equipment).filter(x=>x.itemId!==null).length;
  $('status').replaceChildren(element('span',{text:t('draftStatus',{count:n})}),element('span',{'aria-live':'polite',text:hostMessage||t(project.nativeMetadata?.requiresReview?'native.requiresReview':project.nativeMetadata?.playerConfigured===false?'native.blankSnapshot':nativeStatus&&!nativeStatus.catalogReady?'native.catalogPending':'pending')}));
}
function renderAll(){
  document.documentElement.lang=locale;document.title=t('title');
  $('projects').setAttribute('aria-label',t('projectsLabel'));
  document.querySelector('[data-divider="0"]').setAttribute('aria-label',t('resizeLeft'));
  document.querySelector('[data-divider="1"]').setAttribute('aria-label',t('resizeRight'));
  renderToolbar();renderProjects();renderPanels();renderStatus();
}
function resize(){
  const widths=layout.widths;
  $('workspace').style.gridTemplateColumns=`minmax(230px,${widths[0]}fr) 8px minmax(260px,${widths[1]}fr) 8px minmax(230px,${widths[2]}fr)`;
  for(const splitter of document.querySelectorAll('.splitter')){
    const index=Number(splitter.dataset.divider);
    const actual=COLUMN_IDS.map(column=>$(column).getBoundingClientRect().width);
    splitter.setAttribute('aria-valuenow',String(Math.round(actual.slice(0,index+1).reduce((a,b)=>a+b,0)/actual.reduce((a,b)=>a+b,0)*100)));
  }
}
function moveDivider(index,delta){
  const widths=COLUMN_IDS.map(column=>$(column).getBoundingClientRect().width);
  const next=resizeDivider(widths,index,delta);
  if(next){layout.widths=next;resize();}
}
for(const splitter of document.querySelectorAll('.splitter')){
  const index=Number(splitter.dataset.divider);
  let previous=null;
  splitter.addEventListener('pointerdown',e=>{
    if(e.button!==0)return;
    previous=e.clientX;splitter.setPointerCapture(e.pointerId);
  });
  splitter.addEventListener('pointermove',e=>{if(previous!==null){moveDivider(index,e.clientX-previous);previous=e.clientX;}});
  for(const event of ['pointerup','pointercancel','lostpointercapture'])splitter.addEventListener(event,()=>{if(previous!==null){previous=null;persistLayout();}});
  splitter.addEventListener('keydown',e=>{if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();moveDivider(index,e.key==='ArrowLeft'?-16:16);persistLayout();}});
}
window.addEventListener('resize',resize);
document.addEventListener('keydown',e=>{
  if(hostBusy||!(e.ctrlKey||e.metaKey)||e.altKey||/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName))return;
  if(e.key.toLowerCase()==='z'){e.preventDefault();if((e.shiftKey?redo:undo)(current(workspace))){hostMessage='';renderAll();}}
});
renderAll();
resize();
