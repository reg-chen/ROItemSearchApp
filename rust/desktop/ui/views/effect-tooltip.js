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
 if(info.movement){
   const move=info.movement;
   if(move.seconds)lines.push({kind:'detail',text:t('effectTip.seconds',{value:move.seconds})});
   if(move.delayReduction!=null)lines.push({kind:'detail',text:t('movement.delayReduction',{percent:move.delayReduction})});
   if(move.evidence)lines.push({kind:'muted',text:t('movement.consumableEvidence.'+move.evidence)});
   if(move.kind==='learned_skill')for(const [level,percent] of (move.delayReductions??[]))lines.push({kind:'detail',text:'Lv.'+level+' · '+t('movement.delayReduction',{percent})});
   if(move.kind==='casting_skill')lines.push({kind:'muted',text:t('movement.reason.casting_delay_unverified')});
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
const instances=new WeakMap(),bindings=new WeakMap(),titleObservers=new WeakMap();
function sharedTooltip(doc){
 if(instances.has(doc))return instances.get(doc);
 const tip=doc.createElement('aside');tip.className='effect-tooltip';tip.id='effect-detail-tooltip';tip.setAttribute('role','tooltip');tip.hidden=true;doc.body.append(tip);
 let anchor=null,focusTarget=null,point=null,geometry=null,frame=null,hideFrame=null,activeContent=null;
 const win=doc.defaultView;
 const cancelHide=()=>{if(hideFrame!=null)win.cancelAnimationFrame(hideFrame);hideFrame=null;};
 const resetPosition=()=>{if(frame!=null)win.cancelAnimationFrame(frame);frame=null;geometry=null;};
 const removeDescription=()=>{if(focusTarget?.getAttribute('aria-describedby')===tip.id)focusTarget.removeAttribute('aria-describedby');};
 const hide=()=>{cancelHide();resetPosition();removeDescription();anchor=null;focusTarget=null;point=null;activeContent=null;tip.hidden=true;};
 // Close before the following paint unless the pointer entered a new
 // tooltip owner in the same frame. No timer or visible show delay.
 const leave=node=>{if(anchor!==node)return;cancelHide();hideFrame=win.requestAnimationFrame(()=>{hideFrame=null;if(anchor===node)hide();});};
 const position=()=>{
   if(!anchor?.isConnected){hide();return;}
   geometry??={rect:anchor.getBoundingClientRect(),width:tip.offsetWidth,height:tip.offsetHeight,viewportWidth:win.innerWidth,viewportHeight:win.innerHeight};
   const {left,top}=tooltipPosition({point,...geometry});
   tip.style.left=left+'px';tip.style.top=top+'px';
 };
 const schedulePosition=(invalidate=false)=>{
   if(invalidate)geometry=null;
   if(frame!=null||!anchor)return;
   frame=win.requestAnimationFrame(()=>{frame=null;position();});
 };
 const show=(node,content,cursor=null)=>{
   if(!content||!node.isConnected)return;
   cancelHide();
   if(anchor===node&&activeContent===content&&!tip.hidden){point=cursor;schedulePosition();return;}
   resetPosition();removeDescription();point=cursor;anchor=node;activeContent=content;focusTarget=node.querySelector('input')??node;
   if(content.nodes){
     tip.replaceChildren(...content.nodes);
   }else{
     const children=[];
     if(content.label){const heading=doc.createElement('strong');heading.textContent=content.label;children.push(heading);}
     for(const line of content.lines){const p=doc.createElement('div');p.className='effect-tip-'+line.kind;p.textContent=line.text;children.push(p);}
     tip.replaceChildren(...children);
   }
   tip.hidden=false;focusTarget.setAttribute('aria-describedby',tip.id);position();
 };
 doc.addEventListener('keydown',e=>{if(e.key==='Escape'&&!tip.hidden)hide();});
 doc.addEventListener('scroll',e=>{if(e.target!==tip&&!tip.contains(e.target)&&anchor)schedulePosition(true);},true);
 win.addEventListener('resize',()=>{if(anchor)schedulePosition(true);});
 // A workspace rerender can remove the owner without a mouseleave.
 new MutationObserver(()=>{if(anchor&&!anchor.isConnected)hide();}).observe(doc.body,{childList:true,subtree:true});
 const move=(node,cursor)=>{if(anchor===node&&point){point=cursor;schedulePosition();}};
 const refresh=(node,content)=>{if(anchor===node){if(content)show(node,content,point);else hide();}};
 const instance={doc,show,hide,leave,move,refresh};
 instances.set(doc,instance);return instance;
}
// Explicit and plain title hints all register with the same per-document
// instance. Re-registering updates cached content without another listener set.
function bindTooltip(control,content,explicit){
 const shared=sharedTooltip(control.ownerDocument);
 const current=bindings.get(control);
 control.removeAttribute('title');
 if(current){
   if(current.explicit&&!explicit)return control;
   current.content=content;current.explicit=explicit;
   shared.refresh(control,content);
   return control;
 }
 const record={content,explicit};bindings.set(control,record);
 let cursor=null;
 control.addEventListener('pointerenter',event=>{cursor={x:event.clientX,y:event.clientY};shared.show(control,record.content,cursor);});
 control.addEventListener('pointermove',event=>{if(cursor){cursor.x=event.clientX;cursor.y=event.clientY;shared.move(control,cursor);}});
 control.addEventListener('pointerleave',()=>{cursor=null;shared.leave(control);});
 control.addEventListener('focusin',()=>shared.show(control,record.content,cursor));
 control.addEventListener('focusout',()=>shared.leave(control));
 return control;
}
export function attachEffectTooltip(control,label,lines){
 if(!lines.length)return control;
 return bindTooltip(control,{label,lines},true);
}
export function attachPreparedTooltip(control,nodes){
 return bindTooltip(control,{nodes},true);
}
export function hideTooltip(doc=document){instances.get(doc)?.hide();}
export function installTitleTooltips(doc=document){
 if(titleObservers.has(doc))return;
 const collect=element=>{
   if(!element.hasAttribute('title'))return;
   const title=element.getAttribute('title');
   bindTooltip(element,title?{label:null,lines:[{kind:'detail',text:title}]}:null,false);
 };
 const adopt=node=>{
   if(node.nodeType!==1)return;
   collect(node);
   for(const child of node.querySelectorAll('[title]'))collect(child);
 };
 adopt(doc.body);
 const observer=new MutationObserver(records=>{
   for(const record of records){
     if(record.type==='attributes')collect(record.target);
     else for(const node of record.addedNodes)adopt(node);
   }
 });
 observer.observe(doc.body,{subtree:true,childList:true,attributes:true,attributeFilter:['title']});
 titleObservers.set(doc,observer);
}
