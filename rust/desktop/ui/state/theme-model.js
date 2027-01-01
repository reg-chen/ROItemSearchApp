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
function relativeLuminance(hex){
  const [r,g,b]=[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16)/255).map(x=>x<=0.04045?x/12.92:((x+0.055)/1.055)**2.4);
  return 0.2126*r+0.7152*g+0.0722*b;
}
export function contrastRatio(background,foreground){
  const a=relativeLuminance(background),b=relativeLuminance(foreground);
  return (Math.max(a,b)+0.05)/(Math.min(a,b)+0.05);
}
export function readableForeground(background,preferred){
  return contrastRatio(background,preferred)>=4.5?preferred:
    contrastRatio(background,'#000000')>=contrastRatio(background,'#ffffff')?'#000000':'#ffffff';
}
// Blend along the source hue towards a neutral endpoint. Keep existing
// readable colors unchanged, including light-theme dark semantic colors.
// Quantize before testing so the actual CSS color meets the threshold.
export function mixHex(from,to,amount){
  return '#'+[1,3,5].map(i=>Math.round(parseInt(from.slice(i,i+2),16)*(1-amount)+parseInt(to.slice(i,i+2),16)*amount).toString(16).padStart(2,'0')).join('');
}
export function readableRichColor(background,source){
  if(contrastRatio(background,source)>=4.5)return source;
  const candidates=[];
  for(const endpoint of ['#000000','#ffffff']){
    if(contrastRatio(background,endpoint)<4.5)continue;
    let low=0,high=1;
    for(let step=0;step<16;step++){
      const mid=(low+high)/2;
      if(contrastRatio(background,mixHex(source,endpoint,mid))>=4.5)high=mid;
      else low=mid;
    }
    candidates.push({amount:high,color:mixHex(source,endpoint,high)});
  }
  return candidates.sort((a,b)=>a.amount-b.amount)[0].color;
}
export function cssTokens(palette){
  const fields={bg:'window',surface:'base',subtle:'alternate',button:'button',text:'text',muted:'muted',border:'border',accent:'highlight',selected:'highlighted',tooltip:'tooltip',edge:'light',shadow:'shadow',focus:'highlight'};
  const tokens=Object.fromEntries(Object.entries(fields).map(([key,value])=>['--'+key,palette[value]]));
  // Preserve original palette values; derive readable control-state foregrounds.
  tokens['--primary-text']=readableForeground(palette.highlight,palette.highlighted);
  tokens['--hover-text']=readableForeground(palette.alternate,palette.text);
  tokens['--tooltip-text']=readableRichColor(palette.tooltip,palette.text);
  tokens['--tooltip-muted']=readableRichColor(palette.tooltip,palette.muted);
  return tokens;
}
