import {toolSurface} from './tool-surface.js';
// The DP key is never read into the renderer. Only explicit saves write a
// Windows user credential; the API session is the same native service as lookup.
export function openPreferences({el,t,button,adapter,hostContainer=null,onClose=null}){
 const surface=toolSurface(el,{hostContainer,onClose,className:'skin-editor preferences-dialog',label:t('workspace.preferences')});
 const dialog=surface.node;
 const key=el('input',{type:'password',autocomplete:'off',placeholder:t('workspace.dpNewKey'),'aria-label':t('monster.apiKey'),maxlength:1024});
 const remember=el('input',{type:'checkbox'});
 const status=el('p',{role:'status',class:'muted',text:t('catalog.loading')});
 let busy=false;
 const update=s=>{remember.checked=!!s.remembered;status.textContent=(s.configured?t('workspace.dpConfigured'):t('workspace.dpNotConfigured'))+(s.remembered?' · '+t('workspace.dpRemembered'):'')+(s.credentialError?' · '+t('workspace.dpCredentialError'):'');};
 const run=async f=>{if(busy)return;busy=true;try{await f();}catch(error){status.textContent=error.message??String(error);}finally{busy=false;}};
 const save=button(t('save'),()=>void run(async()=>{const value=key.value.trim()||null;key.value='';update(await adapter.preferences('save',value,remember.checked));}));
 const clear=button(t('monster.apiKeyClear'),()=>void run(async()=>{key.value='';update(await adapter.preferences('clear'));}));
 const legacy=button(t('monster.apiConfig'),()=>void run(async()=>{key.value='';if(await adapter.config())update(await adapter.preferences('status'));}));
 if(!hostContainer)dialog.append(el('h2',{text:t('workspace.preferences')}));
 dialog.append(el('label',{class:'field'},[el('span',{text:t('workspace.dpKey')}),key]),el('label',{class:'check'},[remember,document.createTextNode(t('workspace.dpRemember'))]),el('p',{class:'muted',text:t('workspace.dpTip')}),status,el('div',{class:'native-inline'},[legacy,clear,save,...(hostContainer?[]:[button(t('tool.close'),()=>surface.close())])]),el('p',{class:'muted',text:t('workspace.updatePreferencePending')}));
 dialog.addEventListener('close',()=>{key.value='';dialog.remove();},{once:true});
 if(hostContainer)window.addEventListener('pagehide',()=>{key.value='';},{once:true});
 surface.mount();surface.show();
 void run(async()=>update(await adapter.preferences('status')));
 return dialog;
}
