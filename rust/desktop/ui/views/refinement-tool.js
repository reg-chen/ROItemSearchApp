import {toolSurface} from './tool-surface.js';
import {formatDisplayName} from '../state/display-names.js';
import {itemReference} from './item-reference.js';
import {budgetPriceEditor,budgetPriceInput} from './budget-price-editor.js';
import {formatBudgetQuantity} from '../state/budget-prices.js';
import {budgetSuccessCell} from './budget-result-cells.js';
import {budgetLuck,luckIcons} from '../state/budget-results.js';
import {createWaitAnimation} from '../presentation/startup-animation.js';

const gradeNames=['N','D','C','B','A'];
const shadowHammerTarget=7;
export async function openRefinementTool({element:el,t,button,hostContainer,onClose,adapter}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('refine.title'),className:'analysis-dialog budget-tool refinement-tool'});
 const status=el('p',{role:'status',class:'muted',text:t('q.loading')});
 const form=el('div',{class:'budget-inputs refinement-form'}),resultNode=el('div',{class:'budget-results refinement-results'});
 let basePriceRaw='';
 const basePrice=budgetPriceInput({element:el,label:t('refine.basePrice'),current:()=>basePriceRaw,onChange:value=>{basePriceRaw=value;updateTotals();}});
 const clearBasePrice=()=>{basePriceRaw='';basePrice.value='';};
 let options=null,trial=null,busy=false,closed=false,results=new Map(),outputs=[];
 const openError=error=>{status.textContent=String(error?.message??error);};
 const priceEditor=budgetPriceEditor({element:el,t,onChange:updateTotals,openItem:adapter.openItem,onError:openError,refinement:true});
 const field=(label,node)=>el('label',{class:'field'},[el('span',{text:t(label)}),node]);
 const select=(values,label,change)=>el('select',{'aria-label':t(label),onchange:change},values.map(v=>el('option',{value:v.id,text:v.label})));
 let selectedShadowId="",shadowRow,shadowSearch,shadowSelect,shadowInfo,baseLabel;
 let profile,initial,goal,initialText,goalText,initialLabel,initialRangeLabel,initialGrade,goalGrade,gradeAt=[],baseRow,gradeRows,stageRows,initialGradeRow,goalGradeRow,sliderTrack,hammerToggle,hammerRow,normalSelection=null,wasHigh=false,baseGrade=null;
 const selections=new Map();let stageKey="",visibleStages=[];
 const math=button(t('q.budgetMath'),()=>void calculate('mathematical'),true);
 const sim=button(t('q.budgetSimulation'),()=>void calculate('simulation'),true);
 const stop=button(t('q.budgetCancel'),()=>void cancel());stop.hidden=true;
 surface.node.append(el('header',{class:'analysis-head'},[el('h2',{text:t('refine.title')}),...(hostContainer?[]:[button(t('tool.close'),()=>surface.close())])]),
  el('div',{class:'budget-workspace'},[form,status,priceEditor.node,resultNode]),el('div',{class:'skin-actions'},[math,sim,stop]));
 surface.node.addEventListener('close',()=>{closed=true;trial?.animation.finish();void cancel();priceEditor.dispose();surface.node.remove();},{once:true});
 surface.mount();surface.show();
 const profileValue=()=>options.profiles.find(p=>p.id===profile.value);
 const shadowHammer=()=>options.shadowHammers?.find(rule=>rule.profiles.includes(profile.value))??null;
 const activeHammer=()=>shadowHammer()&&hammerToggle.checked&&Number(goal.value)>=shadowHammerTarget?shadowHammer():null;
 const selectedShadow=()=>options?.shadowEquipment?.find(item=>item.id===selectedShadowId);
 const safeShadowStages=()=>{
  if(!profile||!shadowHammer()||activeHammer()||!selectedShadowId)return [];
  const p=profileValue(),stages=(p.early_stages??[]).filter(stage=>stage.from>=0&&stage.from<p.min_initial);
  return stages.length===p.min_initial&&stages.every((stage,i)=>stage.from===i&&stage.rate===100&&stage.blessing===0)?stages:[];
 };
 const inferredBasePrice=()=>{
  if(!selectedShadowId)return "";
  const saved=priceEditor.purchasePrice(selectedShadowId);
  if(saved==="")return "";
  if(activeHammer())return saved;
  const stages=safeShadowStages();
  if(!stages.length)return "";
  let sum=BigInt(saved);
  for(const stage of stages){
   const price=priceEditor.effectivePrice(stage.item_id);
   if(price==="")return "";
   sum+=BigInt(price);
  }
  return String(sum);
 };
 const currentBasePrice=()=>basePriceRaw!==""?basePriceRaw:inferredBasePrice();
 const highBase=()=>{const p=profileValue();return !activeHammer()&&p.replacement_from!==null&&Number(goal.value)>p.replacement_from;};
 function resetResults(){results.clear();outputs=[];resultNode.replaceChildren();status.textContent='';}
 function sync(){
  const p=profileValue();
  const shadow=shadowHammer(),gradeEnabled=p.grade;
  if(shadow)goal.value=String(Math.max(p.min_initial,Number(goal.value)));
  hammerRow.hidden=!shadow;
  hammerToggle.disabled=!shadow||Number(goal.value)<shadowHammerTarget;
  if(hammerToggle.disabled)hammerToggle.checked=false;
  const hammer=activeHammer(),high=highBase();
  if(!shadow){
   if(high&&!wasHigh)normalSelection={refine:initial.value,grade:initialGrade.value};
   if(!high&&wasHigh&&normalSelection){initial.value=normalSelection.refine;initialGrade.value=normalSelection.grade;}
   if(high&&baseGrade!==goalGrade.value){if(baseGrade!==null)clearBasePrice();baseGrade=goalGrade.value;}
   wasHigh=high;
   initial.disabled=!gradeEnabled||high;
   if(high){
    initial.max=String(p.max_refine);initial.value=String(p.replacement_from);
   }else if(gradeEnabled){
    const cap=Number(initialGrade.value)===Number(goalGrade.value)?Math.min(14,Number(goal.value)):14;
    initial.max=String(Number(initialGrade.value)===Number(goalGrade.value)?p.max_refine:Math.min(p.max_refine,14));
    if(Number(initial.value)>cap)initial.value=String(cap);
   }else initial.value=String(p.min_initial);
  }else{
   initial.disabled=true;
   initial.value=String(hammer?shadowHammerTarget:p.min_initial);
   const currentBase=hammer?'hammer':'normal';
   if(baseGrade!==null&&baseGrade!==currentBase)clearBasePrice();
   baseGrade=currentBase;
  }
  initialLabel.textContent=t(hammer?'refine.hammerTarget':'refine.initial');
  initial.setAttribute('aria-label',t(hammer?'refine.hammerTarget':'refine.initial'));
  initialRangeLabel.hidden=!!shadow;
  initialText.textContent='+'+initial.value;
  initialText.title=hammer?t('q.budgetExpectedRate',{rate:(hammer.weights.slice(Number(initial.value)).reduce((a,b)=>a+b,0)/1000).toLocaleString('en-US',{maximumFractionDigits:3})}):'';
  goalText.textContent='+'+goal.value;
  initialGrade.disabled=!gradeEnabled||high;goalGrade.disabled=!gradeEnabled;
  if(!gradeEnabled){initialGrade.value='0';goalGrade.value='0';}
  if(high)initialGrade.value=goalGrade.value;
  initialGradeRow.hidden=!gradeEnabled||high;goalGradeRow.hidden=!gradeEnabled;
  // One visible interval track for the fixed-start and same-grade cases.
  // Different grades are separate coordinates because grade upgrades reset refine.
  const layout=initial.disabled?'fixed':initialGrade.value===goalGrade.value?'dual':'split';
  initial.hidden=initial.disabled;
  sliderTrack.setAttribute('data-layout',layout);
  const min=Number(goal.min),max=Number(goal.max);
  const percent=value=>100*(Number(value)-min)/Math.max(1,max-min);
  sliderTrack.style?.setProperty('--refine-start',percent(initial.value)+'%');
  sliderTrack.style?.setProperty('--refine-end',percent(goal.value)+'%');
  baseRow.hidden=!high&&!hammer;
  shadowRow.hidden=!shadow;
  if(!baseRow.hidden){baseLabel.textContent=t("refine.baseState",{refine:hammer?0:p.replacement_from,grade:gradeNames[Number(goalGrade.value)]});basePrice.setAttribute("aria-label",baseLabel.textContent);}
  updateTotals();
  let showsGradeChoices=false;
  gradeAt.forEach((choice,i)=>{
   if(!choice.node)return;
   const visible=!high&&gradeEnabled&&i>=Number(initialGrade.value)&&i<Number(goalGrade.value);
   choice.node.hidden=!visible;choice.radios.forEach(input=>{input.disabled=!visible;});
   showsGradeChoices||=visible;
  });
  gradeRows.hidden=!showsGradeChoices;
  const valid=Number(initialGrade.value)<Number(goalGrade.value)||
   Number(initialGrade.value)===Number(goalGrade.value)&&Number(initial.value)<=Number(goal.value);
  math.disabled=sim.disabled=busy||!valid;
  syncStages(p,high,valid);
  renderPrices(valid);
 }
 const changed=()=>{resetResults();sync();};
 function labelFor(id){return formatDisplayName(options.materialNames?.[id]??'#'+id,String(id));}
 function syncStages(p,high,valid){
  const hammer=activeHammer();
  const from=hammer?Number(initial.value):high?p.replacement_from:p.min_initial;
  const thresholds=gradeAt.filter((_,i)=>i>=Number(initialGrade.value)&&i<Number(goalGrade.value)).map(v=>Number(v.value));
  const terminal=Math.max(Number(goal.value),...thresholds);
  const stages=valid?[...(hammer?p.early_stages??[]:[]),...p.stages].filter(s=>s.from>=from&&s.from<terminal):[];
  visibleStages=stages;
  const key=p.id+':'+stages.map(s=>s.from).join(',');
  if(key===stageKey)return;
  stageKey=key;
  stageRows.hidden=!stages.length;
  const showBlessing=stages.some(s=>s.blessing>0);stageRows.setAttribute('data-blessing',showBlessing?'available':'none');
  stageRows.replaceChildren(...stages.map(s=>{
   const current=selections.get(s.from)??{itemId:s.item_id,blessing:s.blessing>0&&(s.require_blessing||s.from>=10)};
   selections.set(s.from,current);
   const ores=[s,...(s.alternatives??[])];
   let linkCell;const ore=select(ores.map(o=>({id:o.item_id,label:labelFor(o.item_id)+' · '+o.rate+'%'})),'refine.ore',()=>{
    current.itemId=Number(ore.value);resetResults();linkCell.replaceChildren(oreLink());renderPrices(true);
   });ore.value=String(current.itemId);ore.disabled=ores.length===1;
   const bless=el('input',{type:'checkbox',checked:current.blessing,disabled:!s.blessing||s.require_blessing,'aria-label':t('refine.blessing'),onchange:e=>{current.blessing=e.target.checked;resetResults();renderPrices(true);}});
   const oreLink=()=>itemReference({element:el,t,id:String(current.itemId),content:el('span',{text:'↗'}),iconOnly:true,open:adapter.openItem,onError:openError});
   linkCell=el('span',{class:'refinement-ore-link'},[oreLink()]);
   return el('div',{class:'refinement-stage-row'},[el('span',{text:'+'+s.from+' → +'+(s.from+1)}),ore,linkCell,...(s.blessing?[el('label',{class:'refinement-blessing'},[bless,el('span',{text:t('refine.blessing')+' ×'+s.blessing})])]:showBlessing?[el('span',{})]:[])]);
  }));
 }
 function renderPrices(valid=true){
  const ids=new Set();
  if(valid){
   for(const stage of visibleStages){
    const choice=selections.get(stage.from);
    if(choice){ids.add(choice.itemId);if(choice.blessing&&stage.blessing>0&&options.blessingItemId)ids.add(options.blessingItemId);}
   }
   for(let i=Number(initialGrade.value);i<Number(goalGrade.value);i++){
    const step=options.gradeSteps.find(s=>s.grade===i&&s.refine===Number(gradeAt[i].value));
    if(step)ids.add(step.item_id);
   }
   const hammer=activeHammer();if(hammer)ids.add(hammer.item_id);
   for(const stage of safeShadowStages())ids.add(stage.item_id);
  }
  const planned={materials:[...ids].map(id=>({itemId:String(id),name:options.materialNames?.[id]??'#'+id}))};
  priceEditor.render([planned,...results.values()]);
 }
 function fillRange(node,min,max,value){
  node.min=String(min);node.max=String(max);node.step='1';
  node.value=String(Math.max(min,Math.min(max,value)));
 }
 function chooseProfile(){
  const p=profileValue();
  fillRange(initial,p.min_initial,p.max_refine,p.min_initial);
  fillRange(goal,p.min_initial,p.max_refine,Math.min(p.max_refine,12));
  hammerToggle.checked=false;
  initialGrade.value=goalGrade.value='0';selections.clear();stageKey='';clearBasePrice();wasHigh=false;normalSelection=null;baseGrade=null;
  selectedShadowId="";shadowSearch.value="";renderShadowChoices();changed();
 }
 function renderShadowChoices(){
  const query=shadowSearch.value.trim().toLocaleLowerCase();
  const choices=(options.shadowEquipment??[]).filter(item=>(profile.value==="shadowWeapon"?item.weapon:profile.value==="shadowArmor"&&item.armor)&&(item.id===selectedShadowId||String(item.id).includes(query)||item.name.toLocaleLowerCase().includes(query)));
  shadowSelect.replaceChildren(el("option",{value:"",text:t("refine.shadowUnspecified")}),...choices.map(item=>el("option",{value:item.id,text:formatDisplayName(item.name,item.id,{includeId:true})})));
  shadowSelect.value=selectedShadowId;
 }
 function updateTotals(){
  if(shadowInfo&&options&&profile){
   const item=selectedShadow(),price=item?priceEditor.purchasePrice(item.id):"";
   shadowInfo.hidden=!item;
   if(item)shadowInfo.replaceChildren(itemReference({element:el,t,id:item.id,content:el("span",{text:t("refine.shadowSavedPrice",{amount:price===""?t('q.budgetUnpriced'):formatBudgetQuantity(price,true)})}),open:adapter.openItem,onError:openError}));
   const inferred=inferredBasePrice();
   basePrice.placeholder=inferred!==""?formatBudgetQuantity(inferred,true):t('q.budgetUnpriced');
   basePrice.title=inferred!==""&&!activeHammer()?t("refine.shadowInferredPrice",{amount:formatBudgetQuantity(inferred,true)}):"";
  }
  for(const report of outputs)report.update();
 }
 function render(){
  resultNode.replaceChildren();outputs=[];
  for(const method of ['mathematical','simulation']){
   const data=results.get(method);if(!data)continue;
   const mathResult=method==='simulation'?results.get('mathematical'):null;
   const qtyCell=(value,expected,zeny=false)=>{
    const luck=expected==null?null:budgetLuck(value,expected);
    return el('td',{},[el('span',{text:formatBudgetQuantity(value,zeny)}),...(luck?[el('span',{class:'enchant-budget-luck',text:luckIcons[luck],title:t('q.budgetLuck.'+luck)+' · '+formatBudgetQuantity(expected,zeny),role:'img'})]:[])]);
   };
   const base=!/^0+(?:\.0+)?$/.test(data.baseEquipmentCount)?{
    label:(selectedShadow()?selectedShadow().name+' · ':'')+t('refine.baseCopies',{refine:activeHammer()?0:profileValue().replacement_from}),quantity:data.baseEquipmentCount,price:currentBasePrice,
    quantityCell:()=>qtyCell(data.baseEquipmentCount,mathResult?.baseEquipmentCount)
   }:null;
   const report=priceEditor.report({materials:data.materials,expectedMaterials:mathResult?.materials??null,base,
    materialCell:m=>el('td',{},[itemReference({element:el,t,id:m.itemId,content:el('span',{text:formatDisplayName(m.name,m.itemId,{includeId:true})}),open:adapter.openItem,onError:openError})]),
    quantityCell:(m,expected)=>qtyCell(m.quantity,expected,m.itemId===null)
   });
   outputs.push(report);
   const outcomeColumns=data.hammer?['stay','drop','replace','other']:['stay','drop','replace'];
   const outcome=(a,kind)=>a.method==='hammer'?(kind==='drop'?data.hammer?.downgrades:kind==='other'?data.hammer?.otherFailures:'0')??'0':a.failure?.kind===kind?a.failures:'0';
   const actionRows=data.actions.map(a=>el('tr',{},[el('td',{text:a.method==='hammer'?'→ +'+data.hammer.targetRefine:(profileValue().grade?gradeNames[a.from.grade]+' ':'')+'+'+a.from.refine}),el('td',{text:t('refine.action.'+a.method)}),el('td',{text:formatBudgetQuantity(a.attempts)}),budgetSuccessCell({element:el,t,action:a,simulation:method==='simulation'}),...outcomeColumns.map(kind=>el('td',{text:formatBudgetQuantity(outcome(a,kind))}))]));
   // Aggregate the same displayed counts with exact decimal arithmetic.
   const sum=values=>{
    let cent=0n;
    for(const value of values){const [n,d='']=String(value).split('.');cent+=BigInt(n)*100n+BigInt(d.padEnd(2,'0'));}
    return formatBudgetQuantity(method==='simulation'?(cent/100n).toString():String(cent/100n)+'.'+String(cent%100n).padStart(2,'0'));
   };
   const summary=el('tr',{},[el('td',{colspan:2,text:t('refine.statisticsTotal')}),el('td',{text:sum(data.actions.map(a=>a.attempts))}),el('td',{text:sum(data.actions.map(a=>a.successes))}),...outcomeColumns.map(kind=>el('td',{text:sum(data.actions.map(a=>outcome(a,kind)))}))]);
   const table=(head,body,kind)=>el('table',{class:'analysis-table '+kind},[
    el('thead',{},[el('tr',{},head.map(k=>el('th',{text:t(k)})))]),el('tbody',{},body),el('tfoot',{},[summary])
   ]);
   const hammerDetails=data.hammer?el('details',{},[
    el('summary',{text:t('refine.hammerOutcomes')}),
    el('table',{class:'analysis-table enchant-budget-actions'},[el('thead',{},[el('tr',{},['refine.stage','q.budgetExpectedRateLabel','q.budgetAttempts'].map(key=>el('th',{text:t(key)})))]),el('tbody',{},data.hammer.outcomes.map((n,i)=>el('tr',{},[el('td',{text:'+'+i}),el('td',{text:((activeHammer()?.weights[i]??0)/1000).toLocaleString('en-US',{maximumFractionDigits:3})+'%'}),el('td',{text:formatBudgetQuantity(n)})])))])
   ]):null;
   resultNode.append(el('section',{class:'enchant-budget-case'},[
    el('h4',{class:'budget-case-title',text:t(method==='mathematical'?'q.budgetMath':'q.budgetSimulation')}),
    el('p',{class:'muted',text:t('refine.attempts',{count:formatBudgetQuantity(data.attempts)})}),
    ...(data.hammer?.finalRefine!=null?[el('p',{text:t('refine.hammerFinal',{refine:data.hammer.finalRefine})})]:[]),
    report.node,
    el('details',{open:true},[el('summary',{text:t('q.budgetActions')}),table(['refine.stage','q.budgetAction','q.budgetAttempts','q.budgetSuccesses','refine.failureStay','refine.failureDrop','refine.failureBreak',...(data.hammer?['refine.failureOther']:[])],actionRows,'enchant-budget-actions')]),...(hammerDetails?[hammerDetails]:[])
   ]));
  }
  renderPrices();updateTotals();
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
   const shadow=shadowHammer(),hammer=activeHammer();
   const request={profileId:profile.value,initialRefine:shadow?(hammer?0:profileValue().min_initial):Number(initial.value),initialGrade:Number(initialGrade.value),goalRefine:Number(goal.value),goalGrade:Number(goalGrade.value),blessingFrom:10,selections:Object.fromEntries([...selections].filter(([from])=>!shadow||from>=(hammer?Number(initial.value):profileValue().min_initial))),gradeAt:gradeAt.map(v=>Number(v.value)),method,...(hammer?{hammer:{itemId:hammer.item_id,targetRefine:Number(initial.value)}}:{})};
   const data=await adapter.budget(request,run?.id);
   if(closed)return;
   if(run?.cancelled){status.textContent=t('q.budgetCancelled');return;}
   results.set(method,data);status.textContent='';render();
  }catch(error){if(!closed){const message=error?.message??String(error);status.textContent=run?.cancelled||message==='simulationCancelled'?t('q.budgetCancelled'):message==='overflow'?t('q.budgetOverflow'):t('refine.error.'+message);}}
  finally{run?.animation.finish();if(run?.id!=null)void adapter.budgetCancel(run.id).catch(()=>{});trial=null;busy=false;stop.hidden=true;if(!closed){form.inert=false;sync();}}
 }
 try{
  options=await adapter.options();if(closed)return;
  priceEditor.configureExchange(options.exchangeCosts,options.materialNames);
  const groups={legacy:[],advanced:[],shadow:[]};
  for(const p of options.profiles){
   const group=p.id==='shadowArmor'||p.id==='shadowWeapon'?'shadow':p.grade?'advanced':'legacy';
   groups[group].push(p);
  }
  profile=el('select',{'aria-label':t('refine.profile'),onchange:chooseProfile},Object.entries(groups).filter(([,items])=>items.length).map(([group,items])=>el('optgroup',{label:t('refine.group.'+group)},items.map(p=>el('option',{value:p.id,text:t('refine.profile.'+p.id)})))));
  profile.value=Object.values(groups).find(items=>items.length)?.[0].id??'';
  initial=el('input',{type:'range','aria-label':t('refine.initial'),oninput:changed});
  goal=el('input',{type:'range','aria-label':t('refine.goal'),oninput:changed});
  initialText=el('output',{class:'refinement-range-value'});goalText=el('output',{class:'refinement-range-value'});
  initialLabel=el('span',{text:t('refine.initial')});
  const rangeLabel=(label,output)=>el('span',{class:'refinement-range-label'},[label==='refine.initial'?initialLabel:el('span',{text:t(label)}),output]);
  initialRangeLabel=rangeLabel('refine.initial',initialText);
  sliderTrack=el('div',{class:'refinement-track',onpointerdown:event=>{
   if(event.target!==sliderTrack||initial.disabled||initialGrade.value!==goalGrade.value)return;
   const rect=sliderTrack.getBoundingClientRect();
   const fraction=Math.max(0,Math.min(1,(event.clientX-rect.left-7)/Math.max(1,rect.width-14)));
   const value=Math.round(Number(goal.min)+fraction*(Number(goal.max)-Number(goal.min)));
   const input=Math.abs(value-Number(initial.value))<Math.abs(value-Number(goal.value))?initial:goal;
   input.value=String(value);input.focus();changed();
  }},[initial,goal]);
  const grades=gradeNames.map((label,i)=>({id:i,label}));
  initialGrade=select(grades,'refine.initialGrade',changed);
  goalGrade=select(grades,'refine.goalGrade',changed);
  gradeAt=gradeNames.slice(1).map((_,i)=>{
   const steps=options.gradeSteps.filter(s=>s.grade===i);
   const choice={value:String(steps.at(-1).refine),node:null,radios:[]};
   if(steps.length>1){
    choice.radios=steps.map(s=>el('input',{type:'radio',name:'refine-grade-'+i,value:s.refine,checked:choice.value===String(s.refine),'aria-label':t('refine.gradeAt.'+i)+' +'+s.refine,onchange:event=>{if(event.target.checked){choice.value=String(s.refine);changed();}}}));
    choice.node=el('div',{class:'field refinement-grade-choice'},[el('span',{text:t('refine.gradeAt.'+i)}),el('div',{class:'refinement-grade-options'},choice.radios.map((radio,j)=>el('label',{class:'check'},[radio,el('span',{text:'+'+steps[j].refine})])))]);
   }
   return choice;
  });
  gradeRows=el('div',{class:'refinement-grade-rows'},gradeAt.flatMap(choice=>choice.node?[choice.node]:[]));
  hammerToggle=el('input',{type:'checkbox','aria-label':t('refine.useHammer'),onchange:changed});
  hammerRow=el('label',{class:'check refinement-hammer-toggle'},[hammerToggle,el('span',{text:t('refine.useHammer')})]);
  baseLabel=el('span',{text:t('refine.basePrice')});baseRow=el('label',{class:'field'},[baseLabel,basePrice]);
  shadowSearch=el('input',{type:'search','aria-label':t('refine.shadowSearch'),placeholder:t('refine.shadowSearch'),oninput:renderShadowChoices});
  shadowSelect=el('select',{'aria-label':t('refine.shadowEquipment'),onchange:()=>{selectedShadowId=shadowSelect.value;clearBasePrice();render();}});
  shadowInfo=el('div',{class:'refinement-shadow-info',hidden:true});
  shadowRow=el('div',{class:'refinement-shadow-row'},[field('refine.shadowEquipment',el('div',{class:'refinement-shadow-picker'},[shadowSearch,shadowSelect])),shadowInfo]);
  stageRows=el('div',{class:'refinement-matrix'});
  initialGradeRow=field('refine.initialGrade',initialGrade);goalGradeRow=field('refine.goalGrade',goalGrade);
  form.append(el('div',{class:'refinement-selection'},[field('refine.profile',profile),el('div',{class:'refinement-range'},[el('div',{class:'refinement-range-header'},[initialRangeLabel,rangeLabel('refine.goal',goalText)]),sliderTrack,el('div',{class:'refinement-grade-selectors'},[initialGradeRow,goalGradeRow])])]),el('div',{class:'refinement-policy'},[gradeRows,shadowRow,hammerRow,baseRow]),stageRows);
  chooseProfile();status.textContent='';
 }catch(error){if(!closed)status.textContent=String(error?.message??error);}
}
