import {decimalBudgetDifference,differenceNode} from '../presentation/signed-difference.js';
import {toolSurface} from './tool-surface.js';
import {formatDisplayName} from '../state/display-names.js';
import {itemReference} from './item-reference.js';
import {createWaitAnimation} from '../presentation/startup-animation.js';
import {budgetPriceEditor} from './budget-price-editor.js';
import {formatBudgetQuantity,budgetAcquisitionRows} from '../state/budget-prices.js';
import {budgetSuccessCell} from './budget-result-cells.js';

let lastBudget=null;

export {budgetLuck} from '../state/budget-results.js';
import {budgetLuck,luckIcons} from '../state/budget-results.js';
// The renderer only collects a read-only plan. Native Core resolves exact
// occurrences, prerequisites, material identities and probability.
export async function openEnchantBudget({element:el,t,button,adapter,targetId,targetLabel,routes,context,selectedRow,selectedRoute,modeOptions={},hostContainer=null,onClose=null}){
 const group=routes.find(r=>r.id===selectedRoute)?.groupId;
 if(!targetId||!group||!adapter.budget)return;
 // Catalog displays physical holes in reverse of the official enchant order.
 const options=routes.filter(r=>r.groupId===group).reverse();
 const surface=toolSurface(el,{hostContainer,onClose,label:t('q.enchantBudgetTitle'),className:'analysis-dialog budget-tool enchant-budget-dialog'});
 const status=el('p',{role:'status',class:'muted',text:t('q.loading')});
 const inputs=el('div',{class:'budget-inputs enchant-budget-inputs'}),results=el('div',{class:'budget-results enchant-budget-results'});
 let closed=false,busy=false,revision=0,fields=[],trial=null;
 const methods=['mathematical','simulation'];
 const methodLabels={mathematical:'q.budgetMath',simulation:'q.budgetSimulation'};
 const saved=new Map(),previous=new Map(),upgradeStates=new WeakMap();
 const priceEditor=budgetPriceEditor({element:el,t,onChange:updatePriceOutputs,openItem:adapter.openItem,onError:error=>{status.textContent=String(error?.message??error);}}),pricing=priceEditor.node;
 priceEditor.configureExchange(modeOptions.exchangeCosts,modeOptions.materialNames);
 let priceOutputs=[];
 const buttons=methods.map(method=>button(t(methodLabels[method]),()=>void calculate(method),true));
 function syncButtons(){const active=fields.filter(f=>f.goal.active());for(const b of buttons)b.disabled=busy||!active.length||active.some(f=>!f.mode.value());}
 function syncGoalOrder(){
  let blocked=false;
  for(const field of fields){
   field.goal.setDisabled(blocked);
   field.mode.sync([...new Set(fieldRoutes(field).map(route=>route.mode))],field.goal.active());
   if(!field.goal.active())blocked=true;
  }
 }
 const close=button(t('tool.close'),()=>surface.close());
 const stop=button(t('q.budgetCancel'),()=>void cancelTrial());stop.hidden=true;
 async function cancelTrial(){
  const run=trial;if(!run||run.cancelled)return;
  run.cancelled=true;stop.disabled=true;
  if(!closed)status.textContent=t('q.budgetCancelling');
  if(run.id!==null)await adapter.budgetCancel(run.id).catch(error=>{
   if(!closed&&trial===run){run.cancelled=false;stop.disabled=false;status.textContent=String(error?.message??error);}
  });
 }
 const grade=el('select',{'aria-label':t('grade')},['N','D','C','B','A'].map((label,i)=>el('option',{value:i,text:label})));
 const initial=context?.initialTargetId===targetId?context.budgetInitial:null;
 const equipped=initial!=null;
 let includeCurrent=equipped;
 const baselineLabel=t(equipped?'q.budgetCurrent':'q.budgetCustom');
 let targetTable,baselineHeader;
 const baselineToggle=equipped?null:el('label',{class:'check budget-baseline-toggle'},[el('input',{type:'checkbox','aria-label':t('q.budgetSetBaseline'),checked:false,onchange:event=>{includeCurrent=event.target.checked;syncBaseline();changed();}}),el('span',{text:t('q.budgetSetBaseline')})]);
 function syncBaseline(){
  if(!targetTable)return;
  targetTable.setAttribute('data-baseline',includeCurrent?'current':'blank');
  baselineHeader.hidden=!includeCurrent;
  fields.forEach(f=>{f.baselineCell.hidden=!includeCurrent;f.start.disabled=!includeCurrent;});
 }
 grade.value=String(modeOptions.gradeSensitive?initial?.grade??0:0);
 surface.node.append(el('header',{class:'analysis-head'},[el('h2',{text:t('q.enchantBudgetTitle')}),...(hostContainer?[]:[close])]),el('div',{class:'budget-workspace'},[inputs,status,pricing,results]),el('div',{class:'skin-actions'},[...buttons,stop]));
 surface.node.addEventListener('close',()=>{closed=true;revision++;trial?.animation?.finish();void cancelTrial();priceEditor.dispose();surface.node.remove();},{once:true});
 surface.mount();surface.show();
 function planKey(){return JSON.stringify([context?.token??null,targetId,group,grade.value,includeCurrent,fields.map(f=>[f.socket,includeCurrent?f.start.value:null,f.goal.key(),f.mode.value()])]);}
 function changed(){syncGoalOrder();revision++;saved.clear();previous.clear();results.replaceChildren();priceOutputs=[];status.textContent='';syncButtons();renderPrices();}
 grade.addEventListener('change',changed);
 function select(choices,placeholder){
  const node=el('select',{},[el('option',{value:'',text:placeholder}),...choices.map(x=>el('option',{value:x.id,text:formatDisplayName(x.label,x.id)}))]);
  node.addEventListener('change',changed);return node;
 }
 function modePicker(socket,label){
  const node=el('div',{class:'budget-mode-options'});
  let value=null,layout='',radios=[];
  function sync(modes,active){
   const available=['random','direct'].filter(mode=>modes.includes(mode));
   if(!available.includes(value))value=available[0]??null;
   const next=JSON.stringify([available,active]);
   if(next!==layout){
    layout=next;radios=[];
    if(!active||available.length<2){
     node.replaceChildren(el('span',{text:active?t(value?'q.budgetMode.'+value:'q.budgetMode.unverified'):'—'}));
    }else{
     radios=available.map(mode=>{
      const control=el('input',{type:'radio',name:'budget-mode-'+socket,value:mode,'aria-label':label+' '+t('q.budgetMode.'+mode),onchange:e=>{
       if(e.target.checked){value=mode;changed();}
      }});
      return {mode,control,row:el('label',{class:'check'},[control,el('span',{text:t('q.budgetMode.'+mode)})])};
     });
     node.replaceChildren(...radios.map(r=>r.row));
    }
   }
   for(const radio of radios)radio.control.checked=radio.mode===value;
   // One supported mode is indicated by text only; an unverified source
   // never produces a selectable radio.
  }
  return {node,sync,value:()=>value};
 }
 function goalPicker(choices,canSkip,label){
  let any=false,selected=new Set(),disabled=false;
  const summary=el('summary',{'aria-label':label+' '+t('q.budgetGoal')});
  const node=el('details',{class:'budget-goal-picker'},[summary]);
  const list=el('div',{class:'budget-goal-list'});
  const anyButton=button(t('q.budgetAnyGoal'),()=>select('*'));
  const skip=canSkip?button(t('q.budgetNoGoal'),()=>select('')):null;
  const records=choices.map(x=>{
   const control=el('input',{type:'checkbox',onchange:e=>{
    any=false;if(e.target.checked)selected.add(x.id);else selected.delete(x.id);
    if(!selected.size&&!canSkip)any=true;
    paint();changed();
   }});
   return {id:x.id,label:x.label,control,row:el('label',{class:'check'},[control,el('span',{text:formatDisplayName(x.label,x.id)})])};
  });
  list.append(el('div',{class:'native-inline'},[anyButton,...(skip?[skip]:[])]),...records.map(x=>x.row));
  node.append(list);
  function paint(){
   const ids=records.filter(x=>selected.has(x.id));
   summary.textContent=any?t('q.budgetAnyGoal'):ids.length===0?t('q.budgetNoGoal'):ids.map(x=>formatDisplayName(x.label,x.id)).join(', ');
   summary.title=summary.textContent;
   summary.setAttribute('aria-label',label+' '+t('q.budgetGoal')+': '+summary.textContent);
   for(const row of records){row.control.checked=selected.has(row.id);row.control.disabled=disabled;}
   anyButton.disabled=disabled;if(skip)skip.disabled=disabled;
   node.inert=disabled;
  }
  function set(value){any=value==='*';selected=new Set(value&&value!=='*'?[value]:[]);paint();}
  function select(value){set(value);changed();node.open=false;}
  return {node,set,active:()=>any||selected.size>0,key:()=>any?'*':[...selected].sort(),
   setDisabled(value){disabled=value;if(value){set('');node.open=false;}else paint();},
   request(){const ids=[...selected].sort();return {goalItemId:ids.length===1?ids[0]:null,...(any?{anyGoal:true}:ids.length>1?{goalItemIds:ids}:{})};}};
 }
 try{
  const details=await Promise.all(options.map(route=>adapter.loadDetail({kind:'enchant',targetId,routeId:route.id})));
  if(closed)return;
  fields=options.map((route,index)=>{
   const rows=details[index]?.rows??[],socket=Number(route.id.split(':').at(-1)),choices=new Map(),goals=new Map();
   for(const row of rows){
    if(row.fromItem?.id)choices.set(row.fromItem.id,row.fromItem);
    if(row.outputItem?.id){choices.set(row.outputItem.id,row.outputItem);goals.set(row.outputItem.id,row.outputItem);}
   }
   const current=initial?.enchants?.[String(socket)]??(equipped&&context?.socket===socket?context.selectedItemId:null);
   if(current&&!choices.has(current))choices.set(current,{id:current,label:'#'+current});
   const start=select([...choices.values()],t('q.budgetBlank'));
   const goal=goalPicker([...goals.values()],index>0,route.label);
   const mode=modePicker(socket,route.label);
   // Earlier holes must actually be filled before the selected later goal.
   goal.set(index===0||index<options.findIndex(r=>r.id===selectedRoute)?'*':'');
   start.value=current??'';
   if(selectedRoute===route.id&&selectedRow?.outputItem?.id)goal.set(selectedRow.outputItem.id);
   start.setAttribute('aria-label',route.label+' '+baselineLabel);
   const baselineCell=el('td',{},[start]);
   return {socket,start,goal,mode,label:route.label,baselineCell};
  });
  baselineHeader=el('th',{text:baselineLabel});
  targetTable=el('table',{class:'analysis-table enchant-budget-targets'},[
   el('thead',{},[el('tr',{},[el('th',{text:t('q.enchantRoute')}),baselineHeader,el('th',{text:t('q.budgetGoal')}),el('th',{text:t('q.budgetMode')})])]),
   el('tbody',{},fields.map(f=>el('tr',{},[el('td',{text:f.label}),f.baselineCell,el('td',{},[f.goal.node]),el('td',{},[f.mode.node])])))
  ]);
  inputs.append(el('div',{class:'budget-target-head'},[el('h3',{text:formatDisplayName(targetLabel,targetId)}),...(modeOptions.gradeSensitive?[el('label',{class:'field'},[el('span',{text:t('grade')}),grade])]:[])]),...(baselineToggle?[baselineToggle]:[]),el('div',{class:'analysis-table-wrap'},[targetTable]));
  syncBaseline();
  changed();
  if(lastBudget?.key===planKey()){for(const [key,value] of lastBudget.saved)saved.set(key,value);for(const [key,value] of lastBudget.previous)previous.set(key,value);render();}
 }catch(error){if(!closed)status.textContent=String(error?.message??error);}
 function updatePriceOutputs(){
  for(const report of priceOutputs)report.update();
 }
 function fieldRoutes(field){
  if(!field.goal.active())return [];
  const options=modeOptions.grades?.[grade.value]?.[field.socket]??{};
  const key=field.goal.key(),goals=key==='*'?['*']:key;
  const starts=['',...(includeCurrent&&field.start.value?[field.start.value]:[])];
  return starts.flatMap(start=>goals.flatMap(goal=>options[start]?.[goal]??[]));
 }
 function renderPrices(){
  const ids=new Set(fields.flatMap(field=>fieldRoutes(field).filter(route=>route.mode===field.mode.value()).flatMap(route=>route.materials)));
  const planned={materials:[...ids].map(id=>({itemId:id,name:modeOptions.materialNames?.[id]??'#'+id}))};
  const cases=[...saved.values()].flatMap(result=>result.cases);
  priceEditor.render([planned,...cases,...cases.flatMap(c=>selectedUpgrades(c).map(u=>({materials:u.materials})))]);
 }
 function upgradeState(c){
  let state=upgradeStates.get(c);
  if(!state){
   state={bases:new Map(),targets:new Map(),computed:false};
   const suggested=new Map();for(const base of c.upgradeBases??[]){if(base.suggested){if(!suggested.has(base.socket))suggested.set(base.socket,[]);suggested.get(base.socket).push(base.itemId);}}
   for(const [socket,ids] of suggested)if(ids.length===1)state.bases.set(socket,ids[0]);
   upgradeStates.set(c,state);
  }
  return state;
 }
 function selectedUpgrades(c){
  const state=upgradeStates.get(c);
  if(!state)return [];
  return (c.upgradeOptions??[]).filter(u=>state.bases.get(u.socket)===u.sourceItemId&&state.targets.get(u.socket)===u.targetItemId);
 }
 const materialCell=m=>el('td',{},[itemReference({element:el,t,id:m.itemId,content:el('span',{text:formatDisplayName(m.name,m.itemId,{includeId:true})}),open:adapter.openItem,onError:error=>{status.textContent=String(error?.message??error);}})]);
 function upgradePanel(c){
  if(!c.upgradeOptions?.length)return null;
  const state=upgradeState(c),output=el('div',{class:'budget-upgrade-output'}),basisSummary=el('p',{class:'muted budget-upgrade-bases'});
  const rows=new Map();for(const base of c.upgradeBases??[]){if(!rows.has(base.socket))rows.set(base.socket,[]);rows.get(base.socket).push(base);}
  const slotLabel=socket=>fields.find(f=>f.socket===socket)?.label??String(socket);
  const acquisition=(c.acquired??[]).filter(a=>rows.has(a.socket));
  const acquisitionSummary=acquisition.length?el('p',{class:'muted budget-upgrade-acquired',text:t('q.budgetUpgradeAcquired')+'：'+[...rows.keys()].map(socket=>{
   const outcomes=acquisition.filter(a=>a.socket===socket);
   return outcomes.length?slotLabel(socket)+' '+outcomes.map(a=>formatDisplayName(a.label,a.itemId)+(c.method==='mathematical'?' ('+(100*a.probability).toLocaleString('en-US',{maximumFractionDigits:3})+'%)':'')).join(' / '):'';
  }).filter(Boolean).join('；')}):null;
  let reports=[];
  const action=button(t('q.budgetUpgradeCalculate'),()=>{state.computed=true;paint();},!selectedUpgrades(c).length);
  function clearReports(){
   for(const report of reports){const i=priceOutputs.indexOf(report);if(i>=0)priceOutputs.splice(i,1);}
   reports=[];output.replaceChildren();
  }
  function paint(){
   clearReports();
   const selected=selectedUpgrades(c);
   action.disabled=!selected.length;
   if(!state.computed||!selected.length)return;
   const materials=budgetAcquisitionRows(selected.flatMap(u=>u.materials),new Map());
   const matchesAcquisition=selected.every(u=>(c.acquired??[]).some(a=>a.socket===u.socket&&a.itemId===u.sourceItemId));
   const combined=matchesAcquisition?budgetAcquisitionRows([...c.materials,...selected.flatMap(u=>u.materials)],new Map()):null;
   if(!materials)return;
   for(const u of selected){
    const label=fields.find(f=>f.socket===u.socket)?.label??String(u.socket);
    output.append(el('p',{class:'muted',text:label+' · '+u.path.map(n=>formatDisplayName(n.label,n.itemId)).join(' → ')}));
   }
   const combinedTitle=c.method==='mathematical'?'q.budgetUpgradeCombinedMath':'q.budgetUpgradeCombined';
   for(const [title,values] of [['q.budgetUpgradeCost',materials],...(combined?[[combinedTitle,combined]]:[])]){
    const report=priceEditor.report({materials:values,materialCell,quantityCell:m=>el('td',{text:formatBudgetQuantity(m.quantity,m.itemId===null)})});
    reports.push(report);priceOutputs.push(report);
    output.append(el('h4',{class:'budget-case-title',text:t(title)}),report.node);
   }
   if(!matchesAcquisition)output.append(el('p',{class:'muted',text:t('q.budgetUpgradeCustomBase')}));
  }
  function updateBasisSummary(){
   basisSummary.textContent=t('q.budgetUpgradeCurrentBases')+'：'+[...rows].map(([socket,bases])=>{
    const selected=bases.find(b=>b.itemId===state.bases.get(socket));
    return slotLabel(socket)+' '+(selected?formatDisplayName(selected.label,selected.itemId):t('q.budgetUpgradeSelectBase'));
   }).join(' / ');
  }
  const controls=[...rows].map(([socket,bases])=>{
   const label=slotLabel(socket);
   const source=el('select',{'aria-label':label+' '+t('q.budgetUpgradeBase'),value:state.bases.get(socket)??'',onchange:()=>{
    if(source.value)state.bases.set(socket,source.value);else state.bases.delete(socket);
    state.targets.delete(socket);refreshTargets();state.computed=false;updateBasisSummary();paint();renderPrices();
   }},[el('option',{value:'',text:t('q.budgetUpgradeSelectBase')}),...bases.map(b=>el('option',{value:b.itemId,text:formatDisplayName(b.label,b.itemId)}))]);
   const target=el('select',{'aria-label':label+' '+t('q.budgetUpgradeTarget'),onchange:()=>{
    if(target.value)state.targets.set(socket,target.value);else state.targets.delete(socket);
    state.computed=false;paint();renderPrices();
   }});
   function refreshTargets(){
    const options=c.upgradeOptions.filter(u=>u.socket===socket&&u.sourceItemId===state.bases.get(socket));
    target.replaceChildren(el('option',{value:'',text:t('q.budgetNoUpgrade')}),...options.map(u=>el('option',{value:u.targetItemId,text:formatDisplayName(u.label,u.targetItemId)})));
    target.value=state.targets.get(socket)??'';target.disabled=!options.length;
   }
   refreshTargets();
   return el('div',{class:'budget-upgrade-row'},[
    el('label',{class:'field'},[el('span',{text:label+' · '+t('q.budgetUpgradeBase')}),source]),
    el('label',{class:'field'},[el('span',{text:label+' · '+t('q.budgetUpgradeTarget')}),target])
   ]);
  });
  updateBasisSummary();
  const node=el('details',{class:'budget-upgrade-panel',open:state.computed},[el('summary',{text:t('q.budgetUpgradeCalculate')}),basisSummary,...(acquisitionSummary?[acquisitionSummary]:[]),...controls,action,output]);
  paint();return node;
 }
 function render(){
   results.replaceChildren();priceOutputs=[];
   for(const base of includeCurrent?['current','blank']:['blank']){
    const cases=methods.flatMap(m=>saved.get(m)?.cases??[]).filter(c=>c.baseline===base);
    if(!cases.length)continue;
    const section=el('section',{class:'enchant-budget-baseline'},[el('h3',{text:base==='current'?baselineLabel:t('q.budgetWhite')})]);
    for(const c of cases){
     const prior=previous.get(c.method)?.cases.find(x=>x.baseline===base);
     const math=c.method==='simulation'?saved.get('mathematical')?.cases.find(x=>x.baseline===base):null;
     const materials=c.materials;
     const report=priceEditor.report({materials,expectedMaterials:math?.materials??null,previousMaterials:prior?.materials??null,
      materialCell,
      quantityCell:(m,expected)=>{
       const luck=math?budgetLuck(m.quantity,expected):null;
       const luckLabel=luck?t('q.budgetLuck.'+luck)+' · '+t('q.budgetMath')+': '+formatBudgetQuantity(expected,m.itemId===null):'';
       return el('td',{},[el('span',{text:formatBudgetQuantity(m.quantity,m.itemId===null)}),...(luck?[el('span',{class:'enchant-budget-luck',text:luckIcons[luck],title:luckLabel,'aria-label':luckLabel,role:'img'})]:[]),...(math&&expected!=null?[el('small',{class:'budget-quantity-difference'},[differenceNode(el,decimalBudgetDifference(m.quantity,expected,m.itemId===null))])]:[])]);
      },
      previousCell:prior?(m,quantity)=>el('td',{text:formatBudgetQuantity(quantity,m.itemId===null)}):null
     });
     priceOutputs.push(report);
     const actionRows=(c.actions??[]).map(a=>{
      const action=a.socket==null?t('q.budgetResetAction'):
       (fields.find(f=>f.socket===a.socket)?.label??String(a.socket))+' · '+(a.mode?t('q.budgetMode.'+a.mode):'')+t(a.fromLabel?'q.budgetUpgradeAction':'q.budgetEnchantAction')+' '+(a.fromLabel?a.fromLabel+' → ':'')+(a.toLabel??t('q.budgetAnyGoal'));
      return el('tr',{},[el('td',{text:action}),el('td',{text:formatBudgetQuantity(a.attempts)}),budgetSuccessCell({element:el,t,action:a,simulation:c.method==='simulation'}),el('td',{text:formatBudgetQuantity(a.failures)})]);
     });
     const upgrade=upgradePanel(c);
     section.append(el('div',{class:'enchant-budget-case'},[
      el('h4',{class:'budget-case-title',text:t(methodLabels[c.method])}),
      ...(c.simulation?[el('p',{class:'muted',text:t('q.budgetTrialStats',c.simulation)})]:[]),
      ...(materials.length||prior?.materials?.length||math?.materials?.length?[report.node]:[el('p',{class:'muted',text:t('q.budgetZero')})]),
      ...(upgrade?[upgrade]:[]),
      ...(actionRows.length?[el('details',{open:true},[el('summary',{text:t('q.budgetActions')}),el('table',{class:'analysis-table enchant-budget-actions'},[el('thead',{},[el('tr',{},['q.budgetAction','q.budgetAttempts','q.budgetSuccesses','q.budgetFailures'].map(k=>el('th',{text:t(k)})))]),el('tbody',{},actionRows)])])]:[]),
      ...(c.steps.length?[el('details',{},[el('summary',{text:t('q.budgetSteps')}),el('ul',{},c.steps.map(s=>el('li',{text:fields.find(f=>f.socket===s.socket)?.label+' · '+(s.acceptedItemIds?.length?s.label:s.toItemId==null?t('q.budgetAnyGoal'):formatDisplayName(s.label,s.toItemId))+(s.mode?' · '+t('q.budgetMode.'+s.mode):'')+(s.mode==='random'?' · '+(100*s.weight/s.range).toFixed(3)+'%':'')})))])]:[])
     ]));
    }
    results.append(section);
   }
   renderPrices();updatePriceOutputs();
 }
 async function calculate(method){
  if(busy||closed||!fields.some(f=>f.goal.active())||fields.some(f=>f.goal.active()&&!f.mode.value()))return;
  const ticket=++revision;busy=true;syncButtons();inputs.inert=true;status.textContent=t('q.loading');
  const run=method==='simulation'&&adapter.budgetBegin&&adapter.budgetCancel?{id:null,cancelled:false}:null;
  trial=run;stop.hidden=!run;stop.disabled=false;
  const animation=run?createWaitAnimation({mount:()=>inputs,scoped:true,showAfter:300}):null;
  if(run)run.animation=animation;
  animation?.start();
  try{
   if(run){
    run.id=await adapter.budgetBegin();
    if(closed||run.cancelled){await adapter.budgetCancel(run.id);if(!closed)status.textContent=t('q.budgetCancelled');return;}
   }
   const request={targetId,tableId:group,grade:Number(grade.value),method,includeCurrent,slots:fields.map(f=>({socket:f.socket,initialItemId:includeCurrent?f.start.value||null:null,...(f.goal.active()&&f.mode.value()?{mode:f.mode.value()}:{}),...f.goal.request()}))};
   const result=await adapter.budget(request,run?.id);
   if(closed||ticket!==revision)return;
   if(run?.cancelled){status.textContent=t('q.budgetCancelled');return;}
   if(saved.has(method))previous.set(method,saved.get(method));
   saved.set(method,result);
   status.textContent=result.unavailable.some(r=>r.reason==='overflow')?t('q.budgetOverflow'):result.cases.length?'':t('q.budgetUnavailable');
   lastBudget={key:planKey(),saved:new Map(saved),previous:new Map(previous)};
   render();
  }catch(error){if(!closed&&ticket===revision)status.textContent=run?.cancelled||error?.message==='simulationCancelled'?t('q.budgetCancelled'):String(error?.message??error);}
  finally{
   animation?.finish();
   if(run?.id!==null&&run?.id!==undefined)void adapter.budgetCancel(run.id).catch(()=>{});
   trial=null;busy=false;stop.hidden=true;
   if(!closed){inputs.inert=false;syncButtons();}
  }
 }
}
