import {formatDisplayName} from '../state/display-names.js';
import {catalogId} from '../state/catalog-identity.js';
import {toolSurface} from './tool-surface.js';
import {syncRotation,addRotationCard,moveRotationCard,removeRotationCard,autoTargets,setAutoTarget,rotationRequest} from '../state/analysis-drafts.js';
import {targetValue} from '../state/damage-inputs.js';
const seconds=ms=>ms==null?'—':(ms/1000).toFixed(3);
const fmt=v=>v==null?'—':Number(v).toLocaleString(undefined,{maximumFractionDigits:2});
const elements=['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'];
import {CHART_SERIES} from '../state/theme-colors.js';
export function rotationPickerRows(rows,draft,query,attackOnly){
 const term=query.trim().toLocaleLowerCase(),learned=new Map((draft.skills??[]).map(s=>[String(s.id),s.level]));
 return rows.filter(r=>(term?(r.name+' '+r.code+' '+r.id).toLocaleLowerCase().includes(term):r.profession)&&(!attackOnly||r.attack)).flatMap(r=>{
  const actual=learned.get(r.id),base={...r,level:r.maximum,variant:'maximum',key:JSON.stringify([r.id,r.maximum])};
  return Number.isInteger(actual)&&actual>0&&actual<=65535&&actual!==r.maximum?[base,{...r,level:actual,variant:'learned',key:JSON.stringify([r.id,actual])}]:[base];
 });
}
export function drawTimeline(canvas,result,name,t){
 const rows=result?.bySkill??[],dpr=globalThis.devicePixelRatio||1,w=Math.max(720,canvas.parentElement.clientWidth||720),h=Math.max(140,65+44*rows.length);
 canvas.style.width=w+'px';canvas.style.height=h+'px';canvas.width=w*dpr;canvas.height=h*dpr;
 const p=canvas.getContext('2d');p.scale(dpr,dpr);
 const style=getComputedStyle(canvas),color=token=>style.getPropertyValue(token).trim(),fg=color('--text'),border=color('--border'),surface=color('--surface');
 const colors=CHART_SERIES.map(color);
 p.fillStyle=surface;p.fillRect(0,0,w,h);p.fillStyle=fg;p.font='12px sans-serif';
 if(!result){p.fillText(t('rotation.timelineEmpty'),16,30);return;}
 const left=190,right=18,top=34,width=w-left-right,duration=result.durationMs;
 const px=ms=>left+Math.max(0,Math.min(duration,ms))/duration*width;
 p.strokeStyle=border;p.textAlign='center';
 for(let i=0;i<=10;i++){const x=left+i*width/10;p.beginPath();p.moveTo(x,top-7);p.lineTo(x,h-23);p.stroke();p.fillStyle=fg;p.fillText(fmt(duration*i/10000)+'s',x,15);}
 p.textAlign='left';
 const grouped=new Map();for(const e of result.events){const key=e.skillId+':'+e.level;if(!grouped.has(key))grouped.set(key,[]);grouped.get(key).push(e);}
 const rect=(start,end,y,height,color,min=1)=>{if(end<=start||start>=duration)return;p.fillStyle=color;p.fillRect(px(start),y,Math.max(min,px(end)-px(start)),height);};
 rows.forEach((r,i)=>{
  const y=top+i*44,c=colors[i%colors.length],events=grouped.get(r.skillId+':'+r.level)??[];
  p.fillStyle=fg;p.fillText(name(r.skillId)+' Lv.'+r.level,5,y+14,left-10);
  const intervals=[...new Set(events.map(e=>e.aspdEndMs-e.castEndMs))].sort((a,b)=>a-b),motions=[...new Set(events.filter(e=>e.motionMs!=null).map(e=>e.motionMs))].sort((a,b)=>a-b);
  const range=a=>a.length?seconds(a[0])+(a.length>1?'～'+seconds(a.at(-1)):''):'—';
  p.font='10px sans-serif';p.fillText(t('tool.aspdInterval')+' '+range(intervals)+'s / '+t('rotation.motionShort')+' '+range(motions)+'s',5,y+31,left-10);p.font='12px sans-serif';
  p.strokeStyle=border;p.strokeRect(left,y,width,26);
  p.globalAlpha=.28;for(const e of events)rect(e.castEndMs,e.cooldownEndMs,y+3,15,c);
  p.globalAlpha=.34;for(const e of events)rect(e.castEndMs,e.gcdEndMs,y+3,15,color('--global-delay'));
  p.globalAlpha=1;for(const e of events){const automatic=e.triggeredByEntry!=null||e.triggeredBy!=null;const start=px(e.startMs);if(e.startMs>=duration)continue;p.fillStyle=c;p.fillRect(start,y+(automatic?9:3),Math.max(3,px(e.castEndMs)-start),automatic?4:15);}
  for(const e of events){rect(e.castEndMs,e.aspdEndMs,y+18,4,color('--attack-interval'));if(e.motionMs>0)rect(e.castEndMs,e.castEndMs+e.motionMs,y+22,4,color('--timeline-motion'));}
 });
 p.fillStyle=fg;p.fillText(t('rotation.legend'),5,h-7,w-10);
}
export function openRotationTool(workspace,project,session,{element:el,t,button,adapter,hostContainer=null,onClose=null}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('tool.rotation'),className:'analysis-dialog rotation-dialog'}),s=session.rotation;
 const head=hostContainer?null:el('header',{class:'analysis-head'},[el('h2',{text:t('tool.rotation')}),button(t('tool.close'),()=>surface.close())]);
 const body=el('div',{class:'analysis-body rotation-body'}),context=el('div',{class:'notice rotation-context'}),controls=el('div'),cardsHost=el('div',{class:'rotation-cards'}),summary=el('div',{class:'rotation-summary'}),timelineHost=el('div',{class:'rotation-timeline'}),eventsHost=el('div',{class:'rotation-events'});
 const results=el('section',{class:'rotation-results','data-selectable-output':''},[el('h3',{text:t('rotation.results')}),summary]);
 const left=el('section',{},[el('h3',{text:t('rotation.cards')}),controls,cardsHost,el('p',{class:'muted',text:t('rotation.autocastNote')})]);
 const canvas=el('canvas',{'aria-label':t('tool.timeline'),role:'img'});timelineHost.append(canvas);
 const interval=el('p',{class:'muted'});
 body.append(el('h3',{text:t('rotation.heading')}),el('p',{text:t('rotation.explanation')}),context,el('div',{class:'rotation-options',id:'rotation-options'}),el('div',{class:'rotation-split'},[left,results]),el('h3',{text:t('rotation.timeline')}),interval,timelineHost,el('h3',{text:t('rotation.events')}),eventsHost,el('p',{class:'muted',text:t('rotation.rules')}));
 surface.node.append(...(head?[head]:[]),body);surface.mount();surface.show();
 let catalog=[],rowsById=new Map(),catalogJob=null,query='',attackOnly=true,pick='',result=null,error='',timer=null,revision=0,running=false,closed=false,dragged=null,defaultAdded=false;
 const formatElement=id=>id==null?t('rotation.unknown'):elements[id]?t('target.'+elements[id]):'#'+id;
 const row=id=>rowsById.get(catalogId(id));
 const name=id=>formatDisplayName(row(id)?.name,id);
 const key=()=>JSON.stringify([s.character,s.duration,s.mode,s.cards]);
 const input=(value,min,max,step,change)=>el('input',{type:'number',value,min,max,step,onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}});
 const label=(text,node)=>el('label',{class:'field'},[el('span',{text}),node]);
 const select=(values,value,change,disabled=false)=>{const node=el('select',{disabled,onchange:e=>change(e.target.value)},values.map(([id,text])=>el('option',{value:String(id),text})));node.value=String(value??'');return node;};
 const check=(label,checked,change)=>el('label',{class:'check'},[el('input',{type:'checkbox',checked,onchange:e=>change(e.target.checked)}),document.createTextNode(label)]);
 const table=(headers,rows)=>el('div',{class:'analysis-table-wrap'},[el('table',{class:'analysis-table'},[el('thead',{},[el('tr',{},headers.map(h=>el('th',{scope:'col',text:h})))]),el('tbody',{},rows.map(r=>el('tr',{},r.map(v=>el('td',{text:String(v)})))) )])]);
 function contextView(){
  const d=s.character?.draft??project.draft,c=d.combatSettings??{},special=Object.entries(c.special??{}).filter(([k,v])=>v===true&&k!=='total_srl').map(([k])=>t('workspace.special.'+k));
  context.replaceChildren(el('strong',{text:t('rotation.context',{name:project.name,count:d.selectedBuffs?.length??0})}),el('div',{text:t('rotation.targetContext',{multiplier:c.damage_multiplier_percent??100,betelgeuse:c.betelgeuse_reduction_percent??0,def:targetValue(c,'def'),res:targetValue(c,'res'),mdef:targetValue(c,'mdef'),mres:targetValue(c,'mres')})}),el('div',{text:t('rotation.specialContext',{effects:special.join('、')||t('tool.none')})}));
 }
 function showResults(){
  const status=error?error:running||timer?t('tool.calculating'):result?t(s.mode==='optimal'?'rotation.optimalComplete':'rotation.complete',{count:result.events.length}):s.cards.length?t('tool.resultStale'):t('rotation.addFirst');
  const total=result?.events.length??0,manual=result?.events.filter(e=>e.triggeredByEntry==null&&e.triggeredBy==null).length??0,auto=total-manual;
  const counts=[t('tool.skill'),t('tool.active'),t('tool.autocast'),t('rotation.countTotal'),t('singleDamage'),t('totalDamage'),t('tool.share'),t('rotation.minTotal')];
  const rows=result?.bySkill.map(x=>[name(x.skillId)+' Lv.'+x.level,fmt(x.manualCount),fmt(x.autoCount),fmt(x.count),fmt(x.damagePerCast),fmt(x.totalDamage),fmt(x.sharePercent)+'%',fmt(x.minTotalDamage)])??[];
  if(result)rows.push([t('rotation.sum'),fmt(manual),fmt(auto),fmt(total),'—',fmt(result.totalDamage),result.totalDamage?'100%':'0%',fmt(result.minTotalDamage)]);
  summary.replaceChildren(el('p',{class:error?'notice':'muted',role:'status',text:status}),el('strong',{class:'rotation-total',text:t('rotation.totalDamage')+'：'+fmt(result?.totalDamage)+'　DPS：'+fmt(result?.dps)}),el('p',{text:t('rotation.counts',{manual:result?fmt(manual):'—',auto:result?fmt(auto):'—',total:result?fmt(total):'—'})}),table(counts,rows),el('p',{class:'muted',text:t('tool.optimalNote')}));
  interval.textContent=t('rotation.interval',{aspd:seconds(result?.aspdMs)})+'　'+t('rotation.motionUnavailable');
  const eventHeaders=['tool.index','tool.skill','tool.trigger','tool.start','tool.finish','tool.globalEnd','tool.cooldownEnd','tool.aspdEnd','tool.aspdInterval','tool.motion'].map(t);
  const events=result?.events.slice(0,300).map((x,i)=>[i+1,name(x.skillId)+' Lv.'+x.level,x.triggeredBy!=null?t('tool.autoTrigger')+' ('+name(x.triggeredBy)+')':t('tool.manual'),...([x.startMs,x.castEndMs,x.gcdEndMs,x.cooldownEndMs,x.aspdEndMs,x.aspdEndMs-x.castEndMs,x.motionMs].map(seconds))])??[];
  eventsHost.replaceChildren(table(eventHeaders,events));
  requestAnimationFrame(()=>{if(!closed&&canvas.isConnected)drawTimeline(canvas,result,name,t);});
  for(const c of s.cards){const e=cardsHost.querySelector('[data-rotation-attribute="'+c.id+'"]'),applied=result?.cards?.find(r=>r.entryId===c.id)?.appliedElement;if(e)e.textContent=t('rotation.attribute',{original:formatElement(row(c.skillId)?.originalElement),effective:applied==null?t('rotation.awaiting'):formatElement(applied)});}
 }
 function schedule(){
  revision++;result=null;error='';clearTimeout(timer);timer=null;
  if(s.cards.length&&s.character&&adapter.available){timer=setTimeout(()=>{timer=null;void calculate();},65);}showResults();
 }
 async function calculate(){
  if(closed||running||!s.cards.length||!s.character||!adapter.available)return;
  running=true;const token=revision,sourceKey=key();showResults();
  try{const next=await adapter.rotation(rotationRequest(s));if(!closed&&token===revision&&sourceKey===key())result=next;}
  catch(e){if(!closed&&token===revision)error=e.message??String(e);}
  finally{running=false;if(!closed){showResults();if(revision!==token&&!timer&&s.cards.length)void calculate();}}
 }
 function add(r,level=r?.level){
  if(s.cards.length>=12){error=t('rotation.maximum');showResults();return;}
  if(!r){error=t('rotation.choose');showResults();return;}
  if(!Number.isInteger(level)||level<1||level>65535){error=t('tool.invalidSkill');showResults();return;}
  addRotationCard(s,r.id,level);query='';pick='';renderPicker();renderCards();schedule();
 }
 function addCurrent(){
  const d=project.draft,r=row(d.attackSkill);if(!r||!Number.isInteger(d.attackLevel)||d.attackLevel<1){error=t('rotation.currentMissing');showResults();return;}add(r,d.attackLevel);
 }
 function renderPicker(){
  const rows=rotationPickerRows(catalog,project.draft,query,attackOnly);
  const picker=select([['',t('rotation.choose')],...rows.map(r=>[r.key,r.name+' Lv.'+(r.level??'—')+(r.variant==='learned'?' ('+t('skills.learned')+')':'')+(!r.formulaAvailable?' · '+t('rotation.noFormula'):'')])],pick,v=>pick=v);
  const search=el('input',{type:'search',placeholder:t('tool.skillSearch'),value:query,oninput:e=>{query=e.target.value;pick='';updatePicker();}});
  function updatePicker(){const rows=rotationPickerRows(catalog,project.draft,query,attackOnly);picker.replaceChildren(el('option',{value:'',text:t('rotation.choose')}),...rows.map(r=>el('option',{value:r.key,text:r.name+' Lv.'+(r.level??'—')+(r.variant==='learned'?' ('+t('skills.learned')+')':'')+(!r.formulaAvailable?' · '+t('rotation.noFormula'):'')})));picker.value=pick;}
  controls.replaceChildren(el('div',{class:'rotation-picker'},[picker,button(t('rotation.addSkill'),()=>add(rotationPickerRows(catalog,project.draft,query,attackOnly).find(r=>r.key===pick))),button(t('rotation.currentSkill'),addCurrent)]),search,el('div',{class:'native-inline'},[select([['attack',t('rotation.attackOnly')],['all',t('rotation.allSkills')]],attackOnly?'attack':'all',v=>{attackOnly=v==='attack';pick='';updatePicker();}),el('span',{class:'muted',text:t('rotation.searchHint')})]));
 }
 function renderCards(){
  cardsHost.replaceChildren(...s.cards.map((c,i)=>{
   const move=before=>{moveRotationCard(s,c.id,before);renderCards();schedule();};
   const drop=e=>{e.preventDefault();if(dragged!==null){const r=e.currentTarget.getBoundingClientRect(),before=e.clientY>r.top+r.height/2?s.cards[i+1]?.id??null:c.id;moveRotationCard(s,dragged,before);dragged=null;renderCards();schedule();}};
   const opt=el('article',{class:'rotation-card',ondragover:e=>e.preventDefault(),ondrop:drop},[
    el('div',{class:'rotation-card-head'},[el('span',{class:'rotation-grip',draggable:'true',text:'⠿','aria-label':t('tool.drag'),ondragstart:e=>{dragged=c.id;e.dataTransfer.setData('text/plain',String(c.id));},ondragend:()=>dragged=null}),el('strong',{text:(i+1)+'. '+name(c.skillId)+' Lv.'+c.level,title:'#'+c.skillId}),el('small',{'data-rotation-attribute':c.id,text:t('rotation.attribute',{original:formatElement(row(c.skillId)?.originalElement),effective:t('rotation.awaiting')})}),button('↑',()=>move(s.cards[i-1].id),i===0),button('↓',()=>move(s.cards[i+2]?.id??null),i===s.cards.length-1),button('×',()=>{removeRotationCard(s,c.id);renderCards();schedule();})]),
    el('div',{class:'rotation-card-options'},[label(t('tool.element'),select([['',t('rotation.autoElement')],...elements.map((e,id)=>[id,t('target.'+e)])],c.element??'',v=>{c.element=v===''?null:Number(v);schedule();})),label(t('tool.autocast'),select([['',t('tool.none')],...autoTargets(s,c).map(x=>[x.id,name(x.skillId)+' Lv.'+x.level])],c.autoTarget??'',v=>{setAutoTarget(s,c.id,v===''?null:Number(v));schedule();},c.autoOnly)),check(t('tool.autoOnly'),c.autoOnly,v=>{c.autoOnly=v;renderCards();schedule();})]),
    el('div',{class:'native-inline'},[check(t('tool.showMotion'),c.showMotion,v=>{c.showMotion=v;renderCards();schedule();}),...(c.showMotion?[input(c.motion??'',0,30,0.001,v=>{c.motion=v;schedule();}),el('span',{text:c.motion==null?t('rotation.motionUnavailable'):t('rotation.seconds')}),button(t('tool.motionDefault'),()=>{c.motion=null;renderCards();schedule();})]:[])]),
    ...(!row(c.skillId)?.formulaAvailable?[el('small',{class:'muted',text:t('rotation.noFormula')})]:[])
   ]);return opt;
  }),el('div',{class:'rotation-drop-end',ondragover:e=>e.preventDefault(),ondrop:e=>{e.preventDefault();if(dragged!==null){moveRotationCard(s,dragged,null);dragged=null;renderCards();schedule();}}}));
 }
 function options(){
  body.querySelector('#rotation-options').replaceChildren(label(t('tool.duration'),input(s.duration,.1,600,.1,v=>{s.duration=v;schedule();})),label(t('tool.mode'),select(['priority','fixed','optimal'].map(v=>[v,t('tool.mode.'+v)]),s.mode,v=>{s.mode=v;schedule();})),label(t('tool.motionGender'),select([['male',t('tool.male')],['female',t('tool.female')]],s.motionGender,v=>{s.motionGender=v;schedule();})),button(t('tool.sync'),async()=>{try{if(adapter.refresh)await adapter.refresh();else await refresh();}catch(e){error=e.message;showResults();}}));
 }
 async function refresh(forceCatalog=false){
  syncRotation(s,project);contextView();schedule();
  const job=project.draft.jobId;
  if((job!==catalogJob||forceCatalog)&&adapter.rotationCatalog){try{const rows=await adapter.rotationCatalog(job);if(closed||project.draft.jobId!==job)return;catalog=rows;rowsById=new Map(rows.map(row=>[catalogId(row.id),row]).filter(([id])=>id!==null));catalogJob=job;}catch(e){error=e.message;showResults();}}
  if(closed)return;
  renderPicker();renderCards();
  if(!s.cards.length&&!defaultAdded&&catalog.length){defaultAdded=true;if(row(project.draft.attackSkill)&&project.draft.attackLevel>0)addCurrent();}
  showResults();
 }
 const repaint=()=>{if(!closed&&canvas.isConnected)drawTimeline(canvas,result,name,t);};
 const observer=new ResizeObserver(repaint);observer.observe(timelineHost);
 globalThis.addEventListener('ro-theme-change',repaint);
 surface.node.addEventListener('close',()=>{closed=true;clearTimeout(timer);observer.disconnect();globalThis.removeEventListener('ro-theme-change',repaint);surface.node.remove();},{once:true});
 options();renderPicker();renderCards();showResults();void refresh();
 return {refresh};
}
