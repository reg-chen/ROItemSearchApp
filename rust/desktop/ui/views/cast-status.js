import {attachEffectTooltip} from './effect-tooltip.js';
// Render existing Core results as original text or four-track cycle visualization.
// Unit conversion and animation only: no game-stat/timing formulas are executed here.
const secs=ms=>Number.isFinite(ms)?(ms/1000).toFixed(3).replace(/(\.\d*?[1-9])0+$|\.0+$/,'$1')+'s':'—';
const n=(value,places=3)=>Number.isFinite(value)?value.toFixed(places).replace(/(\.\d*?[1-9])0+$|\.0+$/,'$1'):'—';
const exact=(value)=>typeof value==='string'&&/^-?\d+$/.test(value)?value:'?';
export function castTracks(info){
 const t=info?.timing,a=info?.aspd;
 return [
  {id:'cast',ms:t?.castTotalMs,parts:t?[t.fixedMs,t.fixedBaseMs,t.variableMs,t.variableBaseMs]:[]},
  {id:'gcd',ms:t?.globalPostMs,parts:t?[t.globalPostMs,t.globalPostBaseMs]:[]},
  {id:'cooldown',ms:t?.cooldownMs,parts:t?[t.cooldownMs,t.cooldownBaseMs]:[]},
  {id:'aspd',ms:Number.isFinite(a?.attacksPerSecond)&&a.attacksPerSecond>0?1000/a.attacksPerSecond:null,parts:a?[a.rounded,a.attacksPerSecond]:[]}
 ].filter(row=>Number.isFinite(row.ms)&&row.ms>0);
}
export function castTrackOffsets(tracks){
 const cast=tracks.find(row=>row.id==='cast')?.ms??0;
 const post=Math.max(0,...tracks.filter(row=>row.id!=='cast').map(row=>row.ms));
 const cycle=cast+post;
 return tracks.map(row=>({id:row.id,start:row.id==='cast'?0:cast/cycle,end:(row.id==='cast'?cast:cast+row.ms)/cycle,cycle}));
}
function reason(t,code){
 if(!code)return '';
 const key='cast.error.'+code,result=t(key);
 return result===key?code:result;
}
export function paintCastStatus(node,entry,mode,{element,t}){
 const data=entry?.data,info=data?.castInfo;
 node.setAttribute?.('aria-busy',String(!!entry?.pending));
 const key=JSON.stringify([entry?.error??'',data?.complete,info]);
 if(node.dataset.value===key){showCastMode(node,mode);return;}
 node.dataset.value=key;
 for(const animation of node.getAnimations?.({subtree:true})??[])animation.cancel();
 node.castPresentation=null;
 const content=[];
 if(!info){
  node.replaceChildren(element('p',{class:'muted',text:entry?.error??t('cast.waiting')}));
  return;
 }
 const no=info.noCast,aspd=info.aspd,timing=info.timing;
 const uninterrupted=info.uninterruptibleCast===true?' '+t('cast.uninterruptible'):'';
 const gapText=no&&(no.reached?t('cast.excess',{value:exact(no.excess)}):t('cast.gap',{dex:exact(no.neededDex),int:exact(no.neededInt)}));
 if(no){
  content.push(element('div',{class:'cast-text-no-cast'},[
   element('div',{class:'cast-text-no-cast-heading'},[
    element('span',{class:'cast-text-label',text:t('cast.noCastLabel')+uninterrupted}),
    element('span',{class:'cast-text-status '+(no.reached?'is-reached':'is-unreached'),text:t(no.reached?'cast.reached':'cast.notReached')})
   ]),
   element('div',{class:'cast-text-score'},[
    element('span',{text:exact(no.totalDex)+' + '+exact(no.intPart)+' = '}),
    element('strong',{text:exact(no.score)}),
    element('span',{class:'cast-text-base',text:' / '+exact(no.target)})
   ]),
   element('div',{class:'cast-text-gap',text:gapText})
  ]));
 }else content.push(element('p',{class:'muted',text:t('cast.noCastUnavailable')+uninterrupted+': '+reason(t,info.statusError)}));
 const signed=(value,suffix)=>Number.isFinite(value)?(value>0?'+':'')+n(value,3)+suffix:'—';
 const detailLine=(label,value)=>({kind:'detail',text:t(label)+': '+value});
 const modifiers=timing?{
  'cast.fixed':[detailLine('cast.fixed',signed(timing.fixedFlatDeltaMs/1000,'s')+' / '+signed(timing.fixedPercentDelta,'%'))],
  'cast.variable':[detailLine('cast.equipmentVariable',signed(timing.variableEquipmentPercentDelta,'%'))],
  'cast.gcd':[detailLine('cast.gcdModifier',signed(timing.globalPostPercentDelta,'%'))],
  'cast.cooldown':[detailLine('cast.cooldown',timing.cooldownFlatDeltaMs===0?'-0s':signed(Number.isFinite(timing.cooldownFlatDeltaMs)?timing.cooldownFlatDeltaMs/1000:NaN,'s'))]
 }:{};
 const tooltip=(control,label,lines)=>{
   if(!lines.length)return control;
   // The shared themed tooltip is used by the real document; plain title is
   // also useful for detached presentation test nodes.
   if(control.ownerDocument?.body)attachEffectTooltip(control,label,lines);
   return control;
 };
 if(timing&&content[0]){
   const lines=Object.values(modifiers).flat();
   tooltip(content[0],t('workspace.information'),lines);
 }
 const pair=(label,final,base)=>t(label)+': '+secs(final)+' ('+secs(base)+')';
 const aspdText=aspd?t('cast.aspdText',{aspd:n(aspd.rounded),hits:n(aspd.attacksPerSecond,2)}):t('cast.aspdUnavailable')+(info.aspdError?': '+reason(t,info.aspdError):'');
 const frequency=timing?.frequency;
 const frequencyText=frequency&&Number.isFinite(frequency.castsPerSecond)?t('cast.skillFrequency',{rate:n(frequency.castsPerSecond,2)}):null;
 const aspdMod=(rate,flat)=>signed(rate,'%')+' / '+signed(flat,' ASPD');
 const aspdModifiers=[];
 if(aspd){
   if(Number.isFinite(aspd.earlyRatePercent)&&Number.isFinite(aspd.earlyFlat))aspdModifiers.push(detailLine('cast.aspdEarly',aspdMod(aspd.earlyRatePercent,aspd.earlyFlat)));
   if(Number.isFinite(aspd.generalRatePercent)&&Number.isFinite(aspd.generalFlat))aspdModifiers.push(detailLine('cast.aspdGeneral',aspdMod(aspd.generalRatePercent,aspd.generalFlat)));
   if(aspd.cappedInt!=null&&Number(aspd.cappedInt)!==Math.trunc(aspd.rounded))aspdModifiers.push(detailLine('cast.aspdEffective',exact(aspd.cappedInt)));
 }
 const timingViews=[],animations=[];
 {
  const row=(label,primary,secondary='',lines=[])=>tooltip(element('div',{class:'cast-text-timing-cell',...(lines.length?{tabindex:'0',title:lines.map(line=>line.text).join('\n')}:{})},[
   element('dt',{class:'cast-text-label',text:label}),
   element('dd',{class:'cast-text-value'},[
    element('strong',{text:primary}),
    ...(secondary?[element('span',{class:'cast-text-base',text:secondary})]:[])
   ])
  ]),null,lines);
  const times=(label,final,base)=>row(t(label),secs(final),' ('+secs(base)+')',modifiers[label]??[]);
  const cells=timing?[
   times('cast.fixed',timing.fixedMs,timing.fixedBaseMs),
   times('cast.variable',timing.variableMs,timing.variableBaseMs),
   times('cast.gcd',timing.globalPostMs,timing.globalPostBaseMs),
   times('cast.cooldown',timing.cooldownMs,timing.cooldownBaseMs)
  ]:[];
  if(aspd){
   cells.push(row('ASPD',n(aspd.rounded),' ('+n(aspd.attacksPerSecond,2)+t('cast.hitsPerSecond')+')',aspdModifiers));
   cells.push(row(t('cast.skillFrequencyLabel'),frequencyText?t('cast.skillFrequencyRate',{rate:n(frequency.castsPerSecond,2)}):'—'));
  }
  timingViews.push(element('dl',{class:'cast-text-timing'},cells));
 }
 {
  const rows=castTracks(info),offsets=castTrackOffsets(rows),tracks=element('div',{class:'cast-tracks','aria-label':t('cast.cycle')});
  const animate=!globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
  for(const row of rows){
   const label=t('cast.'+row.id);
   const detail=row.id==='cast'?pair('cast.fixed',row.parts[0],row.parts[1])+' / '+pair('cast.variable',row.parts[2],row.parts[3]):row.id==='aspd'?aspdText:pair('cast.'+row.id,row.parts[0],row.parts[1]);
   const fill=element('span',{class:'cast-track-fill','aria-hidden':'true'});
   const primary=row.id==='aspd'?n(aspd.rounded):secs(row.ms);
   const secondary=row.id==='aspd'?n(aspd.attacksPerSecond,2)+t('cast.hitsPerSecond')+(frequencyText?'':' · '+secs(row.ms)):
     row.id==='cast'?secs(row.parts[0])+' + '+secs(row.parts[2]):
     row.parts[0]!==row.parts[1]?'('+secs(row.parts[1])+')':'';
   const track=element('div',{class:'cast-track cast-track-'+row.id,...(row.id==='cast'?{title:detail}:{}),'data-cast-track':row.id},[
     fill,element('span',{class:'cast-track-text'},[
       element('span',{class:'cast-track-label cast-text-label',text:label}),
       element('span',{class:'cast-track-metrics'},[
         element('strong',{text:primary}),
         ...(secondary?[element('span',{class:'cast-track-secondary',text:secondary})]:[]),
         ...(row.id==='aspd'&&frequencyText?[element('strong',{class:'cast-skill-frequency',text:frequencyText})]:[])
       ])
     ])
   ]);
   const details=row.id==='aspd'?aspdModifiers:row.id==='cast'?[...(modifiers['cast.fixed']??[]),...(modifiers['cast.variable']??[])]:(modifiers['cast.'+row.id]??[]);
   if(details.length){track.setAttribute('tabindex','0');tooltip(track,null,row.id==='cast'?[{kind:'detail',text:detail},...details]:details);}
   tracks.append(track);
   if(animate&&typeof fill.animate==='function'){
    const {start,end,cycle}=offsets.find(o=>o.id===row.id);
    animations.push({fill,start,end,cycle});
   }else fill.style.width='100%';
  }
  timingViews.push(tracks);
 }
 // Both alternative timings occupy the same grid cell. The larger natural
 // height determines the shared footprint, including wrapping at narrow widths.
 // The unselected view is inert and invisible, with no running animation.
 if(timingViews.some(view=>view.children.length)){
  content.push(element('div',{class:'cast-mode-stack'},timingViews));
  node.castPresentation={text:timingViews[0],bar:timingViews[1],animations,mode:null};
 }
 if(!aspd)content.push(element('p',{class:'muted',text:aspdText}));
 if(!timing)content.push(element('p',{class:'muted',text:t('cast.timingUnavailable')+': '+reason(t,info.timingError)}));
 if(!data.complete)content.push(element('p',{class:'muted',text:t('cast.partial')}));
 node.replaceChildren(...content);
 showCastMode(node,mode);
}
function showCastMode(node,mode){
 const presentation=node.castPresentation;
 if(!presentation||presentation.mode===mode)return;
 presentation.mode=mode;
 for(const kind of ['text','bar']){
  const hidden=kind!==mode,view=presentation[kind];
  view.setAttribute('aria-hidden',String(hidden));
  view.inert=hidden;
 }
 for(const animation of presentation.bar.getAnimations?.({subtree:true})??[])animation.cancel();
 if(mode!=='bar')return;
 for(const {fill,start,end,cycle} of presentation.animations){
  if(!node.isConnected||cycle<=0)continue;
  const frames=[{width:'0%',offset:0},...(start>0?[{width:'0%',offset:start}]:[]),{width:'100%',offset:end},...(end<1?[{width:'100%',offset:1}]:[])];
  fill.animate(frames,{duration:cycle,iterations:Infinity});
 }
}
export function castStatusView({element,t,button,mode,onMode}){
 const choose=next=>{
  if(next===mode)return;
  mode=next;bar.setAttribute('aria-pressed',String(mode==='bar'));text.setAttribute('aria-pressed',String(mode==='text'));onMode(mode);
 };
 const bar=button(t('workspace.bar'),()=>choose('bar')),text=button(t('workspace.text'),()=>choose('text'));
 bar.setAttribute('aria-pressed',String(mode==='bar'));text.setAttribute('aria-pressed',String(mode==='text'));
 return element('div',{class:'native-cast'},[
  element('div',{class:'native-inline'},[element('span',{text:t('workspace.information')}),bar,text]),
  element('div',{id:'cast-status-content','aria-live':'polite'})
 ]);
}
