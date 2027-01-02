import {comparisonScalar,comparisonRange,numericDelta,signedScalar,exactEffect,hasExactDifference,pairedSkillDelta,unpairedSkill,UNKNOWN} from '../presentation/comparison-result.js';
import {differenceParts} from '../presentation/signed-difference.js';
import {comparisonDetails} from './comparison-details.js';
import {openRotationTool} from './rotation-tool.js';
import {toolSurface} from './tool-surface.js';
import {catalog} from '../presentation/catalog.js';
import {captureComparison,comparisonEntries,normalizeBaseline,removeComparison,equipmentRows,unavailableAnalysisAdapter,comparisonRequest} from '../state/analysis-drafts.js';

export function openAnalysisTool(kind,workspace,project,session,{element:el,t,button,adapter=unavailableAnalysisAdapter,hostContainer=null,onClose=null}){
  if(kind==='tool.rotation')return openRotationTool(workspace,project,session,{element:el,t,button,adapter,hostContainer,onClose});
  const surface=toolSurface(el,{hostContainer,onClose,label:t(kind)});
  const dialog=surface.node;
  const close=()=>surface.close();
  const head=hostContainer?null:el('header',{class:'analysis-head'},[el('h2',{text:t(kind)}),button(t('tool.close'),close)]);
  const body=el('div',{class:'analysis-body'});
  dialog.append(...(head?[head]:[]),body);surface.mount();
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  const label=(text,control)=>el('label',{class:'field compare-inline-field'},[el('span',{text}),control]);
  const select=(key,values,value,onChange,disabled=false)=>{
    const node=el('select',{'aria-label':t(key),disabled,onchange:e=>onChange(e.target.value)},values.map(([v,name])=>el('option',{value:String(v),text:name})));node.value=String(value);const setTitle=()=>{node.title=node.selectedOptions[0]?.textContent??'';};setTitle();node.addEventListener('change',setTitle);return node;
  };
  const check=(key,value,change,disabled=false)=>el('label',{class:'check'},[el('input',{type:'checkbox',checked:value,disabled,onchange:e=>change(e.target.checked)}),document.createTextNode(t(key))]);
  const inputNum=(key,value,min,max,step,change)=>label(t(key),el('input',{type:'number',min,max,step,value,onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}}));
  let busy=false,error='',compareResult=null,baselineMonster=false,filterQuery='';
  const pending=()=>el('p',{class:'notice',text:error||t(busy?'tool.calculating':adapter.available?'tool.resultStale':'tool.corePending')});
  const table=(headers,rows)=>el('div',{class:'analysis-table-wrap'},[el('table',{class:'analysis-table'},[
    el('thead',{},[el('tr',{},headers.map(value=>el('th',{scope:'col'},[typeof value==='string'?document.createTextNode(value):value])))]),
    el('tbody',{},rows)
  ])]);
  const textCell=(text,changed=false)=>typeof text==='string'?el('td',{text,class:changed?'analysis-diff':''}):el('td',{class:changed?'analysis-diff':''},[text]);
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
  const fmt=comparisonScalar;
  const appendDeltaText=(value,delta)=>delta==null?value:el('span',{},[el('span',{text:value+' ('}),...differenceParts(el,delta),el('span',{text:')'})]);
  const appendDelta=(value,delta)=>appendDeltaText(value,delta==null?null:signedScalar(delta));
  function issueText(issue){
    const loc=issue.location??{};
    const context=[loc.field,loc.slot==null?null:t('slot.'+loc.slot),loc.item_id?'#'+loc.item_id:null,loc.skill_id?'#'+loc.skill_id:null].filter(Boolean).join(' · ');
    return [issue.code,context,issue.message].filter(Boolean).join(' | ');
  }
  function renderedCompare(result,visible){
    if(!result)return pending();
    const cols=result.columns;
    const header=[t('tool.compareResults'),...visible.map(e=>e.name)];
    const row=(label,values)=>el('tr',{},[el('th',{scope:'row',text:label}),...values.map(v=>textCell(v))]);
    const diagnostics=cols.flatMap(c=>c.error||c.complete===false?[el('details',{class:'notice compare-diagnostic'},[el('summary',{text:'#'+c.entryId+': '+t('tool.incomplete')+' · '+t('log.details')}),el('pre',{text:c.blockingIssues?.length?c.blockingIssues.map(issueText).join('\n'):c.error??(c.blockingDiagnostics??[]).join('\n')})])]:[]);
    const usable=validate=>cols.map(c=>c.complete===true?validate(c):UNKNOWN);
    const rows=['STR','AGI','VIT','INT','DEX','LUK','POW','STA','WIS','SPL','CON','CRT'].map((k,i)=>row(k,usable(c=>appendDelta(fmt(c.stats?.[i]),c.delta?.stats?.[i]))));
    for(const k of ['hp','sp','aspd'])rows.push(row(k.toUpperCase(),usable(c=>k==='aspd'?appendDeltaText(fmt(c[k]),c.delta?.aspd?numericDelta(c.delta.aspd,t):null):appendDelta(fmt(c[k]),c.delta?.[k]))));
    const skillCount=Math.max(0,...cols.map(c=>c.complete===true?c.skills?.length??0:0));
    for(let i=0;i<skillCount;i++)rows.push(row(t('tool.skill')+' '+(i+1),usable(c=>{
      const skill=c.skills?.[i],pair=pairedSkillDelta(c,i),unpaired=unpairedSkill(c,i);
      if(!skill)return unpaired?UNKNOWN+' · '+t('compare.unpaired'):UNKNOWN;
      const total='#'+skill.skillId+' Lv.'+skill.level+' · '+comparisonRange(skill);
      if(unpaired)return total+' · '+t('compare.unpaired');
      return pair?appendDeltaText(total,t('compare.min')+': '+numericDelta(pair.minimum,t)+'; '+t('compare.max')+': '+numericDelta(pair.maximum,t)):total;
    })));
    for(const effect of result.effects){
      const label=effect.label;
      if(filterQuery&&!((label+' '+effect.labelEn).toLowerCase().includes(filterQuery.toLowerCase())))continue;
      if(session.comparison.onlyDiff&&!effect.exactDeltas?.some(hasExactDifference))continue;
      rows.push(row(label,cols.map((c,i)=>{
        if(c.complete!==true)return UNKNOWN;
        const current=exactEffect(effect.values?.[i],effect.unit,t),difference=effect.exactDeltas?.[i];
        return appendDeltaText(current,difference?exactEffect(difference,effect.unit,t,true):null);
      })));
    }
    const details=cols.flatMap((c,i)=>{
      const node=c.complete===true?comparisonDetails(c,visible[i]?.name??'#'+c.entryId,{el,t,table,textCell}):null;
      return node?[node]:[];
    });
    return el('div',{},[...diagnostics,table(header,rows),...details]);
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
    const snapshots=el('div',{class:'analysis-controls compare-snapshots'},s.entries.map(e=>el('div',{class:'compare-snapshot'},[el('span',{text:entryName(e),title:entryName(e)}),el('button',{type:'button',class:'close',text:'×','aria-label':t('closeProjectLabel',{name:entryName(e)}),onclick:()=>run(async()=>{await release([e.nativeId]);removeComparison(s,e.id);await computeComparison();})})])));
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
  function render(){body.replaceChildren(...renderCompare());body.inert=busy;if(head)head.inert=busy;}
  render();surface.show();if(kind==='tool.compare'&&adapter.available){if(session.comparison.entries.length)calculateCompare();else if(typeof project.name==='string'&&project.nativeId)capture(project,true);}
}
