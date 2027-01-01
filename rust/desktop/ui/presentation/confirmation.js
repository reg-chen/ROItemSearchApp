import {translate} from './strings.js';
import {readPngExportPreferences,rememberPngExportChoice} from '../state/png-export-preferences.js';

// One short-lived modal per renderer, including independent tool windows.
// The browser's modal top layer makes the underlying controls inert and traps
// focus without disabling or creating another native window.
let pending=null;
export function showConfirmation({title,message,confirmLabel,cancelLabel,inform=false,anchor=null,highlight=false,alternateLabel=null,selectFields=[]}){
 if(pending)return Promise.resolve(false);
 const previous=document.activeElement;
 if(anchor===document.body||anchor===document.documentElement)anchor=null;
 const make=(tag,className,text)=>{const e=document.createElement(tag);e.className=className;if(text!==undefined)e.textContent=text;return e;};
 const modal=make('dialog','confirmation-layer');
 modal.setAttribute('aria-label',title);
 modal.setAttribute('aria-describedby','confirmation-message');
 const card=make('section','confirmation-card');
 const heading=make('h2','confirmation-title',title);
 const body=make('p','confirmation-message',message);body.id='confirmation-message';
 const actions=make('footer','confirmation-actions');
 const ok=make('button','button-primary',confirmLabel);ok.type='button';
 const alternate=alternateLabel?make('button','',alternateLabel):null;
 if(alternate)alternate.type='button';
 const cancel=inform?null:make('button','',cancelLabel);
 if(cancel){cancel.type='button';cancel.autofocus=true;actions.append(cancel);}
 else ok.autofocus=true;
 if(alternate)actions.append(alternate);
 actions.append(ok);card.append(heading,body);
 const selected={};
 if(selectFields.length){
  const fields=make('div','confirmation-fields');
  for(const field of selectFields){
   const label=make('label','confirmation-field'),caption=make('span','',field.label),select=make('select','');
   for(const [value,text] of field.options){const option=make('option','',text);option.value=value;select.append(option);}
   select.value=field.options.some(([value])=>value===field.initialValue)?field.initialValue:field.options[0][0];selected[field.key]=select;
   label.append(caption,select);fields.append(label);
  }
  const update=()=>{for(const field of selectFields)selected[field.key].disabled=!!field.disabledWhen?.(selected);};
  for(const select of Object.values(selected))select.addEventListener('change',update);
  update();card.append(fields);
 }
 card.append(actions);modal.append(card);
 const badge=highlight&&anchor?.isConnected?make('div','confirmation-anchor',anchor.textContent.trim()):null;
 if(badge){badge.setAttribute('aria-hidden','true');modal.append(badge);}
 function place(){
  const gap=12,w=innerWidth,h=innerHeight,r=card.getBoundingClientRect();
  const a=anchor?.isConnected?anchor.getBoundingClientRect():null;
  const visible=a&&a.width>0&&a.height>0&&a.right>0&&a.bottom>0&&a.left<w&&a.top<h;
  let x=(w-r.width)/2,y=(h-r.height)/2;
  if(visible){
   x=a.right+gap+r.width<=w-gap?a.right+gap:a.left-r.width-gap>=gap?a.left-r.width-gap:(w-r.width)/2;
   y=a.top+(a.height-r.height)/2;
   if(x<a.right&&x+r.width>a.left)y=a.bottom+gap+r.height<=h-gap?a.bottom+gap:a.top-r.height-gap;
  }
  card.style.left=Math.max(gap,Math.min(x,w-r.width-gap))+'px';
  card.style.top=Math.max(gap,Math.min(y,h-r.height-gap))+'px';
  if(badge){
   badge.hidden=!visible;
   if(visible){badge.style.left=a.left+'px';badge.style.top=a.top+'px';badge.style.width=a.width+'px';badge.style.height=a.height+'px';}
  }
 }
 return new Promise(resolve=>{
  let settled=false;
  function finish(accepted){
   if(settled)return;settled=true;
   globalThis.removeEventListener('resize',place);
   if(modal.open)modal.close();
   modal.remove();pending=null;
   if(previous?.isConnected&&!previous.disabled&&!previous.closest('[inert]'))previous.focus({preventScroll:true});
   resolve(accepted);
  }
  pending=modal;
  ok.addEventListener('click',()=>finish(selectFields.length?Object.fromEntries(Object.entries(selected).map(([k,v])=>[k,v.value])):true));
  alternate?.addEventListener('click',()=>finish('alternate'));
  cancel?.addEventListener('click',()=>finish(false));
  modal.addEventListener('cancel',event=>{event.preventDefault();finish(false);});
  modal.addEventListener('close',()=>finish(false));
  document.body.append(modal);
  try{modal.showModal();place();globalThis.addEventListener('resize',place);(cancel??ok).focus({preventScroll:true});}
  catch{finish(false);}
 });
}

