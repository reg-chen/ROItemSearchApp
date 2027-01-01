import {toolSurface} from './tool-surface.js';
import {updateSelectionView} from './update-selection.js';

// The view owns only display state; the native session owns all selections,
// dependency expansion, file identities and the release source.
let activeSurface=null;
export function openUpdater({element:el,t,button,adapter,event=globalThis.__TAURI__?.event,hostContainer=null,onClose=null}){
 if(activeSurface){activeSurface.node.focus();return;}
 const surface=toolSurface(el,{label:t('workspace.update'),className:'analysis-dialog updater-dialog',hostContainer,onClose});activeSurface=surface;
 let busy=false,disposed=false,view=null,unlisten=()=>{},cancelRequested=false;
 const status=el('p',{role:'status',class:'muted'}),reason=el('p',{class:'updater-reason muted',hidden:true}),versions=el('div',{}),tree=el('div',{}),progress=el('progress',{max:1,value:0});
 progress.hidden=true;
 const check=button(t('workspace.updateCheck'),()=>void refresh());
 const apply=button(t('workspace.updateApply'),()=>void install(),true);
 const close=button(t('tool.close'),()=>void closeOrCancel());
 const body=el('div',{class:'analysis-body updater-body'},[versions,status,reason,progress,tree]);
 surface.node.append(el('header',{class:'analysis-head'},[el('h2',{text:t('workspace.update')}),close]),body,el('div',{class:'skin-actions'},[check,apply]));
 function controls(){check.disabled=busy;apply.disabled=busy||view?.status!=='ready'||!view.selectedCount;close.textContent=t(busy?'workspace.updateCancel':'tool.close');tree.inert=busy;}
 function render(next){
  if(disposed)return;view=next;
  versions.textContent=[next.installedRelease,next.latestRelease].filter(Boolean).join(' → ');
  status.textContent=next.status==='disabled'?t('workspace.updateSourcePending'):next.status==='offline'?t('workspace.updateOffline'):next.selectedCount?t('workspace.updateAvailable',{count:next.selectedCount}):t('workspace.updateCurrent');
  reason.textContent=next.reason??'';reason.hidden=!next.reason;
  tree.replaceChildren(...(next.status==='ready'?[updateSelectionView({rows:next.choices,el,t,onToggle:(id,checked)=>void toggle(id,checked)})]:[]));
  controls();
 }
 async function run(action){
  if(busy||disposed)return;busy=true;cancelRequested=false;controls();
  try{await action();}
  catch(error){if(!disposed)status.textContent=cancelRequested?t('workspace.updateCancelled'):String(error?.message??error);}
  finally{busy=false;progress.hidden=true;if(!disposed)controls();}
 }
 async function refresh(){await run(async()=>{view=null;tree.replaceChildren();reason.hidden=true;reason.textContent='';status.textContent=t('workspace.updateChecking');render(await adapter.check(false));});}
 async function toggle(id,checked){await run(async()=>render(await adapter.toggle(id,checked)));}
 async function install(){await run(async()=>{
   if(!view?.selectedCount)return;
   progress.hidden=false;progress.removeAttribute('value');status.textContent=t('workspace.updatePreparing');
   // This returns only when the verified helper is ready to request a
   // normal workspace close. Actual update is after process termination.
   await adapter.apply();view=null;tree.replaceChildren();
   status.textContent=t('workspace.updateReadyToClose');
 });}
 async function closeOrCancel(){
   if(busy){cancelRequested=true;await adapter.cancel().catch(()=>{});return;}
   surface.close();
 }
 surface.node.addEventListener('cancel',e=>{if(busy){e.preventDefault();void closeOrCancel();}});
 surface.node.addEventListener('close',()=>{disposed=true;if(busy)void adapter.cancel().catch(()=>{});activeSurface=null;unlisten();surface.node.remove();},{once:true});
 surface.mount();surface.show();
 void (async()=>{
   try{if(event?.listen){const stop=await event.listen('ro-update-progress',e=>{if(!disposed&&busy){const p=e.payload;progress.hidden=false;progress.max=Math.max(1,p.total);progress.value=p.done;status.textContent=p.path;}});if(disposed)stop();else unlisten=stop;}}catch{}
   if(!disposed)await refresh();
 })();
}
