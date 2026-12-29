import {formatSetRequirements} from './presentation/set-list.js';
import {captureEquipmentScroll,restoreEquipmentScroll,updateEquipmentSearchScope} from './presentation/panel-scroll.js';
import {openAboutReport,openDiagnosticReport} from './views/report-tools.js';
import {openPreferences} from './views/preferences.js';
import {monsterScope,monsterScopeMatches,applyMonsterWindowPatch} from './state/monster-window.js';
import {newDamageComparison,readComparison,maximizeComparison,compareDamageReport,compareVisible} from './state/damage-comparison.js';
import {attachEffectTooltip,buffTooltipLines,attackTooltipLines} from './views/effect-tooltip.js';
import {skillTreeScopeMatches} from './presentation/skill-tree.js';
import {damageText,paintCalculation,openCalculationTrace} from './views/calculation.js';
import {castStatusView,paintCastStatus} from './views/cast-status.js';
import {SPECIAL_DAMAGE_KEYS,visibleWeights,skillMetadata,selectDamageSkill,targetValue,setTargetValue,betelgeuseVisible,setBetelgeuse,clearMonster} from './state/damage-inputs.js';
import {openPresetManager,saveNamedPreset,presetNameInput} from './views/preset-manager.js';
import {equipmentBaseline,applyEquipmentPreset} from './state/equipment-preset.js';
import {functionEditorView,createFunctionEditorSession} from './views/function-editor.js';
import {setNativeSnapshot,enhancementPreviews,occupiedSlot,snapshotMatches} from './state/native-project.js';
import {effectiveEnhancementView} from './views/native-project.js';
import {searchSession,searchKindForSlot,clearSearch,applyCatalogSelection} from './state/catalog-search.js';
import {workspaceSearchView} from './views/workspace-search.js';
import {skillChoices,filterSkillChoices} from './state/skill-choices.js';
import {partNavigation} from './views/part-navigation.js';
import {openSkillEditor} from './views/skill-editor.js';
import {catalog} from './presentation/catalog.js';
import {DEFAULT_LOCALE,locales,normalizeLocale,translate} from './presentation/strings.js';
import {STAT_CODES,newWorkspace,current,applyEdit,undo,redo,addProject,duplicateProjectName,addOpenedProject,closeProject,emptyEquipment,parseOfficialId,replaceEquipmentItem,replaceEquipmentAttachment} from './state/workspace.js';
import {COLUMN_IDS,defaultLayout,restoreLayout,tabColumn,moveTab,resizeDivider} from './state/layout.js';
import {analysisSession,analysisSessionIds,comparisonSource} from './state/analysis-drafts.js';
import {openAnalysisTool} from './views/analysis-tools.js';
import {openQueryTool} from './views/query-tools.js';
import {openReplayTool} from './views/replay-tool.js';
import {emptyReplayAdapter} from './state/replay-tool.js';
import {createQueryAdapter} from './adapters/query-tools.js';
import {unavailableQueryAdapter} from './state/query-tools.js';
import {appearanceControls} from './views/appearance.js';
import {filterTotalEffectLines} from './views/total-effect-filter.js';
import {workspaceRequest,restoreWorkspace} from './state/workspace-session.js';
import {bindToolbarMenus} from './state/toolbar-menus.js';
import {TAB_ICONS,addWorkspaceIcon,BUFF_CATEGORY_ICONS,workspaceIcon} from './presentation/workspace-icons.js';
import {pendingProjection,visualProjection} from './state/projection-view.js';

const LOCALE_KEY='ro-desktop-locale-v1';
let locale=DEFAULT_LOCALE;
try{locale=normalizeLocale(localStorage.getItem(LOCALE_KEY));}catch{/* Optional browser preferences. */}
const t=(key,params)=>translate(locale,key,params);
const $=id=>document.getElementById(id);
bindToolbarMenus($('toolbar'),document);
const workspace=newWorkspace();
const analysisSessions=new Map(),searchSessions=new Map();
const damageComparison=newDamageComparison(readComparison(globalThis.localStorage));
let nativeHost=null,nativeStatus=null,hostBusy=false,hostMessage='';
let logOpened=false,lastLogKey=null,logSequence=0;
const logHistory=[];
const buffOrderCache=new Map();
const functionSessions=new Map();
const characterCache=new Map(),damageChoiceCache=new Map(),damageSkillFilters=new Map(),damageSkillGroups=new Map();let mergeBonuses=false;const triggerCache=new Map();
const enhancementCache=enhancementPreviews();
const enchantSlotCache=new Map(),lapineTargetCache=new Map(),lapineGeneratedNotes=new WeakMap();let activeEnchant=null,activeLapine=null,querySequence=0,queryListenersInstalled=false;
const treeCache=new Map();let customSkillRows=[];
function syncHostStatus(status){
  nativeStatus=status;functionSessions.clear();characterCache.clear();damageChoiceCache.clear();enchantSlotCache.clear();lapineTargetCache.clear();activeEnchant=null;activeLapine=null;sourceCache.clear();names.clear();monsterNames.clear();runeRows=[];namesEpoch++;treeCache.clear();buffOrderCache.clear();triggerCache.clear();enhancementCache.clear();for(const session of searchSessions.values())clearSearch(session);customSkillRows=[];
  if(status?.catalogReady&&nativeHost.runeChoices)nativeHost.runeChoices().then(rows=>{runeRows=rows;renderPanels();}).catch(()=>{});
  if(status?.skillsReady)nativeHost.skills.rows().then(rows=>{customSkillRows=rows;renderPanels();}).catch(()=>{});
  setQueryTransport(status?.catalogReady?nativeHost.query:null);
  setReplayAdapter(status?.replayReady?nativeHost.replay:null);
}
let workspaceRecovered=false,workspaceClosing=false,workspacePromptBusy=false;
async function promptWorkspace(kind,fallback,inform=false){
 if(nativeHost?.workspacePrompt)return nativeHost.workspacePrompt(kind,locale);
 if(inform){globalThis.alert(t(fallback));return true;}
 return globalThis.confirm(t(fallback));
}
async function requestWorkspaceClose(){
 if(hostBusy||workspaceClosing||!nativeHost?.closeWorkspace)return;
 workspaceClosing=true;
 try{
   const dirty=workspace.projects.some(p=>!p.nativeCanSave||!snapshotMatches(p));
   const kind=!workspaceRecovered?'workspace_close_unrecovered':dirty?'workspace_close_dirty':'workspace_close';
   if(!await promptWorkspace(kind,workspaceRecovered?'workspace.confirmClose':'workspace.closeWithoutRecovery')){workspaceClosing=false;return;}
   await nativeHost.closeWorkspace(workspaceRecovered?workspaceRequest(workspace):null);
 }catch(error){
   workspaceClosing=false;
   hostMessage=t('workspace.closeFailed')+' '+(error.message??String(error));
   renderStatus();globalThis.alert(hostMessage);
 }
}
function syncNativeTitle(){
 document.title=t('title');
 nativeHost?.mainWindowTitle?.(locale).catch(error=>{hostMessage=error.message??String(error);renderStatus();});
}
async function openAbout(){
 if(!nativeHost?.about)return;
 try{
   if(nativeHost.toolWindow){await nativeHost.toolWindow.open('about');return;}
   openAboutReport(await nativeHost.about(),{element,t,button});
 }catch(error){hostMessage=error.message??String(error);renderStatus();}
}
export async function setNativeHost(host){
  nativeHost=host;installQueryListeners();hostBusy=true;syncNativeTitle();$('workspace').inert=true;$('projects').inert=true;renderToolbar();
  try{
    const event=globalThis.__TAURI__?.event;
    if(event?.listen)await event.listen('ro-workspace-close',requestWorkspaceClose);
    hostMessage=t('catalog.loading');renderStatus();const status=await host.status();syncHostStatus(status);hostMessage=status.startupError??'';
    try{const saved=await host.damageBaseline?.restore();if(saved)damageComparison.baseline=saved;}catch(error){hostMessage=error.message??String(error);}
    let recovered=null;
    try{
      recovered=host.restoreWorkspace?await host.restoreWorkspace():null;
      if(recovered)restoreWorkspace(workspace,recovered);
      workspaceRecovered=true;
    }catch(error){recovered=null;hostMessage=t('workspace.restoreFailed')+' '+(error.message??String(error));}
    if(!recovered&&host.newProject){const project=current(workspace),snapshot=await host.newProject();if(snapshot){setNativeSnapshot(project,snapshot);if(snapshot.playerConfigured===false){project.draft.baseLevel=275;project.draft.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))project.draft.stats[stat]=1;}}}
  }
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
 if(nativeHost.toolWindow){await nativeHost.toolWindow.open('diagnostic');return;}
 const result=await nativeHost.diagnoseProject();if(!result)return;
 try{openDiagnosticReport(result,{element,t,button,onClose:()=>nativeHost.closeProject(result.id).catch(()=>{})});}
 catch(error){await nativeHost.closeProject(result.id).catch(()=>{});throw error;}
});}
function openNativeProject(){return nativeOperation(async()=>{
  const result=await nativeHost.openProject();
  if(result){
    try{const project=addOpenedProject(workspace,result.draft,result.name,result.id);setNativeSnapshot(project,result);hostMessage=t(result.requiresReview?'native.openedReview':result.playerConfigured===false?'native.openedBlank':'native.opened');if(result.saveBlockReason)hostMessage+=' · '+result.saveBlockReason;}
    catch(error){await nativeHost.closeProject(result.id);throw error;}
  }
});}
function importNativeReplay(){return nativeOperation(async()=>{
  const result=await nativeHost.importRrf();
  if(!result)return;
  const session=result.session;
  try{const project=addOpenedProject(workspace,session.draft,session.name,session.id);setNativeSnapshot(project,session);}
  catch(error){await nativeHost.closeProject(session.id);throw error;}
  hostMessage=t('workspace.rrfImported');
  if(result.warnings?.length)showReplayReview();
});}
function showReplayReview(){
  const project=current(workspace),warnings=project.nativeMetadata?.rrfWarnings??[];
  if(!project.nativeMetadata?.rrfReviewPending)return;
  const dialog=element('dialog',{class:'analysis-dialog','aria-label':t('workspace.rrfWarnings')});
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  dialog.append(element('header',{class:'analysis-head'},[element('h2',{text:t('workspace.rrfWarnings')}),button(t('tool.close'),()=>dialog.close())]),
    element('div',{class:'analysis-body'},[element('p',{text:t('workspace.rrfReviewExplain')}),element('ul',{},warnings.map(w=>element('li',{text:String(w)})))]),
    button(t('workspace.rrfReviewAccept'),()=>{dialog.close();nativeOperation(async()=>{
      await nativeHost.reviewRrf(project.nativeId,structuredClone(project.draft));
      project.nativeMetadata.rrfReviewPending=false;
      characterCache.delete(project.id);
      hostMessage=t('workspace.rrfReviewed');
    });}));
  document.body.append(dialog);dialog.showModal();
}
function saveNativeProject(as=false){return nativeOperation(async()=>{
  const project=current(workspace),draft=structuredClone(project.draft);
  if(!as&&project.nativeSaveBlockReason)throw new Error(project.nativeSaveBlockReason);
  const result=(!as&&project.nativeCanSave&&project.nativeId&&nativeHost.saveCurrent)?await nativeHost.saveCurrent(project.nativeId,draft):await nativeHost.saveProject(project.nativeId??null,draft,String(project.name));
  if(!result)return;
  if(!workspace.projects.includes(project)){await nativeHost.closeProject(result.id);return;}
  const previousId=project.nativeId, unchanged=JSON.stringify(draft)===JSON.stringify(project.draft);
  setNativeSnapshot(project,result,{keepDraft:!unchanged});
  if(previousId&&previousId!==result.id)await nativeHost.closeProject(previousId);
  hostMessage=unchanged?t(result.requiresReview?'native.savedReview':'native.saved'):t('native.savedSnapshot');
});}
function newNativeProject(){if(!nativeHost?.newProject)return;return nativeOperation(async()=>{const result=await nativeHost.newProject();if(!result)return;const project=addOpenedProject(workspace,result.draft,result.name,result.id);setNativeSnapshot(project,result);if(result.playerConfigured===false){project.draft.baseLevel=275;project.draft.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))project.draft.stats[stat]=1;}});}
function duplicateCurrent(){
  const source=current(workspace),name=duplicateProjectName(workspace,source.name,t('workspace.copySuffix'));
  if(!source.nativeId){addProject(workspace,true).name=name;renderAll();return;}
  return nativeOperation(async()=>{
    const draft=structuredClone(source.draft);
    const result=await nativeHost.duplicateProject(source.nativeId);
    try{const project=addOpenedProject(workspace,draft,result.name,result.id);setNativeSnapshot(project,result,{draft});project.name=name;}
    catch(error){await nativeHost.closeProject(result.id);throw error;}
  });
}
async function closeCurrentProject(project){
  if(workspace.projects.length<=1||workspacePromptBusy||hostBusy)return;
  workspacePromptBusy=true;
  try{if(!await promptWorkspace('close_tab','workspace.confirmCloseTab'))return;}catch(error){hostMessage=error.message??String(error);renderStatus();return;}finally{workspacePromptBusy=false;}
  if(!workspace.projects.includes(project)||workspace.projects.length<=1)return;
  const close=()=>{if(closeProject(workspace,project.id)){analysisSessions.delete(project.id);searchSessions.delete(project.id);enhancementCache.release(project.id);buffOrderCache.delete(project.id);const projection=characterCache.get(project.id);if(projection?.timer)clearTimeout(projection.timer);characterCache.delete(project.id);damageChoiceCache.delete(project.id);damageSkillGroups.delete(project.id);}renderAll();};
  if(!project.nativeId){close();return;}
  return nativeOperation(async()=>{for(const id of analysisSessionIds(analysisSessions.get(project.id)))await nativeHost.closeProject(id);await nativeHost.closeProject(project.nativeId);close();});
}
let queryAdapter=unavailableQueryAdapter,replayAdapter=emptyReplayAdapter;
// Native desktop composition supplies the real Core transport; static preview leaves it absent.
export function setQueryTransport(transport){queryAdapter=transport?createQueryAdapter(transport):unavailableQueryAdapter;}
export function setReplayAdapter(adapter){replayAdapter=adapter??emptyReplayAdapter;}
function openPreset(slot,anchor){
 const project=current(workspace),d=project.draft,baseline=equipmentBaseline(project,slot),player={jobId:d.jobId,baseLevel:d.baseLevel};
 if(!nativeHost?.presets)return;
 openPresetManager({element,t,button,slot,anchor,adapter:nativeHost.presets,
  isCurrent:()=>current(workspace)===project&&equipmentBaseline(project,slot)===baseline&&project.draft.jobId===player.jobId&&project.draft.baseLevel===player.baseLevel,
  hasData:()=>{const piece=d.equipment[slot];return !!(piece?.itemId||piece?.note||piece?.cards?.some(Boolean)||piece?.enchants?.some(Boolean));},
  load:name=>nativeHost.equipment.open(slot,player,name),
  replace:result=>applyEquipmentPreset(project,slot,result,baseline),
  onLoaded:(name,result)=>{rememberPresetName(project.id+':'+slot,name,result.legacyName);hostMessage=t('native.opened');renderAll();}
 });
}
let rotationOpened=false,rotationSyncTimer=null,rotationSyncBusy=false,rotationContextKey='';
function rotationPayload(project){return {active:project.id,projects:[{id:project.id,name:project.name,nativeId:project.nativeId??null,draft:structuredClone(project.draft)}]};}
function rotationKey(project){return JSON.stringify([project.id,project.name,project.nativeId,project.draft]);}
function scheduleRotationSync(){
 if(!rotationOpened||!nativeHost?.toolWindow)return;
 const p=current(workspace);if(rotationKey(p)===rotationContextKey)return;
 clearTimeout(rotationSyncTimer);
 rotationSyncTimer=setTimeout(async()=>{
   rotationSyncTimer=null;if(rotationSyncBusy){scheduleRotationSync();return;}
   const project=current(workspace),key=rotationKey(project);if(key===rotationContextKey)return;
   rotationSyncBusy=true;
   try{rotationOpened=await nativeHost.toolWindow.open('rotation',rotationPayload(project),null,true)!==false;rotationContextKey=key;}
   catch{rotationOpened=false;/* Closed/replaced tool: stop until the next explicit open. */}
   finally{rotationSyncBusy=false;if(rotationOpened&&rotationKey(current(workspace))!==rotationContextKey)scheduleRotationSync();}
 },120);
}
function openStandalone(kind,refreshOnly=false){
 const project=current(workspace),host=nativeHost;
 if(!host?.toolWindow)return;
 const payload=kind==='rotation'?rotationPayload(project):kind==='compare'?{active:project.id,projects:workspace.projects.map(p=>({id:p.id,name:p.name,nativeId:p.nativeId??null,draft:structuredClone(p.draft)}))}:null;
 const player=kind==='batch'?{jobId:project.draft.jobId,baseLevel:project.draft.baseLevel}:null;
 const key=kind==='rotation'?rotationKey(project):null;
 return host.toolWindow.open(kind,payload,player,refreshOnly).then(open=>{
    if(kind==='rotation'){rotationOpened=open!==false;rotationContextKey=key;scheduleRotationSync();}
 }).catch(error=>{hostMessage=error.message??String(error);renderStatus();});
}
function openTool(kind){if(nativeHost?.toolWindow)return openStandalone(kind.slice(5));const project=current(workspace);openAnalysisTool(kind,workspace,project,analysisSession(analysisSessions,project),{element,t,button});}
function currentLogSnapshot(){
 const project=current(workspace),entry=activeProjection(project),data=entry?.data;
 const metadata=structuredClone(project.nativeMetadata??{});
 // Effective enhance/occupancy rows belong to live item presentation, not
 // hidden diagnostics; migration records stay read-only.
 delete metadata.effectiveEnhancements;
 const warnings=[entry?.error,...(data?.warnings??[]),data?.calculation?.damageError==='no_skill_selected'?null:data?.calculation?.damageError,data?.calculation?.defenseError].filter(Boolean);
 return {projectId:project.id,projectName:String(project.name),snapshotCurrent:snapshotMatches(project),metadata,calculationComplete:typeof data?.complete==='boolean'?data.complete:entry?.error?false:null,warnings:[...new Set(warnings)],status:hostMessage||''};
}
function publishLog(force=false){
 if(!nativeHost?.toolWindow)return;
 const log=currentLogSnapshot(),key=JSON.stringify(log),changed=key!==lastLogKey;
 if(!force&&!changed)return;
 if(changed){
   lastLogKey=key;
   const message=[log.status,...log.warnings].filter(Boolean).join(' · ').slice(0,1024)||t(log.calculationComplete===true?'log.complete':'log.waiting');
   logHistory.unshift({time:new Date().toLocaleTimeString(),project:log.projectName.slice(0,256),message});logHistory.splice(64);
 }
 if(!logOpened)return;
 const sequence=++logSequence;
 nativeHost.toolWindow.logUpdate({...log,revision:sequence,history:logHistory.slice()}).then(open=>{if(sequence===logSequence&&!open)logOpened=false;}).catch(()=>{if(sequence===logSequence)logOpened=false;});
}
async function openLog(){
 if(!nativeHost?.toolWindow)return;
 try{await nativeHost.toolWindow.open('log');logOpened=true;publishLog(true);}
 catch(error){hostMessage=error.message??String(error);renderStatus();}
}
async function openTraceWindow(){
 const data=activeProjection(current(workspace))?.data;
 if(!data?.calculation?.damage)return;
 if(!nativeHost?.toolWindow)return openCalculationTrace(data,{element,t,button,english:locale==='en-US'});
 try{await nativeHost.toolWindow.open('trace');await nativeHost.toolWindow.traceUpdate({complete:data.complete,calculation:{damage:structuredClone(data.calculation.damage)}});}
 catch(error){hostMessage=error.message??String(error);renderStatus();}
}
function refreshSkillRules(){return nativeHost?.skills?.rows().then(rows=>{customSkillRows=rows;characterCache.clear();effectPreview=null;damageChoiceCache.clear();renderPanels();updateCharacterProjection();}).catch(()=>{});}
function openFormulaEditor(){if(nativeHost?.toolWindow)return openStandalone('skills');openSkillEditor({element,t,button,adapter:null});}
function openReplayWindow(){if(nativeHost?.toolWindow)return openStandalone('replay');openReplayTool({element,t,button,adapter:replayAdapter});}

