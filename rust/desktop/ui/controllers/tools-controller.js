import {clearEffectPreview} from '../state/project-scope.js';
// Scoped auxiliary native windows, presets, query events and session synchronization.
import {applyMonsterWindowPatch,monsterScopeMatches} from '../state/monster-window.js';
import {skillTreeScopeMatches} from '../presentation/skill-tree.js';
import {openCalculationTrace} from '../views/calculation.js';
import {openPresetManager} from '../views/preset-manager.js';
import {applyEquipmentPreset,equipmentBaseline} from '../state/equipment-preset.js';
import {snapshotMatches} from '../state/native-project.js';
import {openSkillEditor} from '../views/skill-editor.js';
import {applyEdit,current} from '../state/workspace.js';
import {tabColumn} from '../state/layout.js';
import {analysisSession} from '../state/analysis-drafts.js';
import {openAnalysisTool} from '../views/analysis-tools.js';
import {openQueryTool} from '../views/query-tools.js';
import {openReplayTool} from '../views/replay-tool.js';
import {emptyReplayAdapter} from '../state/replay-tool.js';
import {createQueryAdapter} from '../adapters/query-tools.js';
import {unavailableQueryAdapter} from '../state/query-tools.js';

export function createToolsController({state,ui,controllers}){
  let logOpened=false;
  let lastLogKey=null;
  let logSequence=0;
  const logHistory=[];
  let queryListenersInstalled=false;
  let queryAdapter=unavailableQueryAdapter;
  let replayAdapter=emptyReplayAdapter;
  function setQueryTransport(transport){queryAdapter=transport?createQueryAdapter(transport):unavailableQueryAdapter;}
  function setReplayAdapter(adapter){replayAdapter=adapter??emptyReplayAdapter;}
  function openPreset(slot,anchor){
   const project=current(state.workspace),d=project.draft,baseline=equipmentBaseline(project,slot),offhandBaseline=slot===4?equipmentBaseline(project,3):null,player={jobId:d.jobId,baseLevel:d.baseLevel,placementMode:d.force?'forced':'strict'};
   if(!state.host.client?.presets)return;
   openPresetManager({element:ui.element,t:ui.t,button:ui.button,slot,anchor,adapter:state.host.client.presets,
    isCurrent:()=>current(state.workspace)===project&&equipmentBaseline(project,slot)===baseline&&(slot!==4||equipmentBaseline(project,3)===offhandBaseline)&&project.draft.jobId===player.jobId&&project.draft.baseLevel===player.baseLevel&&(project.draft.force?'forced':'strict')===player.placementMode,
    hasData:()=>{const piece=d.equipment[slot];return !!(piece?.itemId||piece?.note||piece?.cards?.some(Boolean)||piece?.enchants?.some(Boolean));},
    load:name=>state.host.client.equipment.open(slot,player,name),
    replace:result=>{if(applyEquipmentPreset(project,slot,result,baseline))controllers.equipment.finishEquipmentApply(project,{slot,kind:'equipment'},result);},
    onLoaded:(name,result)=>{controllers.equipment.rememberPresetName(project.id+':'+slot,name,result.legacyName);state.host.message=ui.t('native.opened');controllers.workspace.refreshProject(d,{tabs:['equipment','search','function']});}
   });
  }
  let rotationOpened=false;
  let rotationSyncTimer=null;
  let rotationSyncBusy=false;
  let rotationContextKey='';
  function rotationPayload(project){return {active:project.id,projects:[{id:project.id,name:project.name,nativeId:project.nativeId??null,draft:structuredClone(project.draft)}]};}
  function rotationKey(project){return JSON.stringify([project.id,project.name,project.nativeId,project.draft]);}
  function scheduleRotationSync(){
   if(!rotationOpened||!state.host.client?.toolWindow)return;
   const p=current(state.workspace);if(rotationKey(p)===rotationContextKey)return;
   clearTimeout(rotationSyncTimer);
   rotationSyncTimer=setTimeout(async()=>{
     rotationSyncTimer=null;if(rotationSyncBusy){scheduleRotationSync();return;}
     const project=current(state.workspace),key=rotationKey(project);if(key===rotationContextKey)return;
     rotationSyncBusy=true;
     try{rotationOpened=await state.host.client.toolWindow.open('rotation',rotationPayload(project),null,true)!==false;rotationContextKey=key;}
     catch{rotationOpened=false;/* Closed/replaced tool: stop until the next explicit open. */}
     finally{rotationSyncBusy=false;if(rotationOpened&&rotationKey(current(state.workspace))!==rotationContextKey)scheduleRotationSync();}
   },120);
  }
  function openStandalone(kind,refreshOnly=false){
   const project=current(state.workspace),host=state.host.client;
   if(!host?.toolWindow)return;
   const payload=kind==='rotation'?rotationPayload(project):kind==='compare'?{active:project.id,projects:state.workspace.projects.map(p=>({id:p.id,name:p.name,nativeId:p.nativeId??null,draft:structuredClone(p.draft)}))}:null;
   const player=kind==='batch'?{jobId:project.draft.jobId,baseLevel:project.draft.baseLevel}:null;
   const key=kind==='rotation'?rotationKey(project):null;
   return host.toolWindow.open(kind,payload,player,refreshOnly).then(open=>{
      if(kind==='rotation'){rotationOpened=open!==false;rotationContextKey=key;scheduleRotationSync();}
   }).catch(error=>{state.host.message=error.message??String(error);controllers.workspace.renderStatus();});
  }
  function openTool(kind){if(state.host.client?.toolWindow)return openStandalone(kind.slice(5));const project=current(state.workspace);openAnalysisTool(kind,state.workspace,project,analysisSession(state.sessions.analysis,project),{element:ui.element,t:ui.t,button:ui.button});}
  function currentLogSnapshot(){
   const project=current(state.workspace),entry=controllers.projection.activeProjection(project),data=entry?.data;
   const metadata=structuredClone(project.nativeMetadata??{});
   // Effective enhance/occupancy rows belong to live item presentation, not
   // hidden diagnostics; migration records stay read-only.
   delete metadata.effectiveEnhancements;
   const nativeIssues=state.host.issueProject===project.id?(state.host.issues??[]):[];
   const issues=[...(data?.issues??[]),...nativeIssues];
   const noSkill=issues.some(issue=>issue.code==='no_skill_selected');
   const warnings=[entry?.error,...(metadata.rrfWarnings??[]),...(data?.warnings??[]),noSkill?null:data?.calculation?.damageError,data?.calculation?.defenseError,...nativeIssues.map(issue=>issue.message??issue.code)].filter(Boolean);
   return {projectId:project.id,projectName:String(project.name),snapshotCurrent:snapshotMatches(project),metadata,calculationComplete:typeof data?.complete==='boolean'?data.complete:entry?.error?false:null,warnings:[...new Set(warnings)],issues,status:state.host.message||''};
  }
  function publishLog(force=false){
   if(!state.host.client?.toolWindow)return;
   const log=currentLogSnapshot(),key=JSON.stringify(log),changed=key!==lastLogKey;
   if(!force&&!changed)return;
   if(changed){
     lastLogKey=key;
     const message=[log.status,...log.warnings].filter(Boolean).join(' · ').slice(0,1024)||ui.t(log.calculationComplete===true?'log.complete':'log.waiting');
     logHistory.unshift({time:new Date().toLocaleTimeString(),project:log.projectName.slice(0,256),message});logHistory.splice(64);
   }
   if(!logOpened)return;
   const sequence=++logSequence;
   state.host.client.toolWindow.logUpdate({...log,revision:sequence,history:logHistory.slice()}).then(open=>{if(sequence===logSequence&&!open)logOpened=false;}).catch(()=>{if(sequence===logSequence)logOpened=false;});
  }
  async function openLog(){
   if(!state.host.client?.toolWindow)return;
   try{await state.host.client.toolWindow.open('log');logOpened=true;publishLog(true);}
   catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}
  }
  async function openTraceWindow(){
   const data=controllers.projection.activeProjection(current(state.workspace))?.data;
   if(!data?.calculation?.damage)return;
   if(!state.host.client?.toolWindow)return openCalculationTrace(data,{element:ui.element,t:ui.t,button:ui.button,english:state.settings.locale==='en-US'});
   try{await state.host.client.toolWindow.open('trace');await state.host.client.toolWindow.traceUpdate({complete:data.complete,calculation:{damage:structuredClone(data.calculation.damage)}});}
   catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}
  }
  function refreshSkillRules(initial=false){
   if(!state.host.client?.skills?.rows)return;
   const cache=state.catalog.skillCache;cache.clear();
   const generation=cache.generation;
   return cache.read('rows',()=>state.host.client.skills.rows()).then(rows=>{
     if(rows===undefined||generation!==cache.generation)return;
     state.projection.character.clear();clearEffectPreview(state);state.projection.damageChoice.clear();
     if(initial)controllers.workspace.renderTabs(['damage','search']);else controllers.workspace.refreshProject(null,{tabs:['damage','search']});
   }).catch(()=>{});
  }
  function openFormulaEditor(){if(state.host.client?.toolWindow)return openStandalone('skills');openSkillEditor({element:ui.element,t:ui.t,button:ui.button,adapter:null});}
  function openReplayWindow(){if(state.host.client?.toolWindow)return openStandalone('replay');openReplayTool({element:ui.element,t:ui.t,button:ui.button,adapter:replayAdapter});}
  function installQueryListeners(){
   const event=globalThis.__TAURI__?.event;
   if(queryListenersInstalled||!event?.listen)return;
   queryListenersInstalled=true;
   event.listen('ro-tool-refresh',e=>{if(['compare','rotation'].includes(e.payload))void openStandalone(e.payload,e.payload==='rotation');});
   event.listen('ro-monster-selection',async e=>{
     const token=e.payload;let accepted=false;
     try{
       const patch=await state.host.client.monsterWindow.pending(token),project=current(state.workspace);
       if(patch.token!==token||!monsterScopeMatches(project,patch.scope))throw Error(ui.t('q.scopeMismatch'));
       if(patch.monster)state.catalog.displayNames.clear();
       controllers.workspace.commit(d=>applyMonsterWindowPatch(d,patch),true);
       accepted=true;
     }catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}
     await state.host.client.monsterWindow.finish(token,accepted).catch(()=>{});
   });
   event.listen('ro-skill-tree-edit',async e=>{
     const token=e.payload;let accepted=false;
     try{
       const patch=await state.host.client.skillTreeWindow.pending(token),project=current(state.workspace);
       if(patch.token!==token||!skillTreeScopeMatches(project,patch.scope))throw Error(ui.t('q.scopeMismatch'));
       controllers.workspace.commit(d=>{d.skills=structuredClone(patch.levels);});
       accepted=true;
     }catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}
     await state.host.client.skillTreeWindow.finish(token,accepted).catch(()=>{});
   });
   event.listen('ro-skills-changed',()=>{void refreshSkillRules();});
   event.listen('ro-query-selection',async e=>{
     const token=e.payload,binding=state.catalog.activeEnchant?.token===token?state.catalog.activeEnchant:state.catalog.activeLapine?.token===token?state.catalog.activeLapine:null;
     let succeeded=false,message='';
     try{
       const project=current(state.workspace);
       if(!binding||binding.token!==token||binding.project!==project||binding.sessionId!==project.nativeId)throw Error(ui.t('q.scopeMismatch'));
       const previousDraft=project.draft,before=JSON.stringify(previousDraft),draft=structuredClone(previousDraft);
       const result=await state.host.client.queryWindow.apply(token,draft),patch=result.patch,lapinePatch=result.lapinePatch;
       if((state.catalog.activeEnchant!==binding&&state.catalog.activeLapine!==binding)||current(state.workspace)!==project||project.nativeId!==binding.sessionId||JSON.stringify(project.draft)!==before)throw Error(ui.t('q.scopeMismatch'));
       if(patch){
         const origin=binding.menuScopes?binding.menuScopes.find(s=>s.socket===patch.socket):binding;
         if(!origin||patch.sessionId!==origin.sessionId||patch.slot!==origin.slot||patch.socket!==origin.socket||patch.hostId!==origin.hostId||patch.expectedItemId!==origin.expectedItemId)throw Error(ui.t('q.scopeMismatch'));
         applyEdit(project,d=>Object.assign(d,structuredClone(patch.draft)));
         origin.expectedItemId=patch.itemId;
       }
       if(lapinePatch){
         if(binding!==state.catalog.activeLapine||lapinePatch.sessionId!==binding.sessionId||lapinePatch.slot!==binding.slot||lapinePatch.hostId!==binding.hostId||lapinePatch.expectedNote!==binding.expectedNote)throw Error(ui.t('q.scopeMismatch'));
         applyEdit(project,d=>Object.assign(d,structuredClone(lapinePatch.draft)));
         binding.expectedNote=lapinePatch.draft.equipment[binding.slot].note;
         let generated=state.catalog.generatedNotes.get(project);if(!generated){generated=new Map();state.catalog.generatedNotes.set(project,generated);}
         generated.set(binding.slot,{hostId:binding.hostId,lines:lapinePatch.generatedLines??[]});
       }
       message=result.outcome?.attempts?result.outcome.attempts.map(a=>a.group+' '+(a.selected?.display_text??ui.t('q.rollFailed'))).join('\n'):result.outcome?ui.t('q.rollResult',{item:patch?controllers.equipment.itemName(patch.itemId):ui.t('q.rollFailed'),roll:result.outcome.roll,range:result.outcome.rollRange}):ui.t('q.applied');
       succeeded=true;state.host.message=message;controllers.workspace.refreshProject(previousDraft,{tabs:['equipment','search','function']});
     }catch(error){message=error.message??String(error);state.host.message=message;controllers.workspace.renderStatus();}
     await state.host.client.queryWindow.finish(token,succeeded,message).catch(()=>{});
   });
   event.listen('ro-query-closed',e=>{if(e.payload==='query-enchant')state.catalog.activeEnchant=null;if(e.payload==='query-lapine')state.catalog.activeLapine=null;});
  }
  function showQueryWindow(kind,scope=null,explicitLapineSlot=null){
   if(!state.host.client?.queryWindow)return openQueryTool(kind,{element:ui.element,t:ui.t,button:ui.button,adapter:queryAdapter});
   const token=String(++state.catalog.querySequence)+'-'+Date.now(),project=current(state.workspace);
   let lapineScope=null,menuScopes=null;
   const lapineSlot=explicitLapineSlot??(state.selection.socket===null?state.selection.slot:null);
   if(kind==='lapine'&&lapineSlot!==null&&project.nativeId&&project.draft.equipment[lapineSlot]?.itemId){
     const piece=project.draft.equipment[lapineSlot],prior=state.catalog.generatedNotes.get(project)?.get(lapineSlot);
     lapineScope={sessionId:project.nativeId,slot:lapineSlot,hostId:piece.itemId,expectedNote:piece.note??'',previousLines:prior?.hostId===piece.itemId?prior.lines:[]};
   }
   if(kind==='enchant'&&!scope&&state.selection.slot!==null&&state.selection.socket===null&&project.nativeId&&project.draft.equipment[state.selection.slot]?.itemId){
      const piece=project.draft.equipment[state.selection.slot];menuScopes=[0,1,2,3].map(socket=>({sessionId:project.nativeId,slot:state.selection.slot,socket,hostId:piece.itemId,expectedItemId:piece.enchants[socket]??project.draft.slotEnchants?.find(r=>r.slot===state.selection.slot&&r.socket===socket)?.itemId??null}));
   }
   if(kind==='enchant')state.catalog.activeEnchant=scope?{...scope,token,project}:menuScopes?{...menuScopes[0],menuScopes,token,project}:null;
   if(kind==='lapine')state.catalog.activeLapine=lapineScope?{...lapineScope,token,project}:null;
   const budgetSlot=scope?.slot??menuScopes?.[0]?.slot;
   const budgetPiece=budgetSlot!=null?project.draft.equipment[budgetSlot]:null;
   const budgetInitial=kind==='enchant'&&budgetPiece?.itemId?{grade:budgetPiece.grade,enchants:Object.fromEntries([0,1,2,3].map(socket=>[socket,budgetPiece.enchants?.[socket]??project.draft.slotEnchants?.find(r=>r.slot===budgetSlot&&r.socket===socket)?.itemId]).filter(([,id])=>id!=null))}:null;
   state.host.client.queryWindow.open(kind,token,scope,lapineScope,menuScopes,budgetInitial).catch(error=>{if(state.catalog.activeEnchant?.token===token)state.catalog.activeEnchant=null;if(state.catalog.activeLapine?.token===token)state.catalog.activeLapine=null;state.host.message=error.message;controllers.workspace.renderStatus();});
  }
  function openSlotEnchant(id,socket){
   const project=current(state.workspace),piece=project.draft.equipment[id];if(!project.nativeId||!piece?.itemId||!state.catalog.enchantSlots.get(piece.itemId)?.includes(socket))return;
   const scope={sessionId:project.nativeId,slot:id,socket,hostId:piece.itemId,expectedItemId:piece.enchants[socket]??project.draft.slotEnchants?.find(r=>r.slot===id&&r.socket===socket)?.itemId??null};
   showQueryWindow('enchant',scope);
  }
  function openSlotLapine(slot){
   const project=current(state.workspace),piece=project.draft.equipment[slot];
   if(!project.nativeId||!piece?.itemId||state.catalog.lapineTargets.get(piece.itemId)!==true)return;
   showQueryWindow('lapine',null,slot);
  }
  function updateLapineTargets(){
   if(!state.host.status?.catalogReady||!state.host.client?.query?.routes)return;
   const cache=state.catalog.lapineTargets,project=current(state.workspace),ids=cache.missing(Object.values(project.draft.equipment??{}).map(p=>p.itemId).filter(Boolean));
   if(!ids.length)return;
   const generation=cache.generation;
   cache.readMany(ids,async batch=>{
     const results=await Promise.allSettled(batch.map(async id=>(await state.host.client.query.routes({kind:'lapine',targetId:id,showAll:true})).some(route=>route.id.startsWith('lapine:'))));
     return new Map(results.flatMap((row,i)=>row.status==='fulfilled'?[[batch[i],row.value]]:[]));
   }).then(rows=>{if(rows&&rows.size&&generation===cache.generation)controllers.workspace.renderTabs(['equipment']);}).catch(()=>{});
  }
  function skillTreeDialog(){
   const project=current(state.workspace),job=project.draft.jobId;
   if(!job||!state.host.status?.catalogReady||!state.host.client?.skillTreeWindow)return;
   state.host.client.skillTreeWindow.open({projectId:project.id,nativeId:project.nativeId??null,jobId:job,levels:structuredClone(project.draft.skills??[])})
     .catch(error=>{state.host.message=error.message??String(error);controllers.workspace.renderStatus();});
  }

  return {
   installQueryListeners,
   openFormulaEditor,
   openLog,
   openPreset,
   openReplayWindow,
   openSlotEnchant,
   openSlotLapine,
   openStandalone,
   openTool,
   openTraceWindow,
   publishLog,
   refreshSkillRules,
   scheduleRotationSync,
   setQueryTransport,
   setReplayAdapter,
   showQueryWindow,
   skillTreeDialog,
   updateLapineTargets
  };
}
