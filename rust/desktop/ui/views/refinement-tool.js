import {itemSearch} from '../state/item-search.js';
import {toolSurface} from './tool-surface.js';
import {formatDisplayName} from '../state/display-names.js';
import {itemReference} from './item-reference.js';
import {budgetPriceEditor,budgetPriceInput} from './budget-price-editor.js';
import {formatBudgetExact,formatBudgetQuantity} from '../state/budget-prices.js';
import {budgetSuccessCell} from './budget-result-cells.js';
import {signedBudgetDifference,decimalBudgetDifference,differenceNode} from '../presentation/signed-difference.js';
import {budgetLuck,luckIcons} from '../state/budget-results.js';
import {createWaitAnimation} from '../presentation/startup-animation.js';
import {refinementAcquisitionReport} from './refinement-acquisition-report.js';
import {readJsonPreference,writeJsonPreference} from '../state/ui-preferences.js';

const REFINEMENT_SETTINGS_KEY='ro-refinement-last-settings-v1';

const gradeNames=['N','D','C','B','A'];
export async function openRefinementTool({element:el,t,button,hostContainer,onClose,adapter,autoDelay=120}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('refine.title'),className:'analysis-dialog budget-tool refinement-tool'});
 const status=el('p',{role:'status',class:'muted',text:t('q.loading')});
 const form=el('div',{class:'budget-inputs refinement-form'}),resultNode=el('div',{class:'budget-results refinement-results'}),policySlot=el('div',{class:'refinement-strategy-slot',hidden:true});
 let basePriceRaw='';
 const basePrice=budgetPriceInput({element:el,label:t('refine.basePrice'),current:()=>basePriceRaw,onChange:value=>{basePriceRaw=value;updateTotals();persistSettings();}});
 const clearBasePrice=()=>{basePriceRaw='';basePrice.value='';};
 let options=null,trial=null,busy=false,closed=false,results=new Map(),outputs=[],routeMode,baseMode,baseModeRow,optimizedSnapshot=null,dualSnapshot=null,optimizationNotes=[];
 let minimumRules=null,fullCandidates=null,preflight=null,preflightGeneration=0,preflightError=null,restoring=true,lastSettings=null;
 let mathTimer=null,lastMathKey=null,lastStructureKey=null,originalStrategy=null,originalMetrics=null,originalKey=null,eligibleCandidates=null;
 const overrides=new Map();
 const choiceKey=c=>c.phase+":"+c.from.grade+":"+c.from.refine;
 const actionKey=c=>c.method+":"+c.itemId;
 const invalidateMinimum=()=>{++preflightGeneration;minimumRules=null;fullCandidates=null;preflight=null;preflightError=null;};
 const openError=error=>{status.textContent=String(error?.message??error);};
 const priceEditor=budgetPriceEditor({element:el,t,onChange:updateTotals,onExclusionsChange:()=>{resetResults();renderPrices();persistSettings();scheduleMath();},openItem:adapter.openItem,onError:openError});
 const field=(label,node)=>el('label',{class:'field'},[el('span',{text:t(label)}),node]);
 const select=(values,label,change)=>el('select',{'aria-label':t(label),onchange:change},values.map(v=>el('option',{value:v.id,text:v.label})));
 let selectedShadowId="",shadowRow,shadowSearch,shadowSelect,shadowInfo,baseLabel,gearLabel;
 let profile,initial,goal,initialText,goalText,initialLabel,initialRangeLabel,initialGrade,goalGrade,gradeAt=[],baseRow,gradeRows,stageRows,initialGradeRow,goalGradeRow,sliderTrack,hammerToggle,hammerRow,hammerCaption,noBreakToggle,noBreakRow,highRiskWarning,normalSelection=null,wasHigh=false,baseGrade=null;
 const selections=new Map();let stageKey="",visibleStages=[];
 const math=button(t('refine.forceMath'),()=>{clearTimeout(mathTimer);void calculate('mathematical',true);},true);
 const sim=button(t('q.budgetSimulation'),()=>void calculate('simulation'),true);
 const simSteps=button(t('refine.simulateSteps'),()=>void calculate('simulation',false,'attempts'),true);simSteps.hidden=true;
 const stop=button(t('q.budgetCancel'),()=>void cancel());stop.hidden=true;
 surface.node.append(el('header',{class:'analysis-head'},[el('h2',{text:t('refine.title')}),...(hostContainer?[]:[button(t('tool.close'),()=>surface.close())])]),
  el('div',{class:'budget-workspace'},[form,status,priceEditor.node,resultNode]),el('div',{class:'skin-actions'},[math,sim,simSteps,stop]));
 surface.node.addEventListener('close',()=>{persistSettings();closed=true;clearTimeout(mathTimer);trial?.animation.finish();void cancel();priceEditor.dispose();surface.node.remove();},{once:true});
 surface.mount();surface.show();
 const profileValue=()=>options.profiles.find(p=>p.id===profile.value);
 const shadowHammer=()=>options.shadowHammers?.find(rule=>rule.profiles.includes(profile.value))??null;
 const hammerTarget=()=>shadowHammer()?.default_target??null;
 const hammerRate=(rule,weight)=>(100*weight/rule.weights.reduce((a,b)=>a+b,0)).toLocaleString('en-US',{maximumFractionDigits:3});
 const activeHammer=()=>shadowHammer()&&hammerTarget()!==null&&hammerToggle.checked&&Number(goal.value)>=hammerTarget()?shadowHammer():null;
 const blessingFrom=()=>minimumRules?.blessingFrom?.defaultFrom??options.blessingRanges?.[profile.value]?.defaultFrom??0;
 const selectedEquipment=()=>options?.equipment?.find(item=>item.id===selectedShadowId)??options?.shadowEquipment?.find(item=>item.id===selectedShadowId);
 const selectedShadow=()=>shadowHammer()?selectedEquipment():null;
 const legacyFloor=()=>profileValue()?.legacy_protection_floor??null;
 const legacyBase=()=>legacyFloor()!==null&&!exclusiveEquipment();
 const baseRefine=()=>automatic()?(minimumRules?.purchase?.refine??0):activeHammer()?0:legacyBase()?Number(initial.value):profileValue().replacement_from;
 const stateLabel=state=>((profileValue()?.grade&&!exclusiveEquipment()&&selectedEquipment()?.gradable!==false)?gradeNames[state.grade]+' ':'')+'+'+state.refine;
 const purchaseMode=()=>baseMode?.value??'automatic';
 const equipmentSpecialRules=()=>selectedShadowId?(options?.specialRules??[]).filter(r=>r.target_ids?.some(id=>String(id)===selectedShadowId)):[];
 const specialOutcome=(r,from)=>from>=r.min_refine&&from<=r.max_refine?(r.output.kind==='fixed'?r.output.refine:from+1):null;
 // Sort on the verified resulting refine, never item IDs as the primary key.
 const specialOrder=(a,b,from=null)=>(specialOutcome(a,from??a.min_refine)??Infinity)-(specialOutcome(b,from??b.min_refine)??Infinity)||a.min_refine-b.min_refine||String(a.item_id).localeCompare(String(b.item_id),"en",{numeric:true});
 const specialRules=()=>{const specific=equipmentSpecialRules();const rules=specific.some(r=>r.box_only)?specific:[...specific,...(options?.specialRules??[]).filter(r=>r.profile_ids?.includes(profile.value))];return rules.sort((a,b)=>specialOrder(a,b));};
 const specialAt=(from,terminal)=>specialRules().filter(r=>{const next=specialOutcome(r,from);return next!==null&&next>from&&next<=terminal;}).sort((a,b)=>specialOrder(a,b,from));
 const exclusiveEquipment=()=>automatic()&&minimumRules?minimumRules.boxOnly:specialRules().some(r=>r.box_only);
 const specialInitialMin=()=>shadowHammer()?profileValue().min_initial:Math.min(profileValue().min_initial,...specialRules().filter(r=>(r.output.kind==='fixed'&&r.output.refine<=Number(goal.value))||(profileValue().grade===false&&r.output.kind==='increment'&&r.min_refine<profileValue().min_initial)).map(r=>r.min_refine));
 const safeShadowStages=()=>{
  if(!profile||!shadowHammer()||activeHammer()||!selectedShadowId)return [];
  const p=profileValue(),stages=(p.early_stages??[]).filter(stage=>stage.from>=0&&stage.from<p.min_initial);
  return stages.length===p.min_initial&&stages.every((stage,i)=>stage.from===i&&stage.rate===100&&stage.blessing===0)?stages:[];
 };
 const inferredBasePrice=()=>{
  if(!selectedShadowId)return "";
  const saved=priceEditor.purchasePrice(selectedShadowId);
  if(saved==="")return "";
  if(automatic()){
   // Only an N+0 purchase may inherit the item's shared bare unit price.
   // Core handles every acquisition stage, including the guaranteed +4.
   const purchase=minimumRules?.purchase;
   return purchase&&purchase.grade===0&&purchase.refine===0?saved:"";
  }
  if(activeHammer()||legacyBase()&&Number(initial.value)===0)return saved;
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
 const supportsAttempts=()=>options?.optimizationObjectives?.includes('attempts')===true;
 const supportsOverrides=()=>options?.strategyOverrides===true;
 const dual=()=>routeMode?.value==='compare'&&supportsAttempts();
 const automatic=()=>routeMode?.value==='minimum'||routeMode?.value==='steps'&&supportsAttempts()||dual();
 const highBase=()=>!activeHammer()&&(automatic()?!!minimumRules?.requiredInitial:!exclusiveEquipment()&&profileValue().replacement_from!==null&&Number(goal.value)>profileValue().replacement_from);
 const defaultBlessing=s=>s.blessing>0&&(s.require_blessing||s.from>=blessingFrom());
 const requestFor=(method='mathematical',optimization=null)=>{
  const hammer=activeHammer();
  return {profileId:profile.value,initialRefine:hammer?0:Number(initial.value),initialGrade:Number(initialGrade.value),goalRefine:Number(goal.value),goalGrade:Number(goalGrade.value),blessingFrom:blessingFrom(),selections:automatic()?{}:Object.fromEntries(visibleStages.map(s=>[s.from,selections.get(s.from)])),...(selectedShadowId&&options.equipment?{equipmentId:selectedShadowId}:{}),gradeAt:gradeAt.map(v=>Number(v.value)),method,...(optimization?{optimization}:{}),...(hammer?{hammer:{itemId:hammer.item_id,targetRefine:hammerTarget()}}:{})};
 };
 const guardRequested=()=>!noBreakToggle.disabled&&noBreakToggle.checked;
 function refreshMinimum(){
  if(!automatic())return;
  const generation=++preflightGeneration;
  const current=()=>!closed&&automatic()&&preflightGeneration===generation;
  preflightError=null;math.disabled=sim.disabled=simSteps.disabled=true;priceEditor.node.inert=true;
  preflight=(async()=>{
   try {
    const query=()=>adapter.rules(requestFor('mathematical',{baseMode:purchaseMode(),forbidBreak:guardRequested()}));
    let rules=await query();
    if(!current())return;
    // Leaving a fixed high-level basis restores the previous user-selected
    // grade before asking Core for that grade's actual upper bound.
    if(!rules.requiredInitial&&wasHigh&&normalSelection){
     initialGrade.value=String(Math.min(Number(normalSelection.grade),Number(goalGrade.value)));
     initial.min=String(rules.minInitial);initial.max=String(rules.maxRefine);
     initial.value=normalSelection.refine;wasHigh=false;
     rules=await query();
     if(!current())return;
    }
    minimumRules=rules;sync();
    const candidates=await adapter.candidates(requestFor('mathematical',{baseMode:purchaseMode(),forbidBreak:guardRequested(),excludedItems:[]}));
    if(!current())return;
    fullCandidates=candidates;minimumRules=candidates.rules;
   }catch(error){
    if(!current())return;
    preflightError=error?.message??String(error);
   }finally{
    if(current()){
     preflight=null;priceEditor.node.inert=busy;sync();lastStructureKey=structureKey();
     if(preflightError)status.textContent=t('refine.error.'+preflightError);
     persistSettings();
    }
   }
  })();
  return preflight;
 }
 function resetResults(){optimizedSnapshot=dualSnapshot=null;optimizationNotes=[];results.clear();outputs=[];resultNode.replaceChildren();policySlot.replaceChildren();policySlot.hidden=true;status.textContent='';}
 function sync(){
  const p=profileValue();
  const shadow=shadowHammer(),gradeEnabled=p.grade&&!exclusiveEquipment()&&selectedEquipment()?.gradable!==false;
  const only=exclusiveEquipment(),boxTargets=specialRules().filter(r=>r.box_only&&r.output.kind==='fixed').map(r=>r.output.refine);
  if(only&&boxTargets.length){goal.value=String(Math.max(...boxTargets));goal.disabled=true;if(Number(initial.value)>=Number(goal.value))initial.value=String(specialInitialMin());}
  else goal.disabled=false;
  goal.min=String(Math.min(p.min_initial,...specialRules().filter(r=>r.output.kind==='fixed').map(r=>r.output.refine)));
  if(shadow)goal.value=String(Math.max(p.min_initial,Number(goal.value)));
  hammerRow.hidden=!shadow;
  const hammerLabel=t('refine.useHammer',{refine:hammerTarget()??''});
  hammerToggle.setAttribute('aria-label',hammerLabel);hammerCaption.textContent=hammerLabel;
  hammerToggle.disabled=!shadow||hammerTarget()===null||Number(goal.value)<hammerTarget();
  if(hammerToggle.disabled)hammerToggle.checked=false;
  const hammer=activeHammer(),high=highBase(),highRule=automatic()&&high&&!shadow?minimumRules:null;
  const guardAvailable=automatic()&&(!shadow||!!hammer&&Number(goal.value)>hammerTarget());
  noBreakRow.hidden=!guardAvailable;noBreakToggle.disabled=!guardAvailable;
  const shadowRisk=automatic()&&shadow&&p.replacement_from!==null&&Number(goal.value)>p.replacement_from;
  highRiskWarning.hidden=!highRule&&!shadowRisk;
  highRiskWarning.textContent=highRule
   ?t(highRule.forbidBreakWaived||p.minimum_high?.break_unavoidable?'refine.highBreakWarning':'refine.highMixedRiskWarning',{refine:highRule.requiredInitial.refine})+(highRule.forbidBreakWaived?' '+t('refine.highBreakWaiver'):'')
   :shadowRisk?t('refine.shadowBreakWarning',{refine:p.replacement_from}):'';
  if(automatic()&&minimumRules){
   const rules=minimumRules,required=rules.requiredInitial;
   goal.max=String(rules.maxRefine);
   if(high&&!wasHigh)normalSelection={refine:initial.value,grade:initialGrade.value};
   if(!high&&wasHigh&&normalSelection){initial.value=normalSelection.refine;initialGrade.value=normalSelection.grade;}
   wasHigh=high;
   if(required&&!hammer)initialGrade.value=String(required.grade);
   initial.disabled=!!required;
   initial.min=String(hammer?hammerTarget():rules.minInitial);
   initial.max=String(hammer?hammerTarget():required?rules.maxInitial:initialGrade.value===goalGrade.value?rules.maxRefine:rules.maxInitial);
   initial.value=String(hammer?hammerTarget():Math.max(rules.minInitial,Math.min(rules.maxInitial,required?.refine??Number(initial.value))));
   const basis=purchaseMode()+':'+(purchaseMode()==='automatic'?'0:0':(hammer?'0:0':initialGrade.value+':'+initial.value));
   if(baseGrade!==null&&baseGrade!==basis)clearBasePrice();baseGrade=basis;
  }else if(!automatic()&&!shadow){
   // Reset the native slider domain before restoring from a fixed basis.
   initial.min=String(specialInitialMin());initial.max=String(p.max_refine);
   if(high&&!wasHigh)normalSelection={refine:initial.value,grade:initialGrade.value};
   if(!high&&wasHigh&&normalSelection){initial.value=normalSelection.refine;initialGrade.value=normalSelection.grade;}
   if(high&&!legacyBase()){const basis=goalGrade.value+":"+baseRefine();if(baseGrade!==null&&baseGrade!==basis)clearBasePrice();baseGrade=basis;}
   wasHigh=high;
   const minimum=specialInitialMin();
   initial.disabled=high||(!gradeEnabled&&!legacyBase()&&minimum===p.min_initial);
   initial.min=String(minimum);
   if(Number(initial.value)<minimum)initial.value=String(minimum);
   if(high){
    initial.max=String(p.max_refine);initial.value=String(baseRefine());
   }else if(gradeEnabled){
    const gradeCap=Math.max(...options.gradeSteps.filter(s=>s.grade===Number(initialGrade.value)).map(s=>s.refine));
    const cap=Number(initialGrade.value)===Number(goalGrade.value)?Number(goal.value):Math.min(p.max_refine,gradeCap);
    initial.max=String(Number(initialGrade.value)===Number(goalGrade.value)?p.max_refine:cap);
    if(Number(initial.value)>cap)initial.value=String(cap);
   }else if(initial.disabled)initial.value=String(p.min_initial);
   else if(Number(initial.value)>Number(goal.value))initial.value=String(goal.value);
   if(legacyBase()){const basis=initialGrade.value+':'+initial.value;if(baseGrade!==null&&baseGrade!==basis)clearBasePrice();baseGrade=basis;}
  }else if(!automatic()){
   const minimum=specialInitialMin();initial.max=String(p.max_refine);
   initial.disabled=!!hammer||minimum===p.min_initial;
   initial.min=String(minimum);
   if(initial.disabled)initial.value=String(hammer?hammerTarget():p.min_initial);
   else initial.value=String(Math.max(minimum,Math.min(Number(initial.value),Number(goal.value))));
   const currentBase=hammer?'hammer':initialGrade.value+':'+initial.value;
   if(baseGrade!==null&&baseGrade!==currentBase)clearBasePrice();
   baseGrade=currentBase;
  }
  initialLabel.textContent=t(hammer?'refine.hammerTarget':'refine.initial');
  initial.setAttribute('aria-label',t(hammer?'refine.hammerTarget':'refine.initial'));
  initialRangeLabel.hidden=!!shadow&&initial.disabled;
  initialText.textContent='+'+initial.value;
  initialText.title=hammer?t('q.budgetExpectedRate',{rate:hammerRate(hammer,hammer.weights.slice(Number(initial.value)).reduce((a,b)=>a+b,0))}):'';
  goalText.textContent='+'+goal.value;
  initialGrade.disabled=!gradeEnabled||high||exclusiveEquipment();goalGrade.disabled=!gradeEnabled||exclusiveEquipment();
  if(exclusiveEquipment())initialGrade.value=goalGrade.value="0";
  if(!gradeEnabled){initialGrade.value='0';goalGrade.value='0';}
  if(high&&!hammer)initialGrade.value=goalGrade.value;
  if(Number(initialGrade.value)>Number(goalGrade.value))initialGrade.value=goalGrade.value;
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
  baseModeRow.hidden=!automatic();baseMode.disabled=!automatic();
  baseRow.hidden=automatic()?false:!high&&!hammer&&!legacyBase();
  shadowRow.hidden=!shadow&&!options.equipment;
  if(gearLabel){gearLabel.textContent=t(shadow?'refine.shadowEquipment':'refine.equipment');
   shadowSearch.setAttribute('aria-label',t(shadow?'refine.shadowSearch':'refine.equipmentSearch'));
   shadowSearch.placeholder=t(shadow?'refine.shadowSearch':'refine.equipmentSearch');
   shadowSelect.setAttribute('aria-label',t(shadow?'refine.shadowEquipment':'refine.equipment'));}
  if(!baseRow.hidden){
   const purchase=minimumRules?.purchase??{grade:0,refine:0};
   baseLabel.textContent=automatic()?t(purchaseMode()==='automatic'?'refine.barePrice':'refine.manualBasePrice',{state:stateLabel(purchase)}):t(legacyBase()?"refine.legacyBaseState":"refine.baseState",{refine:baseRefine(),grade:gradeNames[Number(initialGrade.value)]});
   basePrice.setAttribute("aria-label",baseLabel.textContent);
  }
  updateTotals();
  let showsGradeChoices=false;
  gradeAt.forEach((choice,i)=>{
   if(!choice.node)return;
   const visible=!high&&gradeEnabled&&i>=Number(initialGrade.value)&&i<Number(goalGrade.value);
   choice.node.hidden=!visible;choice.radios.forEach(input=>{input.disabled=!visible;});
   showsGradeChoices||=visible;
  });
  gradeRows.hidden=automatic()||!showsGradeChoices;
  const valid=Number(initialGrade.value)<Number(goalGrade.value)||
   Number(initialGrade.value)===Number(goalGrade.value)&&Number(initial.value)<=Number(goal.value);
  syncStages(p,high,valid);
  const availableStart=automatic()||Number(initial.value)>=p.min_initial||!!activeHammer()||visibleStages.some(s=>s.from===Number(initial.value));
  math.disabled=busy||!valid||!availableStart||automatic()&&(!fullCandidates||!!preflight||!!preflightError);
  sim.disabled=math.disabled||automatic()&&!optimizationFresh();simSteps.disabled=sim.disabled;simSteps.hidden=!dual();sim.textContent=t(dual()?'refine.simulateCost':'q.budgetSimulation');
  renderPrices(valid);scheduleMath();
 }
 const structureKey=()=>JSON.stringify([profile.value,routeMode.value,purchaseMode(),selectedShadowId,initial.value,goal.value,initialGrade.value,goalGrade.value,hammerToggle.checked,noBreakToggle.checked,gradeAt.map(g=>g.value)]);
 const changed=()=>{
  const key=structureKey();if(!restoring&&key===lastStructureKey)return preflight;
  // Switching between optimization objectives does not change the lock domain.
  const lockDomain=k=>{const parts=JSON.parse(k);if(parts[1]!=='custom')parts[1]='optimized';return JSON.stringify(parts);};
  if(dual()||!restoring&&(!lastStructureKey||lockDomain(key)!==lockDomain(lastStructureKey)))overrides.clear();resetResults();invalidateMinimum();priceEditor.node.inert=busy||automatic();sync();
  lastStructureKey=structureKey();persistSettings();const pending=refreshMinimum();scheduleMath();return pending;
 };
 function labelFor(id){return formatDisplayName(options.materialNames?.[id]??'#'+id,String(id));}
 function syncStages(p,high,valid){
  if(automatic()){visibleStages=[];stageRows.hidden=true;stageKey="";stageRows.replaceChildren();return;}
  const hammer=activeHammer();
  // Custom routes keep user-selected ores; show every recovery level that
  // any selected or selectable downgrade may reach, not a blessing heuristic.
  let from=hammer?hammerTarget():high?p.replacement_from:Number(initial.value);
  if(Number(initialGrade.value)<Number(goalGrade.value))from=Math.min(from,p.min_initial);
  const entries=[...(p.early_stages??[]),...p.stages];
  const lower=entry=>Math.min(...[entry,...(entry.alternatives??[])].map(o=>o.rate===100?entry.from:entry.from-(o.failure_split?.drop??o.drop??0)));
  if(!hammer&&!exclusiveEquipment()){
   let previous;
   do{previous=from;for(const stage of entries)if(stage.from>=from&&stage.from<Number(goal.value))from=Math.min(from,lower(stage));}while(previous!==from);
  }
  const thresholds=gradeAt.filter((_,i)=>i>=Number(initialGrade.value)&&i<Number(goalGrade.value)).map(v=>Number(v.value));
  const terminal=Math.max(Number(goal.value),...thresholds);
  const ordinary=new Map([...(hammer?p.early_stages??[]:[]),...p.stages].map(s=>[s.from,s]));
  const stages=[];
  if(valid)for(let level=from;level<terminal;level++){
   const s=exclusiveEquipment()?undefined:ordinary.get(level);
   const special=specialAt(level,terminal);
   if(s||special.length)stages.push({...s,from:level,special,ordinary:!!s});
  }
  visibleStages=stages;
  const key=JSON.stringify([p.id,selectedShadowId,stages.map(s=>[s.from,s.ordinary,s.special.map(r=>r.item_id)])]);
  if(key===stageKey)return;
  stageKey=key;stageRows.hidden=!stages.length;
  const showBlessing=stages.some(s=>s.blessing>0||s.special.some(r=>r.materials.length>1));stageRows.setAttribute('data-blessing',showBlessing?'available':'none');
  stageRows.replaceChildren(...stages.map(s=>{
   const ores=s.ordinary?[s,...(s.alternatives??[])]:[];
   const choices=[...ores.map(o=>({id:o.item_id,label:labelFor(o.item_id)+' · '+o.rate+'%'})),...s.special.map(r=>({id:r.item_id,label:labelFor(r.item_id)+' · 100%'}))];
   const specialChoice=id=>s.special.find(r=>String(r.item_id)===String(id));
   let current=selections.get(s.from);
   if(!current||!choices.some(o=>String(o.id)===String(current.itemId))){
    // Below the ordinary start, prefer an eligible item-specific recipe;
    // otherwise bridge directly to the verified ordinary baseline (e.g. +7).
    // This avoids defaulting to a +5 then +6 then +7 voucher chain.
    const specific=s.special.find(r=>r.target_ids?.some(id=>String(id)===selectedShadowId));
    const bridge=s.special.find(r=>specialOutcome(r,s.from)===Math.min(p.legacy_protection_floor??p.min_initial,terminal));
    const shortcut=s.from===Number(initial.value)&&s.from<(p.legacy_protection_floor??p.min_initial)?specific??bridge:null;
    current={itemId:shortcut?.item_id??ores[0]?.item_id??specific?.item_id??bridge?.item_id??choices[0].id,blessing:!!defaultBlessing(s)};
   }
   if(specialChoice(current.itemId))current.blessing=false;
   selections.set(s.from,current);
   let linkCell,bless,methodLabel,stepLabel;
   const ore=select(choices,'refine.ore',()=>{
    const wasSpecial=!!specialChoice(current.itemId);current.itemId=Number(ore.value);
    if(specialChoice(current.itemId))current.blessing=false;else if(wasSpecial)current.blessing=!!defaultBlessing(s);
    resetResults();paintMethod();if(legacyBase())syncStages(p,high,valid);renderPrices(true);persistSettings();scheduleMath();
   });ore.value=String(current.itemId);ore.disabled=choices.length===1;
   bless=el('input',{type:'checkbox','aria-label':t('refine.blessing'),onchange:e=>{current.blessing=e.target.checked;resetResults();if(legacyBase())syncStages(p,high,valid);renderPrices(true);persistSettings();scheduleMath();}});
   const oreLink=()=>itemReference({element:el,t,id:String(current.itemId),content:el('span',{text:'↗'}),iconOnly:true,open:adapter.openItem,onError:openError});
   linkCell=el('span',{class:'refinement-ore-link'});
   stepLabel=el('span',{});
   methodLabel=el('span',{});
   const blessLabel=el('label',{class:'refinement-blessing'},[bless,methodLabel]);
   function paintMethod(){
    const special=specialChoice(current.itemId);
    const next=special?specialOutcome(special,s.from):s.from+1;
    stepLabel.textContent='+'+s.from+' → +'+next;
    // Keep ordinary checkbox square and only present a fixed material list for special routes.
    bless.checked=current.blessing;bless.disabled=!!special||!s.blessing||s.require_blessing;bless.hidden=!!special||!s.blessing;
    methodLabel.textContent=special?special.materials.filter(m=>m.item_id!==special.item_id).map(m=>labelFor(m.item_id)+' ×'+m.quantity).join('、'):s.blessing?t('refine.blessing')+' ×'+s.blessing:'';
    blessLabel.hidden=!methodLabel.textContent;
    linkCell.replaceChildren(oreLink());
   }
   paintMethod();
   return el('div',{class:'refinement-stage-row'},[stepLabel,ore,linkCell,...(showBlessing?[blessLabel]:[])]);
  }));
 }
 function candidatePriceIds(){
  const ids=fullCandidates?.materialIds??[];
  // Only ordering is local; Core membership remains authoritative.
  const index=new Map(specialRules().map((r,i)=>[r.item_id,i]));
  return [...ids].sort((a,b)=>(index.get(a)??-1)-(index.get(b)??-1)||a-b);
 }
 function optimizationInputs(objective=routeMode.value==='steps'?'attempts':'cost'){return {baseMode:purchaseMode(),...(supportsAttempts()?{objective}:{}),...(supportsOverrides()?{overrides:dual()?[]:[...overrides.values()].sort((a,b)=>choiceKey(a).localeCompare(choiceKey(b)))}:{}),...priceEditor.optimizationPrices(candidatePriceIds(),currentBasePrice()),forbidBreak:guardRequested()};}
 const expectedAttempts=data=>data.optimization?.expectedAttempts?formatBudgetExact(data.optimization.expectedAttempts):formatBudgetQuantity(data.attempts);
 function optimizationFresh(){const fresh=(snapshot,inputs)=>!!snapshot&&JSON.stringify(inputs)===snapshot.signature&&priceEditor.quoteKey(candidatePriceIds())===snapshot.quote.key;return fresh(optimizedSnapshot,optimizationInputs())&&(!dual()||fresh(dualSnapshot,optimizationInputs('attempts')));}
 function renderPrices(valid=true){
  if(automatic()&&!fullCandidates&&!preflightError)return;
  const ids=new Set();
  if(valid&&automatic()){for(const id of candidatePriceIds())ids.add(id);}
  else if(valid){
   for(const stage of visibleStages){
    const choice=selections.get(stage.from);
    if(choice){const special=stage.special?.find(r=>String(r.item_id)===String(choice.itemId));if(special)for(const m of special.materials)ids.add(m.item_id);else{ids.add(choice.itemId);if(choice.blessing&&stage.blessing>0&&options.blessingItemId)ids.add(options.blessingItemId);}}
   }
   for(let i=Number(initialGrade.value);i<Number(goalGrade.value);i++){
    const step=options.gradeSteps.find(s=>s.grade===i&&s.refine===Number(gradeAt[i].value));
    if(step)ids.add(step.item_id);
   }
   const hammer=activeHammer();if(hammer)ids.add(hammer.item_id);
   for(const stage of safeShadowStages())ids.add(stage.item_id);
  }
  const planned={materials:[...ids].map(id=>({itemId:String(id),name:options.materialNames?.[id]??'#'+id}))};
  priceEditor.setExclusionCandidates(valid&&automatic()?candidatePriceIds():[]);
  priceEditor.render([planned,...results.values()]);
 }
 function fillRange(node,min,max,value){
  node.min=String(min);node.max=String(max);node.step='1';
  node.value=String(Math.max(min,Math.min(max,value)));
 }
 function persistSettings(){
  if(restoring||!profile||!baseMode||!initial||!goal||!shadowSelect)return;
  const value={profileId:profile.value,equipmentId:selectedShadowId,routeMode:routeMode.value,baseMode:purchaseMode(),
   initial:Number(initial.value),goal:Number(goal.value),initialGrade:Number(initialGrade.value),goalGrade:Number(goalGrade.value),
   gradeAt:gradeAt.map(v=>Number(v.value)),hammer:hammerToggle.checked,noBreak:noBreakToggle.checked,basePrice:basePriceRaw,
   normalSelection,wasHigh,selections:[...selections],overrides:[...overrides.values()],excluded:priceEditor.exclusions()};
  const serialized=JSON.stringify(value);
  if(serialized!==lastSettings&&writeJsonPreference(REFINEMENT_SETTINGS_KEY,value))lastSettings=serialized;
 }
 function restoreSettings(){
  const saved=readJsonPreference(REFINEMENT_SETTINGS_KEY);
  if(!saved||!options.profiles.some(p=>p.id===saved.profileId))return false;
  const p=options.profiles.find(p=>p.id===saved.profileId);
  const bounded=(n,min,max,fallback)=>Number.isInteger(n)?Math.max(min,Math.min(max,n)):fallback;
  profile.value=p.id;
  fillRange(initial,p.min_initial,p.max_refine,bounded(saved.initial,0,p.max_refine,p.min_initial));
  fillRange(goal,p.min_initial,p.max_refine,bounded(saved.goal,p.min_initial,p.max_refine,Math.min(p.max_refine,12)));
  // Some vouchers legally enter below min_initial; restore the selection
  // before Core/style normalization checks the actual availability.
  initial.min=String(0);initial.value=String(bounded(saved.initial,0,p.max_refine,p.min_initial));
  routeMode.value=saved.routeMode==='compare'?(supportsAttempts()?'compare':'minimum'):saved.routeMode==='steps'?(supportsAttempts()?'steps':'minimum'):saved.routeMode==='minimum'?'minimum':'custom';
  if(supportsOverrides()&&Array.isArray(saved.overrides))for(const c of saved.overrides){if(['acquisition','refinement'].includes(c?.phase)&&Number.isInteger(c?.from?.grade)&&Number.isInteger(c?.from?.refine)&&typeof c.method==='string'&&Number.isSafeInteger(c.itemId))overrides.set(choiceKey(c),{phase:c.phase,from:c.from,method:c.method,itemId:c.itemId});}
  baseMode.value=saved.baseMode==='manual'?'manual':'automatic';
  goalGrade.value=String(p.grade?bounded(saved.goalGrade,0,gradeNames.length-1,0):0);
  initialGrade.value=String(p.grade?bounded(saved.initialGrade,0,Number(goalGrade.value),0):0);
  gradeAt.forEach((c,i)=>{
   const value=String(saved.gradeAt?.[i]??'');
   if(options.gradeSteps.some(s=>s.grade===i&&String(s.refine)===value)){c.value=value;c.radios.forEach(r=>{r.checked=String(r.value)===value;});}
  });
  const equipment=(options.equipment??options.shadowEquipment??[]).find(x=>x.id===saved.equipmentId&&(!x.profileId||x.profileId===p.id));
  selectedShadowId=equipment?.id??'';
  hammerToggle.checked=saved.hammer===true;noBreakToggle.checked=saved.noBreak===true;
  basePriceRaw=typeof saved.basePrice==='string'&&/^\d{0,39}$/.test(saved.basePrice)?saved.basePrice:'';
  basePrice.value=basePriceRaw.replace(/\B(?=(\d{3})+(?!\d))/g,',');
  if(saved.normalSelection&&/^\d+$/.test(saved.normalSelection.refine)&&/^\d+$/.test(saved.normalSelection.grade)){
   normalSelection={refine:String(bounded(Number(saved.normalSelection.refine),0,p.max_refine,p.min_initial)),grade:String(bounded(Number(saved.normalSelection.grade),0,gradeNames.length-1,0))};
   wasHigh=saved.wasHigh===true;
  }
  if(Array.isArray(saved.selections))for(const entry of saved.selections){
   const [from,choice]=Array.isArray(entry)?entry:[];
   if(Number.isInteger(from)&&from>=0&&from<=p.max_refine&&Number.isSafeInteger(choice?.itemId)&&choice.itemId>0&&typeof choice.blessing==='boolean')selections.set(from,{itemId:choice.itemId,blessing:choice.blessing});
  }
  priceEditor.restoreExclusions(saved.excluded);
  renderShadowChoices();return true;
 }
 function chooseProfile(keepEquipment=false){
  const p=profileValue();
  fillRange(initial,p.min_initial,p.max_refine,p.min_initial);
  fillRange(goal,p.min_initial,p.max_refine,Math.min(p.max_refine,12));
  hammerToggle.checked=false;
  initialGrade.value=goalGrade.value='0';selections.clear();stageKey='';clearBasePrice();wasHigh=false;normalSelection=null;baseGrade=null;
  if(keepEquipment!==true){selectedShadowId="";shadowSearch.value="";}
  // For a profile with verified vouchers that reach the normal start, start
  // at their legal base instead of assuming that +7 is already acquired.
  // A user can still choose the existing +7 base to exclude the voucher.
  if(!shadowHammer()){
   const minimum=specialInitialMin();initial.min=String(minimum);initial.value=String(minimum);
  }
  renderShadowChoices();return changed();
 }
 function renderShadowChoices(){
  const matches=itemSearch(shadowSearch.value,{split:false});
  const legacy=options.shadowEquipment??[],all=options.equipment??legacy;
  const choices=all.filter(item=>{
   if(item.id===selectedShadowId)return true;
   if(!options.equipment&&!(profile.value==="shadowWeapon"?item.weapon:profile.value==="shadowArmor"&&item.armor))return false;
   return matches(item.id,item.name)&&(shadowSearch.value.trim()!==''||!options.equipment||item.profileId===profile.value);
  });
  // Search the complete inventory but only render a bounded list of matches.
  const shown=choices.slice(0,200);
  const selected=choices.find(item=>item.id===selectedShadowId);
  if(selected&&!shown.includes(selected))shown.unshift(selected);
  shadowSelect.replaceChildren(el("option",{value:"",text:t("refine.shadowUnspecified")}),...shown.map(item=>el("option",{value:item.id,text:formatDisplayName(item.name,item.id,{includeId:true})})));
  shadowSelect.value=selectedShadowId;
 }
 function updateTotals(){
  if(shadowInfo&&options&&profile){
   const item=selectedEquipment(),price=item?priceEditor.purchasePrice(item.id):"";
   shadowInfo.hidden=!item;
   if(item)shadowInfo.replaceChildren(itemReference({element:el,t,id:item.id,content:priceEditor.priceStatus(price===""?null:formatBudgetQuantity(price,true)+' Zeny',t("refine.savedPriceLabel")),open:adapter.openItem,onError:openError,focusPrice:true}));
   const inferred=inferredBasePrice();
   basePrice.placeholder=inferred!==""?formatBudgetQuantity(inferred,true):t('q.budgetUnpriced');
   basePrice.title=!automatic()&&inferred!==""&&!activeHammer()&&!legacyBase()?t("refine.shadowInferredPrice",{amount:formatBudgetQuantity(inferred,true)}):"";
  }
  for(const report of outputs)report.update();
  if(automatic()){
   const fresh=optimizationFresh();
   for(const {note,policy} of optimizationNotes){note.hidden=fresh;if(policy)policy.hidden=!fresh&&!overrides.size;}
   policySlot.hidden=(!fresh&&!overrides.size)||!policySlot.children.length;
   if(!busy&&!math.disabled)sim.disabled=simSteps.disabled=!fresh;
  }
  scheduleMath();
 }
 // The mathematical Core result already traverses the selected policy from
 // the initial state, including every nonzero-probability recovery transition.
 // Its action rows are the reachable projection (even counts rounded to 0.00).
 // The larger signed strategy array is a receipt for simulation, never a UI list.
 function strategyPanel(data,editable=true){
  if(!Array.isArray(data.optimization?.strategy)||!Array.isArray(data.actions))return null;
  const p=profileValue(),gradeEnabled=p.grade&&!exclusiveEquipment()&&selectedEquipment()?.gradable!==false;
  const graph=eligibleCandidates?.actions??fullCandidates?.actions??[];
  const stateLabel=state=>(gradeEnabled?gradeNames[state.grade]+' ':'')+'+'+state.refine;
  const material=(id,quantity)=>el('span',{class:'refinement-strategy-material'},[
   itemReference({element:el,t,id:String(id),content:el('span',{text:labelFor(id)}),open:adapter.openItem,onError:openError}),
   ...(quantity!=null&&Number(quantity)!==1?[el('span',{text:' ×'+quantity})]:[])
  ]);
  const rowFor=(action,phase)=>{
   const {from,method}=action,itemId=action.specialItemId??action.selectedItemId??action.itemId;
   const ordinary=method==='refine'||method==='refineBlessed',blessing=method==='refineBlessed';
   const match=c=>c.phase===phase&&c.from.grade===from.grade&&c.from.refine===from.refine&&String(c.itemId)===String(itemId);
   const candidate=graph.find(c=>match(c)&&c.method===method);
   const materials=candidate?.materials??[];
   const blessedCandidate=ordinary?graph.find(c=>match(c)&&c.method==='refineBlessed'):null;
   const blessingQty=blessedCandidate?.materials.find(m=>m.itemId===options.blessingItemId)?.quantity??0;
   const next=candidate?.outcomes.find(o=>o.success)?.next;
   let destination=method==='hammer'&&data.hammer?t('refine.strategyHammerTarget',{refine:data.hammer.targetRefine}):next?stateLabel(next):'';
   const range=action.range??candidate?.range??0;
   const weight=action.weight??candidate?.outcomes.filter(o=>o.success).reduce((n,o)=>n+o.weight,0)??0;
   const primaryQty=materials.find(m=>String(m.itemId)===String(itemId))?.quantity??1;
   const extra=materials.filter(m=>String(m.itemId)!==String(itemId)&&!(ordinary&&m.itemId===options.blessingItemId)).map(m=>m.itemId===null?el('span',{class:'refinement-strategy-material',text:formatBudgetQuantity(String(m.quantity),true)+' Zeny'}):material(m.itemId,m.quantity));
   const rate=range>0?(100*weight/range).toLocaleString('en-US',{maximumFractionDigits:3})+'%':'—';
   const label=(itemId==null?t('refine.action.'+method):labelFor(itemId))+(primaryQty!==1?' ×'+primaryQty:'')+' · '+rate;
   const stepLabel=stateLabel(from)+(destination?' → '+destination:'');
   const linkCell=el('span',{class:'refinement-ore-link'},itemId==null?[]:[itemReference({element:el,t,id:String(itemId),content:el('span',{text:'↗'}),iconOnly:true,open:adapter.openItem,onError:openError})]);
   const buildRow=(value,protection)=>el('div',{class:'refinement-stage-row refinement-route-readonly','data-route-phase':phase,'data-route-method':method,'data-route-grade':from.grade,'data-route-refine':from.refine},[
    el('span',{class:'refinement-route-state',text:stepLabel}),value,linkCell,protection
   ]);
   if(!editable)return buildRow(el('div',{class:'refinement-route-value'},[el('span',{text:label,title:label})]),el('span',{class:'refinement-strategy-extra'},ordinary&&blessingQty?[el('span',{text:blessing?t('refine.blessing')+' ×'+blessingQty:t('refine.noBlessing')})]:extra));
   const key=choiceKey({phase,from}),original=originalStrategy?.find(c=>choiceKey(c)===key);
   const choices=graph.filter(c=>c.phase===phase&&c.from.grade===from.grade&&c.from.refine===from.refine);
   const isOre=c=>c.method==='refine'||c.method==='refineBlessed';
   const groupKey=c=>isOre(c)?'ore:'+c.itemId:actionKey(c);
   const groups=new Map();
   for(const c of choices){const k=groupKey(c);if(!groups.has(k))groups.set(k,[]);groups.get(k).push(c);}
   const group=groups.get(groupKey({method,itemId}))??[];
   const unblessed=group.find(c=>c.method==='refine');
   const blessed=group.find(c=>c.method==='refineBlessed');
   const prefer=(entries,wantsBlessing)=>entries.find(c=>c.method===(wantsBlessing?'refineBlessed':'refine'))??entries[0];
   const candidateLabel=(c,oreOnly=false)=>labelFor(c.itemId)+' · '+t('refine.action.'+(oreOnly&&isOre(c)?'refine':c.method))+' · '+(100*c.outcomes.filter(o=>o.success).reduce((n,o)=>n+o.weight,0)/c.range).toLocaleString('en-US',{maximumFractionDigits:3})+'%';
   const commitChoice=c=>{
    if(!c)return;
    if(original&&actionKey(c)===actionKey(original))overrides.delete(key);
    else overrides.set(key,{phase:c.phase,from:c.from,method:c.method,itemId:c.itemId});
    persistSettings();results.delete('simulation');updateTotals();scheduleMath();
   };
   const routeSelect=el('select',{'aria-label':t('refine.strategyChoice')+' '+stepLabel,title:label,disabled:groups.size<=1,onchange:e=>{
    const entries=groups.get(e.target.value);if(entries?.length)commitChoice(prefer(entries,blessing));
   }},[...groups].map(([k,entries])=>el('option',{value:k,text:candidateLabel(prefer(entries,blessing),true)})));
   routeSelect.value=groupKey({method,itemId});
   const originalLabel=original?choices.find(c=>actionKey(c)===actionKey(original)):null;
   const modified=overrides.has(key)||original&&actionKey(original)!==actionKey({method,itemId});
   const locked=overrides.has(key);
   const lockToggle=el('button',{type:'button',class:'refinement-strategy-lock','aria-label':t(locked?'refine.unlockStage':'refine.lockStage')+' '+stepLabel,'aria-pressed':String(locked),title:t(locked?'refine.unlockStage':'refine.lockStage'),text:locked?'🔒':'🔓',onclick:()=>{
    if(overrides.has(key))overrides.delete(key);
    else if(candidate)overrides.set(key,{phase:candidate.phase,from:candidate.from,method:candidate.method,itemId:candidate.itemId});
    persistSettings();results.delete('simulation');updateTotals();scheduleMath();
   }});
   const readonly=el('div',{class:'refinement-route-value'},[
    ...(supportsOverrides()&&choices.length>1?[el('div',{class:'refinement-route-choice'},[routeSelect,lockToggle])]:[el('span',{text:label,title:label})]),
    ...(modified?[el('small',{class:'muted',text:t('refine.strategyOriginal',{choice:originalLabel?candidateLabel(originalLabel):t('refine.strategyNotReached')})})]:[])
   ]);
   // Blessing is an independent binary choice only when both variants of this
   // ore are legal in the Core graph; a forced option is visibly read-only.
   const protection=ordinary&&blessingQty?el('label',{class:'refinement-blessing'},[
    el('input',{type:'checkbox',checked:blessing,disabled:!supportsOverrides()||!unblessed||!blessed,'aria-label':t('refine.blessing'),onchange:e=>commitChoice(e.target.checked?blessed:unblessed)}),
    el('span',{text:t('refine.blessing')+' ×'+blessingQty})
   ]):el('span',{class:'refinement-strategy-extra'},extra);
   return buildRow(readonly,protection);
  };
  const order=(a,b)=>a.from.grade-b.from.grade||a.from.refine-b.from.refine;
  const acquired=(data.acquisition?.strategyIndices??[]).map(i=>data.optimization.strategy[i]).filter(a=>a?.phase==='acquisition'&&a.method!=='purchase').sort(order).map(a=>rowFor(a,'acquisition'));
  const rows=[...data.actions].sort(order).map(a=>rowFor(a,'refinement'));
  return el('details',{class:'refinement-strategy',open:true,hidden:!optimizationFresh()},[
   el('summary',{text:t(data.optimization.constrained?'refine.strategyEditedTitle':data.optimization.objective==='attempts'?'refine.strategyStepsTitle':'refine.strategyTitle')}),
   ...(editable&&overrides.size&&originalMetrics?.cost!=null?[el('p',{class:'muted',text:t(routeMode.value==='steps'?'refine.strategyOriginalAttempts':'refine.strategyOriginalCost',{cost:formatBudgetQuantity(originalMetrics.cost,true),attempts:originalMetrics.attempts})})]:[]),
   ...(editable&&overrides.size?[button(t('refine.resetStrategy'),()=>{overrides.clear();persistSettings();results.delete('simulation');updateTotals();scheduleMath();})]:[]),
   ...(acquired.length?[el('h4',{class:'muted',text:t('refine.phaseAcquisition')}),el('div',{class:'refinement-matrix refinement-acquisition-matrix'},acquired)]:[]),
   ...(rows.length?[...(data.acquisition?[el('h4',{class:'muted',text:t('refine.phaseRefinement')})]:[]),el('p',{class:'muted',text:t('refine.strategyRecovery')}),el('div',{class:'refinement-matrix refinement-strategy-matrix'},rows)]:[el('p',{class:'muted',text:t('refine.strategyAtGoal')})])]);
 }
 function renderOverrideRepair(){
  // Core rejected a lock or the constrained graph. No new policy is valid.
  // Expose explicit removal controls even when a saved strategy has not
  // produced a result in this window. Never silently discard user choices.
  const release=key=>{if(key===null)overrides.clear();else overrides.delete(key);persistSettings();resetResults();scheduleMath();};
  policySlot.replaceChildren(el('details',{class:'refinement-strategy',open:true},[
   el('summary',{text:t('refine.strategyRepair')}),
   ...[...overrides].map(([key,c])=>el('div',{class:'refinement-stage-row'},[
    el('span',{text:t(c.phase==='acquisition'?'refine.phaseAcquisition':'refine.phaseRefinement')+' '+stateLabel(c.from)}),
    el('span',{text:labelFor(c.itemId)+' · '+t('refine.action.'+c.method)}),
    button(t('refine.removeLock'),()=>release(key))
   ])),
   button(t('refine.resetStrategy'),()=>release(null))
  ]));policySlot.hidden=false;
 }
 function render(){
  resultNode.replaceChildren();policySlot.replaceChildren();policySlot.hidden=true;outputs=[];optimizationNotes=[];
  const panels=[];
  const entries=dual()?[['mathematical','cost','mathematical'],['mathematical','attempts','mathematical-steps'],['simulation','cost','simulation'],['simulation','attempts','simulation-steps']]:[['mathematical',null,'mathematical'],['simulation',null,'simulation']];
  for(const [method,objective,key] of entries){
   const data=results.get(key);if(!data)continue;
   const mathResult=method==='simulation'?results.get(objective==='attempts'?'mathematical-steps':'mathematical'):null;
   // Mathematical strategies may compare to one another. A sampled run
   // always compares to the expectation of the exact strategy it replayed.
   const other=dual()&&method==='mathematical'?results.get(method+(objective==='cost'?'-steps':'')):null;
   const snapshot=objective==='attempts'?dualSnapshot:optimizedSnapshot;
   const differenceAgainst=method==='simulation'?mathResult:other;
   const differenceLabel=t(other?'refine.deltaOther':'refine.deltaExpected');
   const attemptsDelta=differenceAgainst&&data.acquisition?.totalCost&&differenceAgainst.acquisition?.totalCost
    ?signedBudgetDifference(data.optimization.expectedAttempts??{numerator:data.attempts,denominator:'1'},differenceAgainst.optimization.expectedAttempts??{numerator:differenceAgainst.attempts,denominator:'1'}):null;
   const qtyCell=(value,expected,zeny=false)=>{
    const luck=expected==null?null:budgetLuck(value,expected);
    return el('td',{},[el('span',{text:formatBudgetQuantity(value,zeny)}),...(luck?[el('span',{class:'enchant-budget-luck',text:luckIcons[luck],title:t('q.budgetLuck.'+luck)+' · '+formatBudgetQuantity(expected,zeny),role:'img'})]:[]),...(expected!=null?[el('small',{class:'budget-quantity-difference'},[differenceNode(el,decimalBudgetDifference(value,expected,zeny))])]:[])]);
   };
   let reportNode;
   if(data.acquisition&&data.optimization&&snapshot){
    reportNode=refinementAcquisitionReport({element:el,t,adapter,priceEditor,data,comparisonResult:differenceAgainst,simulation:method==='simulation',quote:snapshot.quote,differenceLabel,baseName:selectedEquipment()?.name??t('refine.baseEquipment'),stateLabel,onError:openError});
   }else{
   const base=!/^0+(?:\.0+)?$/.test(data.baseEquipmentCount)?{
    label:((legacyBase()?selectedEquipment():selectedShadow())?.name? (legacyBase()?selectedEquipment():selectedShadow()).name+' · ':'')+t('refine.baseCopies',{refine:baseRefine()}),quantity:data.baseEquipmentCount,price:currentBasePrice,
    quantityCell:()=>qtyCell(data.baseEquipmentCount,mathResult?.baseEquipmentCount)
   }:null;
   const report=priceEditor.report({materials:data.materials,expectedMaterials:mathResult?.materials??null,base,
    authoritativeTotal:method==='mathematical'&&data.optimization?()=>optimizationFresh()?data.optimization.expectedCost?.roundedZeny:null:null,
    materialCell:m=>el('td',{},[itemReference({element:el,t,id:m.itemId,content:el('span',{text:formatDisplayName(m.name,m.itemId,{includeId:true})}),open:adapter.openItem,onError:openError})]),
    quantityCell:(m,expected)=>qtyCell(m.quantity,expected,m.itemId===null)
   });
   outputs.push(report);reportNode=report.node;
   }
   const outcomeColumns=data.hammer?['stay','drop','replace','other']:['stay','drop','replace'];
   const outcomeFields={stay:'stayFailures',drop:'dropFailures',replace:'breakFailures',other:'otherFailures'};
   const outcome=(a,kind)=>a.method==='hammer'?(kind==='drop'?data.hammer?.downgrades:kind==='other'?data.hammer?.otherFailures:'0')??'0':a[outcomeFields[kind]]??(a.failure?.kind===kind?a.failures:'0');
   const assumptions=new Map();
   for(const a of data.actions.filter(a=>a.failure?.kind==='mixed')){
    const f=a.failure,levels=a.from.refine-f.refine,rate=100*f.breakWeight/f.range;
    if(!Number.isFinite(rate))continue;
    const format=n=>n.toLocaleString('en-US',{maximumFractionDigits:4});
    const values={levels,breakRate:format(rate),dropRate:format(100-rate)};
    assumptions.set(JSON.stringify(values),t('refine.mixedFailureAssumption',values));
   }
   const actionRows=data.actions.map(a=>el('tr',{},[el('td',{text:a.method==='hammer'?'→ +'+data.hammer.targetRefine:(profileValue().grade?gradeNames[a.from.grade]+' ':'')+'+'+a.from.refine}),el('td',{},[a.specialItemId?itemReference({element:el,t,id:a.specialItemId,content:el('span',{text:labelFor(a.specialItemId)+' → +'+a.successRefine}),open:adapter.openItem,onError:openError}):data.optimization&&a.selectedItemId?itemReference({element:el,t,id:a.selectedItemId,content:el('span',{text:labelFor(a.selectedItemId)+' · '+t('refine.action.'+a.method)}),open:adapter.openItem,onError:openError}):el('span',{text:t('refine.action.'+a.method)})]),el('td',{text:formatBudgetQuantity(a.attempts)}),budgetSuccessCell({element:el,t,action:a,simulation:method==='simulation'}),...outcomeColumns.map(kind=>el('td',{text:formatBudgetQuantity(outcome(a,kind))}))]));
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
    el('table',{class:'analysis-table enchant-budget-actions'},[el('thead',{},[el('tr',{},['refine.stage','q.budgetExpectedRateLabel','q.budgetAttempts'].map(key=>el('th',{text:t(key)})))]),el('tbody',{},data.hammer.outcomes.map((n,i)=>el('tr',{},[el('td',{text:'+'+i}),el('td',{text:hammerRate(activeHammer(),activeHammer().weights[i]??0)+'%'}),el('td',{text:formatBudgetQuantity(n)})])))])
   ]):null;
   const optimizationNote=data.optimization?el('p',{class:'muted',text:t(data.optimization.constrained?'refine.optimizationConstrained':data.optimization.objective==='attempts'?'refine.optimizationSteps':'refine.optimizationExact')+(data.optimization.unpricedCandidates||data.optimization.unpricedBase?' · '+t('refine.optimizationPartial',{count:data.optimization.unpricedCandidates+(data.optimization.unpricedBase?1:0)}):'')}):null;
   const stale=data.optimization?el('p',{class:'muted',text:t('refine.optimizationStale'),hidden:optimizationFresh()}):null;
   const policy=method==='mathematical'&&automatic()?strategyPanel(data,!dual()):null;
   if(stale)optimizationNotes.push({note:stale,policy});
   if(policy){panels.push(policy);policySlot.hidden=policy.hidden;}
   resultNode.append(el('section',{class:'enchant-budget-case','data-refinement-objective':objective??'single','data-refinement-method':method},[
    el('h4',{class:'budget-case-title',text:t(method==='mathematical'?'q.budgetMath':'q.budgetSimulation')+(objective?' · '+t(objective==='cost'?'refine.routeMinimum':'refine.routeSteps'):'')}),
    el('p',{class:'muted refinement-attempts',title:method==='mathematical'&&data.optimization?.expectedAttempts?data.optimization.expectedAttempts.numerator+'/'+data.optimization.expectedAttempts.denominator:undefined},[
     el('span',{text:t(method==='mathematical'?'refine.expectedAttempts':'refine.attempts',{count:method==='mathematical'?expectedAttempts(data):formatBudgetQuantity(data.attempts)})}),
     ...(attemptsDelta!==null?[el('span',{class:'refinement-attempts-delta',title:differenceLabel+' · '+t('refine.deltaAttempts')},[differenceNode(el,attemptsDelta)])]:[])
    ]),
    ...(data.hammer?.finalRefine!=null?[el('p',{text:t('refine.hammerFinal',{refine:data.hammer.finalRefine})})]:[]),
    ...(optimizationNote?[optimizationNote,stale]:[]),...[...assumptions.values()].map(text=>el('p',{class:'muted',text})),reportNode,
    el('details',{open:true},[el('summary',{text:t(data.acquisition?'refine.refinementActions':'q.budgetActions')}),table(['refine.stage','q.budgetAction','q.budgetAttempts','q.budgetSuccesses','refine.failureStay','refine.failureDrop','refine.failureBreak',...(data.hammer?['refine.failureOther']:[])],actionRows,'enchant-budget-actions')]),...(hammerDetails?[hammerDetails]:[])
   ]));
  }
  policySlot.replaceChildren(...panels);policySlot.setAttribute('data-comparison',dual()?'true':'false');resultNode.setAttribute('data-comparison',dual()?'true':'false');
  renderPrices();updateTotals();
 }
 async function cancel(){
  const run=trial;
  if(!run||run.cancelled)return;run.cancelled=true;stop.disabled=true;
  if(!closed)status.textContent=t('q.budgetCancelling');
  if(run.id!==null)await adapter.budgetCancel(run.id).catch(error=>{if(!closed&&trial===run){run.cancelled=false;stop.disabled=false;status.textContent=String(error?.message??error);}});
 }
 function mathKey(){
  if(!options||!profile||!routeMode||!initial||!goal||!stageRows||math.disabled||preflight||restoring)return null;
  const inputs=automatic()?optimizationInputs():null;
  return JSON.stringify([requestFor('mathematical',inputs),automatic()?priceEditor.quoteKey(candidatePriceIds()):null,dual()]);
 }
 function scheduleMath(){
  if(closed||busy||restoring||autoDelay===null)return;
  const key=mathKey();if(!key||key===lastMathKey)return;
  clearTimeout(mathTimer);mathTimer=setTimeout(()=>{mathTimer=null;if(mathKey()===key&&key!==lastMathKey)void calculate('mathematical');},autoDelay);
 }
 async function calculate(method,forced=false,objective='cost'){
  if(busy||closed||automatic()&&method==='simulation'&&!optimizationFresh())return;
  const auto=automatic();
  if(auto&&preflight)await preflight;
  if(auto!==automatic())return;
  if(closed||busy||auto&&(!fullCandidates||preflightError))return;
  const calculationKey=method==='mathematical'?mathKey():null;
  if(method==='mathematical'){if(!forced&&(!calculationKey||calculationKey===lastMathKey))return;lastMathKey=calculationKey;clearTimeout(mathTimer);}
  const comparison=dual(),simSnapshot=comparison&&objective==='attempts'?dualSnapshot:optimizedSnapshot;
  const snapshot=auto?(method==='simulation'?simSnapshot.inputs:optimizationInputs()):null;
  const quote=auto?(method==='simulation'?simSnapshot.quote:priceEditor.quoteSnapshot(candidatePriceIds())):null;
  if(auto&&method==='mathematical'){optimizedSnapshot=dualSnapshot=null;results.delete('simulation');results.delete('simulation-steps');}
  busy=true;form.inert=true;priceEditor.node.inert=true;sync();status.textContent=t('q.loading');
  const run=method==='simulation'?{id:null,cancelled:false,animation:createWaitAnimation({mount:()=>form,scoped:true,showAfter:300})}:null;
  trial=run;stop.hidden=!run;stop.disabled=false;run?.animation.start();
  try{
   if(run){run.id=await adapter.budgetBegin();if(run.cancelled||closed){await adapter.budgetCancel(run.id);if(!closed)status.textContent=t('q.budgetCancelled');return;}}
   const request=requestFor(method,snapshot?{...snapshot,...(method==='simulation'?{strategy:simSnapshot.strategy}:{})}:null);
   if(auto&&method==='mathematical'){
    // Keep the complete legal alternatives visible even after a strategy
    // override. Only the mathematical solve consumes the locked choices.
    const inputs=supportsOverrides()?{...snapshot,overrides:[]}:snapshot;
    eligibleCandidates=await adapter.candidates(requestFor('mathematical',inputs));
    const key=JSON.stringify([requestFor('mathematical',inputs),quote.key]);
    if(!snapshot.overrides?.length){originalKey=key;}
    else if(forced||originalKey!==key||!originalStrategy){
     const baseline=await adapter.budget(requestFor('mathematical',inputs));
     originalStrategy=baseline.optimization.strategy;originalMetrics={cost:baseline.optimization.expectedCost?.roundedZeny,attempts:expectedAttempts(baseline)};originalKey=key;
    }
   }
   if(closed||run?.cancelled)return;
   const data=await adapter.budget(request,run?.id);
   let steps=null,stepsInputs=null;
   if(comparison&&method==='mathematical'){
    stepsInputs={...snapshot,objective:'attempts'};
    steps=await adapter.budget(requestFor('mathematical',stepsInputs));
    if(!Array.isArray(steps.optimization?.strategy))throw Error('invalidOptimizationStrategy');
   }
   if(closed)return;
   if(run?.cancelled){status.textContent=t('q.budgetCancelled');return;}
   if(auto&&method==='mathematical'){
    if(!Array.isArray(data.optimization?.strategy))throw Error('invalidOptimizationStrategy');
    if(JSON.stringify(optimizationInputs())!==JSON.stringify(snapshot)||priceEditor.quoteKey(candidatePriceIds())!==quote.key)return;
    if(!snapshot.overrides?.length){originalStrategy=data.optimization.strategy;originalMetrics={cost:data.optimization.expectedCost?.roundedZeny,attempts:expectedAttempts(data)};}
    optimizedSnapshot={inputs:snapshot,signature:JSON.stringify(snapshot),quote,strategy:data.optimization.strategy};
    if(steps){dualSnapshot={inputs:stepsInputs,signature:JSON.stringify(stepsInputs),quote,strategy:steps.optimization.strategy};results.set('mathematical-steps',steps);}
   }
   results.set(comparison&&objective==='attempts'&&method==='simulation'?'simulation-steps':method,data);status.textContent='';render();
  }catch(error){if(!closed){const message=error?.message??String(error);if(message==='excludedMaterialsNoPath'||message==='noBreakPath')resetResults();if(auto&&method==='mathematical'&&overrides.size&&['invalidOptimizationOverride','unreachableOptimizationOverride','duplicateOptimizationOverride','excludedMaterialsNoPath','noBreakPath','unreachableGoal'].includes(message)){resetResults();renderOverrideRepair();}status.textContent=run?.cancelled||message==='simulationCancelled'?t('q.budgetCancelled'):message==='overflow'?t('q.budgetOverflow'):t('refine.error.'+message);}}
  finally{run?.animation.finish();if(run?.id!=null)void adapter.budgetCancel(run.id).catch(()=>{});trial=null;busy=false;stop.hidden=true;if(!closed){form.inert=false;priceEditor.node.inert=false;sync();scheduleMath();}}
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
  routeMode=select([{id:'custom',label:t('refine.routeCustom')},{id:'minimum',label:t('refine.routeMinimum')},{id:'steps',label:t('refine.routeSteps')+(supportsAttempts()?'':' · '+t('refine.pendingCore'))},...(supportsAttempts()?[{id:'compare',label:t('refine.routeCompare')}]:[])],'refine.routeMode',()=>{stageKey='';changed();});routeMode.value='custom';
  if(!supportsAttempts()){const stepOption=Array.from(routeMode.children).find(o=>String(o.value)==='steps');if(stepOption)stepOption.disabled=true;}
  baseMode=select([{id:'automatic',label:t('refine.baseModeAuto')},{id:'manual',label:t('refine.baseModeManual')}],'refine.baseMode',()=>{clearBasePrice();baseGrade=null;return changed();});
  baseMode.value='automatic';baseModeRow=field('refine.baseMode',baseMode);
  noBreakToggle=el('input',{type:'checkbox','aria-label':t('refine.noBreak'),checked:false,onchange:changed});
  noBreakRow=el('label',{class:'check refinement-no-break',hidden:true},[noBreakToggle,el('span',{text:t('refine.noBreak')})]);
  highRiskWarning=el('p',{class:'muted refinement-high-warning',hidden:true,'aria-live':'polite'});
  initial=el('input',{type:'range','aria-label':t('refine.initial'),oninput:()=>{
   if(automatic()&&minimumRules&&!minimumRules.requiredInitial)initial.value=String(Math.max(minimumRules.minInitial,Math.min(minimumRules.maxInitial,Number(initial.value))));
   return changed();
  }});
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
  hammerCaption=el('span',{});hammerRow=el('label',{class:'check refinement-hammer-toggle'},[hammerToggle,hammerCaption]);
  baseLabel=el('span',{text:t('refine.basePrice')});baseRow=el('label',{class:'field'},[baseLabel,basePrice]);
  shadowSearch=el('input',{type:'search','aria-label':t('refine.shadowSearch'),placeholder:t('refine.shadowSearch'),oninput:renderShadowChoices});
  shadowSelect=el('select',{'aria-label':t('refine.shadowEquipment'),onchange:()=>{selectedShadowId=shadowSelect.value;clearBasePrice();selections.clear();stageKey='';
   const item=selectedEquipment();
   if(item?.profileId&&profile.value!==item.profileId){profile.value=item.profileId;chooseProfile(true);}
   else changed();}});
  shadowInfo=el('div',{class:'refinement-shadow-info',hidden:true});
  gearLabel=el('span',{text:t('refine.shadowEquipment')});shadowRow=el('div',{class:'refinement-shadow-row'},[el('label',{class:'field'},[gearLabel,el('div',{class:'refinement-shadow-picker'},[shadowSearch,shadowSelect])]),shadowInfo,hammerRow]);
  stageRows=el('div',{class:'refinement-matrix'});
  initialGradeRow=field('refine.initialGrade',initialGrade);goalGradeRow=field('refine.goalGrade',goalGrade);
  form.append(el('div',{class:'refinement-selection'},[el('div',{class:'refinement-profile-mode'},[field('refine.profile',profile),el('div',{class:'refinement-route-mode'},[field('refine.routeMode',routeMode),noBreakRow])]),el('div',{class:'refinement-range'},[el('div',{class:'refinement-grade-selectors'},[initialGradeRow,goalGradeRow]),el('div',{class:'refinement-range-header'},[initialRangeLabel,rangeLabel('refine.goal',goalText)]),sliderTrack])]),el('div',{class:'refinement-policy'},[gradeRows,shadowRow,baseModeRow,baseRow,highRiskWarning]),stageRows,policySlot);
  if(restoreSettings())await changed();else await chooseProfile();
  restoring=false;persistSettings();if(!preflightError)status.textContent='';scheduleMath();
 }catch(error){if(!closed)status.textContent=String(error?.message??error);}
}
