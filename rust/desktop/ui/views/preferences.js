import {TOOLTIP_GROUPS,selectDisabledTooltips,writeDisabledTooltips,watchDisabledTooltips} from '../state/tooltip-preferences.js';
import {readUpdatePreferences,writeUpdatePreference} from '../state/update-preferences.js';
import {toolSurface} from './tool-surface.js';
// Native credentials are independent, never returned to the renderer.
// Selecting a provider changes routing only; it never rewrites either key.
export function openPreferences({el,t,button,adapter,hostContainer=null,onClose=null}){
 const surface=toolSurface(el,{hostContainer,onClose,className:'skin-editor preferences-dialog',label:t('workspace.preferences')});
 const dialog=surface.node;
 const providers=[['divine_pride','Divine Pride'],['ragnaplace','RagnaPlace']];
 const selection=el('select',{'aria-label':t('workspace.apiProvider')},providers.map(([id,name])=>el('option',{value:id,text:name})));
 const rows=new Map();
 const error=el('p',{class:'muted preferences-error','aria-live':'polite',hidden:true});
 let busy=false,active='divine_pride';
 const statusText=s=>(s.configured?t('workspace.dpConfigured'):t('workspace.dpNotConfigured'))+(s.remembered?' · '+t('workspace.dpRemembered'):'')+(s.credentialError?' · '+t('workspace.dpCredentialError'):'');
 const update=s=>{active=s.active;selection.value=active;for(const [id,row] of rows){const value=s[id];row.remember.checked=!!value.remembered;row.status.textContent=statusText(value);}};
 const run=async f=>{if(busy)return;busy=true;selection.disabled=true;for(const row of rows.values())for(const action of row.actions)action.disabled=true;error.textContent='';error.hidden=true;try{await f();}catch(e){selection.value=active;error.textContent=e.message??String(e);error.hidden=false;}finally{busy=false;selection.disabled=false;for(const row of rows.values())for(const action of row.actions)action.disabled=false;}};
 if(!hostContainer)dialog.append(el('h2',{text:t('workspace.preferences')}));
 let disabledTips=new Set();
 const changeTips=(group,disabled)=>writeDisabledTooltips(selectDisabledTooltips(disabledTips,group,disabled));
 const master=el('input',{type:'checkbox','aria-label':t('workspace.disableTooltips'),onchange:e=>changeTips(null,e.target.checked)});
 const tipRows=new Map(TOOLTIP_GROUPS.map(group=>[group,el('input',{type:'checkbox','aria-label':t('workspace.tooltipGroup.'+group),onchange:e=>changeTips(group,e.target.checked)})]));
 const stopTips=watchDisabledTooltips(globalThis,next=>{
  disabledTips=next;
  master.checked=next.size===TOOLTIP_GROUPS.length;
  master.indeterminate=next.size>0&&!master.checked;
  for(const [id,check] of tipRows)check.checked=next.has(id);
 });
 dialog.append(el('section',{class:'tooltip-preference-section','aria-label':t('workspace.tooltipPreferences')},[
  el('label',{class:'check'},[master,document.createTextNode(t('workspace.disableTooltips'))]),
  el('div',{class:'tooltip-preference-groups'},[...tipRows].map(([id,check])=>el('label',{class:'check'},[check,document.createTextNode(t('workspace.tooltipGroup.'+id))])))
 ]));
 const updateOptions=[['autoCheckProgram','workspace.updateAutoCheckProgram'],['autoClose','workspace.updateAutoClose']].map(([key,label])=>{
  const check=el('input',{type:'checkbox','aria-label':t(label),onchange:e=>{
   if(!writeUpdatePreference(key,e.target.checked)){
    e.target.checked=readUpdatePreferences()[key];error.textContent=t('workspace.updatePreferenceSaveFailed');error.hidden=false;
   }
  }});
  check.checked=readUpdatePreferences()[key];
  return el('label',{class:'check'},[check,document.createTextNode(t(label))]);
 });
 dialog.append(el('section',{class:'preference-section','aria-label':t('workspace.updatePreferences')},[
  ...updateOptions
 ]),el('label',{class:'field'},[el('span',{text:t('workspace.apiProvider')}),selection]));
 selection.addEventListener('change',()=>void run(async()=>update(await adapter.preferences('select',null,null,selection.value))));
 for(const [id,name] of providers){
   const key=el('input',{type:'password',autocomplete:'off',placeholder:t('workspace.dpNewKey'),'aria-label':name+' API Key',maxlength:1024});
   const remember=el('input',{type:'checkbox'});
   const status=el('p',{role:'status',class:'muted',text:t('catalog.loading')});
   const save=button(t('save'),()=>void run(async()=>{const value=key.value.trim()||null;key.value='';update(await adapter.preferences('save',value,remember.checked,id));}));
   const clear=button(t('monster.apiKeyClear'),()=>void run(async()=>{key.value='';update(await adapter.preferences('clear',null,null,id));}));
   const actions=[clear,save];
   if(id==='divine_pride')actions.unshift(button(t('monster.apiConfig'),()=>void run(async()=>{key.value='';if(await adapter.config())update(await adapter.preferences('status'));})));
   rows.set(id,{key,remember,status,actions});
   dialog.append(el('section',{class:'preference-section'},[el('label',{class:'field'},[el('span',{text:name+' API Key'}),key]),el('label',{class:'check'},[remember,document.createTextNode(t('workspace.dpRemember'))]),status,el('div',{class:'native-inline'},actions)]));
 }
 dialog.append(el('div',{class:'preferences-notes'},[el('p',{class:'muted',text:t('workspace.dpTip')}),el('p',{class:'muted',text:t('workspace.ragnaTerms')}),error]));
 if(!hostContainer)dialog.append(button(t('tool.close'),()=>surface.close()));
 const clearInputs=()=>{stopTips();for(const row of rows.values())row.key.value='';};
 dialog.addEventListener('close',()=>{clearInputs();dialog.remove();},{once:true});
 if(hostContainer)window.addEventListener('pagehide',clearInputs,{once:true});
 surface.mount();surface.show();
 void run(async()=>update(await adapter.preferences('status')));
 return dialog;
}