function comparedDamageText(raw,entry){
 const baseline=compareVisible(damageComparison,entry);
 return baseline?compareDamageReport(damageText(baseline.calculation,t,locale==='en-US'),baseline.current?damageText(baseline.current,t,locale==='en-US'):raw):raw;
}
async function saveDamageComparison(project){
 const host=nativeHost,c=damageComparison;
 if(!host?.damageBaseline||c.busy||current(workspace)!==project)return;
 c.busy=true;
 try{if(!await promptWorkspace('save_baseline','workspace.confirmCompareBaseline')||current(workspace)!==project){c.busy=false;return;}}catch(error){c.busy=false;hostMessage=error.message??String(error);renderStatus();return;}
 c.continuous=false;c.syncSerial++;
 // Original benchmark always selects both maximum-value buffs before evaluating.
 commit(maximizeComparison,true);
 renderPanel(tabColumn(layout,'damage'));
 const source=comparisonSource(project);
 try{
   c.baseline=await host.damageBaseline.save(source);
   c.shown=new WeakMap();c.observed=new WeakSet();
   hostMessage=t('workspace.compareSaved');
   await promptWorkspace('baseline_saved','workspace.compareSaved',true);
   c.continuous=true;
   const active=current(workspace);characterCache.delete(active.id);updateCharacterProjection();
 }catch(error){hostMessage=error.message??String(error);}
 finally{c.busy=false;renderPanel(tabColumn(layout,'damage'));renderStatus();}
}
async function synchronizedDamage(project,entry,manual=false){
 const c=damageComparison;
 if(c.busy||!c.sync||!c.baseline?.syncAvailable||!nativeHost?.damageBaseline||!entry?.data?.calculation?.damage||!manual&&!c.continuous)return;
 if(!manual&&(c.shown.get(entry.data)?.current||c.syncRequest?.data===entry.data&&c.syncRequest?.serial===c.syncSerial))return;
 const serial=++c.syncSerial,key=entry.key,baseline=c.baseline;c.syncRequest={data:entry.data,serial};
 try{
  const pair=await nativeHost.damageBaseline.sync(comparisonSource(project));
  if(c.syncSerial!==serial||!c.sync||c.baseline!==baseline||current(workspace)!==project||projectionKey(project)!==key)return;
  c.shown.set(entry.data,{calculation:pair.baseline,current:pair.current,complete:pair.complete});
  paintCharacterProjection();
  if(!pair.complete){hostMessage=t('tool.incomplete');renderStatus();}
 }catch(error){if(c.syncSerial===serial&&current(workspace)===project&&projectionKey(project)===key){hostMessage=error.message??String(error);renderStatus();}}
 finally{if(c.syncRequest?.serial===serial)c.syncRequest=null;}
}
function runDamageComparison(project){
 const entry=activeProjection(project),c=damageComparison;
 if(!c.baseline){hostMessage=t('workspace.compareMissing');renderStatus();return;}
 if(!entry?.data?.calculation?.damage||entry.pending){hostMessage=t('workspace.damagePending');renderStatus();return;}
 if(c.sync){void synchronizedDamage(project,entry,true);return;}
 compareVisible(c,entry,true);paintCharacterProjection();
}
function setDamageSync(project,value){
 const c=damageComparison;c.sync=value;c.syncSerial++;
 const entry=activeProjection(project);if(entry?.data)c.shown.delete(entry.data);
 if(c.continuous&&entry?.data){
   if(value)void synchronizedDamage(project,entry);
   else compareVisible(c,entry,true);
 }
 paintCharacterProjection();
}
const LAYOUT_KEY='ro-desktop-layout-v1';
let layout=defaultLayout();
try{layout=restoreLayout(JSON.parse(localStorage.getItem(LAYOUT_KEY)));}catch{/* Preview also works if storage is unavailable. */}
const persistLayout=()=>{try{localStorage.setItem(LAYOUT_KEY,JSON.stringify({version:1,...layout}));}catch{/* Layout preferences only; no project data. */}};
const resultTabs=new Set(['current_effect','set_effect','total_effect','damage','defense']);
const scrollByTab=new Map();
let draggedTab=null;
let selectedSlot=null,selectedSocket=null;
const names=new Map(),monsterNames=new Map(),presetNames=new Map(),legacyPresetOrigins=new Map();let namesEpoch=0,nameLoading=false,runeRows=[];
let selectedPreview=null,effectPreview=null;const sourceCache=new Map();
function rememberPresetName(key,name,legacyName){presetNames.set(key,name);if(legacyName===name)legacyPresetOrigins.set(key,legacyName);else legacyPresetOrigins.delete(key);}
function forgetPresetName(key){presetNames.delete(key);legacyPresetOrigins.delete(key);}
function itemName(id,placeholder=t('empty')){return id?names.get(String(id))??'#'+id:placeholder;}
function updateNames(){
  if(nameLoading||!nativeStatus?.catalogReady||!nativeHost?.names)return;
  const d=current(workspace).draft,ids=new Set();
  for(const p of Object.values(d.equipment??{})){if(p.itemId)ids.add(String(p.itemId));for(const id of [...(p.cards??[]),...(p.enchants??[])])if(id)ids.add(String(id));}
  for(const row of d.slotEnchants??[])if(row.itemId)ids.add(String(row.itemId));
  for(const p of [d.rune,d.pet])if(p?.itemId)ids.add(String(p.itemId));
  if(d.targetId&&!monsterNames.has(d.targetId)&&nativeHost.monsterNames){const id=d.targetId;monsterNames.set(id,'#'+id);nativeHost.monsterNames([id]).then(rows=>{if(rows?.[id])monsterNames.set(id,rows[id]);const node=document.querySelector('.damage-monster-button');if(node?.dataset.monsterId===id)node.textContent=t('workspace.monsterSearch')+' ('+(monsterNames.get(id)??'#'+id)+')';}).catch(()=>{});}
  const missing=[...ids].filter(id=>!names.has(id));if(!missing.length)return;
  const epoch=namesEpoch;nameLoading=true;nativeHost.names(missing.slice(0,200)).then(rows=>{if(epoch!==namesEpoch)return;for(const id of missing.slice(0,200))names.set(id,rows?.[id]??'#'+id);for(const node of document.querySelectorAll('[data-item-name]')){const id=node.dataset.itemName;if(names.has(id)){node.textContent=names.get(id);node.title=names.get(id)+' #'+id;}}}).catch(()=>{}).finally(()=>{nameLoading=false;});
}
function focusSearch(slot,kind=searchKindForSlot(slot),socket=null,slotOnly=false){
  selectedSlot=slot;selectedSocket=socket;selectedPreview=null;effectPreview=null;const project=current(workspace),session=searchSession(searchSessions,project);session.includeOther=!!project.draft.force;session.kind=kind;session.sharedHost=kind==='equipment'&&!project.draft.equipment[slot]?.itemId?occupiedSlot(project,slot,enhancementCache):null;session.socket=socket??0;session.slotOnly=slotOnly;session.query='';session.selectedKind=null;session.selectedId=kind==='equipment'?(project.draft.equipment[slot]?.itemId??session.sharedHost?.hostId):kind==='rune'?project.draft.rune?.itemId:kind==='pet'?project.draft.pet?.itemId:kind==='monster'?project.draft.targetId:socket!==null?(project.draft.equipment[slot]?.cards?.[socket]??project.draft.equipment[slot]?.enchants?.[socket]??project.draft.slotEnchants?.find(r=>r.slot===slot&&r.socket===socket)?.itemId):null;session.preferredId=session.selectedId;clearSearch(session);
  const column=tabColumn(layout,'search');layout.active[column]='search';persistLayout();
  // The linked scope changes only the search pane. Keep the equipment form
  // (including a lower visible row, scroll position and unsaved input) mounted.
  updateEquipmentSearchScope(document.getElementById('panel-equipment'),selectedSlot,selectedSocket);
  renderPanel(column);
  const functionColumn=tabColumn(layout,'function');
  if(functionColumn!==column&&layout.active[functionColumn]==='function')renderPanel(functionColumn);
  $(column).querySelector('input[type=search]')?.focus({preventScroll:true});
}
function clearSearchField(){if(selectedSlot===null)return;const session=searchSession(searchSessions,current(workspace));commit(d=>{if(session.kind==='equipment'){const host=session.sharedHost;if(host&&d.equipment[host.hostSlot]?.itemId===host.hostId){d.equipment[host.hostSlot].itemId=null;d.equipment[host.hostSlot].cards=[null,null,null,null];d.equipment[host.hostSlot].enchants=[null,null,null,null];}else if(!host)replaceEquipmentItem(d,selectedSlot,null);}else if(['card','enchant','attachment'].includes(session.kind)){const socket=selectedSocket??0;if(d.equipment[selectedSlot])replaceEquipmentAttachment(d,selectedSlot,socket,'cards',null);d.slotEnchants=(d.slotEnchants??[]).filter(r=>r.slot!==selectedSlot||r.socket!==socket);}else if(session.kind==='rune')d.rune=null;else if(session.kind==='pet')d.pet=null;else if(session.kind==='monster')clearMonster(d);},true);}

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
function refreshEquipmentFields(){
 const draft=current(workspace).draft;
 for(const key of ['refine','grade']){
   for(const node of document.querySelectorAll('[data-'+key+'-slot]')){
     const slot=Number(node.getAttribute('data-'+key+'-slot')),value=draft.equipment[slot]?.[key];
     if(value!=null&&document.activeElement!==node&&node.value!==String(value))node.value=String(value);
   }
 }
 for(const node of document.querySelectorAll('[data-enhancement-slot]'))node.refreshEnhancement?.();
}
function commit(edit,rerender=false) {
  if(applyEdit(current(workspace),edit)) {
    hostMessage='';
    if(rerender) renderPanels();else refreshEquipmentFields();
    renderToolbar();renderProjects();renderStatus();updateNames();updateEnchantSlots();updateLapineTargets();updateCharacterProjection();for(const id of ['buff','triggers']){const tab=document.getElementById('tab-'+id);if(tab){const label=tab.querySelector('[data-tab-label]');if(label)label.textContent=t(id)+' ('+(id==='buff'?((current(workspace).draft.selectedBuffs?.length??0)+(current(workspace).draft.dynamicSkills?.length??0)):current(workspace).draft.attackSelections?.length??0)+')';}}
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
 event.listen('ro-tool-refresh',e=>{if(['compare','rotation'].includes(e.payload))void openStandalone(e.payload,e.payload==='rotation');});
 event.listen('ro-monster-selection',async e=>{
   const token=e.payload;let accepted=false;
   try{
     const patch=await nativeHost.monsterWindow.pending(token),project=current(workspace);
     if(patch.token!==token||!monsterScopeMatches(project,patch.scope))throw Error(t('q.scopeMismatch'));
     if(patch.monster)monsterNames.set(String(patch.monster.monster_id),patch.monster.name);
     commit(d=>applyMonsterWindowPatch(d,patch),true);
     accepted=true;
   }catch(error){hostMessage=error.message??String(error);renderStatus();}
   await nativeHost.monsterWindow.finish(token,accepted).catch(()=>{});
 });
 event.listen('ro-skill-tree-edit',async e=>{
   const token=e.payload;let accepted=false;
   try{
     const patch=await nativeHost.skillTreeWindow.pending(token),project=current(workspace);
     if(patch.token!==token||!skillTreeScopeMatches(project,patch.scope))throw Error(t('q.scopeMismatch'));
     if(applyEdit(project,d=>{d.skills=structuredClone(patch.levels);})){
       // Preserve main layout/focus: repaint only the derived projection and
       // history/status controls, never replace the entire workspace.
       renderToolbar();updateCharacterProjection();
       const label=document.querySelector('#projects .project.active > button:first-child');
       if(label)label.textContent=t('projectLabel',{name:project.name})+(project.nativeDraft&&!snapshotMatches(project)?' *':'');
     }
     accepted=true;
   }catch(error){hostMessage=error.message??String(error);renderStatus();}
   await nativeHost.skillTreeWindow.finish(token,accepted).catch(()=>{});
 });
 event.listen('ro-skills-changed',()=>{void refreshSkillRules();});
 event.listen('ro-query-selection',async e=>{
   const token=e.payload,binding=activeEnchant?.token===token?activeEnchant:activeLapine?.token===token?activeLapine:null;
   let succeeded=false,message='';
   try{
     const project=current(workspace);
     if(!binding||binding.token!==token||binding.project!==project||binding.sessionId!==project.nativeId)throw Error(t('q.scopeMismatch'));
     const before=JSON.stringify(project.draft),draft=structuredClone(project.draft);
     const result=await nativeHost.queryWindow.apply(token,draft),patch=result.patch,lapinePatch=result.lapinePatch;
     if((activeEnchant!==binding&&activeLapine!==binding)||current(workspace)!==project||project.nativeId!==binding.sessionId||JSON.stringify(project.draft)!==before)throw Error(t('q.scopeMismatch'));
     if(patch){
       const origin=binding.menuScopes?binding.menuScopes.find(s=>s.socket===patch.socket):binding;
       if(!origin||patch.sessionId!==origin.sessionId||patch.slot!==origin.slot||patch.socket!==origin.socket||patch.hostId!==origin.hostId||patch.expectedItemId!==origin.expectedItemId)throw Error(t('q.scopeMismatch'));
       applyEdit(project,d=>Object.assign(d,structuredClone(patch.draft)));
       origin.expectedItemId=patch.itemId;
     }
     if(lapinePatch){
       if(binding!==activeLapine||lapinePatch.sessionId!==binding.sessionId||lapinePatch.slot!==binding.slot||lapinePatch.hostId!==binding.hostId||lapinePatch.expectedNote!==binding.expectedNote)throw Error(t('q.scopeMismatch'));
       applyEdit(project,d=>Object.assign(d,structuredClone(lapinePatch.draft)));
       binding.expectedNote=lapinePatch.draft.equipment[binding.slot].note;
       let generated=lapineGeneratedNotes.get(project);if(!generated){generated=new Map();lapineGeneratedNotes.set(project,generated);}
       generated.set(binding.slot,{hostId:binding.hostId,lines:lapinePatch.generatedLines??[]});
     }
     message=result.outcome?.attempts?result.outcome.attempts.map(a=>a.group+' '+(a.selected?.display_text??t('q.rollFailed'))).join('\n'):result.outcome?t('q.rollResult',{item:patch?itemName(patch.itemId):t('q.rollFailed'),roll:result.outcome.roll,range:result.outcome.rollRange}):t('q.applied');
     succeeded=true;hostMessage=message;renderAll();
   }catch(error){message=error.message??String(error);hostMessage=message;renderStatus();}
   await nativeHost.queryWindow.finish(token,succeeded,message).catch(()=>{});
 });
 event.listen('ro-query-closed',e=>{if(e.payload==='query-enchant')activeEnchant=null;if(e.payload==='query-lapine')activeLapine=null;});
}
function showQueryWindow(kind,scope=null,explicitLapineSlot=null){
 if(!nativeHost?.queryWindow)return openQueryTool(kind,{element,t,button,adapter:queryAdapter});
 const token=String(++querySequence)+'-'+Date.now(),project=current(workspace);
 let lapineScope=null,menuScopes=null;
 const lapineSlot=explicitLapineSlot??(selectedSocket===null?selectedSlot:null);
 if(kind==='lapine'&&lapineSlot!==null&&project.nativeId&&project.draft.equipment[lapineSlot]?.itemId){
   const piece=project.draft.equipment[lapineSlot],prior=lapineGeneratedNotes.get(project)?.get(lapineSlot);
   lapineScope={sessionId:project.nativeId,slot:lapineSlot,hostId:piece.itemId,expectedNote:piece.note??'',previousLines:prior?.hostId===piece.itemId?prior.lines:[]};
 }
 if(kind==='enchant'&&!scope&&selectedSlot!==null&&selectedSocket===null&&project.nativeId&&project.draft.equipment[selectedSlot]?.itemId){
    const piece=project.draft.equipment[selectedSlot];menuScopes=[0,1,2,3].map(socket=>({sessionId:project.nativeId,slot:selectedSlot,socket,hostId:piece.itemId,expectedItemId:piece.enchants[socket]??project.draft.slotEnchants?.find(r=>r.slot===selectedSlot&&r.socket===socket)?.itemId??null}));
 }
 if(kind==='enchant')activeEnchant=scope?{...scope,token,project}:menuScopes?{...menuScopes[0],menuScopes,token,project}:null;
 if(kind==='lapine')activeLapine=lapineScope?{...lapineScope,token,project}:null;
 nativeHost.queryWindow.open(kind,token,scope,lapineScope,menuScopes).catch(error=>{if(activeEnchant?.token===token)activeEnchant=null;if(activeLapine?.token===token)activeLapine=null;hostMessage=error.message;renderStatus();});
}
function openSlotEnchant(id,socket){
 const project=current(workspace),piece=project.draft.equipment[id];if(!project.nativeId||!piece?.itemId||!enchantSlotCache.get(piece.itemId)?.includes(socket))return;
 const scope={sessionId:project.nativeId,slot:id,socket,hostId:piece.itemId,expectedItemId:piece.enchants[socket]??project.draft.slotEnchants?.find(r=>r.slot===id&&r.socket===socket)?.itemId??null};
 showQueryWindow('enchant',scope);
}
function openSlotLapine(slot){
 const project=current(workspace),piece=project.draft.equipment[slot];
 if(!project.nativeId||!piece?.itemId||lapineTargetCache.get(piece.itemId)!==true)return;
 showQueryWindow('lapine',null,slot);
}
function updateLapineTargets(){
 if(!nativeStatus?.catalogReady||!nativeHost?.query?.routes)return;
 const status=nativeStatus,project=current(workspace);
 const ids=[...new Set(Object.values(project.draft.equipment??{}).map(p=>p.itemId).filter(Boolean))].filter(id=>!lapineTargetCache.has(id));
 if(!ids.length)return;
 for(const id of ids)lapineTargetCache.set(id,null);
 Promise.allSettled(ids.map(async id=>({id,eligible:(await nativeHost.query.routes({kind:'lapine',targetId:id,showAll:true})).some(route=>route.id.startsWith('lapine:'))}))).then(results=>{
   if(nativeStatus!==status)return;
   for(let i=0;i<results.length;i++){
     const row=results[i];if(row.status==='fulfilled')lapineTargetCache.set(row.value.id,row.value.eligible);
     else lapineTargetCache.delete(ids[i]);
   }
   const col=tabColumn(layout,'equipment');if(layout.active[col]==='equipment')renderPanel(col);
 });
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
    ['log.title',openLog],
    ['skills.title',openFormulaEditor],
    ['replay.title',openReplayWindow],
    ...['enchant','lapine','reform','rune'].map(kind=>['q.'+kind,()=>showQueryWindow(kind)]),
    ['tool.compare',()=>openTool('tool.compare')],
    ['tool.rotation',()=>openTool('tool.rotation')],
    ['batch.title',()=>{if(nativeStatus?.catalogReady)openStandalone('batch');}]
  ];
  menu.append(element('summary',{text:t('toolsMenu')}),element('div',{class:'tools-menu-list'},entries.map(([key,callback])=>button(t(key),()=>open(callback)))));
  return menu;
}
function menu(label,entries){
  const node=element('details',{class:'tools-menu'});
  node.append(element('summary',{text:label}),element('div',{class:'tools-menu-list'},entries.map(([text,action,disabled])=>button(text,()=>{node.open=false;action();},disabled))));

  return node;
}
function renderToolbar(){
  const p=current(workspace);
  $('toolbar').replaceChildren(menu(t('workspace.file'),[
    [t('open')+'  Ctrl+O',openNativeProject,!nativeStatus||hostBusy],
    [t('workspace.importRrf'),importNativeReplay,!nativeStatus?.catalogReady||!nativeHost?.importRrf||hostBusy],
    [t('workspace.rrfReviewMenu'),showReplayReview,!p.nativeMetadata?.rrfReviewPending||hostBusy],
    [t('save')+'  Ctrl+S',()=>saveNativeProject(),!nativeStatus||hostBusy],
    [t('workspace.saveAs')+'  Ctrl+Shift+S',()=>saveNativeProject(true),!nativeStatus||hostBusy],
    [t('workspace.exportRoc'),()=>nativeOperation(async()=>{const project=current(workspace),result=await nativeHost.exportRoc(project.nativeId??null,structuredClone(project.draft));if(result!==null)hostMessage=t(result.hasUnexportableFormula?'workspace.rocFormulaWarning':'workspace.rocExported');}),!nativeStatus?.catalogReady||!nativeHost?.exportRoc||hostBusy],
    [t('workspace.exportPng'),()=>nativeOperation(async()=>{const result=await nativeHost.exportPng(current(workspace).nativeId);if(result!==null)hostMessage=t('native.saved');}),!p.nativeCanSave||!snapshotMatches(p)||!nativeHost],
    [t('native.diagnose'),diagnoseNativeProject,!nativeStatus?.legacyCatalogReady||hostBusy]
  ]),toolsMenu(),menu(t('workspace.settings'),[[t('workspace.preferences'),()=>nativeHost?.toolWindow?openStandalone('preferences'):openPreferences({el:element,t,button,adapter:nativeHost.divinePride}),!nativeHost?.divinePride?.preferences],[t('editSkin'),()=>appearanceControls(element,t,button,renderToolbar)[2].click()],[t('language'),()=>{const box=element('dialog',{class:'skin-editor'});box.append(title('language'),languageControl(),button(t('tool.close'),()=>box.close()));box.addEventListener('close',()=>box.remove(),{once:true});document.body.append(box);box.showModal();}],[t('native.catalog'),selectCatalog,!nativeHost||hostBusy],[t('resetLayout'),()=>{layout=defaultLayout();persistLayout();resize();renderPanels();}]]),
  menu(t('workspace.update'),[[t('workspace.notImplemented'),()=>{},true]]),button(t('workspace.about'),openAbout,!nativeHost?.about),
  addWorkspaceIcon(element('button',{id:'calculation-trace-button',type:'button',text:t('workspace.damageHistory'),onclick:openTraceWindow,disabled:!activeProjection(p)?.data?.calculation?.damage}),'total'),menu(t('workspace.debug'),[[t('native.diagnose'),diagnoseNativeProject,!nativeStatus?.legacyCatalogReady||hostBusy]]),
  element('div',{class:'toolbar-end'},[
    ...appearanceControls(element,t,button,renderToolbar).slice(0,2),
    button('↶ '+t('undo')+' '+p.past.length,()=>{if(undo(p)){hostMessage='';renderAll();}},!p.past.length||hostBusy),
    button('↷ '+t('redo')+' '+p.future.length,()=>{if(redo(p)){hostMessage='';renderAll();}},!p.future.length||hostBusy)
  ]));
}
function languageControl(){
  const select=element('select',{'aria-label':t('language'),onchange:e=>{locale=normalizeLocale(e.target.value);try{localStorage.setItem(LOCALE_KEY,locale);}catch{/* Optional browser preferences. */}syncNativeTitle();renderAll();}},Object.entries(locales).map(([id,spec])=>element('option',{value:id,text:spec.name})));
  select.value=locale;return select;
}
function renderProjects(){
  $('projects').replaceChildren(element('strong',{text:t('workspace.projects')}),element('div',{class:'project-items'},workspace.projects.map(p=>element('div',{class:'project'+(p.id===workspace.active?' active':'')},[
    button(t('projectLabel',{name:p.name})+(p.nativeDraft&&!snapshotMatches(p)?' *':''),()=>{workspace.active=p.id;hostMessage='';selectedPreview=null;selectedSlot=null;selectedSocket=null;renderAll();}),
    element('button',{type:'button',class:'close',text:'×','aria-label':t('closeProjectLabel',{name:p.name}),disabled:workspace.projects.length<=1||hostBusy,onclick:()=>closeCurrentProject(p)})
  ]))),button('＋',newNativeProject,hostBusy),button(t('workspace.copy'),duplicateCurrent,hostBusy),button(t('resetLayout'),()=>{layout=defaultLayout();persistLayout();resize();renderPanels();}));
}
function skillTreeDialog(){
 const project=current(workspace),job=project.draft.jobId;
 if(!job||!nativeStatus?.catalogReady||!nativeHost?.skillTreeWindow)return;
 nativeHost.skillTreeWindow.open({projectId:project.id,nativeId:project.nativeId??null,jobId:job,levels:structuredClone(project.draft.skills??[])})
   .catch(error=>{hostMessage=error.message??String(error);renderStatus();});
}
const projectionKey=project=>JSON.stringify([project.nativeId??null,project.draft]);
function updateCharacterProjection(){
 scheduleRotationSync();
 const project=current(workspace);if(!nativeStatus?.catalogReady||!nativeHost?.characterStats)return;
 const key=projectionKey(project),cached=characterCache.get(project.id);
 if(cached?.key===key)return;
 if(cached?.timer)clearTimeout(cached.timer);
 const entry=pendingProjection(cached,key,project,structuredClone(project.draft));characterCache.set(project.id,entry);paintCharacterProjection();renderStatus();
 entry.timer=setTimeout(async()=>{
   if(characterCache.get(project.id)!==entry||projectionKey(project)!==key){if(characterCache.get(project.id)===entry)characterCache.delete(project.id);return;}
   try{const data=await nativeHost.characterStats(entry.draft,project.nativeId??null);if(characterCache.get(project.id)!==entry||projectionKey(project)!==key)return;entry.data=data;if(data.buffOrder)buffOrderCache.set(project.id,data.buffOrder);damageChoiceCache.set(project.id,{key:damageChoicesKey(project),rows:data.damageSkills??[]});}
   catch(error){entry.error=error.message??String(error);}
   if(current(workspace)===project){paintCharacterProjection();renderStatus();updateEffectPreview();if(damageComparison.sync)void synchronizedDamage(project,entry);}
 },60);
}
function paintCharacterProjection(){
 const equipmentPanel=document.getElementById('panel-equipment'),equipmentAnchor=captureEquipmentScroll(equipmentPanel);
 const p=current(workspace),entry=characterCache.get(p.id);
 const currentEntry=entry?.key===projectionKey(p)?entry:null,displayEntry=visualProjection(entry,projectionKey(p)),data=displayEntry?.data;
 const allocation=document.querySelector('[data-allocation-points]');
 if(allocation){
   const points=data?.allocationPoints;
   allocation.textContent=points?t('workspace.statPointsRemaining',{stat:points.statRemaining,trait:points.traitRemaining}):t('workspace.statPoints');
 }
 const show=v=>v==null?'?':(String(v).startsWith('-')?String(v):'+'+v);
 for(const out of document.querySelectorAll('[data-stat-projection]')){
   const row=data?.rows?.find(x=>x.stat===out.dataset.statProjection);
   const cells=out.querySelectorAll('span');
   const values=row?[show(row.job),show(row.equipment),show(row.other),'= '+(row.total??'?')]:['?','?','?','= ?'];
   out.classList.toggle('merged',mergeBonuses);
   if(row&&mergeBonuses&&[row.job,row.equipment,row.other].every(v=>v!=null)){
     try{values[0]=show((BigInt(row.job)+BigInt(row.equipment)+BigInt(row.other)).toString());}catch{}
   }
   cells.forEach((cell,index)=>cell.textContent=values[index]);
   if(!row)continue;
   out.title=t('workspace.statJob')+': '+(row.job??'?')+'; '+t('workspace.statGear')+': '+(row.equipment??'?')+'; '+t('workspace.statOther')+': '+(row.other??'?')+'; '+t('workspace.statTotal')+': '+(row.total??'?');
 }
 paintEquipmentNotes(p,data,displayEntry);paintDamageChoices();paintEvaluatedEffects();paintCalculation(displayEntry,{t,english:locale==='en-US',compareDamage:comparedDamageText});
 const castNode=document.getElementById('cast-status-content');if(castNode)paintCastStatus(castNode,displayEntry,castMode,{element,t});
 const character=document.getElementById('panel-character');if(character)character.setAttribute('aria-busy',String(!!displayEntry?.pending));
 document.querySelectorAll("[data-buff-order]").forEach(node=>node.dispatchEvent(new Event("buff-order-changed")));
 const note=document.getElementById('character-projection-status');if(note){note.textContent=displayEntry?.error||data?.complete===false?t('log.incomplete'):data?.warnings?.length?t('log.details'):'';note.hidden=!note.textContent;}
 restoreEquipmentScroll(equipmentPanel,equipmentAnchor);publishLog();
}
function character(){
 const d=current(workspace).draft;
 const row=(label,input,tail=[])=>element('div',{class:'native-character-row'},[element('label',{text:label}),input,...tail]);
 const numeric=(value,change,min=0,max=999)=>element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}});
 const jobs=element('select',{'aria-label':t('job'),onchange:e=>{const id=Number(e.target.value);commit(x=>{x.jobId=id;if(id&&x.baseLevel===0){x.baseLevel=275;x.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))if(x.stats[stat]===0)x.stats[stat]=1;}},true);}},catalog.jobs.map(id=>element('option',{value:id,text:id?t('job.'+id):t('selectJob')})));
 jobs.value=String(d.jobId);
 const hpVisible=!!d.combatSettings?.hpsp_input_widget;
 const combatFlag=(k,v)=>commit(x=>{x.combatSettings??={};x.combatSettings[k]=v;},true);
 return [title('character'),element('output',{id:'calculation-pools',class:'muted',text:'HP —　SP —'}),
    row('BaseLv',numeric(!d.jobId&&d.baseLevel===0?275:d.baseLevel,v=>commit(x=>x.baseLevel=v),0),[element('output',{'data-allocation-points':'',class:'allocation-points','aria-live':'polite',text:t('workspace.statPoints')})]),
    row('JobLv',numeric(!d.jobId&&d.jobLevel===0?60:d.jobLevel,v=>commit(x=>x.jobLevel=v),0),[element('output',{text:t('workspace.jobLevelInput')})]),
    row('JOB',jobs,[button(t('workspace.skillTable'),skillTreeDialog,!d.jobId||!nativeStatus?.catalogReady),check('HPSP',hpVisible,v=>combatFlag('hpsp_input_widget',v))]),
    element('div',{class:'stat-component-legend'},[element('span'),element('span',{class:'stat-projection'},['statJobShort','statGearShort','statOtherShort','statTotalShort'].map(key=>element('span',{text:t('workspace.'+key)})))]),
    ...STAT_CODES.map(code=>row(code,numeric(!d.jobId&&d.stats[code]===0&&STAT_CODES.slice(0,6).includes(code)?1:d.stats[code],v=>commit(x=>x.stats[code]=v)),[element('output',{class:'stat-projection','data-stat-projection':code},['?','?','?','= ?'].map(value=>element('span',{text:value})))])),
    element('p',{id:'character-projection-status',class:'muted',hidden:true}),
    ...(hpVisible?[check(t('workspace.logoutHp'),!!d.combatSettings?.use_logout_hpsp,v=>combatFlag('use_logout_hpsp',v)),element('div',{class:'native-inline'},[numberField('MHP',d.mhp,v=>commit(x=>x.mhp=v)),numberField('MSP',d.msp,v=>commit(x=>x.msp=v))]),...['hpPercent','spPercent'].map(key=>element('label',{class:'row'},[element('span',{text:key==='hpPercent'?'HP':'SP'}),element('input',{type:'range',min:0,max:100,value:d[key],oninput:e=>e.target.nextElementSibling.value=e.target.value+'%',onchange:e=>commit(x=>x[key]=Number(e.target.value))}),element('output',{text:d[key]+'%'})]))]:[]),
    element('div',{class:'native-stat-checks'},[check(t('workspace.mergeBonus'),mergeBonuses,v=>{mergeBonuses=v;paintCharacterProjection();}),check(t('includeJobBonus'),d.includeJobBonus,v=>commit(x=>x.includeJobBonus=v))])
 ];
}
function equipment(){
  const project=current(workspace),d=project.draft;
  const patch=(slot,update,rerender=false)=>commit(x=>{x.equipment[slot]??=emptyEquipment();update(x.equipment[slot]);},rerender);
  const savePreset=(slot,piece,name)=>nativeOperation(async()=>{const scope=project.id+':'+slot;const ok=await saveNamedPreset(name,(key,replace,legacyName)=>nativeHost.equipment.save(slot,structuredClone(piece),{jobId:d.jobId,baseLevel:d.baseLevel},key,replace,legacyName),t,globalThis.confirm,legacyPresetOrigins.get(scope)??null);if(ok){forgetPresetName(scope);hostMessage=t('native.saved');}});
  const nav=partNavigation({element,t,slots:catalog.slots});
  const result=[element('div',{class:'native-inline equipment-top'},[element('strong',{text:t('workspace.equipmentCard')}),nav])];
  const nameBox=(label,id,slot,kind=searchKindForSlot(slot),socket=null,slotOnly=false)=>element('button',{type:'button',class:'name-field'+(selectedSlot===slot&&selectedSocket===socket?' active':'')+(!id?' empty-field':''),text:itemName(id,label),title:id?itemName(id,label)+' #'+id:label,'data-search-slot':slot,'data-search-socket':socket??'',...(id?{'data-item-name':String(id)}:{}),onclick:()=>focusSearch(slot,kind,socket,slotOnly)});
  for(const {id,group} of catalog.slots){
    const supportsPreset=['equipment','shadow','costume'].includes(group),piece=d.equipment[id]??emptyEquipment(),occupied=occupiedSlot(project,id,enhancementCache);
    const section=element('section',{class:'equipment-row',id:'equip-'+id,...(occupied?{'data-occupied-host':occupied.hostSlot}:{})},[element('div',{class:'equipment-row-title'},[element('strong',{text:t('slot.'+id)}),...(occupied?[element('small',{text:t('native.occupiedBadge',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId})})]:[])])]);
    if(occupied&&!piece.itemId){
      // Both visible rows represent one physical item. The secondary row owns
      // its own independent slot enchants, never another equipment occurrence.
      const host=d.equipment[occupied.hostSlot];
      const refine=element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:host.refine,'data-refine-slot':occupied.hostSlot,'aria-label':t('refine'),onchange:e=>{if(e.target.validity.valid)patch(occupied.hostSlot,x=>x.refine=Number(e.target.value));}});
      const grade=element('select',{class:'short-grade','data-grade-slot':occupied.hostSlot,'aria-label':t('grade'),onchange:e=>patch(occupied.hostSlot,x=>x.grade=Number(e.target.value))},['N','D','C','B','A'].map((name,i)=>element('option',{value:i,text:name})));grade.value=String(host.grade);
      section.append(element('div',{class:'native-inline'},[
        nameBox(t('workspace.equipmentName'),host.itemId,id),
        button(t('clear'),()=>commit(x=>{const p=x.equipment[occupied.hostSlot];p.itemId=null;p.cards=[null,null,null,null];p.enchants=[null,null,null,null];},true)),refine,grade
      ]));
      for(let i=0;i<4;i++){
        const independent=id>=41&&id<=43,physical=independent?id:occupied.hostSlot;
        const selected=independent?d.slotEnchants?.find(row=>row.slot===id&&row.socket===i)?.itemId:host.cards[i]??host.enchants[i];
        section.append(element('div',{class:'native-inline'},[
          nameBox(t('workspace.cardName',{index:i+1}),selected,physical,independent?'enchant':'attachment',i,independent),
          ...(!independent&&enchantSlotCache.get(host.itemId)?.includes(i)?[button(t('enchant'),()=>openSlotEnchant(physical,i),!!host.cards[i])]:[]),
          button(t('clear'),()=>commit(x=>{if(!independent)replaceEquipmentAttachment(x,physical,i,'cards',null);else x.slotEnchants=(x.slotEnchants??[]).filter(row=>row.slot!==id||row.socket!==i);},true))
        ]));
      }
      const note=equipmentNoteField(id,piece);
      section.append(element('div',{class:'native-inline'},[note,...(piece.itemId&&lapineTargetCache.get(piece.itemId)===true?[element('button',{type:'button',text:t('enchant'),'aria-label':t('q.lapine'),title:t('q.lapine'),onclick:()=>openSlotLapine(id)})]:[]),button(t('clear'),()=>patch(id,x=>x.note='',true))]));
      result.push(section);continue;
    }
    if(supportsPreset){
      const key=project.id+':'+id,preset=presetNameInput({element,t,value:presetNames.get(key)??'',onChanged:name=>presetNames.set(key,name)});
      section.append(element('div',{class:'native-inline preset-strip'},[preset,button(t('save'),()=>savePreset(id,piece,preset.value),!piece.itemId||!nativeStatus?.equipmentReady),button(t('workspace.loadEquipment'),e=>openPreset(id,e.currentTarget),!nativeStatus?.equipmentReady||!nativeHost?.presets)]));
      const refine=element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:piece.refine,'data-refine-slot':id,'aria-label':t('refine'),onchange:e=>{if(e.target.validity.valid)patch(id,x=>x.refine=Number(e.target.value));}});
      const grade=element('select',{class:'short-grade','data-grade-slot':id,'aria-label':t('grade'),onchange:e=>patch(id,x=>x.grade=Number(e.target.value))},['N','D','C','B','A'].map((name,i)=>element('option',{value:i,text:name})));grade.value=String(piece.grade);
      section.append(element('div',{class:'native-inline'},[nameBox(t('workspace.equipmentName'),piece.itemId,id),button(t('clear'),()=>commit(x=>replaceEquipmentItem(x,id,null),true)),refine,grade]));
      for(let i=0;i<4;i++){
        const independentId=d.slotEnchants?.find(r=>r.slot===id&&r.socket===i)?.itemId,selected=piece.cards[i]??piece.enchants[i]??independentId;
        section.append(element('div',{class:'native-inline'},[nameBox(t('workspace.cardName',{index:i+1}),selected,id,independentId?'enchant':'attachment',i,!!independentId),...(piece.itemId&&enchantSlotCache.get(piece.itemId)?.includes(i)?[button(t('enchant'),()=>openSlotEnchant(id,i),!!piece.cards[i])]:[]),button(t('clear'),()=>commit(x=>{replaceEquipmentAttachment(x,id,i,'cards',null);x.slotEnchants=(x.slotEnchants??[]).filter(r=>r.slot!==id||r.socket!==i);},true))]));
      }
      const note=equipmentNoteField(id,piece);
      section.append(element('div',{class:'native-inline'},[note,...(piece.itemId&&lapineTargetCache.get(piece.itemId)===true?[element('button',{type:'button',text:t('enchant'),'aria-label':t('q.lapine'),title:t('q.lapine'),onclick:()=>openSlotLapine(id)})]:[]),button(t('clear'),()=>patch(id,x=>x.note='',true))]));
      section.append(...effectiveEnhancementView(project,id,{element,t,preview:nativeStatus?.equipmentReady?(p,slot)=>enhancementCache.get(p,slot,request=>nativeHost.equipment.preview(request),value=>{
        if(current(workspace)===p){
          const rendered=[...document.querySelectorAll('[data-occupied-host="'+slot+'"]')].map(node=>Number(node.id.slice(6))).sort((a,b)=>a-b);
          const next=[...value.occupiedSlots].sort((a,b)=>a-b);
          if(JSON.stringify(rendered)!==JSON.stringify(next)){const col=tabColumn(layout,'equipment');if(layout.active[col]==='equipment')renderPanel(col);}
        }
      }):null}));
    }else if(['rune','pet','skill'].includes(group)){
      const value=group==='skill'?(d.skills??[]):d[group];
      const key=project.id+':'+id,preset=presetNameInput({element,t,value:presetNames.get(key)??'',onChanged:name=>presetNames.set(key,name)});
      const ready=!!nativeStatus?.equipmentReady&&!!nativeHost?.categoryPreset;
      section.append(element('div',{class:'native-inline preset-strip category-preset'},[
        preset,button(t('save'),()=>nativeOperation(async()=>{
          const payload={kind:group,value:structuredClone(group==='skill'?project.draft.skills??[]:project.draft[group])};
          if(await saveNamedPreset(preset.value,(name,replace,legacyName)=>nativeHost.categoryPreset.save(payload,name,replace,legacyName),t,globalThis.confirm,legacyPresetOrigins.get(key)??null)){forgetPresetName(key);hostMessage=t('native.saved');}
        }),!ready||!(group==='skill'?value.length:value?.itemId)),
        button(t('workspace.loadEquipment'),e=>{
          const field=group==='skill'?'skills':group,baseline=JSON.stringify(project.draft[field]??null);
          openPresetManager({element,t,button,slot:id,anchor:e.currentTarget,adapter:nativeHost.presets,
            isCurrent:()=>current(workspace)===project&&JSON.stringify(project.draft[field]??null)===baseline,
            hasData:()=>group==='skill'?(project.draft.skills??[]).length>0:!!project.draft[group]?.itemId,
            load:name=>nativeHost.categoryPreset.open(group,name),
            replace:result=>{if(result.preset?.kind!==group)throw Error(t('preset.invalid'));commit(x=>{x[field]=structuredClone(result.preset.value);},false);},
            onLoaded:(name,result)=>{rememberPresetName(key,name,result.legacyName);hostMessage=t('native.opened');renderAll();}
          });
        },!ready||!nativeHost?.presets)
      ]));
      if(group==='skill'){section.append(button(t('workspace.skillTable'),skillTreeDialog,!d.jobId||!nativeStatus?.catalogReady));}
      else{
        const options=group==='rune'?Array.from({length:(runeRows.find(r=>r.itemId===value?.itemId)?.maxGroups??6)+1},(_,i)=>String(i)):
          Array.from({length:5},(_,i)=>t('workspace.intimacy.'+i));
        const select=element('select',{class:group==='rune'?'short-grade':'pet-intimacy','aria-label':t('workspace.'+(group==='rune'?'groups':'intimacy')),title:t('workspace.'+(group==='rune'?'groups':'intimacy')),disabled:!value,onchange:e=>commit(x=>x[group][group==='rune'?'groups':'intimacy']=Number(e.target.value),true)},options.map((name,i)=>element('option',{value:i,text:name})));
        select.value=String(value?.[group==='rune'?'groups':'intimacy']??(group==='pet'?4:0));
        const refine=element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:value?.refine??0,disabled:!value,'aria-label':t('refine'),title:t('refine'),onchange:e=>{if(e.target.validity.valid)commit(x=>x.rune.refine=Number(e.target.value));}});
        section.append(element('div',{class:'native-inline category-field'},[
          nameBox(t('workspace.'+group+'Name'),value?.itemId,id,group),
          button(t('clear'),()=>commit(x=>x[group]=null,true)),...(group==='rune'?[refine]:[]),select
        ]));
      }
    }
    if(occupied) section.append(element('p',{class:'notice',text:t('native.occupiedConflict',{slot:t('slot.'+occupied.hostSlot),id:occupied.hostId})}));
    result.push(section);
  }
  return result;
}
function search(){
 const project=current(workspace),session=searchSession(searchSessions,project);
 return workspaceSearchView({element,t,button,project,slot:selectedSlot,session,ready:!!nativeStatus?.catalogReady,active:selectedSlot!==null,
   invoke:request=>nativeHost.choices(request),loadSource:id=>nativeHost.itemSources([id]),loadMonster:id=>nativeHost.monsterSnapshot(id),divinePride:nativeHost?.divinePride,clearField:clearSearchField,
   onSelected:row=>{if(row){selectedPreview=row;if(session.kind==='monster')monsterNames.set(row.id,row.name);else names.set(row.id,row.name);refreshSourceView();}else{selectedPreview=null;effectPreview=null;paintEvaluatedEffects();}},
   onForce:v=>commit(d=>d.force=v),onChanged:()=>{if(session.sharedHost&&project.draft.equipment[selectedSlot]?.itemId)session.sharedHost=null;hostMessage='';renderAll();},isCurrent:p=>current(workspace)===p
 });
}
function activeProjection(project=current(workspace)){
 const entry=characterCache.get(project.id);
 return entry?.key===projectionKey(project)?entry:null;
}
function damageChoicesKey(project){return JSON.stringify([project.draft.jobId,project.draft.skills??[]]);}
function paintDamageChoices(){
 const select=document.querySelector('[data-damage-skill]');if(!select)return;
 const project=current(workspace),entry=activeProjection(project),cached=damageChoiceCache.get(project.id),source=entry?.data?.damageSkills??(cached?.key===damageChoicesKey(project)?cached.rows:[]),groups=skillChoices(source,customSkillRows);
 const d=project.draft,chosen=filterSkillChoices(groups,d.attackSkill,d.attackLevel,damageSkillGroups.get(project.id),damageSkillFilters.get(project.id)??'');
 const optionSignature=JSON.stringify([locale,chosen.blocks]);
 if(select.dataset.optionSignature!==optionSignature){
   select.dataset.optionSignature=optionSignature;
   select.replaceChildren(element('option',{value:'',text:t('skills.choose')}),...chosen.blocks.map(block=>element('optgroup',{label:t('skills.block.'+block.id)},block.rows.map(row=>element('option',{value:row.key,text:row.name+' #'+row.id+' Lv.'+row.level+(row.source==='custom'?' ('+t('skills.custom')+')':'')+(row.formulaAvailable===false?' — '+t('workspace.formulaUnavailable'):'')})))));
 }
 const selection=chosen.selected?.key??'';if(select.value!==selection)select.value=selection;
 const level=document.getElementById('damage-skill-level');if(level){if(document.activeElement!==level)level.value=chosen.available?String(d.attackLevel??chosen.selected.level):'';level.disabled=!chosen.available;level.max=String(chosen.maximum);}
 const note=document.getElementById('damage-skill-status');if(note)note.textContent=entry?.error??(!entry?.data&&d.jobId?t('catalog.loading'):d.attackSkill&&!chosen.available?t('skills.stale'):'');
}
function damageSkillSelector(){
 const select=element('select',{'data-damage-skill':'1','aria-label':t('skills.damageSelect'),onchange:e=>{const [id,level,group]=e.target.value?JSON.parse(e.target.value):[null,null,null];const project=current(workspace);if(group)damageSkillGroups.set(project.id,group);else damageSkillGroups.delete(project.id);commit(draft=>selectDamageSkill(draft,id,level,skillMetadata(customSkillRows,id)),true);}});
 return [select];
}
let regularBuffCategory="all";
function buffs(){
 const project=current(workspace),body=element('div',{class:'workspace-choice-list','data-buff-order':'1'}),filter=element('input',{type:'search',placeholder:t('workspace.buffSearch'),'aria-label':t('workspace.buffSearch')});
 const priorityBody=element('div',{'data-buff-priority':''}),separator=element('hr',{'data-buff-separator':'1'}),regularBody=element('div',{'data-buff-regular':''});
 const tabs=element('div',{class:'buff-category-tabs',role:'group','aria-label':t('workspace.buffCategoryFilter')},['all','skill','food','npc'].map(category=>{
   const tab=element('button',{type:'button','data-buff-category':category,'aria-pressed':String(regularBuffCategory===category),text:t('workspace.buffCategory.'+category),onclick:()=>{regularBuffCategory=category;fill(true);}});
   if(category!=='all')addWorkspaceIcon(tab,BUFF_CATEGORY_ICONS[category]);
   return tab;
 }));
 body.append(priorityBody,separator,tabs,regularBody);
 function fill(regularOnly=false){
   const query=filter.value.trim().toLocaleLowerCase(),order=activeProjection(project)?.data?.buffOrder??buffOrderCache.get(project.id);
   if(!order){priorityBody.textContent=activeProjection(project)?.error??t('catalog.loading');separator.hidden=true;tabs.hidden=true;regularBody.replaceChildren();return;}
   tabs.hidden=false;
   const priorityRows=order.priority,regularRows=order.regular;
   const byId=new Map([...priorityRows,...regularRows].filter(row=>!row.dynamic).map(row=>[String(row.id),row]));
   const renderSection=ordered=>{
     const shown=[];
     for(const info of ordered){
     const row=info;
     const label=row.label,category=BUFF_CATEGORY_ICONS[row.category]?t('workspace.buffCategory.'+row.category):'';
     const details=buffTooltipLines(info,{t,english:locale==='en-US',category});
     if(![label,category,row.category??'',...details.map(line=>line.text)].join(' ').toLocaleLowerCase().includes(query))continue;
     const id=info.id,checked=info.dynamic?(project.draft.dynamicSkills??[]).includes(Number(id)):(project.draft.selectedBuffs??[]).includes(id);
     const control=check(label,checked,on=>{commit(x=>{
       if(info.dynamic){x.dynamicSkills=(x.dynamicSkills??[]).filter(v=>v!==Number(id));if(on)x.dynamicSkills.push(Number(id));return;}
       const exclusive=new Set(row.exclusiveGroups??[]);x.selectedBuffs=(x.selectedBuffs??[]).filter(v=>v!==id&&(!on||!(byId.get(v)?.exclusiveGroups??[]).some(g=>exclusive.has(g))));if(on)x.selectedBuffs.push(id);
     });fill();},false);
     control.dataset.buffId=id;control.dataset.buffGroup=String(info.group);
     if(category){
       const icon=workspaceIcon(BUFF_CATEGORY_ICONS[row.category]);
       icon.classList.add('buff-category-icon');control.insertBefore(icon,control.lastChild);
       control.querySelector('input').setAttribute('aria-label',category+'：'+label);
     }
     attachEffectTooltip(control,label,details);
     shown.push(control);
     }
     return shown;
   };
   if(!regularOnly){
     const priority=renderSection(priorityRows);priorityBody.replaceChildren(...priority);separator.hidden=!priority.length;
   }
   for(const tab of tabs.querySelectorAll('[data-buff-category]'))tab.setAttribute('aria-pressed',String(tab.dataset.buffCategory===regularBuffCategory));
   const regular=renderSection(regularBuffCategory==='all'?regularRows:regularRows.filter(row=>row.category===regularBuffCategory));
   regularBody.replaceChildren(...regular);
 }
 filter.addEventListener('input',()=>fill());body.addEventListener('buff-order-changed',()=>fill());
 fill();return [filter,element('p',{class:'muted',text:t('workspace.buffPreview')}),body];
}
function triggerView(){
 const p=current(workspace),d=p.draft,key=JSON.stringify(d.equipment),filter=element('input',{type:'search',placeholder:t('workspace.triggerSearch')}),body=element('div',{class:'workspace-choice-list'});
 let record=triggerCache.get(p.id);
 const equal=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
 function fill(){const needle=filter.value.toLocaleLowerCase();if(!record?.rows){body.textContent=record?.error??t('catalog.loading');return;}body.replaceChildren(...record.rows.filter(row=>(row.display.label+' '+row.display.attackLabel+' '+row.display.description).toLocaleLowerCase().includes(needle)).map(row=>{
   const selected=(p.draft.attackSelections??[]).some(v=>equal(v,row.selection));
   const label=[t('slot.'+row.selection.slot),row.display.label,row.display.attackLabel,row.display.description].filter(Boolean).join(' · ');
   const control=check(label,selected,on=>commit(x=>{x.attackSelections=(x.attackSelections??[]).filter(v=>!equal(v,row.selection));if(on)x.attackSelections.push(row.selection);}));
   return attachEffectTooltip(control,row.display.label,attackTooltipLines(row.display,{t}));
 }));}
 filter.addEventListener('input',fill);
 if(record?.key!==key&&nativeStatus?.catalogReady&&nativeHost?.triggers){record={key};triggerCache.set(p.id,record);const expected=record;nativeHost.triggers(d).then(rows=>{if(triggerCache.get(p.id)!==expected)return;expected.rows=rows;fill();}).catch(error=>{expected.error=error.message;fill();});}
 fill();return [filter,element('p',{class:'muted',text:t('workspace.triggerPreview')}),body];
}
// As in the original desktop, the equipment list shows evaluated descriptions.
 // The editable function source remains exclusively in the function page.
