import {itemReference} from './item-reference.js';
import {formatDisplayName} from '../state/display-names.js';
import {budgetPrices,setBudgetPrice,budgetPriceBreakdown,formatBudgetQuantity,BUDGET_PRICE_KEY,normalizeBudgetPrice,formatBudgetPrice,budgetPricePriority,setBudgetPricePriority,exchangeUnitPrice,budgetEffectivePrices,budgetAcquisitionRows,BUDGET_PRIORITY_KEY} from '../state/budget-prices.js';

// The material and equipment-base input share a single grouped-price control.
// On each edit, move the caret by digit count rather than string length.
export function budgetPriceInput({element:el,label,value='',placeholder='—',current,onChange,onCommit}){
 return el('input',{type:'text',inputmode:'numeric',pattern:'[0-9,]+',maxlength:51,value:formatBudgetPrice(value),placeholder,'aria-label':label,...(onCommit?{onkeydown:e=>{
  if(e.key!=='Enter'||e.isComposing||e.keyCode===229||e.repeat)return;
  e.preventDefault();e.stopPropagation();onCommit();
 }}:{}),oninput:e=>{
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
export function budgetPriceEditor({element:el,t,onChange,openItem,onError,editable=false,refinement=false}){
 const prices=budgetPrices();let priority=refinement?budgetPricePriority():'direct';let priorityField=null;
 const fields=new Map(),recipeFields=new Map(),expanded=new Map(),linkFields=new Map();
 let disposed=false,costs={},names={},renderKey=null,plannedMaterials=[];
 const unpriced=()=>t('q.budgetUnpriced');
 const node=el(editable?'section':'details',{class:editable?'item-price-editor':'enchant-budget-pricing',hidden:true});
 function configureExchange(exchangeCosts,materialNames){
  costs=exchangeCosts??{};names=materialNames??{};renderKey=null;
 }
 function refresh(){
  for(const [id,inputs] of fields)for(const field of inputs)field.refresh(prices.get(id)??'');
  if(!editable)renderPriceList();
  for(const [id,output] of linkFields)output.textContent=prices.has(id)?formatBudgetQuantity(prices.get(id),true):unpriced();
  if(priorityField)priorityField.value=priority;
  for(const [id,output] of recipeFields){
   const amount=exchangeUnitPrice(costs[id],prices);
   output.textContent=t('q.budgetExchangeUnit',{amount:amount===null?unpriced():formatBudgetQuantity(amount,true)});
  }
  onChange();
 }
 function priceField(id,label,unitLabel=t('q.budgetUnitPrice')){
  let draft=prices.get(id)??'',dirty=false;
  const saved=()=>prices.get(id)??'';
  const normalized=value=>value==='0'?'':value;
  const commit=()=>{
   if(!dirty||draft==='1')return;
   if(!setBudgetPrice(prices,id,draft)){onError?.(Error(t('itemLookup.priceSaveFailed')));return;}
   dirty=false;refresh();
  };
  const save=el('button',{type:'button',text:t('save'),'aria-label':t('save')+' '+label,disabled:true,onclick:commit});
  const field=budgetPriceInput({element:el,label:label+' '+unitLabel,value:draft,placeholder:unpriced(),current:()=>draft,onCommit:commit,onChange:value=>{
   draft=value;dirty=normalized(draft)!==saved();save.disabled=!dirty||draft==='1';
  }});
  if(!fields.has(id))fields.set(id,new Set());
  fields.get(id).add({refresh:value=>{
   if(!dirty){draft=value;field.value=formatBudgetPrice(value);}
   dirty=normalized(draft)!==value;save.disabled=!dirty||draft==='1';
  }});
  return el('div',{class:'budget-price-save'},[field,save]);
 }
 function link(id,name){
  const label=formatDisplayName(name,id);
  return itemReference({element:el,t,id,content:el('span',{text:label,title:label}),open:openItem,onError});
 }
 function recipeEditor(id,cost){
  const output=el('output',{class:'budget-exchange-unit','aria-live':'polite'});
  const amount=exchangeUnitPrice(cost,prices);
  output.textContent=t('q.budgetExchangeUnit',{amount:amount===null?unpriced():formatBudgetQuantity(amount,true)});
  recipeFields.set(id,output);
  const rows=Object.entries(cost.materials).map(([material,qty])=>{
   const name=names[material]??'#'+material;
   return el('div',{class:'budget-exchange-line'},[
    el('span',{},[link(material,name),el('span',{text:' ×'+formatBudgetQuantity(qty)})]),
    priceField(material,formatDisplayName(name,material))
   ]);
  });
  return el('details',{class:'budget-exchange-details',open:expanded.get(id)??false,ontoggle:e=>expanded.set(id,e.target.open)},[
   el('summary',{text:t('q.budgetExchangeRecipe')}),
   ...rows,el('div',{class:'budget-exchange-fee',text:t('q.budgetExchangeFee',{amount:formatBudgetQuantity(cost.zeny,true)})}),output
  ]);
 }
 function renderPriceList(){
  const projected=budgetAcquisitionRows(plannedMaterials.map(m=>({...m,quantity:'1'})),prices,costs,priority,names)??[];
  const materials=projected.filter(m=>m.itemId!==null);
  const key=JSON.stringify(materials.map(m=>[m.itemId,m.name]));
  if(key===renderKey)return;
  renderKey=key;linkFields.clear();
  node.hidden=materials.length===0;
  if(node.hidden){node.replaceChildren();return;}
  if(refinement&&!priorityField)priorityField=el('select',{'aria-label':t('q.budgetPricePriority'),value:priority,onchange:()=>{
   if(setBudgetPricePriority(priorityField.value)){priority=priorityField.value;refresh();}
   else{priorityField.value=priority;onError?.(Error(t('itemLookup.priceSaveFailed')));}
  }},['direct','exchange'].map(id=>el('option',{value:id,text:t('q.budgetPriority.'+id)})));
  node.replaceChildren(el('summary',{text:t('q.budgetPrices')}),...(priorityField?[el('label',{class:'field budget-price-priority'},[el('span',{text:t('q.budgetPricePriority')}),priorityField])]:[]),el('div',{class:'budget-price-grid'},materials.map(({itemId:id,name})=>{
   const label=formatDisplayName(name,id);
   const value=el('span',{class:'budget-price-link-value',text:prices.has(id)?formatBudgetQuantity(prices.get(id),true):unpriced()});
   linkFields.set(id,value);
   const content=el('span',{class:'budget-material-price-content'},[el('span',{text:label,title:label}),value]);
   return el('div',{class:'budget-material-price'},[itemReference({element:el,t,id,content,open:openItem,onError})]);
  })));
 }
 function render(cases){
  const materials=new Map();
  for(const c of cases)for(const m of c.materials)if(m.itemId!==null)materials.set(String(m.itemId),m);
  if(!editable){plannedMaterials=[...materials.values()];renderPriceList();return;}
  const key=JSON.stringify([...materials].sort(([a],[b])=>a.localeCompare(b)));
  if(key===renderKey)return;
  renderKey=key;fields.clear();recipeFields.clear();linkFields.clear();
  node.hidden=materials.size===0;
  if(node.hidden){node.replaceChildren();return;}
  node.replaceChildren(...[...materials].map(([id,material])=>el('div',{class:'item-price-entry'},[
   el('div',{class:'item-price-direct'},[
    el('span',{text:t(material.equipment?'itemLookup.equipmentPrice':'itemLookup.price')}),
    priceField(id,formatDisplayName(material.name,id),t(material.equipment?'itemLookup.equipmentPrice':'itemLookup.price'))
   ]),
   ...(costs[id]?[recipeEditor(id,costs[id])]:[])
  ])));
 }
 // Both tools project actual acquisition materials for every comparison.
 // Rebuild atomically only if the projected rows or comparison quantities
 // change; price-only edits update the same text nodes.
 function report({materials,materialCell,quantityCell,previousCell=null,previousMaterials=null,expectedMaterials=null,base=null}){
  let cells=[],rowKey=null;
  function row(material,baseRow=false,expected,previous){
   const unit=el('span',{text:unpriced()}),subtotal=el('td',{class:'budget-report-subtotal'});
   const priceLink=baseRow||material.itemId===null?unit:itemReference({element:el,t,id:material.itemId,content:unit,open:openItem,onError});
   const unitCell=el('td',{class:'budget-report-unit'},[priceLink]);
   cells.push({unit,subtotal});
   return el('tr',{},[
    baseRow?el('td',{text:base.label}):materialCell(material),
    unitCell,
    baseRow?(base.quantityCell?.()??el('td',{text:formatBudgetQuantity(base.quantity)})):quantityCell(material,expected),
    ...(previousCell?[baseRow?el('td',{text:'—'}):previousCell(material,previous)]:[]),
    subtotal
   ]);
  }
  const headers=['q.material','q.budgetUnitPrice','q.quantity',...(previousCell?['q.budgetPrevious']:[]),'q.budgetLineTotal'];
  const total=el('output',{class:'budget-report-total','aria-live':'polite'}),body=el('tbody',{});
  const table=el('table',{class:'analysis-table budget-material-table'},[
   el('thead',{},[el('tr',{},headers.map(key=>el('th',{scope:'col',text:t(key)})))]),body,
   el('tfoot',{},[el('tr',{},[el('td',{colspan:headers.length},[total])])])
  ]);
  function update(){
   const project=rows=>budgetAcquisitionRows(rows??[],prices,costs,priority,names);
   const current=project(materials),expected=project(expectedMaterials),previous=project(previousMaterials);
   if(current===null||expected===null||previous===null){total.textContent=t('q.budgetUnavailable');return;}
   const projected=new Map(current.map(m=>[m.itemId,m]));
   for(const m of [...expected,...previous])if(!projected.has(m.itemId))projected.set(m.itemId,{...m,quantity:'0'});
   const rows=[...projected.values()],expectedById=new Map(expected.map(m=>[m.itemId,m.quantity])),previousById=new Map(previous.map(m=>[m.itemId,m.quantity]));
   const key=JSON.stringify([rows,expected,previous]);
   if(key!==rowKey){
    cells=[];const next=rows.map(m=>row(m,false,expectedMaterials?expectedById.get(m.itemId)??'0':null,previousById.get(m.itemId)??'0'));
    if(base)next.push(row(null,true));body.replaceChildren(...next);rowKey=key;
   }
   const result=budgetPriceBreakdown(rows,prices,base?{quantity:base.quantity,price:base.price()}:null);
   for(const [i,cell] of cells.entries()){
    const line=result?.lines[i];
    cell.unit.textContent=line?(line.unitPrice==='—'?unpriced():line.unitPrice):'—';
    cell.subtotal.textContent=line?(line.total==='—'?unpriced():line.total):'—';
   }
   total.textContent=result?t(result.missing?'q.budgetPricePartial':'q.budgetPriceTotal',{amount:result.amount,missing:result.missing}):t('q.budgetUnavailable');
  }
  update();return {node:table,update};
 }
 function storageChanged(event){
  if(disposed)return;
  if(event.key===BUDGET_PRICE_KEY){prices.clear();for(const [id,price] of budgetPrices())prices.set(id,price);}
  else if(event.key===BUDGET_PRIORITY_KEY&&refinement){priority=budgetPricePriority();}
  else return;
  refresh();
 }
 globalThis.addEventListener?.('storage',storageChanged);
 function dispose(){disposed=true;globalThis.removeEventListener?.('storage',storageChanged);fields.clear();recipeFields.clear();linkFields.clear();}
 return {node,render,report,dispose,configureExchange,purchasePrice:id=>prices.get(String(id))??'',effectivePrice:id=>budgetEffectivePrices(prices,costs,priority).get(String(id))??''};
}
