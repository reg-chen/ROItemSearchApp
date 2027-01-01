import {toolSurface} from './tool-surface.js';
import {formatDisplayName} from '../state/display-names.js';
import {budgetPriceEditor} from './budget-price-editor.js';
import {budgetLuck,luckIcons} from '../state/budget-results.js';
import {createWaitAnimation} from '../presentation/startup-animation.js';

const gradeNames=['N','D','C','B','A'];
const limits=(min,max)=>Array.from({length:max-min+1},(_,i)=>min+i);
export async function openRefinementTool({element:el,t,button,hostContainer,onClose,adapter}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('refine.title'),className:'analysis-dialog budget-tool refinement-tool'});
 const status=el('p',{role:'status',class:'muted',text:t('q.loading')});
 const form=el('div',{class:'budget-inputs refinement-form'}),resultNode=el('div',{class:'budget-results refinement-results'});
 const priceInput=()=>el('input',{type:'text',inputmode:'numeric',pattern:'[0-9]{1,39}',maxlength:39,placeholder:'—',oninput:()=>updateTotals()});
 const basePrice=priceInput();
 let options=null,trial=null,busy=false,closed=false,results=new Map(),outputs=[];
 const priceEditor=budgetPriceEditor({element:el,t,onChange:updateTotals});
 const field=(label,node)=>el('label',{class:'field'},[el('span',{text:t(label)}),node]);
 const select=(values,label,change)=>el('select',{'aria-label':t(label),onchange:change},values.map(v=>el('option',{value:v.id,text:v.label})));
 let profile,initial,goal,initialGrade,goalGrade,blessing,gradeAt=[],baseRow,gradeRows,blessRow,initialGradeRow,goalGradeRow,normalSelection=null,wasHigh=false,baseGrade=null;
 const controls=()=>[profile,initial,goal,initialGrade,goalGrade,blessing,...gradeAt];
 const math=button(t('q.budgetMath'),()=>void calculate('mathematical'),true);
 const sim=button(t('q.budgetSimulation'),()=>void calculate('simulation'),true);
 const stop=button(t('q.budgetCancel'),()=>void cancel());stop.hidden=true;
 surface.node.append(el('header',{class:'analysis-head'},[el('h2',{text:t('refine.title')}),...(hostContainer?[]:[button(t('tool.close'),()=>surface.close())])]),
  el('div',{class:'budget-workspace'},[form,status,priceEditor.node,resultNode]),el('div',{class:'skin-actions'},[math,sim,stop]));
 surface.node.addEventListener('close',()=>{closed=true;trial?.animation.finish();void cancel();priceEditor.dispose();surface.node.remove();},{once:true});
 surface.mount();surface.show();
 const profileValue=()=>options.profiles.find(p=>p.id===profile.value);
 const highBase=()=>{const p=profileValue();return p.replacement_from!==null&&Number(goal.value)>p.replacement_from;};
 function resetResults(){results.clear();outputs=[];resultNode.replaceChildren();priceEditor.render([]);status.textContent='';}
 function sync(){
  const p=profileValue();
  const high=highBase(),gradeEnabled=p.grade;
  if(high&&!wasHigh)normalSelection={refine:initial.value,grade:initialGrade.value};
  if(!high&&wasHigh&&normalSelection){initial.value=normalSelection.refine;initialGrade.value=normalSelection.grade;}
  if(high&&baseGrade!==goalGrade.value){if(baseGrade!==null)basePrice.value='';baseGrade=goalGrade.value;}
  wasHigh=high;
  initial.disabled=!gradeEnabled||high;
  if(high)initial.value=String(p.replacement_from);
  else if(gradeEnabled&&Number(initial.value)>Math.min(14,Number(goal.value)))initial.value=String(Math.min(14,Number(goal.value)));
  else if(!gradeEnabled)initial.value=String(p.min_initial);
  initialGrade.disabled=!gradeEnabled||high;goalGrade.disabled=!gradeEnabled;
  if(!gradeEnabled){initialGrade.value='0';goalGrade.value='0';}
  if(high)initialGrade.value=goalGrade.value;
  initialGradeRow.hidden=!gradeEnabled||high;goalGradeRow.hidden=!gradeEnabled;
  baseRow.hidden=!high;blessRow.hidden=!gradeEnabled||high;gradeRows.hidden=!gradeEnabled||high;
  gradeAt.forEach((node,i)=>{node.disabled=high||!gradeEnabled||i<Number(initialGrade.value)||i>=Number(goalGrade.value)||node.children.length===1;});
  const valid=Number(initialGrade.value)<Number(goalGrade.value)||
   Number(initialGrade.value)===Number(goalGrade.value)&&Number(initial.value)<=Number(goal.value);
  math.disabled=sim.disabled=busy||!valid;
 }
 const changed=()=>{resetResults();sync();};
 function fillRange(node,min,max,value){
  node.replaceChildren(...limits(min,max).map(n=>el('option',{value:n,text:'+'+n})));
  node.value=String(Math.max(min,Math.min(max,value)));
 }
 function chooseProfile(){
  const p=profileValue();
  fillRange(initial,p.min_initial,p.max_refine,p.min_initial);
  fillRange(goal,p.min_initial,p.max_refine,Math.min(p.max_refine,12));
  initialGrade.value=goalGrade.value='0';blessing.value='10';basePrice.value='';wasHigh=false;normalSelection=null;baseGrade=null;
  changed();
 }
 function updateTotals(){
  for(const {node,data} of outputs)node.textContent=priceEditor.total(data.materials,{quantity:data.baseEquipmentCount,price:basePrice.value});
 }
 function render(){
  resultNode.replaceChildren();outputs=[];
  for(const method of ['mathematical','simulation']){
   const data=results.get(method);if(!data)continue;
   const total=el('output',{class:'budget-price-total',role:'status'});
   outputs.push({node:total,data});
   const mathResult=method==='simulation'?results.get('mathematical'):null;
   const qtyCell=(value,expected)=>{
    const luck=expected==null?null:budgetLuck(value,expected);
    return el('td',{},[el('span',{text:value}),...(luck?[el('span',{class:'enchant-budget-luck',text:luckIcons[luck],title:t('q.budgetLuck.'+luck)+' · '+expected,role:'img'})]:[])]);
   };
   const rows=data.materials.map(m=>el('tr',{},[el('td',{text:formatDisplayName(m.name,m.itemId)}),qtyCell(m.quantity,mathResult?.materials.find(x=>x.itemId===m.itemId)?.quantity)]));
   if(!/^0+(?:\.0+)?$/.test(data.baseEquipmentCount))rows.push(el('tr',{},[el('td',{text:t('refine.baseCopies',{refine:profileValue().replacement_from})}),qtyCell(data.baseEquipmentCount,mathResult?.baseEquipmentCount)]));
   const actionRows=data.actions.map(a=>el('tr',{},[el('td',{text:(profileValue().grade?gradeNames[a.from.grade]+' ':'')+'+'+a.from.refine}),el('td',{text:t('refine.action.'+a.method)}),el('td',{text:a.attempts}),el('td',{text:a.successes}),el('td',{text:a.failures})]));
   const table=(head,body,kind)=>el('table',{class:'analysis-table '+kind},[
    el('thead',{},[el('tr',{},head.map(k=>el('th',{text:t(k)})))]),el('tbody',{},body)
   ]);
   resultNode.append(el('section',{class:'enchant-budget-case'},[
    el('h4',{class:'budget-case-title',text:t(method==='mathematical'?'q.budgetMath':'q.budgetSimulation')}),total,
    el('p',{class:'muted',text:t('refine.attempts',{count:data.attempts})}),
    table(['q.material','q.quantity'],rows,'budget-material-table'),
    el('details',{open:true},[el('summary',{text:t('q.budgetActions')}),table(['refine.stage','q.budgetAction','q.budgetAttempts','q.budgetSuccesses','q.budgetFailures'],actionRows,'enchant-budget-actions')])
   ]));
  }
  priceEditor.render([...results.values()]);updateTotals();
 }
 async function cancel(){
  const run=trial;
  if(!run||run.cancelled)return;run.cancelled=true;stop.disabled=true;
  if(!closed)status.textContent=t('q.budgetCancelling');
  if(run.id!==null)await adapter.budgetCancel(run.id).catch(error=>{if(!closed&&trial===run){run.cancelled=false;stop.disabled=false;status.textContent=String(error?.message??error);}});
 }
 async function calculate(method){
  if(busy||closed)return;busy=true;form.inert=true;sync();status.textContent=t('q.loading');
  const run=method==='simulation'?{id:null,cancelled:false,animation:createWaitAnimation({mount:()=>form,scoped:true,showAfter:300})}:null;
  trial=run;stop.hidden=!run;stop.disabled=false;run?.animation.start();
  try{
   if(run){run.id=await adapter.budgetBegin();if(run.cancelled||closed){await adapter.budgetCancel(run.id);if(!closed)status.textContent=t('q.budgetCancelled');return;}}
   const request={profileId:profile.value,initialRefine:Number(initial.value),initialGrade:Number(initialGrade.value),goalRefine:Number(goal.value),goalGrade:Number(goalGrade.value),blessingFrom:Number(blessing.value),gradeAt:gradeAt.map(v=>Number(v.value)),method};
   const data=await adapter.budget(request,run?.id);
   if(closed)return;
   if(run?.cancelled){status.textContent=t('q.budgetCancelled');return;}
   results.set(method,data);status.textContent='';render();
  }catch(error){if(!closed){const message=error?.message??String(error);status.textContent=run?.cancelled||message==='simulationCancelled'?t('q.budgetCancelled'):message==='overflow'?t('q.budgetOverflow'):t('refine.error.'+message);}}
  finally{run?.animation.finish();if(run?.id!=null)void adapter.budgetCancel(run.id).catch(()=>{});trial=null;busy=false;stop.hidden=true;if(!closed){form.inert=false;sync();}}
 }
 try{
  options=await adapter.options();if(closed)return;
  profile=select(options.profiles.map(p=>({id:p.id,label:t('refine.profile.'+p.id)})),'refine.profile',chooseProfile);
  initial=select([],'refine.initial',changed);goal=select([],'refine.goal',changed);
  const grades=gradeNames.map((label,i)=>({id:i,label}));
  initialGrade=select(grades,'refine.initialGrade',changed);
  goalGrade=select(grades,'refine.goalGrade',changed);
  blessing=select(limits(7,10).map(n=>({id:n,label:'+'+n})),'refine.blessingFrom',changed);
  gradeAt=gradeNames.slice(1).map((_,i)=>{
   const steps=options.gradeSteps.filter(s=>s.grade===i);
   const node=select(steps.map(s=>({id:s.refine,label:'+'+s.refine})),'refine.gradeAt.'+i,changed);
   node.value=String(steps.at(-1).refine);return node;
  });
  gradeRows=el('div',{class:'refinement-grade-rows'},gradeAt.map((node,i)=>field('refine.gradeAt.'+i,node)));
  baseRow=field('refine.basePrice',basePrice);blessRow=field('refine.blessingFrom',blessing);
  initialGradeRow=field('refine.initialGrade',initialGrade);goalGradeRow=field('refine.goalGrade',goalGrade);
  form.append(el('div',{class:'refinement-selection'},[field('refine.profile',profile),el('div',{class:'refinement-range'},[field('refine.initial',initial),initialGradeRow,field('refine.goal',goal),goalGradeRow])]),el('div',{class:'refinement-policy'},[blessRow,gradeRows,baseRow]),el('p',{class:'budget-note muted',text:t('refine.feeNote')}));
  chooseProfile();status.textContent='';
 }catch(error){if(!closed)status.textContent=String(error?.message??error);}
}
