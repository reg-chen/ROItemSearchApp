import {RULE_FLAGS,RULE_ELEMENTS,RULE_RACES,RULE_WEAPONS,skillRuleFormValues,skillRuleFromForm} from '../state/skill-rule-form.js';

// All edits use the existing SkillRuleSpec wire contract. Inputs never execute formulas.
export function skillRuleForm({el,t,spec,rows,onDirty,triggerListId=null}){
 const initial=skillRuleFormValues(spec),values=structuredClone(initial);
 const key=k=>'skillForm.'+k,label=k=>t(key(k));
 const set=(k,v)=>{values[k]=v;onDirty();};
 const pending=[];
 const wrap=(k,control,help=null,wide=false)=>el('label',{class:'skill-form-field'+(wide?' wide':'')},[el('span',{text:label(k)}),control,...(help?[el('small',{text:label(help)})]:[])]);
 const textField=(k,{formula=false,help=null,number=false,min=null,max=null,step=null}={})=>{
  const input=el(formula?'textarea':'input',{...(formula?{rows:2,spellcheck:'false'}:{type:number?'number':'text',min,max,step,spellcheck:'false'}),'aria-label':label(k),oninput:e=>set(k,e.target.value)});
  input.value=values[k];return wrap(k,input,help,formula);
 };
 const select=(k,options,onChange=null)=>{
  const input=el('select',{'aria-label':label(k),onchange:e=>{const old=values[k];set(k,e.target.value);onChange?.(e.target.value,old);}},options.map(([v,n])=>el('option',{value:String(v),text:n})));
  input.value=values[k];return {input,field:wrap(k,input)};
 };
 const check=k=>el('label',{class:'skill-form-check'},[el('input',{type:'checkbox',checked:values[k],onchange:e=>set(k,e.target.checked)}),el('span',{text:label(k)})]);
 const elements=RULE_ELEMENTS.map((name,id)=>[id,t('target.'+name)]);
 const group=(name,children,{advanced=false,open=false}={})=>advanced
  ?el('details',{class:'skill-form-group',open},[el('summary',{text:label(name)}),el('div',{class:'skill-form-grid'},children)])
  :el('section',{class:'skill-form-group'},[el('h3',{text:label(name)}),el('div',{class:'skill-form-grid'},children)]);

 function idPicker(k,options,searchable=false){
  const names=new Map(options.map(([id,name])=>[Number(id),name]));
  const chips=el('div',{class:'skill-form-chips','aria-label':label(k)}),status=el('small',{class:'skill-form-validation','aria-live':'polite'});
  const render=()=>{chips.replaceChildren(...values[k].map((id,index)=>el('span',{class:'skill-form-chip'},[
   el('span',{text:(names.get(id)??'#'+id)+(names.has(id)?' #'+id:'')}),
   el('button',{type:'button',text:'×','aria-label':label('removeId')+' '+(names.get(id)??id),onclick:()=>{set(k,values[k].filter((_,i)=>i!==index));render();}})
  ])));};
  let input,choices=null;
  if(searchable){
   const listId=triggerListId??'skill-rule-trigger-ids';
   if(!triggerListId)choices=el('datalist',{id:listId},options.map(([id,name])=>el('option',{value:String(id),label:name,text:name})));
   input=el('input',{type:'text',inputmode:'numeric',list:listId,'aria-label':label(k),placeholder:label('skillIdSearch')});
  }else{
   input=el('select',{'aria-label':label(k)},[el('option',{value:'',text:label('chooseId')}),...options.map(([id,name])=>el('option',{value:String(id),text:name}))]);
  }
  const add=()=>{const raw=input.value.trim();if(!raw)return true;const exact=options.filter(([,name])=>name===raw);const id=/^\d+$/.test(raw)?Number(raw):searchable&&exact.length===1?exact[0][0]:NaN;if(!Number.isInteger(id)||id<0||id>4294967295){status.textContent=label('invalidId');return false;}if(!values[k].includes(id))set(k,[...values[k],id]);input.value='';status.textContent='';render();return true;};
  if(searchable){input.addEventListener('input',onDirty);pending.push(()=>{if(!add())throw Error(k);});}
  input.addEventListener('keydown',e=>{if(e.key==='Enter'){e.preventDefault();add();}});
  if(!searchable)input.addEventListener('change',()=>{if(input.value!=='')add();});
  render();
  return el('div',{class:'skill-form-field wide'},[el('span',{text:label(k)}),el('div',{class:'skill-form-picker'},[input,...(choices?[choices]:[]),...(searchable?[el('button',{type:'button',text:label('addId'),onclick:add})]:[])]),status,chips]);
 }
 const officialRows=rows.filter(r=>/^\d+$/.test(r.id)).map(r=>[Number(r.id),r.name]);
 const main=group('basic',[
  select('kind',['physical','magic','d_b','shield'].map(k=>[k,label('kind.'+k)])).field,
  textField('max_level',{number:true,min:1,max:65535,step:1}),
  select('element',elements).field,
  textField('hits',{help:'hitsHelp'}),
  textField('formula',{formula:true,help:'formulaHelp'}),
 ]);
 const advanced=group('advanced',[
  el('div',{class:'skill-form-flags wide'},RULE_FLAGS.map(check)),
  idPicker('special_ranged_weapons',RULE_WEAPONS.map(id=>[id,label('weapon.'+id)])),
  textField('critical_formula',{formula:true,help:'criticalHelp'}),
  textField('special_atk_formula',{formula:true,help:'specialAtkHelp'}),
 ],{advanced:true,open:RULE_FLAGS.some(k=>values[k])||values.special_ranged_weapons.length>0||!!values.critical_formula||!!values.special_atk_formula});
 const special=group('special',[
  idPicker('special_races',RULE_RACES.map((name,id)=>[id,t('target.'+name)])),
  idPicker('special_buffs',officialRows,true),
  textField('special_formula',{formula:true,help:'specialHelp'}),
  textField('special_critical',{number:true,step:'any',help:'criticalHelp'}),
 ],{advanced:true,open:!!values.special_formula||values.special_races.length>0||values.special_buffs.length>0||values.special_critical!==''});
 const comboBody=el('div',{class:'skill-form-grid wide'},[
  textField('combo_formula',{formula:true}),
  select('combo_element',[['',label('inheritElement')],...elements]).field,
  textField('combo_hits',{help:'hitsHelp'}),
  textField('combo_special',{formula:true}),
 ]);
 const comboToggle=el('label',{class:'skill-form-check wide'},[el('input',{type:'checkbox',checked:values.combo_enabled,onchange:e=>{set('combo_enabled',e.target.checked);comboBody.hidden=!e.target.checked;}}),el('span',{text:label('combo_enabled')})]);
 comboBody.hidden=!values.combo_enabled;
 const combo=group('combo',[comboToggle,comboBody],{advanced:true,open:values.combo_enabled});
 const roundInitial=textField('round_initial',{number:true,step:'any'}),roundStep=textField('round_step',{number:true,step:'any'});
 const round=select('round_mode',['none','add','multiply'].map(k=>[k,label('round.'+k)]),(mode,old)=>{roundInitial.hidden=roundStep.hidden=mode==='none';if(old==='none'&&mode!=='none'&&values.round_initial==='0'&&mode==='multiply'){roundInitial.querySelector('input').value='1';set('round_initial','1');}});
 roundInitial.hidden=roundStep.hidden=values.round_mode==='none';
 const repeated=group('repeated',[textField('decay_hits',{number:true,min:0,max:4294967295,step:1,help:'decayHelp'}),round.field,roundInitial,roundStep],{advanced:true,open:Number(values.decay_hits)>0||values.round_mode!=='none'});
 return {node:el('div',{class:'skill-rule-fields'},[main,advanced,special,combo,repeated]),read(){try{for(const flush of pending)flush();return skillRuleFromForm(spec,values);}catch(error){throw Error(label('badValue')+': '+label(error.message));}}};
}
