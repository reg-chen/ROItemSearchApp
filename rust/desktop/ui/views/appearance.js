import {writeJsonPreference} from '../state/ui-preferences.js';
import {attachEffectTooltip,hideTooltip} from './effect-tooltip.js';
import {openColorPicker} from '../presentation/color-picker.js';
import {setRoRichTextPalette} from '../presentation/ro-rich-text.js';
import {confirmMessage} from '../presentation/confirmation.js';
import {presets} from '../presentation/skin-presets.js';
import {BASE_COLOR_FIELDS,THEME_COLOR_GROUPS,MODES,restoreAppearance,saveCustom,deleteCustom,effectiveMode,cssTokens,resolvePalette,readableForeground} from '../state/theme-model.js';
import {PNG_PALETTES,PNG_STYLES,resolvePngPalette,skillPngDefaults} from '../state/theme-images.js';
import {APPEARANCE_KEY,readAppearance,selectedSkin,setActiveAppearance} from '../state/appearance-storage.js';

const KEY=APPEARANCE_KEY;
const media=matchMedia('(prefers-color-scheme: dark)');
let appearance=readAppearance();
const skins=()=>[...presets,...appearance.custom];
const selected=()=>selectedSkin(appearance);

function paint(target,skin,mode){
  target.dataset.theme=mode;
  for(const [key,value] of Object.entries(cssTokens(skin[mode],mode)))target.style.setProperty(key,value);
}
function paintApp(){setActiveAppearance(appearance);const skin=selected(),mode=effectiveMode(appearance.mode,media.matches);paint(document.documentElement,skin,mode);setRoRichTextPalette(document,resolvePalette(skin[mode],mode));globalThis.dispatchEvent?.(new Event('ro-theme-change'));}
function persist(){return writeJsonPreference(KEY,appearance);}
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
  let mode=effectiveMode(appearance.mode,media.matches),page='ui',group='base',pngStyle='classic';
  const name=el('input',{type:'text',maxlength:80,placeholder:t('skinName'),value:template.startsWith('custom-')?draft.name:''});
  const source=el('select',{'aria-label':t('skinTemplate')},skins().map(s=>el('option',{value:s.id,text:s.name})));
  source.value=template;
  const fieldGrid=el('div',{class:'skin-fields'});
  const preview=el('section',{class:'skin-preview'});
  const feedback=el('p',{role:'status',class:'skin-feedback'});
  const storeResult=()=>{if(!persist()){feedback.textContent=t('skinStorageFailed');return false;}return true;};
  const groupSelect=el('select',{'aria-label':t('skinColorGroup'),onchange:e=>{group=e.target.value;refresh();}},THEME_COLOR_GROUPS.map(g=>el('option',{value:g.id,text:t('skinGroup.'+g.id)})));
  const pngSelect=el('select',{'aria-label':t('skinPngStyle'),onchange:e=>{pngStyle=e.target.value;refresh();}},PNG_STYLES.map(id=>el('option',{value:id,text:t('skinPng.'+id)})));
  const paletteMode=el('select',{'aria-label':t('paletteMode'),onchange:e=>{mode=e.target.value;refresh();}},['light','dark'].map(id=>el('option',{value:id,text:t(id)})));
  paletteMode.value=mode;
  const pageButton=id=>el('button',{type:'button','aria-pressed':String(page===id),text:t('skinPage.'+id),onclick:()=>{page=id;refresh();}});
  const uiTab=pageButton('ui'),pngTab=pageButton('png');
  const modeLabel=el('label',{class:'field'},[el('span',{text:t('paletteMode')}),paletteMode]);
  const groupLabel=el('label',{class:'field'},[el('span',{text:t('skinColorGroup')}),groupSelect]);
  const pngLabel=el('label',{class:'field'},[el('span',{text:t('skinPngStyle')}),pngSelect]);
  const skillDefaults=()=>{
    const tokens=cssTokens(draft[mode],mode);
    return skillPngDefaults(token=>tokens[token]);
  };
  const imageColors=()=>resolvePngPalette(pngStyle,draft.png?.[pngStyle]??{},skillDefaults());
  const swatch=(label,bg,fg,border)=>{const node=el('span',{text:label});node.style.background=bg;node.style.color=readableForeground(bg,fg);node.style.borderColor=border;return node;};
  function paintPreview(){
    paint(preview,draft,mode);
    if(page==='png'){
      const p=imageColors();
      preview.style.setProperty('--bg',p.bg);preview.style.setProperty('--text',p.text);
      preview.style.setProperty('--border',p.edge);preview.style.setProperty('--subtle',p.card1);
      const hero=el('div',{class:'card'});
      hero.style.background=p.hero1&&p.hero2?'linear-gradient(135deg,'+p.hero1+','+p.hero2+')':p.panel??p.card1;
      hero.style.color=p.gold??(pngStyle==='skills'?p.accent:p.hero1??p.text);
      if(pngStyle==='classic'||pngStyle==='wide'){hero.style.background='linear-gradient(135deg,'+p.card1+','+p.card2+')';hero.style.color=p.hero1;}
      hero.append(el('span',{text:t('totalDamage')}),el('strong',{text:'123,456,789'}));
      hero.style.display='grid';hero.style.gap='6px';
      const sample=el('div',{class:'skin-preview-swatch'},Object.keys(p).map(key=>swatch(t('pngColor.'+key),p[key],p.text,p.edge)));
      preview.replaceChildren(el('strong',{text:t('skinPreview')}),hero,sample);
    }else{
      const p=resolvePalette(draft[mode],mode),fields=THEME_COLOR_GROUPS.find(g=>g.id===group).fields;
      const sample=el('div',{class:'skin-preview-swatch'},fields.map(f=>swatch(t('color.'+f.key),p[f.key],p.text,p.border)));
      const card=el('div',{class:'card'},[el('span',{text:t('character')}),el('div',{class:'row'},[el('input',{value:'STR 120',readonly:''}),button(t('choose'),()=>{})]),el('span',{class:'badge',text:t('selectedColor')})]);
      preview.replaceChildren(el('strong',{text:t('skinPreview')}),card,sample);
    }
  }
  function refresh(){
    uiTab.setAttribute('aria-pressed',String(page==='ui'));pngTab.setAttribute('aria-pressed',String(page==='png'));
    modeLabel.hidden=groupLabel.hidden=page!=='ui';pngLabel.hidden=page!=='png';
    const palette=page==='ui'?draft[mode]:(draft.png??={})[pngStyle]??={};
    const values=page==='ui'?resolvePalette(palette,mode):imageColors();
    const fields=page==='ui'?THEME_COLOR_GROUPS.find(g=>g.id===group).fields.map(f=>f.key):Object.keys(PNG_PALETTES[pngStyle]);
    hideTooltip(dialog.ownerDocument);
    fieldGrid.replaceChildren(...fields.map(key=>{
      const label=t((page==='ui'?'color.':'pngColor.')+key);
      const tip=t(page==='png'?'pngTip.'+key:'skinTip.'+(key.startsWith('series')?'series':key));
      const sample=el('span',{class:'skin-color-chip'}),hex=el('span',{text:values[key]});sample.style.backgroundColor=values[key];
      const input=el('button',{type:'button',class:'skin-color-button','aria-label':label,onclick:()=>{hideTooltip(dialog.ownerDocument);openColorPicker({element:el,button,t,label,value:resolveColor(),onApply:value=>{palette[key]=value;refresh();}});}},[sample,hex]);
      const resolveColor=()=>page==='ui'?resolvePalette(palette,mode)[key]:imageColors()[key];
      const base=page==='ui'&&BASE_COLOR_FIELDS.includes(key);
      const reset=button(t('skinAuto'),()=>{delete palette[key];refresh();},base||!Object.hasOwn(palette,key));
      return attachEffectTooltip(el('div',{class:'skin-field-row'},[el('label',{class:'skin-color'},[el('span',{text:label}),input]),reset]),label,[{kind:'detail',text:tip}]);
    }));
    paintPreview();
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
  dialog.append(el('h2',{text:t('editSkin')}),el('p',{class:'muted',text:t('skinIntro')}),
    el('div',{class:'grid2'},[el('label',{class:'field'},[el('span',{text:t('skinTemplate')}),source]),el('label',{class:'field'},[el('span',{text:t('skinName')}),name])]),
    el('div',{class:'skin-page-tabs',role:'group'},[uiTab,pngTab]),
    el('div',{class:'skin-group-selector'},[modeLabel,groupLabel,pngLabel]),
    el('div',{class:'skin-editor-body'},[fieldGrid,preview]),feedback,
    el('div',{class:'skin-actions'},[remove,button(t('skinSaveAs'),()=>save(false)),overwrite,button(t('cancel'),()=>dialog.close())]));
  dialog.addEventListener('close',()=>{hideTooltip(dialog.ownerDocument);dialog.remove();},{once:true});
  document.body.append(dialog);refresh();dialog.showModal();
}
