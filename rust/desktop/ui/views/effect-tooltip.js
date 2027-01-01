import {formatDisplayName} from '../state/display-names.js';
import {refreshRoRichTextColors,parseRoRichText} from '../presentation/ro-rich-text.js';
import {tooltipPosition} from '../presentation/tooltip-position.js';
// Source-backed detail presentation; no effect evaluation or eligibility.
const join=values=>values.filter(v=>v!==null&&v!==undefined&&v!=='').join(' · ');
// Comparison is for display only. Preserve original source strings, not
// a guessed interpretation of RO opcodes, and never merge distinct sources.
const normalized=value=>String(value??'').normalize('NFKC').replace(/\s+/g,'').toLocaleLowerCase();
const contains=(description,part)=>!!normalized(part)&&normalized(description).includes(normalized(part));
const numberPattern=value=>String(value).replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
function describesDuration(description,value){
 if(!(value>0))return false;
 const text=normalized(description),n=numberPattern(value);
 // Duration phrases only: a cooldown, a periodic tick, or an unrelated
 // quantity with the same number must not hide the actual trigger duration.
 return new RegExp('(?:持續|維持|為期|duration:?|lasts?|for)'+n+'(?:秒|seconds?|s)(?![\\d.])','i').test(text)
  ||new RegExp('(?<![\\d.])'+n+'秒(?:鐘)?(?:內|期間)','i').test(text)
  ||new RegExp('(?:機率|概率|變身)[^。；;]{0,24}(?<![\\d.])'+n+'秒鐘','i').test(text);
}
function describesChance(description,value){
 if(!(value>0))return false;
 const text=normalized(description),n=numberPattern(value);
 return new RegExp('(?:機率|概率|機會|chance(?:of)?)[：:]?[(（]?'+n+'%(?![\\d.])','i').test(text)
  ||new RegExp('(?<![\\d.])'+n+'%(?:的)?(?:機率|概率|機會|chance)','i').test(text);
}
function extraTiming(info,description,t){
 return join([
  info.seconds>0&&!describesDuration(description,info.seconds)?t('effectTip.seconds',{value:info.seconds}):'',
  info.chancePct>0&&!describesChance(description,info.chancePct)?t('effectTip.chance',{value:info.chancePct}):''
 ]);
}
// Only exact same-line duplicates within the same presentation section are
// redundant. Repeated code operations and repeated effects of different
// sources are meaningful and deliberately retained.
export function distinctTooltipLines(lines,label=''){
 let seen=new Set(label?[normalized(label)]:[]);
 return lines.filter(line=>{
  if(!line?.text)return false;
  const key=normalized(line.text);
  if(line.kind==='heading'||line.kind==='condition'){seen=new Set([key]);return true;}
  if(line.kind==='code')return true;
  if(seen.has(key))return false;
  seen.add(key);return true;
 });
}
export function statBonusTooltipLines(row,t,merged){
 if(!row||!merged)return [];
 return [['workspace.statJob',row.job],['workspace.statGear',row.equipment],['workspace.statOther',row.other]].map(([key,value])=>({kind:'detail',text:t(key)+': '+(value??'—')}));
}
export function buffTooltipLines(info,{t,english=false,category='',nested=false,presetSeconds=null,monsterName=()=>null}){
 const lines=[];
 if(category)lines.push({kind:'muted',text:category});
 if(info.stale)lines.push({kind:'muted',text:t('workspace.statPartial')});
 const effects=info.effectDetails??[];
 if(effects.length){
   if(!nested)lines.push({kind:'heading',text:t(info.evaluatedEffects?'effectTip.evaluated':'effectTip.modeled')});
   for(const effect of effects)lines.push({kind:'detail',text:join([english?effect.labelEn:effect.label,english?effect.displayEn:effect.display])});
 }else{
   if(info.evaluatedEffects)lines.push({kind:'muted',text:t('effectTip.noDirectEffects')});
   if(info.ruleDescription?.length){
     lines.push({kind:'heading',text:t('effectTip.ruleSource')});
     for(const line of info.ruleDescription)lines.push({kind:line.condition?'condition':'detail',text:english?line.textEn:line.text});
   }else if(info.sourceLines?.length){
     lines.push({kind:'muted',text:t('effectTip.ruleUnavailable')});
   }
   if(info.officialDescription?.length){
     lines.push({kind:'heading',text:t('effectTip.officialDescription')});
     for(const line of info.officialDescription)lines.push({kind:'detail',text:richPlain(line)});
   }
 }
 if(info.passiveEffectDetails?.length){
   lines.push({kind:'heading',text:t('effectTip.passiveEffects')});
   for(const effect of info.passiveEffectDetails)lines.push({kind:'detail',text:join([english?effect.labelEn:effect.label,english?effect.displayEn:effect.display])});
 }
 if(info.movement){
   const move=info.movement;
   if(move.seconds&&move.seconds!==presetSeconds)lines.push({kind:'detail',text:t('effectTip.seconds',{value:move.seconds})});
   if(move.delayReduction!=null)lines.push({kind:'detail',text:t('movement.delayReduction',{percent:move.delayReduction})});
   if(move.evidence)lines.push({kind:'muted',text:t('movement.consumableEvidence.'+move.evidence)});
   if(move.kind==='learned_skill')for(const [level,percent] of (move.delayReductions??[]))lines.push({kind:'detail',text:'Lv.'+level+' · '+t('movement.delayReduction',{percent})});
   if(move.kind==='casting_skill')lines.push({kind:'muted',text:t('movement.reason.casting_delay_unverified')});
 }
 if(info.monsterScope?.length){
   const scope=new Set(info.monsterScope.map(String)),covered=new Set();
   const detail=ids=>({kind:'detail',text:t('effectTip.monsters',{ids:ids.map(id=>formatDisplayName(monsterName(id),id,{includeId:true})).join(', ')})});
   for(const map of info.monsterScopeMaps??[]){
     const ids=[...new Set((map.monsterIds??[]).filter(id=>scope.has(String(id))))];
     if(!ids.length)continue;
     for(const id of ids)covered.add(String(id));
     lines.push({kind:'heading',text:map.mapName||map.mapCode},detail(ids));
   }
   const remaining=info.monsterScope.filter(id=>!covered.has(String(id)));
   if(remaining.length){
     if(covered.size)lines.push({kind:'heading',text:t('effectTip.monsterMapUnknown')});
     lines.push(detail(remaining));
   }
 }
 const sourceBlocks=new Set();
 for(const source of info.sourceDetails??[]){
   const block=[{kind:'heading',text:source.itemName+' #'+source.itemId}];
   if(source.description)block.push({kind:'detail',text:source.description});
   const timing=extraTiming(source,source.description,t);
   if(timing)block.push({kind:'muted',text:timing});
   if(source.followUp&&!contains(source.description,source.followUp))block.push({kind:'detail',text:t('effectTip.followUp',{value:source.followUp})});
   const gates=join([
     source.minimumRefine>0?t('effectTip.refine',{value:source.minimumRefine}):'',
     source.minimumGrade>0?t('effectTip.grade',{value:['','D','C','B','A'][source.minimumGrade]}):'',
     source.minimumCombinedRefine>0?t('effectTip.combinedRefine',{value:source.minimumCombinedRefine}):''
   ]);
   if(gates)block.push({kind:'muted',text:gates});
   if(source.partners?.length)block.push({kind:'muted',text:t('effectTip.partners',{value:[...new Set(source.partners)].join(' / ')})});
   if(source.requires?.length)block.push({kind:'muted',text:t('effectTip.requires',{value:[...new Set(source.requires)].join(', ')})});
   if(source.learned?.length)block.push({kind:'muted',text:t('effectTip.learned',{value:[...new Set(source.learned.map(([name,level])=>name+' Lv.'+level))].join(', ')})});
   if(source.jobs?.length)block.push({kind:'muted',text:t('effectTip.jobs',{value:[...new Set(source.jobs)].join(', ')})});
   if(source.pureJob!=null)block.push({kind:'muted',text:t('effectTip.pureJob',{value:source.pureJob})});
   if(source.weaponTypes?.length)block.push({kind:'muted',text:t('effectTip.weaponTypes',{value:[...new Set(source.weaponTypes)].join(', ')})});
   const key=JSON.stringify(block.map(line=>[line.kind,normalized(line.text)]));
   if(!sourceBlocks.has(key)){sourceBlocks.add(key);lines.push(...block);}
 }
 return distinctTooltipLines(lines);
}
export function attackTooltipLines(display,{t}){
 const lines=[],description=display.description??'';
 if(display.attackLabel&&!contains(description,display.attackLabel))lines.push({kind:'muted',text:display.attackLabel});
 // Source prose is verbatim. Show independent timing/condition fields only
 // when their exact meaning is not already present in that description.
 if(description)lines.push({kind:'detail',text:description});
 if(display.transformLabel&&!contains(description,display.transformLabel))lines.push({kind:'detail',text:display.transformLabel});
 const timing=extraTiming(display,description,t);
 if(timing)lines.push({kind:'muted',text:timing});
 return distinctTooltipLines(lines);
}
const richPlain=value=>parseRoRichText(value).map(run=>run.kind==='text'?run.text:' ').join('').trim();
const prereqKey=value=>normalized(String(value??'').normalize('NFKC').replace(/\b(?:lv|level)\.?(?=\s*\d)/gi,'')).replace(/[、,;；·/]/g,'');
// The original skill description normally includes its own title, MAX Lv
// and requirements. Use Core metadata once and retain the original alias and
// any conflicting or more detailed official condition instead of deleting it.
export function skillTooltipDescription(name,maximum,requirements,description){
 let title=name;const rows=Array.isArray(description)?[...description]:[String(description??'')];
 const first=richPlain(rows[0]??''),plainName=normalized(name),firstKey=normalized(first);
 if(plainName&&(firstKey===plainName||(firstKey.startsWith(plainName+'(')&&firstKey.endsWith(')')))){
  title=first;rows.shift();
 }
 const requires=prereqKey(requirements??'');
 const filtered=rows.filter((row,i)=>{
  if(i>7)return true;
  const plain=richPlain(row).normalize('NFKC');
  const level=plain.match(/^(?:MAX\s*Lv\.?|最高等級)\s*[:：]\s*(\d+)\s*$/i);
  if(level&&maximum!=null&&Number(level[1])===Number(maximum))return false;
  const prerequisite=plain.match(/^(?:習得條件|前置技能|Prerequisites?)\s*[:：]\s*(.+)$/i);
  if(prerequisite&&requires&&prereqKey(prerequisite[1])===requires)return false;
  return true;
 });
 return {title,description:filtered};
}
// Plain text equal to a completely visible control label is not a useful
// hint. Retain it when the label is actually clipped or the control is a
// text/select input whose native text viewport may be narrower than its box.
export function redundantPlainTitle(control,title){
 const tag=String(control.tagName??'').toUpperCase();
 if(['INPUT','TEXTAREA','SELECT'].includes(tag))return false;
 const visible=normalized(control.innerText??control.textContent);
 if(!visible||visible!==normalized(title))return false;
 const clipped=node=>Number(node.scrollWidth)>Number(node.clientWidth)+1||Number(node.scrollHeight)>Number(node.clientHeight)+1;
 return !clipped(control)&&![...(control.children??[])].some(clipped);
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
   if(!content||!node.isConnected||(content.plain&&redundantPlainTitle(node,content.lines[0]?.text)))return;
   cancelHide();
   if(anchor===node&&activeContent===content&&!tip.hidden){point=cursor;schedulePosition();return;}
   resetPosition();removeDescription();point=cursor;anchor=node;activeContent=content;focusTarget=node.querySelector('input')??node;
   if(content.nodes){
     tip.replaceChildren(...content.nodes);
     refreshRoRichTextColors(tip);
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
   const same=current.explicit===explicit&&!content?.nodes&&!current.content?.nodes&&JSON.stringify(current.content)===JSON.stringify(content);
   if(same)return control;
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
 const unique=distinctTooltipLines(lines,label);
 if(!unique.length)return bindings.has(control)?bindTooltip(control,null,true):control;
 return bindTooltip(control,{label,lines:unique},true);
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
   bindTooltip(element,title?{label:null,plain:true,lines:[{kind:'detail',text:title}]}:null,false);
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
