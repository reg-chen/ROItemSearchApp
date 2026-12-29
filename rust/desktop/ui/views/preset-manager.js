import {confirmMessage} from '../presentation/confirmation.js';
// Original shared-folder manager. The native service owns directory and
// filename resolution, legal part filtering and all payload validation.
export async function saveNamedPreset(name,save,t,confirm=message=>confirmMessage(t,message),legacyName=null){
  const key=String(name??'').trim();
  if(!key)throw Error(t('preset.enterName'));
  if(key.includes('.'))throw Error(t('preset.noDot'));
  if(legacyName===key)legacyName=null;
  if(legacyName&&!await confirm(t('preset.confirmMigration',{old:legacyName,name:key})))return false;
  try{return await save(key,false,legacyName);}
  catch(error){
    if(error?.message!=='preset already exists')throw error;
    if(!await confirm(t('preset.confirmOverwrite',{name:key})))return false;
    return save(key,true,legacyName);
  }
}
export function presetNameInput({element,t,value,onChanged}){
  return element('input',{placeholder:t('workspace.presetName'),title:t('preset.noDot'),value,
    onbeforeinput:e=>{if((e.data??'').includes('.'))e.preventDefault();},
    onpaste:e=>{if((e.clipboardData?.getData('text')??'').includes('.'))e.preventDefault();},
    oninput:e=>{const input=e.target;const clean=input.value.replaceAll('.','');if(clean!==input.value)input.value=clean;onChanged(input.value);}
  });
}
export function openPresetManager({element:el,t,button,slot,anchor,adapter,load,replace,hasData,isCurrent,onLoaded,confirm=message=>confirmMessage(t,message)}){
  const dialog=el('dialog',{class:'skin-editor equipment-preset-dialog','aria-label':t('preset.manager',{slot:t('slot.'+slot)})});
  const list=el('select',{size:12,'aria-label':t('preset.list')});
  const status=el('p',{'aria-live':'polite'});
  let busy=false,closed=false;
  const report=error=>{status.textContent=error?.message??String(error);};
  const refreshButtons=()=>{loadButton.disabled=busy||!list.value;deleteButton.disabled=busy||!list.value;};
  async function refresh(){
    const names=await adapter.list(slot);
    if(closed)return;
    const selected=list.value;
    list.replaceChildren(...names.map(name=>el('option',{value:name,text:name})));
    if(names.includes(selected))list.value=selected;
    else list.selectedIndex=-1;
    status.textContent=names.length?'':t('preset.empty');
  }
  async function run(action){
    if(busy||closed)return;
    busy=true;refreshButtons();
    try{await action();}catch(error){if(!closed)report(error);}
    finally{busy=false;if(!closed)refreshButtons();}
  }
  const doLoad=()=>run(async()=>{
    const name=list.value;if(!name||!isCurrent())return;
    if(hasData()&&!await confirm(t('preset.confirmReplace',{slot:t('slot.'+slot)})))return;
    const result=await load(name);
    if(closed||!isCurrent()||!result)return;
    replace(result);onLoaded(name,result);dialog.close();
  });
  const loadButton=button(t('preset.load'),doLoad,true);
  const deleteButton=button(t('preset.delete'),()=>run(async()=>{
    const name=list.value;
    if(!name||!await confirm(t('preset.confirmDelete',{name})))return;
    await adapter.remove(slot,name);await refresh();
  }),true);
  list.addEventListener('change',refreshButtons);
  list.addEventListener('dblclick',doLoad);
  dialog.append(el('h2',{text:t('preset.manager',{slot:t('slot.'+slot)})}),list,status,el('div',{class:'skin-actions'},[loadButton,deleteButton,button(t('tool.close'),()=>dialog.close())]));
  dialog.addEventListener('close',()=>{closed=true;dialog.remove();},{once:true});
  document.body.append(dialog);dialog.showModal();
  // Original manager opens beside the originating Load button, staying
  // within the main window; narrow workspaces simply clamp the position.
  if(anchor?.isConnected){
    const a=anchor.getBoundingClientRect(),b=dialog.getBoundingClientRect(),gap=10;
    const x=a.right+gap+b.width<=window.innerWidth-gap?a.right+gap:a.left-b.width-gap;
    dialog.style.position='fixed';dialog.style.margin='0';
    dialog.style.left=Math.max(gap,Math.min(x,window.innerWidth-b.width-gap))+'px';
    dialog.style.top=Math.max(gap,Math.min(a.top,window.innerHeight-b.height-gap))+'px';
  }
  run(refresh);
  return dialog;
}