export function confirmMessage(t,message,{title=t('prompt.title'),inform=false,anchor=document.activeElement,highlight=false,confirmLabel=t('prompt.ok'),cancelLabel=t('prompt.cancel')}={}){
 return showConfirmation({title,message,inform,anchor,highlight,confirmLabel,cancelLabel});
}

export function workspacePrompt(kind,locale,options={}){
 const t=(key,params)=>translate(locale,key,params);
 const variants={
  workspace_update_close:['prompt.updateClose','workspace.confirmUpdateClose'],
  workspace_close_dirty:['prompt.closeApp','workspace.confirmClose'],
  workspace_close:['prompt.closeApp','prompt.closeClean'],
  workspace_close_unrecovered:['prompt.closeApp','workspace.closeWithoutRecovery'],
  close_tab:['prompt.closeProject',options.name?'prompt.closeNamed':'workspace.confirmCloseTab'],
  save_baseline:['workspace.saveCompare','workspace.confirmCompareBaseline'],
  save_defense_baseline:['workspace.saveCompare','workspace.confirmDefenseBaseline'],
  baseline_saved:['prompt.saved','workspace.compareSaved'],
  rrf_review:['workspace.rrfReviewMenu','workspace.rrfReviewExplain']
 };
 if(!Object.hasOwn(variants,kind))return Promise.reject(new Error('unsupported workspace prompt'));
 const [title,message]=variants[kind];
 return confirmMessage(t,t(message,{name:options.name}),{
  ...options,title:t(title),inform:kind==='baseline_saved',
  ...(kind==='rrf_review'?{confirmLabel:t('workspace.rrfReviewAccept'),cancelLabel:t('workspace.rrfReviewLater')}:{}),
 });
}

// The same themed modal used for confirmations, with a genuinely cancellable
// third choice. No new native window or file path is created on cancellation.
export async function choosePngReportStyle(locale,hasCover=false){
 const t=key=>translate(locale,key);
 const saved=readPngExportPreferences();
 const styles=[['classic',t('workspace.pngClassic')],['compact',t('workspace.pngCompact')],['wide',t('workspace.pngWide')]];
 const selectFields=[
  ...(hasCover?[{key:'mode',label:t('workspace.pngContent'),initialValue:saved.mode,options:[['report',t('workspace.pngReportOnly')],['combined',t('workspace.pngReportCover')],['custom',t('workspace.pngCoverOnly')]]}]:[]),
  {key:'style',label:t('workspace.pngStyle'),initialValue:saved.style,options:styles,disabledWhen:fields=>fields.mode?.value==='custom'}
 ];
 const answer=await showConfirmation({
  title:t('workspace.pngStyle'),message:t('workspace.pngStyleExplain'),
  confirmLabel:t('prompt.ok'),cancelLabel:t('prompt.cancel'),anchor:null,selectFields
 });
 if(!answer)return null;
 const choice={style:answer.style,mode:hasCover?answer.mode:'report'};
 rememberPngExportChoice(choice,hasCover);
 return choice;
}
