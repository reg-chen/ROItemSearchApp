import {readUpdatePreferences} from '../state/update-preferences.js';
import {projectCoverForSave,settleWorkspaceCovers} from '../presentation/project-cover.js';
import {workspacePrompt,confirmMessage} from '../presentation/confirmation.js';
// Native lifecycle and project file operations.
import {openAboutReport,openDiagnosticReport} from '../views/report-tools.js';
import {setNativeSnapshot,snapshotMatches} from '../state/native-project.js';
import {clearSearch} from '../state/catalog-search.js';
import {STAT_CODES,addOpenedProject,addProject,closeProject,current,duplicateProjectName} from '../state/workspace.js';
import {analysisSessionIds} from '../state/analysis-drafts.js';
import {restoreWorkspace,workspaceRequest} from '../state/workspace-session.js';
import {releaseProject,clearProjectSelection} from '../state/project-scope.js';

export function createProjectController({state,ui,controllers}){
  function syncHostStatus(status){
    state.host.status=status;state.catalog.scope.clear();state.sessions.functions.clear();state.projection.character.clear();state.projection.damageChoice.clear();state.catalog.activeEnchant=null;state.catalog.activeLapine=null;state.projection.buffOrder.clear();state.projection.triggers.clear();state.catalog.enhancements.clear();clearProjectSelection(state);for(const session of state.sessions.search.values())clearSearch(session);
    if(status?.catalogReady&&state.host.client.runeChoices){const cache=state.catalog.runeCache,generation=cache.generation;cache.read('rows',()=>state.host.client.runeChoices()).then(rows=>{if(rows!==undefined&&generation===cache.generation)controllers.workspace.renderTabs(['equipment']);}).catch(()=>{});}
    if(status?.skillsReady)controllers.tools.refreshSkillRules(true);
    controllers.tools.setQueryTransport(status?.catalogReady?state.host.client.query:null);
    controllers.tools.setReplayAdapter(status?.replayReady?state.host.client.replay:null);
  }
  let workspaceRecovered=false;
  let workspaceClosing=false;
  let closingUpdateId=null;
  let workspacePromptBusy=false;
  async function promptWorkspace(kind,_fallback,options){
   const prompt=state.host.client?.workspacePrompt??workspacePrompt;
   return options?prompt(kind,state.settings.locale,options):prompt(kind,state.settings.locale);
  }
  async function requestWorkspaceClose(event){
   const updateId=event?.payload?.updateId??null;
   const cancelUpdate=async()=>{if(updateId!==null)await state.host.client?.cancelWorkspaceClose?.(updateId);};
   if(workspaceClosing){
     if(updateId!==null&&updateId!==closingUpdateId)await cancelUpdate();
     return;
   }
   if(state.host.busy||!state.host.client?.closeWorkspace||(updateId!==null&&!workspaceRecovered)){
     await cancelUpdate();
     return;
   }
   workspaceClosing=true;closingUpdateId=updateId;
   try{
     const dirty=state.workspace.projects.some(p=>!p.nativeCanSave||!snapshotMatches(p));
     const kind=updateId!==null?'workspace_update_close':!workspaceRecovered?'workspace_close_unrecovered':dirty?'workspace_close_dirty':'workspace_close';
     if(!(updateId!==null&&readUpdatePreferences().autoClose)&&!await promptWorkspace(kind,workspaceRecovered?'workspace.confirmClose':'workspace.closeWithoutRecovery',{anchor:null})){workspaceClosing=false;closingUpdateId=null;await cancelUpdate();return;}
     ui.$('workspace').inert=true;ui.$('projects').inert=true;
     if(workspaceRecovered)await settleWorkspaceCovers(state.workspace);
     await state.host.client.closeWorkspace(workspaceRecovered?workspaceRequest(state.workspace):null,updateId);
   }catch(error){
     await cancelUpdate().catch(()=>{});
     workspaceClosing=false;closingUpdateId=null;ui.$('workspace').inert=false;ui.$('projects').inert=false;
     state.host.message=ui.t('workspace.closeFailed')+' '+(error.message??String(error));
     controllers.workspace.renderStatus();await confirmMessage(ui.t,state.host.message,{title:ui.t('prompt.closeApp'),inform:true,anchor:null});
   }
  }
  function syncNativeTitle(){
   document.title=ui.t('title');
   state.host.client?.mainWindowTitle?.(state.settings.locale).catch(error=>{state.host.message=error.message??String(error);controllers.workspace.renderStatus();});
  }
  async function openAbout(){
   if(!state.host.client?.about)return;
   try{
     if(state.host.client.toolWindow){await state.host.client.toolWindow.open('about');return;}
     openAboutReport(await state.host.client.about(),{element:ui.element,t:ui.t,button:ui.button});
   }catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}
  }
  async function setNativeHost(host){
    state.host.client=host;controllers.tools.installQueryListeners();state.host.busy=true;syncNativeTitle();ui.$('workspace').inert=true;ui.$('projects').inert=true;controllers.workspace.renderToolbar();
    try{
      const event=globalThis.__TAURI__?.event;
      if(event?.listen)await event.listen('ro-workspace-close',requestWorkspaceClose);
      state.host.message=ui.t('catalog.loading');controllers.workspace.renderStatus();const status=await host.status();syncHostStatus(status);state.host.message=status.startupError??'';
      try{state.comparison.baseline=await host.damageBaseline?.restore()??null;}catch(error){state.host.message=error.message??String(error);}
      try{const saved=await host.defenseBaseline?.restore();if(saved)state.defenseComparison.baseline=saved;}catch(error){state.host.message=error.message??String(error);}
      let recovered=null;
      try{
        recovered=host.restoreWorkspace?await host.restoreWorkspace():null;
        if(recovered)restoreWorkspace(state.workspace,recovered);
        workspaceRecovered=true;
      }catch(error){recovered=null;state.host.message=ui.t('workspace.restoreFailed')+' '+(error.message??String(error));}
      if(!recovered&&host.newProject){const project=current(state.workspace),snapshot=await host.newProject();if(snapshot){setNativeSnapshot(project,snapshot);if(snapshot.playerConfigured===false){project.draft.baseLevel=275;project.draft.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))project.draft.stats[stat]=1;}}}
    }
    catch(error){state.host.message=error.message;state.host.status=null;}
    finally{state.host.busy=false;ui.$('workspace').inert=false;ui.$('projects').inert=false;}
    controllers.workspace.renderAll();
    // Opt-in checks the application only, without downloading or applying.
    if(workspaceRecovered&&readUpdatePreferences().autoCheckProgram&&host.updater){
      void host.updater.check(true).then(view=>{
        if(view.status==='ready'&&view.selectedCount&&!state.host.busy&&!state.host.message){
          state.host.message=ui.t('workspace.updateProgramAvailable');
          controllers.workspace.renderStatus();
        }
      }).catch(()=>{});
    }
  }
  async function nativeOperation(action,{reportSaveFailure=false,tabs=[]}={}){
    if(state.host.busy||!state.host.client)return;
    const project=current(state.workspace),before=project.draft,metadata=JSON.stringify(project.nativeMetadata),status=state.host.status;
    const focused=globalThis.document?.activeElement;
    state.host.busy=true;state.host.message='';state.host.issues=[];state.host.issueProject=null;const operationProject=current(state.workspace).id;ui.$('workspace').inert=true;ui.$('projects').inert=true;controllers.workspace.renderToolbar();controllers.workspace.renderStatus();
    try{await action();}
    catch(error){state.host.message=error.message??String(error);state.host.issues=Array.isArray(error.issues)?error.issues:[];state.host.issueProject=operationProject;if(reportSaveFailure){controllers.workspace.renderStatus();await confirmMessage(ui.t,ui.t('workspace.saveFailed'),{title:ui.t('workspace.saveFailedTitle'),inform:true,anchor:null});}}
    finally{
      state.host.busy=false;ui.$('workspace').inert=false;ui.$('projects').inert=false;
      // Saving is a file operation, not an editor navigation. Restore focus
      // without scrolling before any necessary canonical-data refresh.
      if(focused?.isConnected&&(document.activeElement===document.body||document.activeElement===focused))focused.focus({preventScroll:true});
      if(current(state.workspace)!==project||state.host.status!==status){if(current(state.workspace)!==project)clearProjectSelection(state);controllers.workspace.renderAll();}
      else controllers.workspace.refreshProject(before,{tabs:[...tabs,...(metadata!==JSON.stringify(project.nativeMetadata)?['equipment','search','function']:[])]});
    }
  }
  function selectCatalog(){return nativeOperation(async()=>{
    const status=await state.host.client.selectCatalog();
    if(status){syncHostStatus(status);state.host.message=status.startupError??ui.t(status.legacyCatalogReady?'native.catalogReady':'native.catalogReadOnly');}
  });}
  function diagnoseNativeProject(){return nativeOperation(async()=>{
   if(state.host.client.toolWindow){await state.host.client.toolWindow.open('diagnostic');return;}
   const result=await state.host.client.diagnoseProject();if(!result)return;
   try{openDiagnosticReport(result,{element:ui.element,t:ui.t,button:ui.button,onClose:()=>state.host.client.closeProject(result.id).catch(()=>{})});}
   catch(error){await state.host.client.closeProject(result.id).catch(()=>{});throw error;}
  });}
  function openNativeProject(){return nativeOperation(async()=>{
    const result=await state.host.client.openProject();
    if(result){
      try{const project=addOpenedProject(state.workspace,result.draft,result.name,result.id);setNativeSnapshot(project,result);state.host.message=ui.t(result.requiresReview?'native.openedReview':result.playerConfigured===false?'native.openedBlank':'native.opened');if(result.saveBlockReason)state.host.message+=' · '+result.saveBlockReason;}
      catch(error){await state.host.client.closeProject(result.id);throw error;}
    }
  });}
  async function importNativeReplay(){
    let importedProject=null;
    await nativeOperation(async()=>{
      const result=await state.host.client.importRrf();
      if(!result)return;
      const session=result.session;
      try{const project=addOpenedProject(state.workspace,session.draft,session.name,session.id);setNativeSnapshot(project,session);importedProject=project;}
      catch(error){await state.host.client.closeProject(session.id);throw error;}
      state.host.message=ui.t('workspace.rrfImported');
      if(result.unobservedTraits?.length)state.host.message+=' · '+ui.t('workspace.rrfTraitsUnobserved')+' ('+result.unobservedTraits.join('、')+')';
    });
    if(importedProject&&current(state.workspace)===importedProject&&importedProject.nativeMetadata?.rrfReviewPending)await showReplayReview();
  }
  async function showReplayReview(){
    const project=current(state.workspace),id=project.nativeId;
    if(!id||!project.nativeMetadata?.rrfReviewPending||state.host.busy||workspacePromptBusy)return;
    workspacePromptBusy=true;
    try{
      // Details remain in the project Log; the native themed prompt only
      // requests the explicit acknowledgement. No internal wide modal.
      const accepted=await promptWorkspace('rrf_review','workspace.rrfReviewExplain');
      if(!accepted||current(state.workspace)!==project||project.nativeId!==id||!project.nativeMetadata?.rrfReviewPending)return;
      await nativeOperation(async()=>{
        await state.host.client.reviewRrf(id,structuredClone(project.draft));
        project.nativeMetadata.rrfReviewPending=false;
        state.projection.character.delete(project.id);
        state.host.message=ui.t('workspace.rrfReviewed');
      });
    }catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}
    finally{workspacePromptBusy=false;}
  }
  function saveNativeProject(as=false,format='json'){
    return nativeOperation(async()=>{
    const project=current(state.workspace),draft=structuredClone(project.draft);
    if(!as&&project.nativeSaveBlockReason)throw new Error(project.nativeSaveBlockReason);
    const selectedCover=await projectCoverForSave(project,state.host.client);
    const cover=typeof selectedCover==='function'?async()=>{
      try{return await selectedCover();}
      catch(error){if(error.message==='workspace.coverInvalid')throw new Error(ui.t(error.message));throw error;}
    }:selectedCover;
    const result=(!as&&project.nativeCanSave&&project.nativeId&&state.host.client.saveCurrent)?await state.host.client.saveCurrent(project.nativeId,draft,state.settings.locale,cover):await state.host.client.saveProject(project.nativeId??null,draft,String(project.name),state.settings.locale,cover,format);
    if(!result)return;
    // A separate PNG is an export, not a new active save destination.
    // A confirmed replacement of the exact open PNG must refresh its source
    // snapshot, or the next guarded save would see stale bytes.
    if(as&&format==='png'&&result.replacedSource!==true){
      await state.host.client.closeProject(result.id);
      state.host.message=ui.t('workspace.pngExported');
      return;
    }
    if(!state.workspace.projects.includes(project)){await state.host.client.closeProject(result.id);return;}
    const previousId=project.nativeId, unchanged=JSON.stringify(draft)===JSON.stringify(project.draft);
    // Native saves issue a new guarded session even for the same file.
    // Only real canonical draft/metadata changes warrant rebuilding panels.
    const sameDraft=JSON.stringify(project.draft)===JSON.stringify(result.draft);
    setNativeSnapshot(project,result,{keepDraft:!unchanged||sameDraft});
    if(previousId&&previousId!==result.id)await state.host.client.closeProject(previousId);
    state.host.message=unchanged?ui.t(result.requiresReview?'native.savedReview':'native.saved'):ui.t('native.savedSnapshot');
  },{reportSaveFailure:true});}
  function newNativeProject(){if(!state.host.client?.newProject)return;return nativeOperation(async()=>{const result=await state.host.client.newProject();if(!result)return;const project=addOpenedProject(state.workspace,result.draft,result.name,result.id);setNativeSnapshot(project,result);if(result.playerConfigured===false){project.draft.baseLevel=275;project.draft.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))project.draft.stats[stat]=1;}});}
  function duplicateCurrent(){
    const source=current(state.workspace),name=duplicateProjectName(state.workspace,source.name,ui.t('workspace.copySuffix'));
    if(!source.nativeId){const project=addProject(state.workspace,true);project.name=name;project.coverPng=source.coverPng;project.coverLocal=source.coverLocal;clearProjectSelection(state);controllers.workspace.renderAll();return;}
    return nativeOperation(async()=>{
      const draft=structuredClone(source.draft);
      const result=await state.host.client.duplicateProject(source.nativeId);
      try{const project=addOpenedProject(state.workspace,draft,result.name,result.id);setNativeSnapshot(project,result,{draft});project.name=name;project.coverPng=source.coverPng;project.coverLocal=source.coverLocal;}
      catch(error){await state.host.client.closeProject(result.id);throw error;}
    });
  }
  async function closeCurrentProject(project,anchor){
    if(state.workspace.projects.length<=1||workspacePromptBusy||state.host.busy)return;
    workspacePromptBusy=true;
    try{if(!await promptWorkspace('close_tab','workspace.confirmCloseTab',{name:project.name,anchor,highlight:true}))return;}catch(error){state.host.message=error.message??String(error);controllers.workspace.renderStatus();return;}finally{workspacePromptBusy=false;}
    if(!state.workspace.projects.includes(project)||state.workspace.projects.length<=1)return;
    const close=()=>{const active=current(state.workspace)===project;if(closeProject(state.workspace,project.id)){releaseProject(state,project);if(active)clearProjectSelection(state);}};
    if(!project.nativeId){const active=current(state.workspace);close();if(current(state.workspace)!==active)controllers.workspace.renderAll();else controllers.workspace.refreshProject();return;}
    return nativeOperation(async()=>{for(const id of analysisSessionIds(state.sessions.analysis.get(project.id)))await state.host.client.closeProject(id);await state.host.client.closeProject(project.nativeId);close();});
  }

  return {
   closeCurrentProject,
   diagnoseNativeProject,
   duplicateCurrent,
   importNativeReplay,
   nativeOperation,
   newNativeProject,
   openAbout,
   openNativeProject,
   promptWorkspace,
   saveNativeProject,
   selectCatalog,
   setNativeHost,
   showReplayReview,
   syncNativeTitle
  };
}
