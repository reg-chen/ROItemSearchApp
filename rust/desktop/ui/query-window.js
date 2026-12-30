import {installTitleTooltips} from './views/effect-tooltip.js';
import {installScopedSelection} from './presentation/scoped-selection.js';
import {createNativeHost} from './adapters/native-host.js';
import {createQueryAdapter} from './adapters/query-tools.js';
import {openQueryTool} from './views/query-tools.js';
import {normalizeLocale,translate} from './presentation/strings.js';
import './views/appearance.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
installTitleTooltips();
installScopedSelection();
const root=document.getElementById('native-query-root');
const tauri=globalThis.__TAURI__;
let context=null,pending=null,refreshSequence=0;
let locale='zh-TW';try{locale=normalizeLocale(localStorage.getItem('ro-desktop-locale-v1'));}catch{}
const t=(key,params)=>translate(locale,key,params);
const el=(tag,props={},children=[])=>{
 const node=document.createElement(tag);
 for(const [key,val] of Object.entries(props)){
  if(key==='text')node.textContent=val;else if(key==='class')node.className=val;
  else if(key.startsWith('on'))node.addEventListener(key.slice(2),val);
  else if(key==='checked'||key==='disabled')node[key]=val;else node.setAttribute(key,val);
 }
 node.append(...children);return node;
};
const button=(text,action,disabled=false)=>el('button',{type:'button',text,onclick:action,disabled});
if(typeof tauri?.core?.invoke==='function'){
 const native=createNativeHost(tauri.core.invoke);
 async function refresh(){
  const sequence=++refreshSequence;
  if(pending){pending.reject(Error(t('q.scopeMismatch')));pending=null;}
  try{
   const next=await native.queryWindow.context();
   if(sequence!==refreshSequence)return;
   context=next;
   const linked=request=>new Promise((resolve,reject)=>{
    if(pending||request.targetId!==context.initialTargetId||(request.action==='apply'&&!request.itemId)){reject(Error(t('q.scopeMismatch')));return;}
    const token=context.token;
    const selection=context.kind==='lapine'?{kind:'lapine',targetId:request.targetId,routeId:request.routeId,key:request.probabilityKey}:request.action==='random'?{kind:'random',targetId:request.targetId,routeId:request.routeId}:{kind:'route',targetId:request.targetId,routeId:request.routeId,rowId:request.rowId,itemId:request.itemId};
    pending={token,resolve,reject};
    native.queryWindow.submit(token,selection).catch(error=>{if(pending?.token===token){pending=null;reject(error);}});
   });
   const action=context.kind==='lapine'?async request=>{
      if(request.action==='random'){
        if(context.scoped&&request.targetId===context.initialTargetId)return linked(request);
        const rolled=await native.lapine.roll(request.targetId,request.routeId,request.probabilityKey);
        return {log:rolled.attempts.map(a=>a.group+' '+(a.selected?.display_text??t('q.rollFailed')))};
      }
      if(request.action==='reload'){await native.lapine.reload();return {log:[]};}
      throw Error(t('q.failed'));
   }:context.scoped?linked:undefined;
   const adapter=createQueryAdapter({...native.query,openItem:native.itemReference.open,...(action?{action}:{}),...(context.kind==='lapine'?{lapine:native.lapine}:{})});
   await new Promise(resolve=>openQueryTool(context.kind,{element:el,t,button,adapter,hostContainer:root,context,onClose:()=>native.queryWindow.close(),onReady:resolve}));
  }catch(error){if(sequence!==refreshSequence)return;root.replaceChildren(el('p',{text:String(error.message??error)}));}
  finally{if(sequence===refreshSequence){await afterFirstPaint();if(sequence===refreshSequence)await native.queryWindow.ready(windowBackground(),locale).catch(()=>{});}}
 }
 // Rust emits targeted events only. The child cannot emit to or edit a main project.
 await tauri.event.listen('ro-query-context',refresh);
 await tauri.event.listen('ro-query-applied',event=>{
  const result=event.payload;
  if(!pending||result.token!==pending.token)return;
  const callback=pending;pending=null;
  if(result.success){context=result.context;callback.resolve({log:[result.message||t('q.applied')]});}
  else callback.reject(Error(result.message||t('q.scopeMismatch')));
 });
 await refresh();
}else root.textContent=t('q.corePending');
