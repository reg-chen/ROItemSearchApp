import {toolSurface} from './tool-surface.js';
import {catalog} from '../presentation/catalog.js';
import {captureComparison,comparisonEntries,normalizeBaseline,removeComparison,equipmentRows,syncRotation,addRotationCard,moveRotationCard,removeRotationCard,autoTargets,setAutoTarget,unavailableAnalysisAdapter,comparisonRequest,rotationRequest} from '../state/analysis-drafts.js';

export function openAnalysisTool(kind,workspace,project,session,{element:el,t,button,adapter=unavailableAnalysisAdapter,hostContainer=null,onClose=null}){
  const surface=toolSurface(el,{hostContainer,onClose,label:t(kind)});
  const dialog=surface.node;
  const close=()=>surface.close();
  const head=el('header',{class:'analysis-head'},[el('h2',{text:t(kind)}),button(t('tool.close'),close)]);
  const body=el('div',{class:'analysis-body'});
  dialog.append(head,body);surface.mount();
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  const label=(text,control)=>el('label',{class:'field'},[el('span',{text}),control]);
  const select=(key,values,value,onChange,disabled=false)=>{
    const node=el('select',{'aria-label':t(key),disabled,onchange:e=>onChange(e.target.value)},values.map(([v,name])=>el('option',{value:String(v),text:name})));node.value=String(value);return node;
  };
  const check=(key,value,change,disabled=false)=>el('label',{class:'check'},[el('input',{type:'checkbox',checked:value,disabled,onchange:e=>change(e.target.checked)}),document.createTextNode(t(key))]);
  const inputNum=(key,value,min,max,step,change)=>label(t(key),el('input',{type:'number',min,max,step,value,onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}}));
  let busy=false,error='',compareResult=null,rotationResult=null,baselineMonster=false,filterQuery='';
  const pending=()=>el('p',{class:'notice',text:error||t(busy?'tool.calculating':adapter.available?'tool.resultStale':'tool.corePending')});
  const table=(headers,rows)=>el('div',{class:'analysis-table-wrap'},[el('table',{class:'analysis-table'},[
    el('thead',{},[el('tr',{},headers.map(value=>el('th',{scope:'col'},[typeof value==='string'?document.createTextNode(value):value])))]),
    el('tbody',{},rows)
  ])]);
  const textCell=(text,changed=false)=>el('td',{text,class:changed?'analysis-diff':''});
  const sourceSnapshot=async p=>{
    if(!p)throw Error('No project selected');
    if(adapter.refresh){const current=p===project,id=p.id;await adapter.refresh();p=current?project:workspace.projects.find(candidate=>candidate.id===id);if(!p)throw Error('Project no longer exists');}
    const draft=structuredClone(p.draft);
    const captured=p.nativeId?await adapter.snapshot(p.nativeId):null;
    return {id:p.id,name:p.name,nativeId:captured?.id??null,draft};
  };
  const release=async ids=>{for(const id of ids.filter(Boolean))await adapter.release(id);};
  async function run(operation){
    if(busy)return;
    busy=true;error='';render();
    try{await operation();}
    catch(e){error=e?.message??String(e);}
    finally{busy=false;if(dialog.isConnected)render();}
  }
  const computeComparison=async()=>{const s=session.comparison;const visible=comparisonEntries(s,project.id);normalizeBaseline(s,visible);compareResult=null;if(visible.length)compareResult=await adapter.compare(comparisonRequest(s,visible,baselineMonster));};
  const capture=(p,replace=false)=>run(async()=>{
    const captured=await sourceSnapshot(p);
    const old=replace?session.comparison.entries.find(e=>e.projectId===captured.id)?.nativeId:null;
    captureComparison(session.comparison,captured,{replace});
    if(old)await release([old]);
    await computeComparison();
  });
  const calculateCompare=()=>run(computeComparison);
  const fmt=v=>v===null||v===undefined?'—':typeof v==='number'?v.toLocaleString(undefined,{maximumFractionDigits:3}):String(v);
  const fmtDelta=d=>d?(' ('+(d.absolute>=0?'+':'')+fmt(d.absolute)+(d.relativePercent===null?'':(' / '+fmt(d.relativePercent)+'%'))+')'):'';
  function renderedCompare(result,visible){
    if(!result)return pending();
    const cols=result.columns;
    const header=[t('tool.compareResults'),...visible.map(e=>e.name)];
    const row=(label,values)=>el('tr',{},[el('th',{scope:'row',text:label}),...values.map(v=>textCell(v))]);
    const diagnostics=cols.flatMap(c=>c.error||c.complete===false?[el('p',{class:'notice',text:'#'+c.entryId+': '+(c.error??(t('tool.incomplete')+' · '+(c.diagnostics??[]).join('; ')))})]:[]);
    const usable=validate=>cols.map(c=>c.complete===true?validate(c):'—');
    const rows=['STR','AGI','VIT','INT','DEX','LUK','POW','STA','WIS','SPL','CON','CRT'].map((k,i)=>row(k,usable(c=>fmt(c.stats?.[i])+(c.delta?.stats?.[i]!=null?' ('+c.delta.stats[i]+')':''))));
    for(const k of ['hp','sp','aspd'])rows.push(row(k.toUpperCase(),usable(c=>fmt(c[k])+(k==='aspd'?fmtDelta(c.delta?.aspd):c.delta?.[k]!=null?' ('+c.delta[k]+')':''))));
    const skillCount=Math.max(0,...cols.map(c=>c.complete===true?c.skills?.length??0:0));
    for(let i=0;i<skillCount;i++)rows.push(row(t('tool.skill')+' '+(i+1),usable(c=>{const skill=c.skills?.[i];return skill?('#'+skill.skillId+' Lv.'+skill.level+' · '+fmt(skill.minimum)+' – '+fmt(skill.maximum)+fmtDelta(c.delta?.damage?.[i]?.maximum)):'—';})));
    for(const effect of result.effects){
      const label=effect.label;
      if(filterQuery&&!((label+' '+effect.labelEn).toLowerCase().includes(filterQuery.toLowerCase())))continue;
      if(session.comparison.onlyDiff&&!effect.deltas.some(d=>d&&d.absolute!==0))continue;
      rows.push(row(label,cols.map((c,i)=>{if(c.complete!==true)return '—';const x=effect.values[i];return (x?(x.divisor===1?x.numerator:fmt(Number(x.numerator)/x.divisor)):'—')+fmtDelta(effect.deltas[i]);})));
    }
    return el('div',{},[...diagnostics,table(header,rows)]);
  }
  function renderCompare(){
    const s=session.comparison;
    const visible=comparisonEntries(s,project.id);
    normalizeBaseline(s,visible);
    const entryName=e=>t('projectLabel',{name:e.name})+' · #'+e.id;
    if(!workspace.projects.some(p=>p.id===selectedProject))selectedProject=project.id;
    const controls=el('div',{class:'analysis-controls'},[
      button(t('tool.captureCurrent'),()=>capture(project,true),!adapter.available||busy),
      label(t('tool.sourceProject'),select('tool.sourceProject',workspace.projects.map(p=>[p.id,t('projectLabel',{name:p.name})]),selectedProject,v=>selectedProject=Number(v))),
      button(t('tool.addSnapshot'),()=>capture(workspace.projects.find(p=>p.id===selectedProject)),!adapter.available||busy),
      button(t('tool.addFile'),()=>run(async()=>{const file=await adapter.open();if(!file)return;captureComparison(s,{id:null,name:file.name,nativeId:file.id,draft:file.draft});await computeComparison();}),!adapter.available||busy),
      button(t('tool.removeSelected'),()=>run(async()=>{await release(s.entries.filter(e=>e.selected).map(e=>e.nativeId));removeComparison(s);await computeComparison();}),!s.entries.some(e=>e.selected)),
      button(t('clear'),()=>run(async()=>{await release(s.entries.map(e=>e.nativeId));s.entries=[];s.baseline=null;compareResult=null;}),!s.entries.length)
    ]);
    const filters=el('div',{class:'analysis-controls'},[
      check('tool.showCurrent',s.showCurrent,v=>{s.showCurrent=v;compareResult=null;if(adapter.available)calculateCompare();else render();}),
      check('tool.onlyDiff',s.onlyDiff,v=>{s.onlyDiff=v;render();}),
      check('force',s.force,()=>{},true),
      check('tool.baselineMonster',baselineMonster,v=>{baselineMonster=v;compareResult=null;calculateCompare();},busy),
      el('input',{type:'search',placeholder:t('tool.comparisonQuery'),value:filterQuery,onchange:e=>{filterQuery=e.target.value;render();}}),button(t('tool.calculate'),calculateCompare,!adapter.available||busy||!visible.length),
      label(t('tool.baseline'),select('tool.baseline',visible.map(e=>[e.id,entryName(e)]),s.baseline??'',v=>{s.baseline=Number(v);compareResult=null;if(adapter.available)calculateCompare();else render();},!visible.length))
    ]);
    const snapshots=el('div',{class:'analysis-controls'},s.entries.map(e=>el('label',{class:'check'},[el('input',{type:'checkbox',checked:e.selected,onchange:ev=>{e.selected=ev.target.checked;render();}}),document.createTextNode(entryName(e))])));
    const headers=[t('equipment'),...visible.map(e=>el('button',{type:'button',class:s.baseline===e.id?'analysis-baseline':'',text:entryName(e),'aria-pressed':String(s.baseline===e.id),onclick:()=>{s.baseline=e.id;compareResult=null;if(adapter.available)calculateCompare();else render();}}))];
    const format=p=>!p?'—':[
      '#'+p.itemId,'+'+p.refine,['N','D','C','B','A'][p.grade]??'—',
      ...p.cards.flatMap((id,i)=>id?[t('card')+' '+(i+1)+': #'+id]:[]),
      ...p.enchants.flatMap((id,i)=>id?[t('enchant')+' '+(i+1)+': #'+id]:[])
    ].join(' · ');
    const rows=equipmentRows(visible,catalog.slots,s.baseline,s.onlyDiff).map(row=>el('tr',{},[el('th',{scope:'row',text:t('slot.'+row.id)}),...row.values.map((p,i)=>textCell(format(p),row.differs[i]))]));
    return [controls,filters,snapshots,
      el('details',{open:compareOpen.equipment,ontoggle:e=>compareOpen.equipment=e.target.open},[el('summary',{text:t('tool.equipmentDiff')}),el('p',{class:'muted',text:t('tool.rawDiff')}),rows.length?table(headers,rows):el('p',{class:'empty',text:t('tool.noDiff')})]),
      el('details',{open:compareOpen.results,ontoggle:e=>compareOpen.results=e.target.open},[el('summary',{text:t('tool.compareResults')}),renderedCompare(compareResult,visible)])];
  }
  let selectedProject=project.id;
  const compareOpen={equipment:true,results:true};
  let invalid=false;
  let skillId='',level=1,dragged=null,skillQuery='',skillRows=[],eventPage=0;
  function renderRotation(){
    const s=session.rotation;
    const idInput=el('input',{type:'text',value:skillId,oninput:e=>skillId=e.target.value,'aria-label':t('tool.skillId')});
    const add=()=>{rotationResult=null;try{addRotationCard(s,skillId,level);skillId='';invalid=false;}catch{invalid=true;}render();};
    const controls=el('div',{class:'analysis-controls'},[
      inputNum('tool.duration',s.duration,0.1,600,0.1,v=>{s.duration=v;rotationResult=null;render();}),
      label(t('tool.mode'),select('tool.mode',['priority','fixed','optimal'].map(k=>[k,t('tool.mode.'+k)]),s.mode,v=>{s.mode=v;rotationResult=null;render();})),
      label(t('tool.motionGender'),select('tool.motionGender',[['male',t('tool.male')],['female',t('tool.female')]],s.motionGender,v=>s.motionGender=v,true)),
      button(t('tool.sync'),()=>run(async()=>{const old=s.character?.nativeId;syncRotation(s,await sourceSnapshot(project));if(old)await release([old]);rotationResult=null;}),!adapter.available||busy)
    ]);
    const picker=el('div',{class:'analysis-controls'},[
      label(t('tool.skillId'),idInput),
      inputNum('tool.level',level,1,65535,1,v=>level=v),
      button(t('tool.addSkill'),add),
      button(t('tool.currentSkill'),()=>{skillId=project.draft.attackSkill;level=project.draft.attackLevel??1;add();},!project.draft.attackSkill),
      el('input',{type:'search',placeholder:t('tool.skillSearch'),value:skillQuery,oninput:e=>skillQuery=e.target.value}),button(t('tool.skillSearch'),()=>run(async()=>{const page=await adapter.search({kind:'skill',query:skillQuery,allItems:true,eligibleOnly:false,limit:100});skillRows=page.rows??[];}),!adapter.search||busy),
      button(t('tool.calculate'),()=>run(async()=>{rotationResult=null;eventPage=0;rotationResult=await adapter.rotation(rotationRequest(s));}),!adapter.available||busy||!s.character||!s.cards.length)
    ]);
    const cards=s.cards.map((c,i)=>{
      const card=el('article',{class:'card rotation-card',ondragover:e=>{if(dragged!==null)e.preventDefault();},ondrop:e=>{e.preventDefault();if(dragged!==null){moveRotationCard(s,dragged,c.id);dragged=null;rotationResult=null;render();}}},[
        el('div',{class:'analysis-controls'},[
          el('span',{class:'rotation-grip',draggable:'true',text:'⠿','aria-label':t('tool.drag'),ondragstart:e=>{dragged=c.id;e.dataTransfer.setData('text/plain',String(c.id));e.dataTransfer.effectAllowed='move';},ondragend:()=>dragged=null}),
          el('strong',{text:t('tool.skillCard',{id:c.skillId,level:c.level,entry:c.id})}),
          el('button',{type:'button',text:'↑','aria-label':t('tool.moveUp'),disabled:i===0,onclick:()=>{moveRotationCard(s,c.id,s.cards[i-1].id);rotationResult=null;render();}}),
          el('button',{type:'button',text:'↓','aria-label':t('tool.moveDown'),disabled:i===s.cards.length-1,onclick:()=>{moveRotationCard(s,c.id,s.cards[i+2]?.id??null);rotationResult=null;render();}}),
          button(t('tool.remove'),()=>{removeRotationCard(s,c.id);rotationResult=null;render();})
        ]),
        el('div',{class:'analysis-controls'},[
          inputNum('tool.level',c.level,1,65535,1,v=>{c.level=v;rotationResult=null;render();}),
          // Element catalog belongs to Core; no hard-coded assumptions.
          label(t('tool.element'),select('tool.element',[['',t('tool.auto')],...['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'].map((key,i)=>[i,t('target.'+key)])],c.element??'',v=>{c.element=v===''?null:Number(v);rotationResult=null;render();})),
          label(t('tool.autocast'),select('tool.autocast',[['',t('tool.none')],...autoTargets(s,c).map(x=>[x.id,t('tool.skillCard',{id:x.skillId,level:x.level,entry:x.id})])],c.autoTarget??'',v=>{setAutoTarget(s,c.id,v===''?null:Number(v));rotationResult=null;render();},c.autoOnly)),
          check('tool.autoOnly',c.autoOnly,v=>{c.autoOnly=v;rotationResult=null;render();}),
          check('tool.showMotion',c.showMotion,v=>{c.showMotion=v;rotationResult=null;render();})
        ]),
        ...(c.showMotion?[inputNum('tool.motion',c.motion??'',0,30,0.001,v=>{c.motion=v;rotationResult=null;render();}),button(t('tool.motionDefault'),()=>{c.motion=null;rotationResult=null;render();},true)]:[])
      ]);return card;
    });
    const headers=['tool.skill','tool.active','tool.autocast','hits','singleDamage','totalDamage','tool.share','tool.minDamage'].map(t);
    const eventHeaders=['tool.index','tool.skill','tool.trigger','tool.start','tool.finish','tool.globalEnd','tool.cooldownEnd','tool.aspdEnd','tool.aspdInterval','tool.motion'].map(t);
    return [el('p',{class:'muted',text:t('tool.rotationInfo')}),controls,
      el('p',{class:'notice',text:s.character?t('tool.synced',{name:project.name}):t('tool.unsynced')}),
      el('div',{class:'analysis-split'},[
        el('section',{},[el('h3',{text:t('tool.cards')}),picker,...skillRows.map(row=>button(row.name+' (#'+row.id+')',()=>{skillId=row.id;level=row.level??1;add();})),...(invalid?[el('p',{role:'alert',text:t('tool.invalidSkill')})]:[]),...cards]),
        el('section',{},[el('h3',{text:t('tool.rotationResult')}),...(rotationResult?[el('p',{text:t('tool.total')+': '+fmt(rotationResult.totalDamage)+' · '+t('tool.minDamage')+': '+fmt(rotationResult.minTotalDamage)+' · '+t('tool.dps')+': '+fmt(rotationResult.dps)}),table(headers,rotationResult.bySkill.map(x=>el('tr',{},[textCell('#'+x.skillId+' Lv.'+x.level),textCell(fmt(x.manualCount)),textCell(fmt(x.autoCount)),textCell(fmt(x.count)),textCell(fmt(x.damagePerCast)),textCell(fmt(x.totalDamage)),textCell(fmt(x.sharePercent)+'%'),textCell(fmt(x.minTotalDamage))])))]:[pending()]),el('p',{class:'muted',text:t('tool.optimalNote')})])
      ]),
      el('h3',{text:t('tool.timeline')}),...(rotationResult?[el('div',{class:'rotation-timeline'},rotationResult.events.slice(eventPage*250,(eventPage+1)*250).map(x=>{const bar=el('div',{class:'rotation-event',text:'#'+x.skillId,title:'#'+x.skillId+' '+fmt(x.startMs/1000)+'s'});bar.style.marginLeft=(x.startMs/rotationResult.durationMs*100)+'%';bar.style.width=Math.max(0.3,(x.castEndMs-x.startMs)/rotationResult.durationMs*100)+'%';return bar;}))]:[pending()]),
      el('h3',{text:t('tool.events')}),...(rotationResult?[el('div',{class:'analysis-controls'},[button('←',()=>{eventPage--;render();},eventPage===0),el('span',{text:((eventPage*250)+1)+'–'+Math.min((eventPage+1)*250,rotationResult.events.length)+' / '+rotationResult.events.length}),button('→',()=>{eventPage++;render();},(eventPage+1)*250>=rotationResult.events.length)])]:[]),table(eventHeaders,(rotationResult?.events??[]).slice(eventPage*250,(eventPage+1)*250).map((x,i)=>el('tr',{},[textCell(eventPage*250+i+1),textCell('#'+x.skillId+' Lv.'+x.level),textCell(x.triggeredBy?t('tool.autoTrigger')+' #'+x.triggeredBy:t('tool.manual')),...[x.startMs,x.castEndMs,x.gcdEndMs,x.cooldownEndMs,x.aspdEndMs,rotationResult.aspdMs,x.motionMs].map(v=>textCell(v==null?'—':fmt(v/1000)))])))];
  }
  function render(){body.replaceChildren(...(kind==='tool.compare'?renderCompare():renderRotation()));body.inert=busy;head.inert=busy;}
  render();surface.show();if(kind==='tool.compare'&&adapter.available){if(session.comparison.entries.length)calculateCompare();else if(typeof project.name==='string'&&project.nativeId)capture(project,true);}
}