function equipmentNoteField(slot,piece){
 const node=element('button',{type:'button',class:'name-field note-field'+(piece.note?'':' empty-field'),'data-slot-note':slot,'aria-label':t('preset.note'),text:piece.note?t('workspace.noteSet'):t('workspace.option')});
 node.addEventListener('click',()=>focusFunctions(slot));
 return node;
}
function paintEquipmentNotes(project,data,entry){
 const effects=data?.effects;
 for(const node of document.querySelectorAll('[data-slot-note]')){
   const slot=Number(node.dataset.slotNote),source=project.draft.equipment[slot]?.note;
   const previous=entry?.draft?.equipment?.[slot],current=project.draft.equipment[slot];
   const matching=!entry?.pending||(previous?.note===current?.note&&previous?.itemId===current?.itemId);
   const note=matching?effects?.notes?.find(row=>Number(row.slot)===slot):null;
   const english=locale==='en-US';
   const lines=(note?.rows??[]).map(row=>[english?row.labelEn??row.label:row.label,english?row.displayEn??row.display:row.display].filter(Boolean).join(' '));
   const summary=!source?.trim()?t('workspace.option'):lines.length?lines.join('\n'):!entry?.pending&&data?.complete&&effects?.stage==='evaluated'?t('workspace.noteInactive'):t('workspace.noteSet');
   node.textContent=summary;node.title=summary;
   node.classList.toggle('empty-field',!source?.trim());
 }
}
function focusFunctions(slot){
 selectedSlot=slot;selectedSocket=null;const column=tabColumn(layout,'function');
 layout.active[column]='function';persistLayout();renderPanel(column);
}
function functionsView(){
 const project=current(workspace),slot=selectedSlot??null;
 const source=slot===null?'':project.draft.equipment[slot]?.note??'';
 const key=project.id+':'+slot;let session=functionSessions.get(key);
 if(!session){session=createFunctionEditorSession(source);functionSessions.set(key,session);}
 const isCurrent=()=>current(workspace)===project&&selectedSlot===slot;
 return functionEditorView({element,t,button,adapter:nativeStatus?.catalogReady?nativeHost.functions:null,session,slotLabel:slot===null?null:t('slot.'+slot),source,isCurrent,
  onApply:value=>{if(!isCurrent()||slot===null)return false;commit(x=>{x.equipment[slot]??=emptyEquipment();x.equipment[slot].note=value;},true);return true;},
  onClear:()=>{if(!isCurrent()||slot===null)return false;commit(x=>{x.equipment[slot]??=emptyEquipment();x.equipment[slot].note='';},true);return true;}
 });
}
const targetCodes={size:['small','medium','large'],element:['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'],race:['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'],class:['normal','boss']};
function combatPatch(key,value,monster=false,rerender=false){
 commit(x=>{if(monster)setTargetValue(x,key,value);else{x.combatSettings??={};x.combatSettings[key]=value;}},rerender);
}
function damageField(key,control){return element('label',{class:'field'},[element('span',{text:t(key)}),control]);}
function targetControls(defense=false){
 const d=current(workspace).draft,combat=d.combatSettings??{};
 const control=(key,list,monsterField=true)=>{const select=element('select',{'aria-label':t('workspace.'+key),onchange:e=>combatPatch(key,Number(e.target.value),monsterField,true)},list.map((name,id)=>element('option',{value:id,text:t('target.'+name)})));select.value=String(monsterField?targetValue(combat,key):combat[key]??0);return damageField('workspace.'+key,select);};
 const attrs=[control('size',targetCodes.size),control('element',targetCodes.element),...(!defense?[numberField(t('workspace.elementLevel'),targetValue(combat,'element_lv'),v=>{if(v!==null)combatPatch('element_lv',v,true,true);},1,4)]:[]),control('race',targetCodes.race),control('class',targetCodes.class)];
 if(defense)return [element('div',{class:'damage-target-attributes'},[...attrs,control('monster_attack_element',targetCodes.element,false)])];
 const stat=(key,label=key)=>numberField(t('workspace.'+label),targetValue(combat,key),v=>{if(v!==null)combatPatch(key,v,true,true);},0,1000000);
 const spec=skillMetadata(customSkillRows,d.attackSkill);
 const physical=spec&&!['magic'].includes(spec.kind),magical=!spec||spec.kind==='magic';
 const columns=[...(physical||!spec?['defc','def','res']:[]),...(magical?['mdefc','mdef','mres']:[]),'monster_luk'];
 return [element('div',{class:'damage-target-attributes'},attrs),element('div',{class:'damage-target-stats'},columns.map(key=>stat(key,key==='monster_luk'?'luk':key)))];
}
function calculationOutput(kind){return element('div',{class:'native-textbox results-text',id:'calculation-'+kind,role:'status',text:t('calc.waiting')});}
function damageReductionSelect(){
 const d=current(workspace).draft,c=d.combatSettings??{};
 const select=element('select',{'aria-label':t('workspace.reduction'),onchange:e=>combatPatch('damage_multiplier_percent',Number(e.target.value),false,true)},[100,10,1,0.1].map(v=>element('option',{value:v,text:v+'%'})));
 select.value=String(c.damage_multiplier_percent??100);return select;
}
let totalEffectQuery='';
function results(key){
 const d=current(workspace).draft,controls=[];
 if(key==='damage'||key==='defense'){
   const project=current(workspace),combat=d.combatSettings??{};
   const monsterButton=button(t('workspace.monsterSearch')+(d.targetId?' ('+(monsterNames.get(d.targetId)??combat.monster?.name??'#'+d.targetId)+')':''),()=>nativeHost?.monsterWindow?.open(monsterScope(project,key==='defense'?'defense':'damage')).catch(error=>{hostMessage=error.message??String(error);renderStatus();}));
   monsterButton.classList.add('damage-monster-button');if(d.targetId)monsterButton.dataset.monsterId=String(d.targetId);
   if(key==='defense')return [monsterButton,...targetControls(true),calculationOutput('defense')];
   const spec=skillMetadata(customSkillRows,d.attackSkill),formulaText=d.formulaOverride??spec?.formula??'';
   const filter=element('input',{type:'search','aria-label':t('workspace.skillFilter'),value:damageSkillFilters.get(project.id)??'',oninput:e=>{damageSkillFilters.set(project.id,e.target.value);paintDamageChoices();}});
   const attack=element('select',{'aria-label':t('workspace.attackElement'),onchange:e=>commit(x=>{x.combatSettings??={};x.combatSettings.attack_element=Number(e.target.value);x.combatSettings.attack_element_auto=false;},true)},targetCodes.element.map((name,id)=>element('option',{value:id,text:t('target.'+name)})));
   attack.value=String(combat.attack_element??(spec?.element<=9?spec.element:0));
   const hits=element('input',{id:'calculation-hits',readOnly:true,'aria-label':t('workspace.damageHits'),value:spec?.hits&&/^[-+]?\d+$/.test(spec.hits.trim())?spec.hits:t('workspace.notImplemented'),title:spec?.hits??''});
   const formula=element('input',{'aria-label':t('workspace.skillFormula'),placeholder:t('workspace.skillFormula'),value:formulaText,onchange:e=>commit(x=>x.formulaOverride=e.target.value||null,true)});
   controls.push(element('div',{class:'damage-skill-controls'},[
     element('label',{class:'field damage-filter'},[element('span',{text:t('workspace.skillFilter')}),element('div',{class:'native-inline'},[filter,button(t('clear'),()=>{filter.value='';damageSkillFilters.delete(project.id);paintDamageChoices();filter.focus();})])]),
     element('label',{class:'field damage-skill'},[element('span',{text:t('workspace.skillName')}),...damageSkillSelector()]),
     element('label',{class:'field damage-level'},[element('span',{text:t('workspace.skillLevel')}),element('input',{id:'damage-skill-level',type:'number',step:1,min:1,max:65535,value:d.attackLevel??'',onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')commit(x=>x.attackLevel=Number(e.target.value));}})]),
     damageField('workspace.attackElement',attack),damageField('workspace.damageHits',hits),
     ...visibleWeights(spec,formulaText).map(k=>numberField(t('workspace.weight.'+k),combat.skill_weights?.[k]??0,v=>{if(v!==null)commit(x=>{x.combatSettings??={};x.combatSettings.skill_weights??={};x.combatSettings.skill_weights[k]=v;});},0,1000000))
   ]));
   controls.push(element('div',{class:'damage-formula-controls'},[damageField('workspace.skillFormula',formula),damageField('workspace.skillPercent',element('input',{id:'calculation-percent',readOnly:true,value:'—','aria-label':t('workspace.skillPercent')}))]));
   controls.push(element('p',{id:'damage-skill-status',class:'muted damage-skill-status'}),calculationOutput('damage'));
   const comparison=damageComparison;
   controls.push(element('div',{class:'damage-tools damage-separator'},[
     addWorkspaceIcon(button(t('workspace.multiCompare'),()=>openTool('tool.compare')),'compare'),
     button(t('workspace.saveCompare'),()=>saveDamageComparison(project),!nativeHost?.damageBaseline||comparison.busy),
     check(t('workspace.continuousCompare'),comparison.continuous,v=>{comparison.continuous=v;if(!v)comparison.syncSerial++;},comparison.busy),
     check(t('workspace.syncCompare'),comparison.sync,v=>setDamageSync(project,v),comparison.busy||!comparison.baseline?.syncAvailable),
     button(t('workspace.runCompare'),()=>runDamageComparison(project),comparison.busy||!nativeHost?.analysis),
     button(t('workspace.editSkill'),openFormulaEditor)
   ]));
   controls.push(element('div',{class:'damage-special damage-separator'},SPECIAL_DAMAGE_KEYS.map(k=>check(t('workspace.special.'+k),combat.special?.[k]===true,v=>commit(x=>{x.combatSettings??={};x.combatSettings.special??={};x.combatSettings.special[k]=v;})))));
   controls.push(...targetControls());
   if(betelgeuseVisible(combat)){
     const choose=(key,max)=>{const select=element('select',{'aria-label':t('workspace.'+key),disabled:!nativeHost?.betelgeuseReduction,onchange:async e=>{
       const value=Number(e.target.value),serial=projectionKey(project);
       const stars=key==='betelgeuse_def'?value:Number(combat.betelgeuse_def??0),souls=key==='betelgeuse_soul'?value:Number(combat.betelgeuse_soul??0);
       try{const reduction=await nativeHost.betelgeuseReduction(stars,souls);if(current(workspace)===project&&projectionKey(project)===serial)commit(x=>setBetelgeuse(x,key,value,reduction),true);}
       catch(error){hostMessage=error.message;renderStatus();renderPanel(tabColumn(layout,'damage'));}
     }},Array.from({length:max+1},(_,i)=>element('option',{value:i,text:i})));select.value=String(combat[key]??0);return damageField('workspace.'+key,select);};
     controls.push(element('div',{class:'damage-target-attributes'},[choose('betelgeuse_def',5),choose('betelgeuse_soul',10),damageField('workspace.betelgeuse_reduction',element('output',{text:String(combat.betelgeuse_reduction_percent??0)+'%'}))]));
   }
   controls.push(monsterButton,element('div',{class:'damage-actions'},[addWorkspaceIcon(button(t('workspace.openRotation'),()=>openTool('tool.rotation')),'damage'),button(t('workspace.calculate'),()=>{characterCache.delete(project.id);updateCharacterProjection();})]));
   return controls;
 }

 if(key==='total_effect'){
   const search=element('input',{id:'total-effect-search',type:'search','aria-label':t('workspace.filterEffect'),placeholder:t('workspace.filterEffect'),value:totalEffectQuery,oninput:e=>{totalEffectQuery=e.target.value;paintEvaluatedEffects();}});
   return [element('div',{class:'native-inline'},[search,button(t('clear'),()=>{search.value='';totalEffectQuery='';paintEvaluatedEffects();search.focus();})]),element('div',{class:'native-textbox results-text',id:'source-'+key,text:''})];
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
function updateEffectPreview(){
 if(!document.getElementById('source-current_effect')||selectedSlot===null||!nativeStatus?.catalogReady)return;
 const project=current(workspace),session=searchSession(searchSessions,project);
 const row=session.page?.rows.find(r=>r.id===selectedPreview?.id&&r.kind===selectedPreview?.kind);
 if(!row||!['equipment','card','enchant'].includes(row.kind)){effectPreview=null;paintEvaluatedEffects();return;}
 const key=JSON.stringify([project.id,project.draft,selectedSlot,selectedSocket,row.id,row.kind]);
 if(effectPreview?.key===key)return;
 if(effectPreview?.timer)clearTimeout(effectPreview.timer);
 const temp={id:project.id,draft:structuredClone(project.draft),past:[],future:[]};
 if(!applyCatalogSelection(temp,selectedSlot,session,row)){effectPreview=null;paintEvaluatedEffects();return;}
 const entry={key,project,slot:selectedSlot,socket:selectedSocket,id:row.id,data:null};effectPreview=entry;
 entry.timer=setTimeout(async()=>{
   try{const data=await nativeHost.characterStats(temp.draft,project.nativeId??null);if(effectPreview===entry&&current(workspace)===project&&selectedSlot===entry.slot&&selectedSocket===entry.socket&&selectedPreview?.id===entry.id){entry.data=data;paintEvaluatedEffects();}}
   catch(error){if(effectPreview===entry){entry.error=error.message;paintEvaluatedEffects();}}
 },100);
}
function paintEvaluatedEffects(){
 const project=current(workspace),entry=visualProjection(characterCache.get(project.id),projectionKey(project)),data=entry?.data,effects=data?.effects;
 const currentNode=document.getElementById('source-current_effect'),sets=document.getElementById('source-set_effect'),total=document.getElementById('source-total_effect');
 function fill(node,rows){
   if(!node)return;
   node.setAttribute('aria-busy',String(!!entry?.pending));
   const signature=JSON.stringify([locale,hidePhysicalEffects,hideMagicEffects,showEffectSources,node===total?totalEffectQuery:'',entry?.error??'',data?.complete,effects?.truncated]);
   if(node.effectRows===rows&&node.effectPresentation===signature)return;
   node.effectRows=rows;node.effectPresentation=signature;
   const english=locale==='en-US';
   const visibleRows=(rows??[]).filter(row=>!(hidePhysicalEffects&&row.category==='physical')&&!(hideMagicEffects&&row.category==='magical'));
   const rendered=visibleRows.flatMap(row=>{
     const label=english?row.labelEn??row.label:row.label,display=english?row.displayEn??row.display:row.display;
     const sources=showEffectSources&&node!==currentNode?row.sources??[]:[];
     const lines=sources.length?[
       ...sources.map(src=>label+' '+(english?src.displayEn??src.display:src.display)+' ← 〔'+(english?src.labelEn??src.label:src.label)+'〕'),
       ...(sources.length>1?['🧮↳ '+label+' '+display+' ← 〔'+t('workspace.effectSum')+'〕']:[])
     ]:[label+' '+display];
     const visible=node===total?filterTotalEffectLines(lines,totalEffectQuery):lines;
     if(!visible.length)return [];
     if(!sources.length)return [element('div',{class:'effect-value',text:visible[0]})];
     return [element('div',{class:'effect-line'},[
       ...visible.map(text=>element('div',{class:'effect-value',text})),
       ...(row.sourcesTruncated?[element('div',{class:'muted',text:t('workspace.sourceTruncated')})]:[])
     ])];
   });
   node.replaceChildren(...rendered);
   if(entry?.error)node.append(element('p',{class:'notice',text:t('log.incomplete')}));
   else if(data&&!effects)node.append(element('p',{class:'notice',text:t('calc.unavailable')}));
   else if(effects?.truncated)node.append(element('p',{class:'notice',text:t('workspace.sourceTruncated')}));
   if(data&&!data.complete)node.append(element('p',{class:'muted',text:t('log.incomplete')}));
 }
 if(currentNode){
   const preview=effectPreview?.project===project?effectPreview:null,shown=preview?.data?.effects??effects;
   const selectedId=selectedPreview?.id??(selectedSocket===null?project.draft.equipment[selectedSlot]?.itemId:project.draft.equipment[selectedSlot]?.cards?.[selectedSocket]??project.draft.equipment[selectedSlot]?.enchants?.[selectedSocket]);
   const selectedItem=shown?.items?.find(s=>Number(s.slot)===selectedSlot&&String(s.itemId)===String(selectedId)&&(s.socket==null?selectedSocket===null:s.socket===selectedSocket))??shown?.items?.find(s=>Number(s.slot)===selectedSlot&&String(s.itemId)===String(selectedId));
   fill(currentNode,selectedItem?.rows??(!shown?.items?shown?.slots?.find(s=>Number(s.slot)===selectedSlot)?.rows:[])??[]);
   if(preview&&!preview.data)currentNode.textContent=preview.error??t('catalog.loading');
 }
 if(sets)fill(sets,effects?.setTotal??effects?.sets?.flatMap(s=>s.rows)??[]);
 if(total)fill(total,effects?.total??[]);
}
function refreshSourceView(){
 const row=selectedPreview;
 const raw=document.getElementById('raw-item'),setList=document.getElementById('selected-set-list');
 if(row&&['equipment','card','enchant','unknown'].includes(row.kind??'equipment')&&(raw||setList))sourceReport([row.id],data=>{
   if(selectedPreview?.id!==row.id)return;
   const item=data.items[0];
   if(raw?.isConnected)raw.textContent=item?.rawProgram.join('\n')??'';
   if(setList?.isConnected)setList.textContent=(data.truncated?t('workspace.sourceTruncated')+'\n':'')+formatSetRequirements(data.sets,t);
 });
 updateEffectPreview();paintEvaluatedEffects();
}
let castMode='bar';
const CAST_MODE_KEY='ro-desktop-cast-mode-v1';
try{if(localStorage.getItem(CAST_MODE_KEY)==='text')castMode='text';}catch{}
function castStatus(){
 const node=castStatusView({element,t,button,mode:castMode,onMode:mode=>{
   castMode=mode;try{localStorage.setItem(CAST_MODE_KEY,mode);}catch{}
   renderPanel('left');
 }});
 node.dataset.mode=castMode;node.dataset.locale=locale;return node;
}
let showRawEffects=false,showEffectSources=true,hidePhysicalEffects=false,hideMagicEffects=false;
function rawView(){return element('section',{class:'native-effects'},[...(showRawEffects?[element('div',{class:'native-section-label',text:t('workspace.rawEffects')}),element('div',{class:'native-textbox',id:'raw-item',text:t('workspace.notImplemented')}),element('div',{class:'native-textbox',text:t('workspace.notImplemented')})]:[]),element('div',{class:'native-section-label',text:t('workspace.effectParse')})]);}
function resultFilters(){return element('div',{class:'native-result-filters'},[
 check(t('workspace.hideRaw'),!showRawEffects,v=>{showRawEffects=!v;renderPanel('right');}),
 check(t('workspace.sources'),showEffectSources,v=>{showEffectSources=v;paintEvaluatedEffects();}),
 check(t('workspace.hidePhysical'),hidePhysicalEffects,v=>{hidePhysicalEffects=v;paintEvaluatedEffects();}),
 check(t('workspace.hideMagic'),hideMagicEffects,v=>{hideMagicEffects=v;paintEvaluatedEffects();}),
 element('label',{class:'native-inline'},[element('span',{text:t('workspace.reduction')}),damageReductionSelect()])
]);}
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
    id:'tab-'+id,'aria-controls':'panel-'+id,'aria-selected':String(id===key),text:t(id)+(id==='buff'?' ('+(((current(workspace).draft.selectedBuffs?.length??0)+(current(workspace).draft.dynamicSkills?.length??0)))+')':id==='triggers'?' ('+(current(workspace).draft.attackSelections?.length??0)+')':''),
    title:t('moveTabHint'),onclick:()=>{layout.active[column]=id;persistLayout();renderPanel(column);$(column).querySelector('[data-tab-id="'+id+'"]')?.focus();}});
  const label=element('span',{'data-tab-label':'1',text:node.textContent});
  node.replaceChildren(label);addWorkspaceIcon(node,TAB_ICONS[id]);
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
  const equipmentAnchor=oldBody?.dataset.tab===key?captureEquipmentScroll(oldBody):null;
  const focused=document.activeElement,focusState=oldBody?.dataset.tab===key&&oldBody.contains(focused)&&focused.matches('input,select,textarea')?{
    id:focused.id,label:focused.getAttribute('aria-label'),type:focused.tagName,slot:focused.closest('[id^="equip-"]')?.id,
    index:[...oldBody.querySelectorAll('input,select,textarea')].indexOf(focused)
  }:null;
  if(oldBody?.dataset.tab)scrollByTab.set(oldBody.dataset.tab,oldBody.scrollTop);
  const content=key==='character'?character():key==='equipment'?equipment():key==='search'?search():key==='buff'?buffs():key==='triggers'?triggerView():key==='function'?functionsView():resultTabs.has(key)?results(key):key?[title(key),notice()]:[element('div',{class:'empty',text:t('emptyColumn')})];
  const bar=element('div',{class:'tabs',role:'tablist','aria-label':t('workspaceTabs')},layout.tabs[column].map(id=>tabButton(id,column,key)));
  if(!key)bar.append(element('span',{class:'empty-tab-hint',text:t('dropTabHere')}));
  const oldCast=column==='left'?$(column).querySelector('.native-cast'):null;
  const reuseCast=oldCast?.dataset.mode===castMode&&oldCast?.dataset.locale===locale;
  if(oldCast&&!reuseCast)for(const animation of oldCast.getAnimations?.({subtree:true})??[])animation.cancel();
  const body=element('div',{class:'panel-body',role:'tabpanel','data-tab':key??'',id:key?'panel-'+key:'panel-empty-'+column,...(key?{'aria-labelledby':'tab-'+key}:{})},content);
  if(reuseCast&&oldBody){$(column).querySelector('.tabs').replaceWith(bar);oldBody.replaceWith(body);}
  else $(column).replaceChildren(...(column==='right'?[rawView()]:[]),bar,body,...(column==='left'?[castStatus()]:column==='right'?[resultFilters()]:[]));
  body.scrollTop=scrollByTab.get(key)??0;
  if(focusState){
    const fields=[...body.querySelectorAll('input,select,textarea')],target=focusState.id?fields.find(node=>node.id===focusState.id):fields.find(node=>focusState.slot&&node.closest('[id^="equip-"]')?.id===focusState.slot&&node.getAttribute('aria-label')===focusState.label&&node.tagName===focusState.type)??fields[focusState.index];
    if(target&&!target.disabled&&target.tagName===focusState.type&&target.getAttribute('aria-label')===focusState.label)target.focus({preventScroll:true});
  }
  refreshSourceView();paintCharacterProjection();
  // Restore after dynamic notes and cast-status layout have been painted.
  // On real tab transitions keep the existing per-tab numeric behavior.
  restoreEquipmentScroll(body,equipmentAnchor);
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
  const live=activeProjection(project),complete=live?.data?.complete;
  const diagnostic=live?.error||complete===false?t('log.incomplete'):complete===true?(live.data.warnings?.length?t('log.details'):''):project.nativeMetadata?.requiresReview?t('log.details'):'';
  $('status').replaceChildren(element('span',{text:t('draftStatus',{count:n})}),element('span',{'aria-live':'polite',text:hostMessage||t(visualProjection(characterCache.get(project.id),projectionKey(project))?.pending?'workspace.calculationUpdating':project.nativeMetadata?.playerConfigured===false?'native.blankSnapshot':nativeStatus&&!nativeStatus.catalogReady?'native.catalogPending':nativeStatus?.catalogReady?'workspace.dataReady':'pending')}),...(diagnostic?[button(diagnostic,openLog,!nativeHost?.toolWindow)]:[]));publishLog();

}
function renderAll(){
  document.documentElement.lang=locale;document.title=t('title');
  $('projects').setAttribute('aria-label',t('projectsLabel'));
  document.querySelector('[data-divider="0"]').setAttribute('aria-label',t('resizeLeft'));
  document.querySelector('[data-divider="1"]').setAttribute('aria-label',t('resizeRight'));
  renderToolbar();renderProjects();renderPanels();renderStatus();updateNames();updateEnchantSlots();updateLapineTargets();updateCharacterProjection();
  if(damageComparison.sync)void synchronizedDamage(current(workspace),activeProjection());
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
const toolbar=$('toolbar');
toolbar.addEventListener('pointermove',()=>{toolbar.dataset.pointerActive='true';});
toolbar.addEventListener('pointerleave',()=>{delete toolbar.dataset.pointerActive;});
window.addEventListener('blur',()=>{delete toolbar.dataset.pointerActive;});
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
