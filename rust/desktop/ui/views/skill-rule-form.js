import {RULE_ELEMENTS,RULE_RACES,RULE_WEAPONS,skillRuleFormValues,skillRuleFromForm} from '../state/skill-rule-form.js';

// Preserve the original CSV editor's filling order and controls, with typed
// IDs and the official SkillRuleSpec as the only save contract.
export function skillRuleForm({el,t,spec,rows,onDirty,triggerListId=null}){
 const initial=skillRuleFormValues(spec),values=structuredClone(initial);
 const label=k=>t('skillForm.'+k);
 const set=(k,v)=>{values[k]=v;onDirty();};
 const pending=[];
 const wrap=(k,control,help=null)=>el('div',{class:'skill-form-field'},[
  el('label',{text:label(k),title:help?label(help):label(k)}),el('div',{class:'skill-form-value'},[control])
 ]);
 const textField=(k,{formula=false,help=null,number=false,min=null,max=null,step=null,change=null,value=values[k]}={})=>{
  const input=el(formula?'textarea':'input',{...(formula?{rows:1,spellcheck:'false'}:{type:number?'number':'text',min,max,step,spellcheck:'false'}),'aria-label':label(k),title:help?label(help):label(k),oninput:e=>{set(k,e.target.value);change?.();}});
  input.value=value;return {input,field:wrap(k,input,help)};
 };
 const select=(k,options,onChange=null)=>{
  const input=el('select',{'aria-label':label(k),onchange:e=>{const old=values[k];set(k,e.target.value);onChange?.(e.target.value,old);}},options.map(([v,n])=>el('option',{value:String(v),text:n})));
  input.value=values[k];return {input,field:wrap(k,input)};
 };
 const flagInput=k=>el('input',{type:'checkbox',checked:values[k],'aria-label':label(k),onchange:e=>set(k,e.target.checked)});
 const flag=k=>wrap(k,flagInput(k));
 const elements=RULE_ELEMENTS.map((name,id)=>[id,t('target.'+name)]);

 function idPicker(k,options,searchable=false){
  const names=new Map(options.map(([id,name])=>[Number(id),name]));
  const chips=el('div',{class:'skill-form-chips','aria-label':label(k)}),status=el('small',{class:'skill-form-validation','aria-live':'polite'});
  const render=()=>{chips.replaceChildren(...values[k].map((id,index)=>el('span',{class:'skill-form-chip'},[
    el('span',{text:(names.get(id)??'#'+id)+(searchable&&names.has(id)?' #'+id:'')}),
    el('button',{type:'button',text:'×','aria-label':label('removeId')+' '+(names.get(id)??id),onclick:()=>{set(k,values[k].filter((_,i)=>i!==index));render();}})
  ])));};
  let input,choices=null;
  if(searchable){
   const listId=triggerListId??'skill-rule-trigger-ids';
   if(!triggerListId)choices=el('datalist',{id:listId},options.map(([id,name])=>el('option',{value:String(id),label:name,text:name})));
   input=el('input',{type:'text',list:listId,'aria-label':label(k),placeholder:label('skillIdSearch')});
  }else{
   input=el('select',{'aria-label':label(k)},[el('option',{value:'',text:''}),...options.map(([id,name])=>el('option',{value:String(id),text:name}))]);
  }
  function add(){
   const raw=input.value.trim();if(!raw)return true;
   const exact=options.filter(([,name])=>name===raw);
   const ids=exact.length===1&&searchable?[exact[0][0]]:raw.split(/[,|;/\s]+/).map(part=>/^\d+$/.test(part)?Number(part):NaN);
   if(ids.some(id=>!Number.isInteger(id)||id<0||id>4294967295)){status.textContent=label('invalidId');return false;}
   const next=[...new Set([...values[k],...ids])];
   if(next.length!==values[k].length)set(k,next);
   input.value='';status.textContent='';render();return true;
  }
  if(searchable){input.addEventListener('input',onDirty);pending.push(()=>{if(!add())throw Error(k);});}
  else pending.push(()=>{if(!add())throw Error(k);});
  input.addEventListener('keydown',e=>{if(e.key==='Enter'){e.preventDefault();add();}});
  render();
  return wrap(k,el('div',{class:'skill-form-id-list'},[el('div',{class:'skill-form-picker'},[input,...(choices?[choices]:[]),el('button',{type:'button',text:'＋',title:label('addId'),'aria-label':label('addId')+' '+label(k),onclick:add})]),status,chips]));
 }
 const officialRows=rows.filter(r=>/^\d+$/.test(r.id)).map(r=>[Number(r.id),r.name]);
 const ignoreProjectile=el('label',{class:'skill-form-check'},[flagInput('ignore_projectile_element'),el('span',{text:label('ignore_projectile_element')})]);
 const useProjectile=el('label',{class:'skill-form-check'},[flagInput('magic_projectile_element'),el('span',{text:label('magic_projectile_element')})]);
 function projectileVisibility(){const magic=values.kind==='magic';ignoreProjectile.hidden=magic;useProjectile.hidden=!magic;}
 const kind=select('kind',['physical','magic','d_b','shield'].map(k=>[k,label('kind.'+k)]),projectileVisibility);
 const element=select('element',elements);
 projectileVisibility();

 // The legacy form keeps combo controls visible even when not configured.
 // An entirely blank combo stays absent; changing a combo field activates it.
 const comboKeys=['combo_formula','combo_hits','combo_element','combo_special'];
 if(!spec.combo)values.combo_hits='';
 function updateCombo(){values.combo_enabled=comboKeys.some(k=>values[k].trim()!=='');}
 const comboFormula=textField('combo_formula',{formula:true,change:updateCombo});
 const comboElement=select('combo_element',[['',label('inheritElement')],...elements],updateCombo);
 const comboHits=textField('combo_hits',{help:'hitsHelp',change:updateCombo});
 const comboSpecial=textField('combo_special',{formula:true,change:updateCombo});

 // Display the familiar +800 / *1 syntax. Convert only presentation syntax;
 // Core remains responsible for validation and damage calculations.
 const roundStart=el('input',{type:'text',spellcheck:'false','aria-label':label('round_initial'),title:label('roundInitialHelp'),oninput:onDirty});
 const roundStep=el('input',{type:'text',spellcheck:'false','aria-label':label('round_step'),title:label('roundStepHelp'),oninput:onDirty});
 const startRaw=values.round_mode==='none'?'':(values.round_mode==='multiply'?'*':Number(values.round_initial)<0?'':'+')+values.round_initial;
 const stepRaw=values.round_mode==='none'?'':(Number(values.round_step)<0?'':'+')+values.round_step;
 roundStart.value=startRaw;roundStep.value=stepRaw;
 function readRound(){
  if(roundStart.value===startRaw&&roundStep.value===stepRaw){
   for(const k of ['round_mode','round_initial','round_step'])values[k]=initial[k];
   return;
  }
  const start=roundStart.value.trim(),step=roundStep.value.trim();
  if(!start&&!step){values.round_mode='none';return;}
  if(!/^\*?[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(start))throw Error('round_initial');
  if(step&&!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)$/.test(step))throw Error('round_step');
  values.round_mode=start.startsWith('*')?'multiply':'add';
  values.round_initial=start.startsWith('*')?start.slice(1):start;
  values.round_step=step||'0';
 }
 const fields=[
  kind.field,flag('ranged'),flag('delayed_ranged'),flag('skill_cannon'),
  idPicker('special_ranged_weapons',RULE_WEAPONS.map(id=>[id,label('weapon.'+id)])),
  textField('max_level',{number:true,min:1,max:65535,step:1}).field,
  textField('formula',{formula:true,help:'formulaHelp'}).field,
  wrap('element',el('div',{class:'skill-form-element'},[element.input,ignoreProjectile,useProjectile])),
  textField('hits',{help:'hitsHelp'}).field,
  textField('critical_formula',{formula:true,help:'criticalHelp'}).field,
  comboFormula.field,comboElement.field,comboHits.field,
  idPicker('special_races',RULE_RACES.map((name,id)=>[id,t('target.'+name)])),
  idPicker('special_buffs',officialRows,true),
  textField('special_formula',{formula:true,help:'specialHelp'}).field,comboSpecial.field,
  textField('special_critical',{number:true,step:'any',help:'criticalHelp'}).field,
  textField('special_atk_formula',{formula:true,help:'specialAtkHelp'}).field,
  flag('half_bypass_def'),flag('half_bypass_res'),
  textField('decay_hits',{number:true,min:0,max:4294967295,step:1,help:'decayHelp'}).field,
  wrap('round_initial',roundStart,'roundInitialHelp'),wrap('round_step',roundStep,'roundStepHelp')
 ];
 return {node:el('div',{class:'skill-rule-fields'},fields),read(){try{
  for(const flush of pending)flush();readRound();
  const normalized={...values};
  if(normalized.combo_enabled&&!normalized.combo_hits.trim())normalized.combo_hits='1';
  return skillRuleFromForm(spec,normalized);
 }catch(error){throw Error(label('badValue')+': '+label(error.message));}}};
}
