import {createNativeHost} from './adapters/native-host.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import './views/appearance.js';

const root=document.getElementById('native-prompt-root'),invoke=globalThis.__TAURI__?.core?.invoke;
function el(tag,props={},children=[]){
 const node=document.createElement(tag);
 for(const [k,v] of Object.entries(props)){
  if(k==='text')node.textContent=v;
  else if(k==='class')node.className=v;
  else if(k==='disabled')node.disabled=v;
  else if(k.startsWith('on'))node.addEventListener(k.slice(2),v);
  else node.setAttribute(k,v);
 }
 node.append(...children);return node;
}
if(typeof invoke==='function'){
 const api=createNativeHost(invoke).promptWindow;
 let view=null;
 try{
  view=await api.context();
  document.documentElement.lang=view.locale;
  document.title=view.title;
  const english=view.locale==='en-US';
  let pending=false,ready=false;
  const status=el('p',{class:'prompt-error','aria-live':'polite',hidden:''});
  const confirm=el('button',{type:'button',class:'button-primary',text:view.confirm_label??(english?'OK':'確定'),disabled:true,onclick:()=>answer(true)});
  const cancel=view.inform?null:el('button',{type:'button',text:view.cancel_label??(english?'Cancel':'取消'),disabled:true,onclick:()=>answer(false)});
  // Once visible, keep the focused button visually stable until native close.
  // The pending guard still rejects duplicate mouse, keyboard and Escape input.
  const setEnabled=()=>{for(const button of [confirm,cancel].filter(Boolean)){button.disabled=!ready;button.setAttribute('aria-disabled',String(!ready||pending));}};
  async function answer(accepted){
   if(!ready||pending)return;
   pending=true;setEnabled();status.hidden=true;
   try{await api.answer(view.token,accepted);}
   catch(error){pending=false;setEnabled();status.hidden=false;status.textContent=error.message??String(error);}
  }
  root.replaceChildren(el('section',{class:'prompt-surface','aria-label':view.title},[
   el('div',{class:'prompt-message'},[
    el('span',{class:'prompt-indicator'+(view.inform?' inform':''),text:view.inform?'i':'!','aria-hidden':'true'}),
    el('p',{text:view.message})
   ]),
   status,el('footer',{class:'prompt-actions'},[confirm,...(cancel?[cancel]:[])])
  ]));
  // Confirmation defaults to Cancel so accidental Enter does not authorize
  // close/save. Information-only dialogs may safely default to OK.
  document.addEventListener('keydown',event=>{
   if(event.key==='Escape'&&ready&&!pending){event.preventDefault();void answer(false);}
  });
  await afterFirstPaint();
  await api.ready(view.token,windowBackground(),document.documentElement.dataset.theme==='dark');
  ready=true;setEnabled();(cancel??confirm).focus();
 }catch(error){
  root.replaceChildren(el('p',{class:'prompt-error',text:error.message??String(error)}));
  // The native readiness timeout closes a failed hidden renderer and restores
  // the parent. No OS dialog, generic command, or permissive default.
 }
}
