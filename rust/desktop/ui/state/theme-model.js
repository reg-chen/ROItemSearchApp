// The original skin JSON schema is the presentation contract; no executable CSS
// or HTML may be supplied through a preset or a custom color.
export const COLOR_FIELDS=Object.freeze(['window','base','alternate','button','text','muted','border','highlight','highlighted','tooltip','light','shadow']);
export const MODES=Object.freeze(['system','light','dark']);
export function normalizeSkin(raw){
  if(!raw||typeof raw.id!=='string'||!/^[a-z0-9][a-z0-9-]{0,63}$/.test(raw.id)||typeof raw.name!=='string')return null;
  const name=raw.name.trim();
  if(!name||name.length>80)return null;
  const result={id:raw.id,name};
  for(const mode of ['light','dark']){
    if(!raw[mode]||!COLOR_FIELDS.every(key=>typeof raw[mode][key]==='string'&&/^#[a-fA-F0-9]{6}$/.test(raw[mode][key])))return null;
    result[mode]=Object.fromEntries(COLOR_FIELDS.map(key=>[key,raw[mode][key].toLowerCase()]));
  }
  return result;
}
export function defaultAppearance(){return {version:1,skinId:'fluent',mode:'system',custom:[]};}
export function restoreAppearance(raw,presets){
  const result=defaultAppearance();
  if(raw?.version!==1)return result;
  const ids=new Set(presets.map(s=>s.id));
  if(Array.isArray(raw.custom)){
    for(const entry of raw.custom){
      const skin=normalizeSkin(entry);
      if(!skin||!skin.id.startsWith('custom-')||ids.has(skin.id))continue;
      result.custom.push(skin);ids.add(skin.id);
    }
  }
  if(ids.has(raw.skinId))result.skinId=raw.skinId;
  if(MODES.includes(raw.mode))result.mode=raw.mode;
  return result;
}
export function saveCustom(appearance,presets,draft,replaceId=null){
  const existing=appearance.custom.find(x=>x.id===replaceId);
  if(replaceId!==null&&!existing)throw new Error('Only a custom skin can be overwritten');
  const skins=[...presets,...appearance.custom];
  let id=replaceId;
  if(!id){
    let n=1;
    while(skins.some(x=>x.id==='custom-'+n))n++;
    id='custom-'+n;
  }
  const skin=normalizeSkin({...draft,id});
  if(!skin)throw new Error('Invalid skin');
  if(skins.some(x=>x.id!==id&&x.name.toLowerCase()===skin.name.toLowerCase()))throw new Error('Duplicate skin name');
  if(existing)appearance.custom=appearance.custom.map(x=>x.id===id?skin:x);
  else appearance.custom.push(skin);
  appearance.skinId=id;
  return skin;
}
export function deleteCustom(appearance,id){
  if(!appearance.custom.some(s=>s.id===id))return false;
  appearance.custom=appearance.custom.filter(s=>s.id!==id);
  if(appearance.skinId===id)appearance.skinId='fluent';
  return true;
}
export function effectiveMode(mode,prefersDark){return mode==='system'?(prefersDark?'dark':'light'):mode;}
export function cssTokens(palette){
  const fields={bg:'window',surface:'base',subtle:'alternate',button:'button',text:'text',muted:'muted',border:'border',accent:'highlight',selected:'highlighted',tooltip:'tooltip',edge:'light',shadow:'shadow',focus:'highlight'};
  return Object.fromEntries(Object.entries(fields).map(([key,value])=>['--'+key,palette[value]]));
}
