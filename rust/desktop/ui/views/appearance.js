import {setRoRichTextPalette} from '../presentation/ro-rich-text.js';
import {confirmMessage} from '../presentation/confirmation.js';
import {presets} from '../presentation/skin-presets.js';
import {COLOR_FIELDS,MODES,restoreAppearance,saveCustom,deleteCustom,effectiveMode,cssTokens} from '../state/theme-model.js';

const KEY='ro-desktop-appearance-v1';
const media=matchMedia('(prefers-color-scheme: dark)');
let raw=null;
try{raw=JSON.parse(localStorage.getItem(KEY));}catch{/* Optional browser storage. */}
let appearance=restoreAppearance(raw,presets);
const skins=()=>[...presets,...appearance.custom];
const selected=()=>skins().find(s=>s.id===appearance.skinId)??presets.find(s=>s.id==='fluent');

function paint(target,skin,mode){
  target.dataset.theme=mode;
  for(const [key,value] of Object.entries(cssTokens(skin[mode])))target.style.setProperty(key,value);
}
function paintApp(){const skin=selected(),mode=effectiveMode(appearance.mode,media.matches);paint(document.documentElement,skin,mode);setRoRichTextPalette(document,skin[mode]);}
function persist(){
  try{localStorage.setItem(KEY,JSON.stringify(appearance));return true;}
  catch{return false;}
}
function apply(){paintApp();persist();}
globalThis.addEventListener('storage',event=>{if(event.key===KEY){try{appearance=restoreAppearance(JSON.parse(event.newValue),presets);paintApp();}catch{}}});
media.addEventListener('change',()=>{if(appearance.mode==='system')paintApp();});
paintApp();

export function appearanceControls(el,t,button,onChange){
  const skinSelect=el('select',{'aria-label':t('skin'),onchange:e=>{appearance.skinId=e.target.value;apply();}},skins().map(s=>el('option',{value:s.id,text:s.name})));
  skinSelect.value=appearance.skinId;
  const mode=el('select',{'aria-label':t('theme'),onchange:e=>{appearance.mode=e.target.value;apply();}},MODES.map(id=>el('option',{value:id,text:t(id)})));
  mode.value=appearance.mode;
  return [skinSelect,mode,button(t('editSkin'),()=>editSkin(el,t,button,onChange))];
}

function editSkin(el,t,button,onChange){
  const dialog=el('dialog',{class:'skin-editor','aria-label':t('editSkin')});
  let template=selected().id;
  let draft=structuredClone(selected());
  let mode='light';
  const name=el('input',{type:'text',maxlength:80,placeholder:t('skinName'),value:template.startsWith('custom-')?draft.name:''});
  const source=el('select',{'aria-label':t('skinTemplate')},skins().map(s=>el('option',{value:s.id,text:s.name})));
  source.value=template;
  const fieldGrid=el('div',{class:'skin-fields'});
  const preview=el('section',{class:'skin-preview'},[
    el('strong',{text:t('skinPreview')}),
    el('div',{class:'card'},[el('span',{text:t('character')}),el('div',{class:'row'},[el('input',{value:'STR 120',readonly:''}),button(t('choose'),()=>{})]),el('span',{class:'badge',text:t('selectedColor')})]),
    button(t('save'),()=>{},true)
  ]);
  const feedback=el('p',{role:'status',class:'skin-feedback'});
  const storeResult=()=>{if(!persist()){feedback.textContent=t('skinStorageFailed');return false;}return true;};
  function refresh(){
    paint(preview,draft,mode);
    fieldGrid.replaceChildren(...COLOR_FIELDS.map(key=>el('label',{class:'skin-color'},[
      el('span',{text:t('color.'+key)}),
      el('input',{type:'color',value:draft[mode][key],oninput:e=>{draft[mode][key]=e.target.value;paint(preview,draft,mode);}}),
    ])));
    overwrite.disabled=!appearance.custom.some(x=>x.id===template);
    remove.disabled=overwrite.disabled;
  }
  function save(replace){
    try{
      saveCustom(appearance,presets,{...draft,name:name.value},replace?template:null);
      paintApp();onChange();
      if(storeResult())dialog.close();
    }catch(error){
      feedback.textContent=t(error.message==='Duplicate skin name'?'skinDuplicate':'skinInvalid');
    }
  }
  const overwrite=button(t('skinOverwrite'),()=>save(true));
  const remove=button(t('skinDelete'),async()=>{
    if(!appearance.custom.some(x=>x.id===template)||!await confirmMessage(t,t('skinDeleteConfirm'),{title:t('editSkin')}))return;
    deleteCustom(appearance,template);paintApp();onChange();
    if(storeResult())dialog.close();
  });
  source.addEventListener('change',()=>{
    template=source.value;
    draft=structuredClone(skins().find(s=>s.id===template));
    name.value=template.startsWith('custom-')?draft.name:'';
    feedback.textContent='';refresh();
  });
  const paletteMode=el('select',{'aria-label':t('paletteMode'),onchange:e=>{mode=e.target.value;refresh();}},['light','dark'].map(id=>el('option',{value:id,text:t(id)})));
  dialog.append(el('h2',{text:t('editSkin')}),el('p',{class:'muted',text:t('skinIntro')}),
    el('div',{class:'grid2'},[el('label',{class:'field'},[el('span',{text:t('skinTemplate')}),source]),el('label',{class:'field'},[el('span',{text:t('skinName')}),name])]),
    el('label',{class:'field'},[el('span',{text:t('paletteMode')}),paletteMode]),
    el('div',{class:'skin-editor-body'},[fieldGrid,preview]),feedback,
    el('div',{class:'skin-actions'},[remove,button(t('skinSaveAs'),()=>save(false)),overwrite,button(t('cancel'),()=>dialog.close())]));
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  document.body.append(dialog);refresh();dialog.showModal();
}
