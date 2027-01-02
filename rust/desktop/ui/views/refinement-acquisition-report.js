import {addBudgetExact,budgetExactAcquisitionRows,exactZero,formatBudgetExact,formatBudgetQuantity,scaleBudgetExact} from '../state/budget-prices.js';
import {formatDisplayName} from '../state/display-names.js';
import {itemReference} from './item-reference.js';
import {signedBudgetDifference,differenceNode} from '../presentation/signed-difference.js';
import {luckIcons} from '../state/budget-results.js';

// Core is the sole source of phase costs and total cost. The renderer only
// projects exact quantities into the previously chosen acquisition routes.
export function refinementAcquisitionReport({element:el,t,adapter,priceEditor,data,comparisonResult=null,simulation=false,differenceLabel=null,quote,baseName,stateLabel,onError}){
 const acquisition=data.acquisition,difference=comparisonResult?.acquisition;
 const keys=['first','replacements','refinement'];
 const count=value=>formatBudgetExact(value,simulation);
 const money=value=>formatBudgetExact(value,true);
 const lookup=rows=>new Map(rows.map(m=>[m.itemId,m.quantity]));
 const aggregate=report=>({
  purchases:keys.reduce((sum,k)=>addBudgetExact(sum,report[k].purchases),exactZero()),
  attempts:keys.reduce((sum,k)=>addBudgetExact(sum,report[k].attempts),exactZero()),
  materials:keys.flatMap(k=>report[k].materials)
 });
 const total=aggregate(acquisition),differenceTotal=difference?aggregate(difference):null;
 const price=value=>priceEditor.priceStatus(value===null?null:formatBudgetQuantity(value,true));
 const qty=(value,previous,itemId)=>{
  const integer=simulation||itemId===null,shown=formatBudgetExact(value,integer);
  // Compare exact fractions even when display units are rounded.
  let luck=null;
  if(previous&&simulation){
   const actual=BigInt(value.numerator)*BigInt(previous.denominator);
   const expected=BigInt(previous.numerator)*BigInt(value.denominator);
   luck=actual*100n>expected*102n?'unlucky':actual*100n<expected*98n?'lucky':'neutral';
  }
  return el('td',{},[el('span',{text:shown}),...(luck?[el('span',{class:'enchant-budget-luck',text:luckIcons[luck],title:t('q.budgetLuck.'+luck),role:'img'})]:[]),...(previous?[el('small',{class:'budget-quantity-difference'},[differenceNode(el,signedBudgetDifference(value,previous,itemId===null))])]:[])]);
 };
 function table(stage,comparison,authoritative,isOverall=false){
  const rows=budgetExactAcquisitionRows(stage.materials,quote),comparisonRows=comparison?budgetExactAcquisitionRows(comparison.materials,quote):null,previous=comparisonRows?lookup(comparisonRows):null;
  const current=new Map(rows.map(r=>[r.itemId,r]));
  if(comparisonRows)for(const r of comparisonRows)if(!current.has(r.itemId))current.set(r.itemId,{...r,quantity:exactZero()});
  const ordered=[...current.values()];
  if(comparisonRows)ordered.sort((a,b)=>a.itemId===null?b.itemId===null?0:1:b.itemId===null?-1:String(a.itemId).localeCompare(String(b.itemId),'en',{numeric:true}));
  const cells=ordered.map(m=>{
   const unit=m.itemId===null?'1':quote.prices.get(m.itemId)??null;
   const subtotal=money(scaleBudgetExact(m.quantity,unit??'0'));
   const name=el('span',{text:formatDisplayName(m.name,m.itemId,{includeId:true})});
   return el('tr',{},[el('td',{},[m.itemId===null?name:itemReference({element:el,t,id:m.itemId,content:name,open:adapter.openItem,onError})]),
    el('td',{class:'budget-report-unit'},[m.itemId===null?price(unit):itemReference({element:el,t,id:m.itemId,content:price(unit),open:adapter.openItem,onError,focusPrice:true})]),
    qty(m.quantity,previous?previous.get(m.itemId)??exactZero():null,m.itemId),el('td',{class:'budget-report-subtotal'},[price(unit===null?null:subtotal.replaceAll(',',''))])]);
  });
  if(BigInt(stage.purchases.numerator)>0n||comparison&&BigInt(comparison.purchases.numerator)>0n){
   const unit=data.optimization.unpricedBase?null:acquisition.purchasePrice;
   const subtotal=money(scaleBudgetExact(stage.purchases,acquisition.purchasePrice));
   cells.push(el('tr',{},[el('td',{text:baseName+' · '+stateLabel(acquisition.purchase)}),el('td',{},[price(unit)]),
    qty(stage.purchases,comparison?.purchases??null,'base'),el('td',{class:'budget-report-subtotal'},[price(unit===null?null:subtotal.replaceAll(',',''))])]));
  }
  const amount=isOverall?formatBudgetQuantity(authoritative.roundedZeny,true):money(authoritative);
  const missing=(data.optimization.unpricedCandidates??0)+(data.optimization.unpricedBase?1:0);
  const footer=isOverall?t(missing?'q.budgetPricePartial':'q.budgetPriceTotal',{amount,missing}):t('refine.phaseCost',{amount});
  const costDelta=isOverall&&difference?.totalCost?signedBudgetDifference(authoritative,difference.totalCost,true):null;
  const output=el('output',{class:isOverall?'budget-report-total':'refinement-phase-total',text:footer});
  const contents=costDelta===null?[output]:[el('div',{class:'refinement-total-line'},[
   el('span',{class:'refinement-cost-delta',title:(differenceLabel??t('refine.deltaExpected'))+' · '+t('refine.deltaCost')},[differenceNode(el,costDelta)]),output
  ])];
  return el('table',{class:'analysis-table budget-material-table'},[
   el('thead',{},[el('tr',{},['q.material','q.budgetUnitPrice','q.quantity','q.budgetLineTotal'].map(k=>el('th',{scope:'col',text:t(k)})))]),
   el('tbody',{},cells),el('tfoot',{},[el('tr',{},[el('td',{colspan:4},contents)])])
  ]);
 }
 const phases=keys.map(key=>{
  const stage=acquisition[key],comparison=difference?.[key],cost=money(stage.cost);
  return el('details',{class:'refinement-acquisition-stage','data-acquisition-stage':key},[
   el('summary',{text:t('refine.acquisition.'+key)+' · '+cost+' Zeny'}),
   el('p',{class:'muted',text:t('refine.phaseCounts',{attempts:count(stage.attempts),purchases:count(stage.purchases)})}),
   table(stage,comparison,stage.cost)
  ]);
 });
 return el('div',{class:'refinement-acquisition-report'},[
  el('p',{class:'muted',text:t('refine.rebuildCount',{count:count(acquisition.rebuilds)})}),
  table(total,differenceTotal,acquisition.totalCost,true),
  ...phases
 ]);
}
