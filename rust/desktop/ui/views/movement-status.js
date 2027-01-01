import {attachEffectTooltip} from './effect-tooltip.js';

// Desktop only presents Core percentages and source details.
export function movementLines(info,t,{includeModifier=true}={}){
 const row=info?.movement;
 if(!row)return [{kind:'muted',text:t('movement.waiting')}];
 const lines=[];
 if(row.reason)lines.push({kind:'muted',text:t('movement.reason.'+row.reason)});
 lines.push({kind:'muted',text:t('movement.rrfSource')});
 if(includeModifier&&Number.isFinite(row.modifierPercent))lines.push({kind:'detail',text:t('movement.modifier',{percent:Number(row.modifierPercent.toFixed(2))})});
 if(Number.isFinite(row.speedPercent))lines.push({kind:'muted',text:t('movement.relativeSpeed',{percent:Number(row.speedPercent.toFixed(1))})});
 if(Number.isFinite(row.delayMs))lines.push({kind:'detail',text:t('movement.delay',{ms:row.delayMs})});
 if(!row.sources?.length)lines.push({kind:'detail',text:t('movement.baseline')});
 for(const s of row.sources??[]){
  const named=s.kind==='skill'?t('movement.skill.'+s.id):s.kind==='job'?t('job.'+s.id):info.movementItemNames?.[s.id];
  const label=(named&&named!=='movement.skill.'+s.id?named:t('movement.kind.'+s.kind))+(s.id?' #'+s.id:'')+(s.level!=null?' Lv.'+s.level:'');
  lines.push({kind:'heading',text:label});
  if(s.delayReduction!=null)lines.push({kind:'detail',text:t('movement.delayReduction',{percent:s.delayReduction})});
  if(s.documentedPercentage!=null)lines.push({kind:'detail',text:t('movement.documented',{percent:s.documentedPercentage})});
  lines.push({kind:s.state==='active'?'detail':'muted',text:t('movement.reason.'+s.reason)});
 }
 return lines;
}

export function movementSpeedText(report,t){
 if(!report)return '—';
 if(!Number.isFinite(report.modifierPercent))return t('movement.incomplete');
 return Number(report.modifierPercent.toFixed(2))+'%';
}
export function paintMovementStatus(node,entry,{element,t}){
 const info=entry?.data?.castInfo;
 const value=node.querySelector('[data-movement-value]');
 const report=info?.movement;
 const signature=JSON.stringify([report,info?.movementItemNames,entry?.pending]);
 if(value.dataset.signature===signature)return;
 value.dataset.signature=signature;
 value.setAttribute('aria-busy',String(!!entry?.pending));
 const label=element('span',{class:'movement-speed-value',tabindex:'0',text:movementSpeedText(report,t)});
 attachEffectTooltip(label,t('movement.label'),movementLines(info,t,{includeModifier:false}));
 value.replaceChildren(label);
}

export function movementStatusView({element,t}){
 return element('div',{class:'native-movement native-inline',id:'movement-status'},[
   element('span',{text:t('movement.label')}),
   element('output',{'data-movement-value':'','aria-live':'polite',text:'—'})
 ]);
}
