import {itemReference} from './item-reference.js';
import {formatDisplayName} from '../state/display-names.js';
import {budgetPrices,setBudgetPrice,budgetPriceBreakdown,formatBudgetQuantity,BUDGET_PRICE_KEY,normalizeBudgetPrice,formatBudgetPrice} from '../state/budget-prices.js';

// The material and equipment-base input share a single grouped-price control.
// On each edit, move the caret by digit count rather than string length.
export function budgetPriceInput({element:el,label,value='',current,onChange}){
 return el('input',{type:'text',inputmode:'numeric',pattern:'[0-9,]+',maxlength:51,value:formatBudgetPrice(value),placeholder:'—','aria-label':label,oninput:e=>{
  const field=e.target,text=field.value,caret=field.selectionStart;
  const raw=normalizeBudgetPrice(text);
  const display=formatBudgetPrice(raw===null?current():raw);
  if(text!==display){
   let position=display.length;
   if(Number.isInteger(caret)&&caret<text.length){
    let left=text.slice(0,caret).replace(/\D/g,'').length;
    position=0;
    while(position<display.length&&left>0){if(display[position]!==',')left--;position++;}
   }
   field.value=display;
   field.setSelectionRange?.(position,position);
  }
  if(raw!==null)onChange(raw);
 }});
}

// One shared, user-priced material catalog for both cost tools, with exact
// decimal totals. No editor changes trigger native calculations.
export function budgetPriceEditor({element:el,t,onChange,openItem,onError}){
 const prices=budgetPrices();
 const fields=new Map();
 let disposed=false;
 const node=el('details',{class:'enchant-budget-pricing',hidden:true});
 function render(cases){
  const materials=new Map();fields.clear();
  for(const c of cases)for(const m of c.materials)if(m.itemId!==null)materials.set(m.itemId,m.name);
  node.hidden=materials.size===0;
  if(node.hidden){node.replaceChildren();return;}
  node.replaceChildren(el('summary',{text:t('q.budgetPrices')}),el('div',{class:'budget-price-grid'},[...materials].map(([id,name])=>{
    const field=budgetPriceInput({element:el,label:formatDisplayName(name,id)+' '+t('q.budgetUnitPrice'),value:prices.get(id)??'',current:()=>prices.get(id)??'',onChange:value=>{
     if(setBudgetPrice(prices,id,value))onChange();
    }});
    fields.set(id,field);
    const label=formatDisplayName(name,id);
    return el('div',{class:'field budget-price-field'},[itemReference({element:el,t,id,content:el('span',{text:label,title:label}),open:openItem,onError}),field]);
   })));
 }
 // Both tools render one line per material, then a right-aligned total.
 // Price updates mutate only the affected text nodes without replacing rows.
 function report({materials,materialCell,quantityCell,previousCell=null,base=null}){
  const cells=[];
  function row(material,baseRow=false){
   const unit=el('td',{class:'budget-report-unit'}),subtotal=el('td',{class:'budget-report-subtotal'});
   cells.push({unit,subtotal});
   return el('tr',{},[
    baseRow?el('td',{text:base.label}):materialCell(material),
    unit,
    baseRow?(base.quantityCell?.()??el('td',{text:formatBudgetQuantity(base.quantity)})):quantityCell(material),
    ...(previousCell?[baseRow?el('td',{text:'—'}):previousCell(material)]:[]),
    subtotal
   ]);
  }
  const rows=materials.map(m=>row(m));
  if(base)rows.push(row(null,true));
  const headers=['q.material','q.budgetUnitPrice','q.quantity',...(previousCell?['q.budgetPrevious']:[]),'q.budgetLineTotal'];
  const total=el('output',{class:'budget-report-total','aria-live':'polite'});
  const table=el('table',{class:'analysis-table budget-material-table'},[
   el('thead',{},[el('tr',{},headers.map(key=>el('th',{scope:'col',text:t(key)})))]),
   el('tbody',{},rows),
   el('tfoot',{},[el('tr',{},[el('td',{colspan:headers.length},[total])])])
  ]);
  function update(){
   const result=budgetPriceBreakdown(materials,prices,base?{quantity:base.quantity,price:base.price()}:null);
   for(const [i,cell] of cells.entries()){
    cell.unit.textContent=result?.lines[i]?.unitPrice??'—';
    cell.subtotal.textContent=result?.lines[i]?.total??'—';
   }
   total.textContent=result?t(result.missing?'q.budgetPricePartial':'q.budgetPriceTotal',{amount:result.amount,missing:result.missing}):t('q.budgetUnavailable');
  }
  update();return {node:table,update};
 }
 function storageChanged(event){
  if(disposed||event.key!==BUDGET_PRICE_KEY)return;
  prices.clear();for(const [id,price] of budgetPrices())prices.set(id,price);
  for(const [id,field] of fields){if(globalThis.document?.activeElement!==field)field.value=formatBudgetPrice(prices.get(id)??'');}
  onChange();
 }
 globalThis.addEventListener?.('storage',storageChanged);
 function dispose(){disposed=true;globalThis.removeEventListener?.('storage',storageChanged);fields.clear();}
 return {node,render,report,dispose};
}
