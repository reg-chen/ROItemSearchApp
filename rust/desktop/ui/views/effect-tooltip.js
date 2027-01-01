import {tooltipPosition} from '../presentation/tooltip-position.js';
// Source-backed detail presentation; no effect evaluation or eligibility.
const join=values=>values.filter(v=>v!==null&&v!==undefined&&v!=='').join(' · ');
export function buffTooltipLines(info,{t,english=false,category=''}){
 const lines=[];
 if(category)lines.push({kind:'muted',text:category});
 if(info.stale)lines.push({kind:'muted',text:t('workspace.statPartial')});
 const effects=info.effectDetails??[];
 if(effects.length){
   lines.push({kind:'heading',text:t('effectTip.modeled')});
   for(const effect of effects)lines.push({kind:'detail',text:join([english?effect.labelEn:effect.label,english?effect.displayEn:effect.display])});
 }else if(info.sourceLines?.length){
   lines.push({kind:'heading',text:t('effectTip.ruleSource')});
   for(const line of info.sourceLines)lines.push({kind:'code',text:line});
 }
 if(info.monsterScope?.length)lines.push({kind:'detail',text:t('effectTip.monsters',{ids:info.monsterScope.join(', ')})});
 for(const source of info.sourceDetails??[]){
   lines.push({kind:'heading',text:source.itemName+' #'+source.itemId});
   if(source.description)lines.push({kind:'detail',text:source.description});
   const timing=join([source.seconds>0?t('effectTip.seconds',{value:source.seconds}):'',source.chancePct>0?t('effectTip.chance',{value:source.chancePct}):'']);
   if(timing)lines.push({kind:'muted',text:timing});
   if(source.followUp)lines.push({kind:'detail',text:t('effectTip.followUp',{value:source.followUp})});
   const gates=join([
     source.minimumRefine>0?t('effectTip.refine',{value:source.minimumRefine}):'',
     source.minimumGrade>0?t('effectTip.grade',{value:['','D','C','B','A'][source.minimumGrade]}):'',
     source.minimumCombinedRefine>0?t('effectTip.combinedRefine',{value:source.minimumCombinedRefine}):''
   ]);
   if(gates)lines.push({kind:'muted',text:gates});
   if(source.partners?.length)lines.push({kind:'muted',text:t('effectTip.partners',{value:source.partners.join(' / ')})});
   if(source.requires?.length)lines.push({kind:'muted',text:t('effectTip.requires',{value:source.requires.join(', ')})});
   if(source.learned?.length)lines.push({kind:'muted',text:t('effectTip.learned',{value:source.learned.map(([name,level])=>name+' Lv.'+level).join(', ')})});
   if(source.jobs?.length)lines.push({kind:'muted',text:t('effectTip.jobs',{value:source.jobs.join(', ')})});
   if(source.pureJob!=null)lines.push({kind:'muted',text:t('effectTip.pureJob',{value:source.pureJob})});
   if(source.weaponTypes?.length)lines.push({kind:'muted',text:t('effectTip.weaponTypes',{value:source.weaponTypes.join(', ')})});
 }
 return lines;
}
export function attackTooltipLines(display,{t}){
 const lines=[];
 if(display.attackLabel)lines.push({kind:'muted',text:display.attackLabel});
 // The existing catalog text may already include identical timing; it is
 // retained verbatim, while the explicit fields remain independently labeled.
 if(display.description)lines.push({kind:'detail',text:display.description});
 if(display.transformLabel)lines.push({kind:'detail',text:display.transformLabel});
 const timing=join([display.seconds>0?t('effectTip.seconds',{value:display.seconds}):'',display.chancePct>0?t('effectTip.chance',{value:display.chancePct}):'']);
 if(timing)lines.push({kind:'muted',text:timing});
 return lines;
}
let instance=null;
function sharedTooltip(doc){
 if(instance?.doc===doc)return instance;
 const tip=doc.createElement('aside');tip.className='effect-tooltip';tip.id='effect-detail-tooltip';tip.setAttribute('role','tooltip');tip.hidden=true;doc.body.append(tip);
 let anchor=null,focusTarget=null,hideTimer=null,showTimer=null,point=null;
 const hide=()=>{clearTimeout(hideTimer);clearTimeout(showTimer);if(focusTarget?.getAttribute('aria-describedby')===tip.id)focusTarget.removeAttribute('aria-describedby');anchor=null;focusTarget=null;point=null;tip.hidden=true;};
 const leave=()=>{clearTimeout(showTimer);clearTimeout(hideTimer);hideTimer=setTimeout(hide,150);};
 const position=()=>{
   if(!anchor?.isConnected){hide();return;}
   const {left,top}=tooltipPosition({point,rect:anchor.getBoundingClientRect(),width:tip.offsetWidth,height:tip.offsetHeight,viewportWidth:doc.defaultView.innerWidth,viewportHeight:doc.defaultView.innerHeight});
   tip.style.left=left+'px';tip.style.top=top+'px';
 };
 const show=(node,label,lines,focused=false,passive=false,cursor=null)=>{
   clearTimeout(hideTimer);clearTimeout(showTimer);
   if(!lines.length)return;
   const open=()=>{
    if(!node.isConnected)return;
    hide();tip.classList.toggle('is-passive',passive);point=cursor;anchor=node;focusTarget=node.querySelector('input')??node;
    const heading=doc.createElement('strong');heading.textContent=label;
    tip.replaceChildren(heading,...lines.map(line=>{const p=doc.createElement('div');p.className='effect-tip-'+line.kind;p.textContent=line.text;return p;}));
    tip.hidden=false;focusTarget.setAttribute('aria-describedby',tip.id);position();
   };
   if(focused)open();else showTimer=setTimeout(open,250);
 };
 tip.addEventListener('pointerenter',()=>clearTimeout(hideTimer));
 tip.addEventListener('pointerleave',leave);
 doc.addEventListener('keydown',e=>{if(e.key==='Escape'&&!tip.hidden)hide();});
 doc.addEventListener('scroll',e=>{if(e.target!==tip&&!tip.contains(e.target)&&anchor)position();},true);
 doc.defaultView.addEventListener('resize',()=>{if(anchor)position();});
 // A workspace rerender can remove the owner without a mouseleave.
 new MutationObserver(()=>{if(anchor&&!anchor.isConnected)hide();}).observe(doc.body,{childList:true,subtree:true});
 const move=(node,cursor)=>{if(anchor===node&&point){point=cursor;position();}};
 instance={doc,show,hide,leave,move};
 return instance;
}
export function attachEffectTooltip(control,label,lines,{passive=false}={}){
 if(!lines.length)return control;
 const shared=sharedTooltip(control.ownerDocument);
 control.removeAttribute('title');
 let cursor=null;
 control.addEventListener('pointerenter',event=>{cursor={x:event.clientX,y:event.clientY};shared.show(control,label,lines,false,passive,cursor);});
 control.addEventListener('pointermove',event=>{if(cursor){cursor.x=event.clientX;cursor.y=event.clientY;shared.move(control,cursor);}});
 control.addEventListener('pointerleave',shared.leave);
 control.addEventListener('focusin',()=>shared.show(control,label,lines,true,passive));
 control.addEventListener('focusout',shared.leave);
 return control;
}
