import {formatDisplayName} from '../state/display-names.js';
import {budgetPrices,setBudgetPrice,budgetPriceTotal,BUDGET_PRICE_KEY} from '../state/budget-prices.js';

// One shared, user-priced material catalog for both cost tools, with exact
// decimal totals. No editor changes trigger native calculations.
export function budgetPriceEditor({element:el,t,onChange}){
 const prices=budgetPrices();
 const fields=new Map();
 let disposed=false;
 const node=el('details',{class:'enchant-budget-pricing',hidden:true});
 function render(cases){
  const materials=new Map();fields.clear();
  for(const c of cases)for(const m of c.materials)if(m.itemId!==null)materials.set(m.itemId,m.name);
  node.hidden=materials.size===0;
  if(node.hidden){node.replaceChildren();return;}
  node.replaceChildren(el('summary',{text:t('q.budgetPrices')}),el('div',{class:'analysis-table-wrap'},[el('table',{class:'analysis-table'},[
   el('thead',{},[el('tr',{},[el('th',{text:t('q.material')}),el('th',{text:t('q.budgetUnitPrice')})])]),
   el('tbody',{},[...materials].map(([id,name])=>{
    const field=el('input',{type:'text',inputmode:'numeric',pattern:'[0-9]{1,39}',maxlength:39,value:prices.get(id)??'',placeholder:'—','aria-label':formatDisplayName(name,id)+' '+t('q.budgetUnitPrice'),oninput:e=>{
     if(!setBudgetPrice(prices,id,e.target.value))prices.delete(id);
     onChange();
    }});
    fields.set(id,field);
    return el('tr',{},[el('td',{text:formatDisplayName(name,id)}),el('td',{},[field])]);
   }))
  ])]));
 }
 function total(materials,base=null){
  const result=budgetPriceTotal(materials,prices,base);
  return result?t(result.missing?'q.budgetPricePartial':'q.budgetPriceTotal',{amount:result.amount,missing:result.missing}):t('q.budgetUnavailable');
 }
 function storageChanged(event){
  if(disposed||event.key!==BUDGET_PRICE_KEY)return;
  prices.clear();for(const [id,price] of budgetPrices())prices.set(id,price);
  for(const [id,field] of fields){if(globalThis.document?.activeElement!==field)field.value=prices.get(id)??'';}
  onChange();
 }
 globalThis.addEventListener?.('storage',storageChanged);
 function dispose(){disposed=true;globalThis.removeEventListener?.('storage',storageChanged);fields.clear();}
 return {node,render,total,dispose};
}
