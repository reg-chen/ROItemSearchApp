import {setNativeSnapshot,enhancementPreviews,occupiedSlot,snapshotMatches} from './state/native-project.js';
import {preservationSummary,slotPreservationView,migrationReasonLabel,effectiveEnhancementView,activeSlotEnchantView} from './views/native-project.js';
import {searchSession,searchKindForSlot,clearSearch} from './state/catalog-search.js';
import {workspaceSearchView} from './views/workspace-search.js';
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
let buffRows=null,buffLoading=false;
const characterCache=new Map();let mergeBonuses=false;const triggerCache=new Map();
const enhancementCache=enhancementPreviews();
const enchantSlotCache=new Map();let activeEnchant=null,querySequence=0,queryListenersInstalled=false;
const treeCache=new Map();let customSkillRows=[];
function syncHostStatus(status){
  nativeStatus=status;characterCache.clear();enchantSlotCache.clear();activeEnchant=null;sourceCache.clear();names.clear();monsterNames.clear();runeRows=[];namesEpoch++;treeCache.clear();buffRows=null;triggerCache.clear();enhancementCache.clear();for(const session of searchSessions.values())clearSearch(session);customSkillRows=[];
  if(status?.catalogReady&&nativeHost.runeChoices)nativeHost.runeChoices().then(rows=>{runeRows=rows;}).catch(()=>{});
  if(status?.skillsReady)nativeHost.skills.rows().then(rows=>{customSkillRows=rows;renderPanels();}).catch(()=>{});
  setQueryTransport(status?.catalogReady?nativeHost.query:null);
  setReplayAdapter(status?.replayReady?nativeHost.replay:null);
  setEquipmentTransport(status?.equipmentReady?nativeHost.equipment:null);
}
export async function setNativeHost(host){
  nativeHost=host;installQueryListeners();hostBusy=true;$('workspace').inert=true;$('projects').inert=true;renderToolbar();
  try{hostMessage=t('catalog.loading');renderStatus();const status=await host.status();syncHostStatus(status);hostMessage=status.startupError??'';if(host.newProject){const project=current(workspace),snapshot=await host.newProject();if(snapshot){setNativeSnapshot(project,snapshot);if(snapshot.playerConfigured===false){project.draft.baseLevel=275;project.draft.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))project.draft.stats[stat]=1;}}}}
  catch(error){hostMessage=error.message;nativeStatus=null;}
  finally{hostBusy=false;$('workspace').inert=false;$('projects').inert=false;}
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
  if(status){syncHostStatus(status);hostMessage=status.startupError??t(status.legacyCatalogReady?'native.catalogReady':'native.catalogReadOnly');}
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
function saveNativeProject(as=false){return nativeOperation(async()=>{
  const project=current(workspace),draft=structuredClone(project.draft);
  const result=(!as&&project.nativeCanSave&&project.nativeId&&nativeHost.saveCurrent)?await nativeHost.saveCurrent(project.nativeId,draft):await nativeHost.saveProject(project.nativeId??null,draft);
  if(!result)return;
  if(!workspace.projects.includes(project)){await nativeHost.closeProject(result.id);return;}
  const previousId=project.nativeId, unchanged=JSON.stringify(draft)===JSON.stringify(project.draft);
  setNativeSnapshot(project,result,{keepDraft:!unchanged});
  if(previousId&&previousId!==result.id)await nativeHost.closeProject(previousId);
  hostMessage=unchanged?t(result.requiresReview?'native.savedReview':'native.saved'):t('native.savedSnapshot');
});}
function newNativeProject(){if(!nativeHost?.newProject)return;return nativeOperation(async()=>{const result=await nativeHost.newProject();if(!result)return;const project=addOpenedProject(workspace,result.draft,result.name,result.id);setNativeSnapshot(project,result);if(result.playerConfigured===false){project.draft.baseLevel=275;project.draft.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))project.draft.stats[stat]=1;}});}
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
let selectedSlot=null,selectedSocket=null;
const names=new Map(),monsterNames=new Map(),presetNames=new Map();let namesEpoch=0,nameLoading=false,runeRows=[];
let selectedPreview=null;const sourceCache=new Map();
function itemName(id,placeholder=t('empty')){return id?names.get(String(id))??'#'+id:placeholder;}
function updateNames(){
  if(nameLoading||!nativeStatus?.catalogReady||!nativeHost?.names)return;
  const d=current(workspace).draft,ids=new Set();
  for(const p of Object.values(d.equipment??{})){if(p.itemId)ids.add(String(p.itemId));for(const id of [...(p.cards??[]),...(p.enchants??[])])if(id)ids.add(String(id));}
  for(const row of d.slotEnchants??[])if(row.itemId)ids.add(String(row.itemId));
  for(const p of [d.rune,d.pet])if(p?.itemId)ids.add(String(p.itemId));
  if(d.targetId&&!monsterNames.has(d.targetId)&&nativeHost.monsterNames){const id=d.targetId;monsterNames.set(id,'#'+id);nativeHost.monsterNames([id]).then(rows=>{if(rows?.[id])monsterNames.set(id,rows[id]);const col=tabColumn(layout,'damage');if(layout.active[col]==='damage')renderPanel(col);}).catch(()=>{});}
  const missing=[...ids].filter(id=>!names.has(id));if(!missing.length)return;
  const epoch=namesEpoch;nameLoading=true;nativeHost.names(missing.slice(0,200)).then(rows=>{if(epoch!==namesEpoch)return;for(const id of missing.slice(0,200))names.set(id,rows?.[id]??'#'+id);renderPanel(tabColumn(layout,'equipment'));}).catch(()=>{}).finally(()=>{nameLoading=false;});
}
function focusSearch(slot,kind=searchKindForSlot(slot),socket=null,slotOnly=false){
  selectedSlot=slot;selectedSocket=socket;const project=current(workspace),session=searchSession(searchSessions,project);session.includeOther=!!project.draft.force;session.kind=kind;session.socket=socket??0;session.slotOnly=slotOnly;session.query='';session.selectedKind=null;session.selectedId=kind==='equipment'?project.draft.equipment[slot]?.itemId:kind==='rune'?project.draft.rune?.itemId:kind==='pet'?project.draft.pet?.itemId:kind==='monster'?project.draft.targetId:socket!==null?(project.draft.equipment[slot]?.cards?.[socket]??project.draft.equipment[slot]?.enchants?.[socket]??project.draft.slotEnchants?.find(r=>r.slot===slot&&r.socket===socket)?.itemId):null;session.preferredId=session.selectedId;clearSearch(session);
  const column=tabColumn(layout,'search');layout.active[column]='search';persistLayout();renderPanels();$(column).querySelector('input[type=search]')?.focus();
}
function clearSearchField(){if(selectedSlot===null)return;const session=searchSession(searchSessions,current(workspace));commit(d=>{if(session.kind==='equipment')replaceEquipmentItem(d,selectedSlot,null);else if(['card','enchant','attachment'].includes(session.kind)){replaceEquipmentAttachment(d,selectedSlot,selectedSocket??0,'cards',null);d.slotEnchants=(d.slotEnchants??[]).filter(r=>r.slot!==selectedSlot||r.socket!==(selectedSocket??0));}else if(session.kind==='rune')d.rune=null;else if(session.kind==='pet')d.pet=null;else if(session.kind==='monster')d.targetId=null;},true);}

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
    renderToolbar();renderProjects();renderStatus();updateNames();updateEnchantSlots();updateCharacterProjection();for(const id of ['buff','triggers']){const tab=document.getElementById('tab-'+id);if(tab)tab.textContent=t(id)+' ('+(id==='buff'?current(workspace).draft.selectedBuffs?.length??0:current(workspace).draft.attackSelections?.length??0)+')';}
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
function installQueryListeners(){
 const event=globalThis.__TAURI__?.event;
 if(queryListenersInstalled||!event?.listen)return;
 queryListenersInstalled=true;
 event.listen('ro-query-selection',async e=>{
   const token=e.payload,binding=activeEnchant;
   let succeeded=false,message='';
   try{
     const project=current(workspace);
     if(!binding||binding.token!==token||binding.project!==project||binding.sessionId!==project.nativeId)throw Error(t('q.scopeMismatch'));
     const before=JSON.stringify(project.draft),draft=structuredClone(project.draft);
     const patch=await nativeHost.queryWindow.apply(token,draft);
     if(activeEnchant!==binding||current(workspace)!==project||project.nativeId!==binding.sessionId||JSON.stringify(project.draft)!==before||
        patch.sessionId!==binding.sessionId||patch.slot!==binding.slot||patch.socket!==binding.socket||patch.hostId!==binding.hostId||patch.expectedItemId!==binding.expectedItemId)throw Error(t('q.scopeMismatch'));
     // Native returns a validated draft copy. Preserve one undoable change.
     applyEdit(project,d=>Object.assign(d,structuredClone(patch.draft)));
     binding.expectedItemId=patch.itemId;message=t('q.applied');succeeded=true;hostMessage=message;
     renderAll();
   }catch(error){message=error.message??String(error);hostMessage=message;renderStatus();}
   await nativeHost.queryWindow.finish(token,succeeded,message).catch(()=>{});
 });
 event.listen('ro-query-closed',e=>{if(e.payload==='query-enchant')activeEnchant=null;});
}
function showQueryWindow(kind,scope=null){
 if(!nativeHost?.queryWindow)return openQueryTool(kind,{element,t,button,adapter:queryAdapter});
 const token=String(++querySequence)+'-'+Date.now();
 if(kind==='enchant')activeEnchant=scope?{...scope,token,project:current(workspace)}:null;
 nativeHost.queryWindow.open(kind,token,scope).catch(error=>{if(activeEnchant?.token===token)activeEnchant=null;hostMessage=error.message;renderStatus();});
}
function openSlotEnchant(id,socket){
 const project=current(workspace),piece=project.draft.equipment[id];if(!project.nativeId||!piece?.itemId||!enchantSlotCache.get(piece.itemId)?.includes(socket))return;
 const scope={sessionId:project.nativeId,slot:id,socket,hostId:piece.itemId,expectedItemId:piece.enchants[socket]??project.draft.slotEnchants?.find(r=>r.slot===id&&r.socket===socket)?.itemId??null};
 showQueryWindow('enchant',scope);
}
function updateEnchantSlots(){
 if(!nativeStatus?.catalogReady||!nativeHost?.enchantSlots)return;
 const project=current(workspace),ids=[...new Set(Object.values(project.draft.equipment??{}).map(p=>p.itemId).filter(Boolean))].filter(id=>!enchantSlotCache.has(id));
 if(!ids.length)return;
 for(const id of ids)enchantSlotCache.set(id,null);
 nativeHost.enchantSlots(ids.slice(0,64)).then(rows=>{for(const id of ids)enchantSlotCache.set(id,rows[id]??[]);const col=tabColumn(layout,'equipment');if(layout.active[col]==='equipment')renderPanel(col);}).catch(()=>{for(const id of ids)enchantSlotCache.delete(id);});
}
function toolsMenu(){
  const menu=element('details',{class:'tools-menu'}),open=callback=>{menu.open=false;callback();};
  menu.inert=hostBusy;
  const entries=[
    ['skills.title',()=>openSkillEditor({element,t,button,adapter:nativeStatus?.skillsReady?nativeHost.skills:null,onChanged:()=>nativeHost.skills.rows().then(rows=>{customSkillRows=rows;renderPanels();}).catch(()=>{})})],
    ['replay.title',()=>openReplayTool({element,t,button,adapter:replayAdapter})],
    ...['enchant','lapine','reform','rune'].map(kind=>['q.'+kind,()=>showQueryWindow(kind)]),
    ['tool.compare',()=>openTool('tool.compare')],
    ['tool.rotation',()=>openTool('tool.rotation')]
  ];
  menu.append(element('summary',{text:t('toolsMenu')}),element('div',{class:'tools-menu-list'},entries.map(([key,callback])=>button(t(key),()=>open(callback)))));
  return menu;
}
function menu(label,entries){
  const node=element('details',{class:'tools-menu'});
  node.append(element('summary',{text:label}),element('div',{class:'tools-menu-list'},entries.map(([text,action,disabled])=>button(text,()=>{node.open=false;action();},disabled))));
  node.addEventListener('toggle',()=>{if(node.open)for(const sibling of $('toolbar').querySelectorAll('details[open]'))if(sibling!==node)sibling.open=false;});
  return node;
}
function renderToolbar(){
  const p=current(workspace);
  $('toolbar').replaceChildren(menu(t('workspace.file'),[
    [t('open')+'  Ctrl+O',openNativeProject,!nativeStatus||hostBusy],
    [t('workspace.importRrf')+' · '+t('workspace.notImplemented'),()=>{},true],
    [t('save')+'  Ctrl+S',()=>saveNativeProject(),!nativeStatus||hostBusy],
    [t('workspace.saveAs')+'  Ctrl+Shift+S',()=>saveNativeProject(true),!nativeStatus||hostBusy],
    [t('workspace.exportRoc')+' · '+t('workspace.notImplemented'),()=>{},true],
    [t('workspace.exportPng'),()=>nativeOperation(async()=>{const result=await nativeHost.exportPng(current(workspace).nativeId);if(result!==null)hostMessage=t('native.saved');}),!p.nativeCanSave||!snapshotMatches(p)||!nativeHost],
    [t('native.diagnose'),diagnoseNativeProject,!nativeStatus?.legacyCatalogReady||hostBusy]
  ]),toolsMenu(),menu(t('workspace.settings'),[[t('editSkin'),()=>appearanceControls(element,t,button,renderToolbar)[2].click()],[t('language'),()=>{const box=element('dialog',{class:'skin-editor'});box.append(title('language'),languageControl(),button(t('tool.close'),()=>box.close()));box.addEventListener('close',()=>box.remove(),{once:true});document.body.append(box);box.showModal();}],[t('native.catalog'),selectCatalog,!nativeHost||hostBusy],[t('resetLayout'),()=>{layout=defaultLayout();persistLayout();resize();renderPanels();}]]),
  menu(t('workspace.update'),[[t('workspace.notImplemented'),()=>{},true]]),
  button(t('workspace.damageHistory'),()=>{},true),menu(t('workspace.debug'),[[t('native.diagnose'),diagnoseNativeProject,!nativeStatus?.legacyCatalogReady||hostBusy]]),
  element('div',{class:'toolbar-end'},[
    ...appearanceControls(element,t,button,renderToolbar).slice(0,2),
    button('↶ '+t('undo')+' '+p.past.length,()=>{if(undo(p)){hostMessage='';renderAll();}},!p.past.length||hostBusy),
    button('↷ '+t('redo')+' '+p.future.length,()=>{if(redo(p)){hostMessage='';renderAll();}},!p.future.length||hostBusy)
  ]));
}
function languageControl(){
  const select=element('select',{'aria-label':t('language'),onchange:e=>{locale=normalizeLocale(e.target.value);try{localStorage.setItem(LOCALE_KEY,locale);}catch{/* Optional browser preferences. */}renderAll();}},Object.entries(locales).map(([id,spec])=>element('option',{value:id,text:spec.name})));
  select.value=locale;return select;
}
function renderProjects(){
  $('projects').replaceChildren(element('strong',{text:t('workspace.projects')}),element('div',{class:'project-items'},workspace.projects.map(p=>element('div',{class:'project'+(p.id===workspace.active?' active':'')},[
    button(t('projectLabel',{name:p.name})+(p.nativeDraft&&!snapshotMatches(p)?' *':''),()=>{workspace.active=p.id;hostMessage='';selectedPreview=null;selectedSlot=null;selectedSocket=null;renderAll();}),
    element('button',{type:'button',class:'close',text:'×','aria-label':t('closeProjectLabel',{name:p.name}),disabled:workspace.projects.length<=1||hostBusy,onclick:()=>closeCurrentProject(p)})
  ]))),button('＋',newNativeProject,hostBusy),button(t('workspace.copy'),duplicateCurrent,hostBusy),button(t('resetLayout'),()=>{layout=defaultLayout();persistLayout();resize();renderPanels();}));
}
function skillTreeDialog(){
 const project=current(workspace),job=project.draft.jobId;if(!job||!nativeStatus?.catalogReady)return;
 const dialog=element('dialog',{class:'analysis-dialog skill-tree-dialog','aria-label':t('workspace.skillTable')});
 const body=element('div',{class:'analysis-body skill-tree-body'},[element('p',{text:t('catalog.loading')})]);
 dialog.append(element('header',{class:'analysis-head'},[title('workspace.skillTable'),button(t('tool.close'),()=>dialog.close())]),body);
 dialog.addEventListener('close',()=>dialog.remove(),{once:true});document.body.append(dialog);dialog.showModal();
 nativeHost.jobTree(job).then(tree=>{
   if(!dialog.isConnected||current(workspace)!==project||project.draft.jobId!==job)return;
   const nodes=new Map((tree.nodes??[]).map(row=>[row.code,row]));
   const grouped=new Map();for(const entry of tree.layout??[]){if(!grouped.has(entry.group))grouped.set(entry.group,[]);grouped.get(entry.group).push(entry);}
   if(!grouped.size)grouped.set(0,(tree.nodes??[]).map((row,index)=>({code:row.code,index})));
   const cards=new Map(),levels=()=>new Map((project.draft.skills??[]).map(row=>[row.id,row.level]));
   const refresh=()=>{const learned=levels();for(const [code,card] of cards){const row=nodes.get(code),level=learned.get(row.id)??0;card.classList.toggle('learned',level>0);card.querySelector('output').textContent='Lv '+level+'/'+row.maximum;}};
   const change=(row,delta)=>{if(current(workspace)!==project||project.draft.jobId!==job||!row.id||row.quest)return;const level=(levels().get(row.id)??0)+delta;if(level<0||level>row.maximum)return;commit(d=>{d.skills=(d.skills??[]).filter(v=>v.id!==row.id);if(level)d.skills.push({id:row.id,level});});refresh();};
   function hover(code){for(const card of cards.values())card.querySelector('.skill-prereq').textContent='';if(!code)return;const seen=new Set();const mark=current=>{if(seen.has(current))return;seen.add(current);for(const pre of nodes.get(current)?.requires??[]){const card=cards.get(pre.code);if(card)card.querySelector('.skill-prereq').textContent='+'+pre.level;mark(pre.code);}};mark(code);}
   body.replaceChildren(element('div',{class:'native-inline'},[element('strong',{text:t('job.'+job)}),element('span',{text:t('workspace.skillProfileMode')})]));
   for(const [group,entries] of grouped){
     const grid=element('div',{class:'skill-tree-grid'});
     for(const entry of entries){const row=nodes.get(entry.code);if(!row)continue;
       const card=element('button',{type:'button',class:'skill-tree-card',disabled:!row.id||row.quest,'data-skill-id':row.id??'',title:[row.code,...(row.requires??[]).map(r=>(nodes.get(r.code)?.name??r.code)+' Lv.'+r.level)].join('\n'),onclick:()=>change(row,1),oncontextmenu:e=>{e.preventDefault();change(row,-1);},onmouseenter:()=>hover(row.code),onmouseleave:()=>hover(null)},[element('span',{text:row.name??row.code}),element('output',{text:''}),element('span',{class:'skill-prereq',text:''}),...(row.quest?[element('small',{text:t('workspace.questSkill')})]:[])]);
       card.style.gridColumn=String(entry.index%7+1);card.style.gridRow=String(Math.floor(entry.index/7)+1);grid.append(card);cards.set(row.code,card);
     }
     const stageNames=tree.groups?.[group]??[];body.append(element('h3',{text:stageNames.join(' / ')||t('workspace.otherSkills')}),grid);
   }
   const knownIds=new Set([...nodes.values()].map(x=>x.id).filter(Boolean));
   const learnedOutside=(project.draft.skills??[]).filter(x=>!knownIds.has(x.id));
   if(learnedOutside.length)body.append(element('h3',{text:t('workspace.otherSkills')}),element('div',{class:'skill-tree-grid'},learnedOutside.map(row=>element('div',{class:'skill-tree-card learned'},[element('span',{text:'#'+row.id}),element('output',{text:'Lv '+row.level})]))));
   body.append(element('p',{class:'notice',text:t('workspace.skillPointsBoundary')}),...(tree.gaps?.length?[element('p',{class:'notice',text:t('skills.treeGaps')})]:[]));refresh();
 }).catch(error=>{body.textContent=error.message;});
}
function updateCharacterProjection(){
 const project=current(workspace);if(!nativeStatus?.catalogReady||!nativeHost?.characterStats)return;
 const key=JSON.stringify(project.draft),cached=characterCache.get(project.id);
 if(cached?.key===key)return;
 if(cached?.timer)clearTimeout(cached.timer);
 const entry={key,project,data:null,error:''};characterCache.set(project.id,entry);paintCharacterProjection();
 entry.timer=setTimeout(async()=>{
   if(characterCache.get(project.id)!==entry||JSON.stringify(project.draft)!==key){if(characterCache.get(project.id)===entry)characterCache.delete(project.id);return;}
   try{const data=await nativeHost.characterStats(structuredClone(project.draft));if(characterCache.get(project.id)!==entry||JSON.stringify(project.draft)!==key)return;entry.data=data;}
   catch(error){entry.error=error.message??String(error);}
   if(current(workspace)===project)paintCharacterProjection();
 },60);
}
function paintCharacterProjection(){
 const p=current(workspace),entry=characterCache.get(p.id);
 const currentEntry=entry?.key===JSON.stringify(p.draft)?entry:null,data=currentEntry?.data;
 const show=v=>v==null?'?':(String(v).startsWith('-')?String(v):'+'+v);
 for(const out of document.querySelectorAll('[data-stat-projection]')){
   const row=data?.rows?.find(x=>x.stat===out.dataset.statProjection);
   if(!row){out.textContent='= ?';continue;}
   // Preserve actual native components. Merge is a view-only option; never
   // fabricate total when Core returns null. BigInt only formats revealed sums.
   let left=show(row.job)+' '+show(row.equipment)+' '+show(row.other);
   if(mergeBonuses&&[row.job,row.equipment,row.other].every(v=>v!=null)){
     try{left=show((BigInt(row.job)+BigInt(row.equipment)+BigInt(row.other)).toString());}catch{}
   }
   out.textContent=left+' = '+(row.total??'?');
   out.title=t('workspace.statJob')+': '+(row.job??'?')+'; '+t('workspace.statGear')+': '+(row.equipment??'?')+'; '+t('workspace.statOther')+': '+(row.other??'?')+'; '+t('workspace.statTotal')+': '+(row.total??'?');
 }
 const note=document.getElementById('character-projection-status');if(note){note.textContent=currentEntry?.error??'';if(data)note.textContent=(data.complete?'':t('workspace.statPartial')+' ')+(data.warnings??[]).join(' · ');note.hidden=!note.textContent;}
}
function character(){
 const d=current(workspace).draft;
 const row=(label,input,tail=[])=>element('div',{class:'native-character-row'},[element('label',{text:label}),input,...tail]);
 const numeric=(value,change,min=0,max=999)=>element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}});
 const jobs=element('select',{'aria-label':t('job'),onchange:e=>{const id=Number(e.target.value);commit(x=>{x.jobId=id;if(id&&x.baseLevel===0){x.baseLevel=275;x.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))if(x.stats[stat]===0)x.stats[stat]=1;}},true);}},catalog.jobs.map(id=>element('option',{value:id,text:id?t('job.'+id):t('selectJob')})));
 jobs.value=String(d.jobId);
 const hpVisible=!!d.combatSettings?.hpsp_input_widget;
 const combatFlag=(k,v)=>commit(x=>{x.combatSettings??={};x.combatSettings[k]=v;},true);
 return [title('character'),
    row('BaseLv',numeric(!d.jobId&&d.baseLevel===0?275:d.baseLevel,v=>commit(x=>x.baseLevel=v),0),[element('output',{text:t('workspace.statPoints')})]),
    row('JobLv',numeric(!d.jobId&&d.jobLevel===0?60:d.jobLevel,v=>commit(x=>x.jobLevel=v),0),[element('output',{text:t('workspace.jobLevelInput')})]),
    row('JOB',jobs,[button(t('workspace.skillTable'),skillTreeDialog,!d.jobId||!nativeStatus?.catalogReady),check('HPSP',hpVisible,v=>combatFlag('hpsp_input_widget',v))]),
    element('div',{class:'stat-component-legend',text:t('workspace.statLegend')}),
    ...STAT_CODES.map(code=>row(code,numeric(!d.jobId&&d.stats[code]===0&&STAT_CODES.slice(0,6).includes(code)?1:d.stats[code],v=>commit(x=>x.stats[code]=v)),[element('output',{class:'stat-projection','data-stat-projection':code,text:'= ?'})])),
    element('p',{id:'character-projection-status',class:'muted',hidden:true}),
    ...(hpVisible?[check(t('workspace.logoutHp'),!!d.combatSettings?.use_logout_hpsp,v=>combatFlag('use_logout_hpsp',v)),element('div',{class:'native-inline'},[numberField('MHP',d.mhp,v=>commit(x=>x.mhp=v)),numberField('MSP',d.msp,v=>commit(x=>x.msp=v))]),...['hpPercent','spPercent'].map(key=>element('label',{class:'row'},[element('span',{text:key==='hpPercent'?'HP':'SP'}),element('input',{type:'range',min:0,max:100,value:d[key],oninput:e=>e.target.nextElementSibling.value=e.target.value+'%',onchange:e=>commit(x=>x[key]=Number(e.target.value))}),element('output',{text:d[key]+'%'})]))]:[]),
    element('div',{class:'native-stat-checks'},[check(t('workspace.mergeBonus'),mergeBonuses,v=>{mergeBonuses=v;paintCharacterProjection();}),check(t('includeJobBonus'),d.includeJobBonus,v=>commit(x=>x.includeJobBonus=v))])
 ];
}
function equipment(){
  const project=current(workspace),d=project.draft;
  const patch=(slot,update,rerender=false)=>commit(x=>{x.equipment[slot]??=emptyEquipment();update(x.equipment[slot]);},rerender);
  const savePreset=(slot,piece,name)=>nativeOperation(async()=>{const ok=await nativeHost.equipment.save(slot,structuredClone(piece),{jobId:d.jobId,baseLevel:d.baseLevel},name);if(ok)hostMessage=t('native.saved');});
  const nav=element('select',{'aria-label':t('workspace.quickPart'),onchange:e=>document.getElementById('equip-'+e.target.value)?.scrollIntoView({block:'start'})},[element('option',{value:'',text:t('workspace.quickPart')}),...catalog.slots.map(x=>element('option',{value:x.id,text:t('slot.'+x.id)}))]);
  const result=[element('div',{class:'native-inline equipment-top'},[element('strong',{text:t('workspace.equipmentCard')}),nav]),...preservationSummary(project,{element,t,button})];
  const nameBox=(label,id,action,active=false,disabled=false)=>element('button',{type:'button',class:'name-field'+(active?' active':'')+(!id?' empty-field':''),text:itemName(id,label),title:id?itemName(id,label)+' #'+id:label,onclick:action,disabled});
  for(const {id,group} of catalog.slots){
    const supportsPreset=['equipment','shadow','costume'].includes(group),piece=d.equipment[id]??emptyEquipment(),occupied=occupiedSlot(project,id,enhancementCache);
    const section=element('section',{class:'equipment-row',id:'equip-'+id},[element('div',{class:'equipment-row-title'},[element('strong',{text:t('slot.'+id)}),...(occupied?[element('small',{text:t('native.occupiedBadge',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId})})]:[])])]);
    const independent=()=>activeSlotEnchantView(project,id,{element,t,button,onSearch:()=>focusSearch(id,'enchant',0,true),onRemove:socket=>commit(x=>{x.slotEnchants=(x.slotEnchants??[]).filter(row=>row.slot!==id||row.socket!==socket);},true)});
    if(occupied&&!piece.itemId){section.append(...slotPreservationView(project,id,{element,t}),...independent());result.push(section);continue;}
    if(supportsPreset){
      const key=project.id+':'+id,preset=element('input',{placeholder:t('workspace.presetName'),value:presetNames.get(key)??'',oninput:e=>presetNames.set(key,e.target.value)});
      section.append(element('div',{class:'native-inline preset-strip'},[preset,button(t('save'),()=>savePreset(id,piece,preset.value),!piece.itemId||!nativeStatus?.equipmentReady),button(t('workspace.loadEquipment'),()=>openPreset('import',id),!nativeStatus?.equipmentReady)]));
      const refine=element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:piece.refine,'aria-label':t('refine'),onchange:e=>{if(e.target.validity.valid)patch(id,x=>x.refine=Number(e.target.value),true);}});
      const grade=element('select',{class:'short-grade','aria-label':t('grade'),onchange:e=>patch(id,x=>x.grade=Number(e.target.value),true)},['N','D','C','B','A'].map((name,i)=>element('option',{value:i,text:name})));grade.value=String(piece.grade);
      section.append(element('div',{class:'native-inline'},[nameBox(t('workspace.equipmentName'),piece.itemId,()=>focusSearch(id),selectedSlot===id&&selectedSocket===null),button(t('clear'),()=>commit(x=>replaceEquipmentItem(x,id,null),true)),refine,grade]));
      for(let i=0;i<4;i++){
        const independentId=d.slotEnchants?.find(r=>r.slot===id&&r.socket===i)?.itemId,selected=piece.cards[i]??piece.enchants[i]??independentId;
        section.append(element('div',{class:'native-inline'},[nameBox(t('workspace.cardName',{index:i+1}),selected,()=>focusSearch(id,'attachment',i),selectedSlot===id&&selectedSocket===i),...(piece.itemId&&enchantSlotCache.get(piece.itemId)?.includes(i)?[button(t('enchant'),()=>openSlotEnchant(id,i),!!piece.cards[i])]:[]),button(t('clear'),()=>commit(x=>{replaceEquipmentAttachment(x,id,i,'cards',null);x.slotEnchants=(x.slotEnchants??[]).filter(r=>r.slot!==id||r.socket!==i);},true))]));
      }
      const note=element('textarea',{'aria-label':t('preset.note'),rows:1,placeholder:t('workspace.option'),onchange:e=>patch(id,x=>x.note=e.target.value)});note.value=piece.note??'';
      section.append(element('div',{class:'native-inline'},[note,button(t('clear'),()=>patch(id,x=>x.note='',true))]));
      section.append(...effectiveEnhancementView(project,id,{element,t,preview:nativeStatus?.equipmentReady?(p,slot)=>enhancementCache.get(p,slot,request=>nativeHost.equipment.preview(request),value=>{
        if(current(workspace)===p&&(value.occupiedSlots.length||p.nativeMetadata?.occupiedSlots?.some(row=>row.hostSlot===slot))){const col=tabColumn(layout,'equipment');if(layout.active[col]==='equipment')renderPanel(col);}
      }):null}),...slotPreservationView(project,id,{element,t}));
    }else if(group==='rune'||group==='pet'){
      const value=group==='rune'?d.rune:d.pet;
      section.append(element('div',{class:'native-inline'},[nameBox(t('workspace.'+group+'Name'),value?.itemId,()=>focusSearch(id,group),selectedSlot===id),button(t('clear'),()=>commit(x=>x[group]=null,true))]));
      if(value){const controls=group==='rune'?[['refine',0,20],['groups',0,runeRows.find(r=>r.itemId===value.itemId)?.maxGroups??6]]:[['intimacy',0,4]];section.append(element('div',{class:'native-inline'},controls.map(([key,min,max])=>numberField(t('workspace.'+key),value[key],v=>{if(v!==null)commit(x=>x[group][key]=v);},min,max))));}
    }else if(group==='skill')section.append(button(t('workspace.skillTable'),skillTreeDialog,!d.jobId||!nativeStatus?.catalogReady));
    if(occupied) section.append(element('p',{class:'notice',text:t('native.occupiedConflict',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId})}));
    result.push(section);
  }
  return result;
}
function search(){
 const project=current(workspace),session=searchSession(searchSessions,project);
 return workspaceSearchView({element,t,button,project,slot:selectedSlot,session,ready:!!nativeStatus?.catalogReady,active:selectedSlot!==null,
   invoke:request=>nativeHost.choices(request),loadSource:id=>nativeHost.itemSources([id]),clearField:clearSearchField,
   onSelected:row=>{if(row){selectedPreview=row;if(session.kind==='monster')monsterNames.set(row.id,row.name);else names.set(row.id,row.name);refreshSourceView();}},
   onForce:v=>commit(d=>d.force=v),onChanged:()=>{hostMessage='';renderAll();},isCurrent:p=>current(workspace)===p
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
function buffs(){
 const project=current(workspace),d=project.draft,body=element('div',{class:'workspace-choice-list'}),filter=element('input',{type:'search',placeholder:t('workspace.buffSearch'),'aria-label':t('workspace.buffSearch')});
 function fill(){const query=filter.value.trim().toLocaleLowerCase();body.replaceChildren(...(buffRows??[]).filter(row=>(row.label+' '+row.category).toLocaleLowerCase().includes(query)).map(row=>{
   const id=String(row.id),checked=(project.draft.selectedBuffs??[]).includes(id);
   return check((row.category??'')+' '+row.label,checked,on=>{commit(x=>{const exclusive=new Set(row.exclusiveGroups??[]);x.selectedBuffs=(x.selectedBuffs??[]).filter(v=>v!==id&&(!on||!(buffRows.find(r=>String(r.id)===v)?.exclusiveGroups??[]).some(g=>exclusive.has(g))));if(on)x.selectedBuffs.push(id);});fill();},false);
 }));}
 filter.addEventListener('input',fill);
 if(buffRows===null&&!buffLoading&&nativeStatus?.catalogReady&&nativeHost?.buffs){buffLoading=true;nativeHost.buffs().then(rows=>{buffRows=rows;fill();}).catch(error=>{body.textContent=error.message;}).finally(()=>{buffLoading=false;});}
 fill();
 return [filter,element('p',{class:'muted',text:t('workspace.buffPreview')}),body];
}
function triggerView(){
 const p=current(workspace),d=p.draft,key=JSON.stringify(d.equipment),filter=element('input',{type:'search',placeholder:t('workspace.triggerSearch')}),body=element('div',{class:'workspace-choice-list'});
 let record=triggerCache.get(p.id);
 const equal=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
 function fill(){const needle=filter.value.toLocaleLowerCase();if(!record?.rows){body.textContent=record?.error??t('catalog.loading');return;}body.replaceChildren(...record.rows.filter(row=>(row.display.label+' '+row.display.attackLabel+' '+row.display.description).toLocaleLowerCase().includes(needle)).map(row=>{
   const selected=(p.draft.attackSelections??[]).some(v=>equal(v,row.selection));
   const label=[t('slot.'+row.selection.slot),row.display.label,row.display.attackLabel,row.display.description].filter(Boolean).join(' · ');
   return check(label,selected,on=>commit(x=>{x.attackSelections=(x.attackSelections??[]).filter(v=>!equal(v,row.selection));if(on)x.attackSelections.push(row.selection);}));
 }));}
 filter.addEventListener('input',fill);
 if(record?.key!==key&&nativeStatus?.catalogReady&&nativeHost?.triggers){record={key};triggerCache.set(p.id,record);const expected=record;nativeHost.triggers(d).then(rows=>{if(triggerCache.get(p.id)!==expected)return;expected.rows=rows;fill();}).catch(error=>{expected.error=error.message;fill();});}
 fill();return [filter,element('p',{class:'muted',text:t('workspace.triggerPreview')}),body];
}
function functionsView(){
 const d=current(workspace).draft,piece=d.equipment[selectedSlot??10]??emptyEquipment();
 const textarea=element('textarea',{class:'native-textbox workspace-function-input',rows:12,placeholder:t('workspace.option'),'aria-label':t('workspace.option'),onchange:e=>commit(x=>{x.equipment[selectedSlot??10]??=emptyEquipment();x.equipment[selectedSlot??10].note=e.target.value;})});
 textarea.value=piece.note??'';
 return [element('div',{class:'native-inline'},[element('strong',{text:t('slot.'+(selectedSlot??10))}),button(t('clear'),()=>{commit(x=>{x.equipment[selectedSlot??10]??=emptyEquipment();x.equipment[selectedSlot??10].note='';},true);})]),element('label',{class:'field'},[element('span',{text:t('workspace.option')}),textarea]),element('p',{class:'muted',text:t('workspace.functionBoundary')})];
}
const targetCodes={size:['small','medium','large'],element:['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'],race:['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'],class:['normal','boss']};
function combatPatch(key,value,monster=false){
 commit(x=>{x.combatSettings??={};if(monster){x.combatSettings.monster??={};x.combatSettings.monster[key]=value;}else x.combatSettings[key]=value;});
}
function targetControls(){
 const d=current(workspace).draft,combat=d.combatSettings??{},monster=combat.monster??{},control=(key,list,monsterField=true)=>{const select=element('select',{'aria-label':t('workspace.'+key),onchange:e=>combatPatch(key,Number(e.target.value),monsterField)},list.map((name,id)=>element('option',{value:id,text:t('target.'+name)})));select.value=String((monsterField?monster[key]:combat[key])??combat[key]??0);return element('label',{class:'field'},[element('span',{text:t('workspace.'+key)}),select]);};
 return [element('div',{class:'native-inline target-controls'},[control('size',targetCodes.size),control('element',targetCodes.element),numberField(t('workspace.elementLevel'),monster.element_lv??combat.element_lv??1,v=>{if(v!==null)combatPatch('element_lv',v,true);},1,4),control('race',targetCodes.race),control('class',targetCodes.class)]),
 element('div',{class:'target-stats'},['defc','def','mdefc','mdef','res','mres','luk'].map(key=>numberField(t('workspace.'+key),monster[key]??combat[key]??0,v=>{if(v!==null)combatPatch(key,v,true);})))];
}
function results(key){
 const d=current(workspace).draft,controls=[];
 if(key==='damage'||key==='defense'){
   if(key==='damage'){
     controls.push(element('div',{class:'native-inline'},[...damageSkillSelector(),numberField(t('workspace.skillLevel'),d.attackLevel,v=>{if(v!==null)commit(x=>x.attackLevel=v);},1,65535)]));
     const attack=element('select',{'aria-label':t('workspace.attackElement'),onchange:e=>combatPatch('attack_element',Number(e.target.value))},targetCodes.element.map((name,id)=>element('option',{value:id,text:t('target.'+name)})));attack.value=String(d.combatSettings?.attack_element??0);
     const formula=element('input',{placeholder:t('workspace.selectOverride'),value:d.formulaOverride??'',onchange:e=>commit(x=>x.formulaOverride=e.target.value||null)});
     controls.push(element('div',{class:'native-inline'},[element('label',{class:'field'},[element('span',{text:t('workspace.attackElement')}),attack]),element('label',{class:'field'},[element('span',{text:t('workspace.selectOverride')}),formula])]));
     controls.push(element('div',{class:'native-inline'},[button(t('tool.compare'),()=>openTool('tool.compare')),button(t('tool.rotation'),()=>openTool('tool.rotation')),button(t('skills.title'),()=>openSkillEditor({element,t,button,adapter:nativeStatus?.skillsReady?nativeHost.skills:null,onChanged:()=>nativeHost.skills.rows().then(rows=>{customSkillRows=rows;renderPanels();}).catch(()=>{})}))]));
   }
   controls.push(element('div',{class:'native-inline'},[button(t('workspace.monsterSearch'),()=>focusSearch(selectedSlot??10,'monster')),element('span',{text:d.targetId?(monsterNames.get(d.targetId)??'#'+d.targetId):t('workspace.noMonster')})]),...targetControls());
   return [...controls,element('div',{class:'native-textbox results-text',text:t('workspace.notImplemented')})];
 }
 if(key==='total_effect'){
   const rows=Object.entries(d.equipment).filter(([,p])=>p.itemId).map(([slot,p])=>t('slot.'+slot)+'  '+itemName(p.itemId)+'  +'+p.refine+' '+['N','D','C','B','A'][p.grade]+'\n'+[...p.cards,...p.enchants].filter(Boolean).map(id=>'  '+itemName(id)).join('\n'));
   return [element('div',{class:'native-textbox results-text',id:'source-total-effect',text:rows.length?t('workspace.sourceSummary')+'\n'+rows.join('\n')+'\n\n'+t('workspace.aggregationPending'):''})];
 }
 return [element('div',{class:'native-textbox results-text',id:'source-'+key,text:''})];
}
function projectSourceIds(project){
 const ids=[];
 for(const piece of Object.values(project.draft.equipment??{}))if(piece.itemId){
  ids.push(piece.itemId,...piece.cards.filter(Boolean),...piece.enchants.filter(Boolean));
 }
 for(const row of project.draft.slotEnchants??[])ids.push(row.itemId);
 return [...new Set(ids.map(String))];
}
function sourceReport(ids,callback){
 if(!ids.length){callback({items:[],sets:[]});return;}
 if(!nativeStatus?.catalogReady||!nativeHost?.itemSources)return;
 const key=JSON.stringify(ids.slice().sort()),old=sourceCache.get(key);
 if(old?.data){callback(old.data);return;}
 if(!old){
   const record={data:null};sourceCache.set(key,record);
   record.promise=nativeHost.itemSources(ids.slice(0,64)).then(data=>{if(ids.length>64)data={...data,truncated:true};record.data=data;if(sourceCache.size>40)sourceCache.delete(sourceCache.keys().next().value);return data;}).catch(error=>{sourceCache.delete(key);throw error;});
 }
 sourceCache.get(key)?.promise.then(callback).catch(()=>{});
}
function setText(set){return '#'+set.id+'  '+set.members.map(m=>(m.present?'✓ ':'○ ')+(m.name??'#'+m.id)).join(' + ')+'\n'+(set.sourceComplete?'':t('workspace.sourceMissing')+'\n')+set.rawProgram.join('\n');}
function refreshSourceView(){
 const row=selectedPreview,project=current(workspace);
 const selected=document.getElementById('source-current_effect'),raw=document.getElementById('raw-item'),setList=document.getElementById('selected-set-list'),sets=document.getElementById('source-set_effect'),total=document.getElementById('source-total-effect');
 if(row&&['equipment','card','enchant','unknown'].includes(row.kind??'equipment')&&(selected||raw||setList))sourceReport([row.id],data=>{
   if(selectedPreview?.id!==row.id)return;
   const item=data.items[0];
   if(selected?.isConnected)selected.textContent=item?[item.name??'#'+row.id,t('workspace.sourceOnly'),...item.rawProgram,...(item.programState==='available'?[]:[t('workspace.sourceMissing')])].join('\n'):row.description.join('\n');
   if(raw?.isConnected)raw.textContent=item?.rawProgram.join('\n')??'';
   if(setList?.isConnected)setList.textContent=(data.truncated?t('workspace.sourceTruncated')+'\n':'')+data.sets.map(setText).join('\n\n');
 });
 if(sets||total){const ids=projectSourceIds(project),expected=JSON.stringify(ids);sourceReport(ids,data=>{
   if(current(workspace)!==project||JSON.stringify(projectSourceIds(project))!==expected)return;
   if(sets?.isConnected)sets.textContent=(data.truncated?t('workspace.sourceTruncated')+'\n':'')+(data.sets.length?t('workspace.sourceOnly')+'\n'+data.sets.map(setText).join('\n\n'):'');
   if(total?.isConnected)total.textContent=(data.truncated?t('workspace.sourceTruncated')+'\n':'')+(data.items.length?t('workspace.sourceOnly')+'\n'+data.items.map(item=>(item.name??'#'+item.id)+'\n'+item.rawProgram.join('\n')).join('\n\n')+'\n\n'+t('workspace.aggregationPending'):'');
 });}
}
function castStatus(){
 return element('div',{class:'native-cast'},[element('div',{class:'native-inline'},[element('span',{text:t('workspace.information')}),button(t('workspace.bar'),()=>{},true),button(t('workspace.text'),()=>{},true)]),element('p',{text:'固詠 / 變詠 —'}),element('p',{text:'共通延遲 / 技能冷卻 —'}),element('p',{text:'ASPD —'})]);
}
let showRawEffects=false;
function rawView(){return element('section',{class:'native-effects'},[...(showRawEffects?[element('div',{class:'native-section-label',text:t('workspace.rawEffects')}),element('div',{class:'native-textbox',id:'raw-item',text:t('workspace.notImplemented')}),element('div',{class:'native-textbox',text:t('workspace.notImplemented')})]:[]),element('div',{class:'native-section-label',text:t('workspace.effectParse')})]);}
function resultFilters(){return element('div',{class:'native-result-filters'},[check(t('workspace.hideRaw'),!showRawEffects,v=>{showRawEffects=!v;renderPanel('right');}),check(t('workspace.sources'),true,()=>{},true),check(t('workspace.hidePhysical'),false,()=>{},true),check(t('workspace.hideMagic'),false,()=>{},true),element('span',{text:t('workspace.reduction')+': —'})]);}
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
    id:'tab-'+id,'aria-controls':'panel-'+id,'aria-selected':String(id===key),text:t(id)+(id==='buff'?' ('+(current(workspace).draft.selectedBuffs?.length??0)+')':id==='triggers'?' ('+(current(workspace).draft.attackSelections?.length??0)+')':''),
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
  const content=key==='character'?character():key==='equipment'?equipment():key==='search'?search():key==='buff'?buffs():key==='triggers'?triggerView():key==='function'?functionsView():resultTabs.has(key)?results(key):key?[title(key),notice()]:[element('div',{class:'empty',text:t('emptyColumn')})];
  const bar=element('div',{class:'tabs',role:'tablist','aria-label':t('workspaceTabs')},layout.tabs[column].map(id=>tabButton(id,column,key)));
  if(!key)bar.append(element('span',{class:'empty-tab-hint',text:t('dropTabHere')}));
  $(column).replaceChildren(...(column==='right'?[rawView()]:[]),bar,element('div',{class:'panel-body',role:'tabpanel','data-tab':key??'',id:key?'panel-'+key:'panel-empty-'+column,...(key?{'aria-labelledby':'tab-'+key}:{})},content),...(column==='left'?[castStatus()]:column==='right'?[resultFilters()]:[]));
  $(column).querySelector('.panel-body').scrollTop=scrollByTab.get(key)??0;refreshSourceView();paintCharacterProjection();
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
  $('status').replaceChildren(element('span',{text:t('draftStatus',{count:n})}),element('span',{'aria-live':'polite',text:hostMessage||t(project.nativeMetadata?.requiresReview?'native.requiresReview':project.nativeMetadata?.playerConfigured===false?'native.blankSnapshot':nativeStatus&&!nativeStatus.catalogReady?'native.catalogPending':nativeStatus?.catalogReady?'workspace.dataReady':'pending')}));
}
function renderAll(){
  document.documentElement.lang=locale;document.title=t('title');
  $('projects').setAttribute('aria-label',t('projectsLabel'));
  document.querySelector('[data-divider="0"]').setAttribute('aria-label',t('resizeLeft'));
  document.querySelector('[data-divider="1"]').setAttribute('aria-label',t('resizeRight'));
  renderToolbar();renderProjects();renderPanels();renderStatus();updateNames();updateEnchantSlots();updateCharacterProjection();
}
function resize(){
  const widths=layout.widths;
  $('workspace').style.gridTemplateColumns=`minmax(290px,${widths[0]}fr) 7px minmax(300px,${widths[1]}fr) 7px minmax(300px,${widths[2]}fr)`;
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
  if(hostBusy||!(e.ctrlKey||e.metaKey)||e.altKey)return;
  if(e.key.toLowerCase()==='o'){e.preventDefault();openNativeProject();return;}
  if(e.key.toLowerCase()==='s'){e.preventDefault();saveNativeProject(e.shiftKey);return;}
  if(/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName))return;
  if(e.key.toLowerCase()==='z'){e.preventDefault();if((e.shiftKey?redo:undo)(current(workspace))){hostMessage='';renderAll();}}
});
renderAll();
resize();
