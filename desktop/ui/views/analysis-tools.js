import {catalog} from '../presentation/catalog.js';
import {captureComparison,comparisonEntries,normalizeBaseline,removeComparison,equipmentRows,syncRotation,addRotationCard,moveRotationCard,removeRotationCard,autoTargets,setAutoTarget,unavailableAnalysisAdapter} from '../state/analysis-drafts.js';

export function openAnalysisTool(kind,workspace,project,session,{element:el,t,button,adapter=unavailableAnalysisAdapter}){
  // A single modal matches the old independent tool workspace without assuming native Tauri windows.
  const dialog=el('dialog',{class:'analysis-dialog','aria-label':t(kind)});
  const close=()=>dialog.close();
  const head=el('header',{class:'analysis-head'},[el('h2',{text:t(kind)}),button(t('tool.close'),close)]);
  const body=el('div',{class:'analysis-body'});
  dialog.append(head,body);document.body.append(dialog);
  dialog.addEventListener('close',()=>dialog.remove(),{once:true});
  const label=(text,control)=>el('label',{class:'field'},[el('span',{text}),control]);
  const select=(key,values,value,onChange,disabled=false)=>{
    const node=el('select',{'aria-label':t(key),disabled,onchange:e=>onChange(e.target.value)},values.map(([v,name])=>el('option',{value:String(v),text:name})));node.value=String(value);return node;
  };
  const check=(key,value,change,disabled=false)=>el('label',{class:'check'},[el('input',{type:'checkbox',checked:value,disabled,onchange:e=>change(e.target.checked)}),document.createTextNode(t(key))]);
  const inputNum=(key,value,min,max,step,change)=>label(t(key),el('input',{type:'number',min,max,step,value,onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}}));
  const pending=()=>el('p',{class:'notice',text:t(adapter.available?'tool.adapterPending':'tool.corePending')});
  const table=(headers,rows)=>el('div',{class:'analysis-table-wrap'},[el('table',{class:'analysis-table'},[
    el('thead',{},[el('tr',{},headers.map(value=>el('th',{scope:'col'},[typeof value==='string'?document.createTextNode(value):value])))]),
    el('tbody',{},rows)
  ])]);
  const textCell=(text,changed=false)=>el('td',{text,class:changed?'analysis-diff':''});
  function renderCompare(){
    const s=session.comparison;
    const visible=comparisonEntries(s,project.id);
    normalizeBaseline(s,visible);
    const entryName=e=>t('projectLabel',{name:e.name})+' · #'+e.id;
    if(!workspace.projects.some(p=>p.id===selectedProject))selectedProject=project.id;
    const controls=el('div',{class:'analysis-controls'},[
      button(t('tool.captureCurrent'),()=>{captureComparison(s,project,{replace:true});render();}),
      label(t('tool.sourceProject'),select('tool.sourceProject',workspace.projects.map(p=>[p.id,t('projectLabel',{name:p.name})]),selectedProject,v=>selectedProject=Number(v))),
      button(t('tool.addSnapshot'),()=>{captureComparison(s,workspace.projects.find(p=>p.id===selectedProject));render();}),
      button(t('tool.addFile'),()=>{},true),
      button(t('tool.removeSelected'),()=>{removeComparison(s);render();},!s.entries.some(e=>e.selected)),
      button(t('clear'),()=>{s.entries=[];s.baseline=null;render();},!s.entries.length)
    ]);
    const filters=el('div',{class:'analysis-controls'},[
      check('tool.showCurrent',s.showCurrent,v=>{s.showCurrent=v;render();}),
      check('tool.onlyDiff',s.onlyDiff,v=>{s.onlyDiff=v;render();}),
      check('force',s.force,v=>s.force=v),
      check('tool.baselineMonster',false,()=>{},true),
      button(t('tool.filterResults'),()=>{},true),
      label(t('tool.baseline'),select('tool.baseline',visible.map(e=>[e.id,entryName(e)]),s.baseline??'',v=>{s.baseline=Number(v);render();},!visible.length))
    ]);
    const snapshots=el('div',{class:'analysis-controls'},s.entries.map(e=>el('label',{class:'check'},[el('input',{type:'checkbox',checked:e.selected,onchange:ev=>{e.selected=ev.target.checked;render();}}),document.createTextNode(entryName(e))])));
    const headers=[t('equipment'),...visible.map(e=>el('button',{type:'button',class:s.baseline===e.id?'analysis-baseline':'',text:entryName(e),'aria-pressed':String(s.baseline===e.id),onclick:()=>{s.baseline=e.id;render();}}))];
    const format=p=>!p?'—':[
      '#'+p.itemId,'+'+p.refine,['N','D','C','B','A'][p.grade]??'—',
      ...p.cards.flatMap((id,i)=>id?[t('card')+' '+(i+1)+': #'+id]:[]),
      ...p.enchants.flatMap((id,i)=>id?[t('enchant')+' '+(i+1)+': #'+id]:[])
    ].join(' · ');
    const rows=equipmentRows(visible,catalog.slots,s.baseline,s.onlyDiff).map(row=>el('tr',{},[el('th',{scope:'row',text:t('slot.'+row.id)}),...row.values.map((p,i)=>textCell(format(p),row.differs[i]))]));
    return [controls,filters,snapshots,
      el('details',{open:compareOpen.equipment,ontoggle:e=>compareOpen.equipment=e.target.open},[el('summary',{text:t('tool.equipmentDiff')}),el('p',{class:'muted',text:t('tool.rawDiff')}),rows.length?table(headers,rows):el('p',{class:'empty',text:t('tool.noDiff')})]),
      el('details',{open:compareOpen.results,ontoggle:e=>compareOpen.results=e.target.open},[el('summary',{text:t('tool.compareResults')}),pending()])];
  }
  let selectedProject=project.id;
  const compareOpen={equipment:true,results:true};
  let invalid=false;
  let skillId='',level=1,dragged=null;
  function renderRotation(){
    const s=session.rotation;
    const idInput=el('input',{type:'text',inputmode:'numeric',value:skillId,oninput:e=>skillId=e.target.value,'aria-label':t('tool.skillId')});
    const add=()=>{try{addRotationCard(s,skillId,level);skillId='';invalid=false;}catch{invalid=true;}render();};
    const controls=el('div',{class:'analysis-controls'},[
      inputNum('tool.duration',s.duration,0.1,600,0.1,v=>s.duration=v),
      label(t('tool.mode'),select('tool.mode',['priority','fixed','optimal'].map(k=>[k,t('tool.mode.'+k)]),s.mode,v=>s.mode=v)),
      label(t('tool.motionGender'),select('tool.motionGender',[['male',t('tool.male')],['female',t('tool.female')]],s.motionGender,v=>s.motionGender=v)),
      button(t('tool.sync'),()=>{syncRotation(s,project);render();})
    ]);
    const picker=el('div',{class:'analysis-controls'},[
      label(t('tool.skillId'),idInput),
      inputNum('tool.level',level,1,65535,1,v=>level=v),
      button(t('tool.addSkill'),add),
      button(t('tool.currentSkill'),()=>{},true),
      el('input',{type:'search',placeholder:t('tool.skillSearch'),disabled:true})
    ]);
    const cards=s.cards.map((c,i)=>{
      const card=el('article',{class:'card rotation-card',ondragover:e=>{if(dragged!==null)e.preventDefault();},ondrop:e=>{e.preventDefault();if(dragged!==null){moveRotationCard(s,dragged,c.id);dragged=null;render();}}},[
        el('div',{class:'analysis-controls'},[
          el('span',{class:'rotation-grip',draggable:'true',text:'⠿','aria-label':t('tool.drag'),ondragstart:e=>{dragged=c.id;e.dataTransfer.setData('text/plain',String(c.id));e.dataTransfer.effectAllowed='move';},ondragend:()=>dragged=null}),
          el('strong',{text:t('tool.skillCard',{id:c.skillId,level:c.level,entry:c.id})}),
          el('button',{type:'button',text:'↑','aria-label':t('tool.moveUp'),disabled:i===0,onclick:()=>{moveRotationCard(s,c.id,s.cards[i-1].id);render();}}),
          el('button',{type:'button',text:'↓','aria-label':t('tool.moveDown'),disabled:i===s.cards.length-1,onclick:()=>{moveRotationCard(s,c.id,s.cards[i+2]?.id??null);render();}}),
          button(t('tool.remove'),()=>{removeRotationCard(s,c.id);render();})
        ]),
        el('div',{class:'analysis-controls'},[
          inputNum('tool.level',c.level,1,65535,1,v=>{c.level=v;render();}),
          // Element catalog belongs to Core; no hard-coded assumptions.
          label(t('tool.element'),select('tool.element',[['',t('tool.auto')]],'',()=>{},true)),
          label(t('tool.autocast'),select('tool.autocast',[['',t('tool.none')],...autoTargets(s,c).map(x=>[x.id,t('tool.skillCard',{id:x.skillId,level:x.level,entry:x.id})])],c.autoTarget??'',v=>{setAutoTarget(s,c.id,v===''?null:Number(v));render();},c.autoOnly)),
          check('tool.autoOnly',c.autoOnly,v=>{c.autoOnly=v;render();}),
          check('tool.showMotion',c.showMotion,v=>{c.showMotion=v;render();})
        ]),
        ...(c.showMotion?[inputNum('tool.motion',c.motion??'',0,30,0.001,v=>c.motion=v),button(t('tool.motionDefault'),()=>{c.motion=null;render();})]:[])
      ]);return card;
    });
    const headers=['tool.skill','tool.active','tool.autocast','hits','singleDamage','totalDamage','tool.share','tool.minDamage'].map(t);
    const eventHeaders=['tool.index','tool.skill','tool.trigger','tool.start','tool.finish','tool.globalEnd','tool.cooldownEnd','tool.aspdEnd','tool.aspdInterval','tool.motion'].map(t);
    return [el('p',{class:'muted',text:t('tool.rotationInfo')}),controls,
      el('p',{class:'notice',text:s.character?t('tool.synced',{name:project.name}):t('tool.unsynced')}),
      el('div',{class:'analysis-split'},[
        el('section',{},[el('h3',{text:t('tool.cards')}),picker,...(invalid?[el('p',{role:'alert',text:t('tool.invalidSkill')})]:[]),...cards]),
        el('section',{},[el('h3',{text:t('tool.rotationResult')}),pending(),table(headers,[]),el('p',{class:'muted',text:t('tool.optimalNote')})])
      ]),
      el('h3',{text:t('tool.timeline')}),el('p',{class:'empty',text:t('tool.corePending')}),
      el('h3',{text:t('tool.events')}),table(eventHeaders,[])];
  }
  function render(){body.replaceChildren(...(kind==='tool.compare'?renderCompare():renderRotation()));}
  render();dialog.showModal();
}
