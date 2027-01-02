import {itemReference} from './item-reference.js';
import {formatDisplayName} from '../state/display-names.js';
import {budgetPrices,setBudgetPrice,budgetPriceBreakdown,formatBudgetQuantity,BUDGET_PRICE_KEY,normalizeBudgetPrice,formatBudgetPrice,budgetItemPriorities,setBudgetItemPriority,exchangeUnitPrice,budgetEffectivePrices,budgetAcquisitionRows,BUDGET_ITEM_PRIORITIES_KEY} from '../state/budget-prices.js';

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
export function budgetPriceEditor({element:el,t,onChange,openItem,onError,editable=false,onExclusionsChange}){
 const prices=budgetPrices(),priorities=budgetItemPriorities();
 const fields=new Map(),recipeFields=new Map(),expanded=new Map(),materialCards=new Map();
 const excluded=new Set();
 let exclusionCandidates=new Set(),exclusionKey=null;
 let disposed=false,costs={},names={},renderKey=null,plannedMaterials=[],priceGrid=null;
 const unpriced=()=>t('q.budgetUnpriced');
 // A missing price is not a zero price. Keep the same neutral, accessible
 // status glyph in every read-only price display; editable inputs keep their
 // text placeholder so users know what they can enter.
 const renderedPrices=new WeakMap();
 function renderPrice(output,value,prefix='',fallback=false){
  const key=JSON.stringify([value,prefix,fallback]);if(renderedPrices.get(output)===key)return;
  renderedPrices.set(output,key);
  const missingIcon=label=>el('span',{class:'budget-unpriced-icon',role:'img','aria-label':label,title:label});
  if(fallback){
   // Distinguish an unpriced market purchase from an explicit exchange route.
   // The actual price and its acquisition requirements stay unchanged.
   output.textContent='';
   output.replaceChildren(missingIcon(t('q.budgetMarketUnpriced')),el('span',{class:'budget-price-fallback-value',text:(value??'—')+t('q.budgetExchangeFallback')}));
   return;
  }
  if(value!==null){output.replaceChildren();output.textContent=prefix+value;return;}
  output.textContent=prefix;
  output.replaceChildren(...(prefix?[el('span',{text:prefix})]:[]),missingIcon(unpriced()));
 }
 function renderExchangePrice(output,id){
  const amount=exchangeUnitPrice(costs[id],prices);
  if(amount===null)renderPrice(output,null,t('q.budgetExchangeUnitLabel'));
  else renderPrice(output,t('q.budgetExchangeUnit',{amount:formatBudgetQuantity(amount,true)}));
 }
 const node=el(editable?'section':'details',{class:editable?'item-price-editor':'enchant-budget-pricing',hidden:true});
 function configureExchange(exchangeCosts,materialNames){
  costs=exchangeCosts??{};names=materialNames??{};renderKey=null;
 }
 function refresh(){
  for(const [id,inputs] of fields)for(const field of inputs)field.refresh(prices.get(id)??'');
  if(!editable)renderPriceList();
  for(const [id,output] of recipeFields)renderExchangePrice(output,id);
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
  fields.get(id).add({focus:()=>{field.focus?.();field.select?.();},refresh:value=>{
   if(!dirty){draft=value;field.value=formatBudgetPrice(value);}
   dirty=normalized(draft)!==value;save.disabled=!dirty||draft==='1';
  }});
  return el('div',{class:'budget-price-save'},[field,save]);
 }
 function link(id,name){
  const label=formatDisplayName(name,id);
  return itemReference({element:el,t,id,content:el('span',{text:label,title:label}),open:openItem,onError,focusPrice:true});
 }
 function recipeEditor(id,cost){
  const output=el('output',{class:'budget-exchange-unit','aria-live':'polite'});
  renderExchangePrice(output,id);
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
 function setExclusionCandidates(ids){
  const next=[...new Set((ids??[]).map(String))].sort();
  const key=JSON.stringify(next);
  if(key===exclusionKey)return;
  exclusionKey=key;exclusionCandidates=new Set(next);renderKey=null;
 }
 function exclusionControl(id,name){
  const label=t('refine.excludeMaterial');
  return el('label',{class:'budget-material-exclusion'},[
   el('input',{type:'checkbox',checked:excluded.has(id),'aria-label':formatDisplayName(name,id)+' '+label,'data-exclude-material':id,onchange:event=>{
    if(event.target.checked)excluded.add(id);else excluded.delete(id);
    onExclusionsChange?.();onChange();
   }}),el('span',{text:label})
  ]);
 }
 function acquisitionRows(id){
  return budgetAcquisitionRows([{itemId:id,name:names[id]??'#'+id,quantity:'1'}],prices,costs,priorities,names);
 }
 function materialCard(id,name,hasRecipe,eligible){
  const label=formatDisplayName(name,id),value=el('span',{class:'budget-price-link-value'});
  // The canonical item, its price and its controls occupy exactly one card.
  // A recipe's acquisition ingredients expand beneath its own controls.
  const content=el('span',{class:'budget-material-price-content'},[el('span',{text:label,title:label}),value]);
  const priceLink=itemReference({element:el,t,id,content,open:openItem,onError,focusPrice:true});
  const select=hasRecipe?el('select',{'aria-label':label+' '+t('q.budgetPricePriority'),value:priorities.get(id)??'direct',onchange:()=>{
   if(setBudgetItemPriority(priorities,id,select.value))refresh();
   else{select.value=priorities.get(id)??'direct';onError?.(Error(t('itemLookup.priceSaveFailed')));}
  }},['direct','exchange'].map(value=>el('option',{value,text:t('q.budgetPriority.'+value)}))):null;
  const exclusion=eligible?exclusionControl(id,name):null;
  const controls=select||exclusion?el('div',{class:'budget-material-controls'},[...(select?[select]:[]),...(exclusion?[exclusion]:[])]):null;
  const ingredients=hasRecipe?el('div',{class:'budget-material-ingredients',hidden:true}):null;
  const card=el('div',{class:'budget-material-price','data-material-id':id},[priceLink,...(controls?[controls]:[]),...(ingredients?[ingredients]:[])]);
  return {node:card,value,select,exclusion,ingredients,ingredientRows:new Map(),ingredientKey:null,signature:JSON.stringify([name,hasRecipe,eligible])};
 }
 function reconcileMaterialCards(grid,cards){
  // Keep unchanged controls connected: a priority change may add/remove
  // ingredient cards, but must not remount its select or steal focus.
  if(typeof grid.insertBefore!=='function'||typeof grid.removeChild!=='function'){
   if(grid.children.length!==cards.length||cards.some((card,i)=>grid.children[i]!==card))grid.replaceChildren(...cards);
   return;
  }
  const keep=new Set(cards);
  for(const child of Array.from(grid.children))if(!keep.has(child))grid.removeChild(child);
  cards.forEach((card,i)=>{if(grid.children[i]!==card)grid.insertBefore(card,grid.children[i]??null);});
 }
 function renderIngredients(card,id,active,eligibleLeaves){
  if(!card.ingredients)return;
  const cost=costs[id];
  const rows=active?Object.entries(cost.materials??{}):[];
  card.ingredients.hidden=!active;
  const key=JSON.stringify([active,cost.zeny,rows.map(([leaf,qty])=>[leaf,qty,names[leaf],eligibleLeaves.has(leaf)])]);
  if(key!==card.ingredientKey){
   card.ingredientKey=key;
   card.ingredientRows.clear();
   const children=rows.map(([leaf,qty])=>{
    const name=names[leaf]??'#'+leaf,label=formatDisplayName(name,leaf);
    const value=el('span',{class:'budget-price-link-value'});
    const content=el('span',{class:'budget-material-price-content'},[el('span',{text:label+' ×'+formatBudgetQuantity(qty),title:label}),value]);
    const ref=itemReference({element:el,t,id:leaf,content,open:openItem,onError,focusPrice:true});
    const exclusion=eligibleLeaves.has(leaf)?exclusionControl(leaf,name):null;
    card.ingredientRows.set(leaf,{value,exclusion});
    return el('div',{class:'budget-material-ingredient','data-ingredient-id':leaf},[ref,...(exclusion?[exclusion]:[])]);
   });
   if(active&&cost.zeny!=='0')children.push(el('div',{class:'budget-exchange-fee',text:t('q.budgetExchangeFee',{amount:formatBudgetQuantity(cost.zeny,true)})}));
   card.ingredients.replaceChildren(...children);
  }
  for(const [leaf,row] of card.ingredientRows){
   const amount=prices.get(leaf)??null;
   renderPrice(row.value,amount===null?null:formatBudgetQuantity(amount,true));
   if(row.exclusion)row.exclusion.children[0].checked=excluded.has(leaf);
  }
 }
 function renderPriority(select,priority,market,exchange){
  // Native select options accept text, so use a compact cost-down glyph with
  // a localized accessible label. Neither comparison nor refresh selects a
  // different acquisition route.
  const cheaper=market!==null&&exchange!==null&&BigInt(market)!==BigInt(exchange)?
   (BigInt(market)<BigInt(exchange)?'direct':'exchange'):null;
  for(const option of select.children){
   const label=t('q.budgetPriority.'+option.value),marked=option.value===cheaper;
   const text=label+(marked?' ↓':'');
   if(option.textContent!==text)option.textContent=text;
   const hint=marked?t('q.budgetPriorityCheaper',{source:label}):label;
   option.title=marked?hint:'';
   option.setAttribute('aria-label',hint);
  }
  select.value=priority;
 }
 function renderPriceList(){
  const recipeIds=new Set(plannedMaterials.filter(m=>Object.hasOwn(costs,String(m.itemId))).map(m=>String(m.itemId)));
  const eligibleLeaves=new Set([...exclusionCandidates].flatMap(id=>(acquisitionRows(id)??[]).filter(row=>row.itemId!==null&&row.quantity!=='0').map(row=>String(row.itemId))));
  const materials=new Map();
  // Keep one top-level card per planned material. Shared ingredients appear
  // only beneath the recipes that consume them, using the same stored price.
  for(const m of plannedMaterials)if(m.itemId!==null)materials.set(String(m.itemId),m.name);
  node.hidden=materials.size===0;
  if(!priceGrid){priceGrid=el('div',{class:'budget-price-grid'});node.replaceChildren(el('summary',{text:t('q.budgetPrices')}),priceGrid);}
  const rows=[];
  for(const [id,name] of materials){
   const hasRecipe=recipeIds.has(id),eligible=eligibleLeaves.has(id)||exclusionCandidates.has(id);
   const signature=JSON.stringify([name,hasRecipe,eligible]);
   let card=materialCards.get(id);
   if(!card||card.signature!==signature){card=materialCard(id,name,hasRecipe,eligible);materialCards.set(id,card);}
   const priority=priorities.get(id)??'direct';
   const market=prices.get(id)??null,exchange=hasRecipe?exchangeUnitPrice(costs[id],prices):null;
   if(card.select)renderPriority(card.select,priority,market,exchange);
   const acquisition=hasRecipe?acquisitionRows(id):null;
   const byExchange=hasRecipe&&acquisition!==null&&!acquisition.some(row=>String(row.itemId)===id);
   const explicitExchange=byExchange&&priority==='exchange';
   const fallback=byExchange&&!explicitExchange;
   const amount=byExchange?exchange:market;
   renderPrice(card.value,amount===null?null:formatBudgetQuantity(amount,true),explicitExchange?t('q.budgetExchangeUnitLabel'):'',fallback);
   const priceTitle=amount===null?unpriced():formatBudgetQuantity(amount,true);
   card.value.title=fallback?t('q.budgetMarketUnpriced')+' '+t('q.budgetExchangeUnitLabel')+priceTitle:byExchange?t('q.budgetExchangeUnitLabel')+priceTitle:priceTitle;
   card.node.setAttribute('data-acquisition',byExchange?'exchange':'direct');
   if(card.exclusion)card.exclusion.children[0].checked=excluded.has(id);
   renderIngredients(card,id,explicitExchange,eligibleLeaves);
   rows.push(card.node);
  }
  for(const id of materialCards.keys())if(!materials.has(id))materialCards.delete(id);
  reconcileMaterialCards(priceGrid,rows);
 }
 function render(cases){
  const materials=new Map();
  for(const c of cases)for(const m of c.materials)if(m.itemId!==null)materials.set(String(m.itemId),m);
  if(!editable){plannedMaterials=[...materials.values()];renderPriceList();return;}
  const key=JSON.stringify([...materials].sort(([a],[b])=>a.localeCompare(b)));
  if(key===renderKey)return;
  renderKey=key;fields.clear();recipeFields.clear();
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
 function report({materials,materialCell,quantityCell,previousCell=null,previousMaterials=null,expectedMaterials=null,base=null,authoritativeTotal=null}){
  let cells=[],rowKey=null;
  function row(material,baseRow=false,expected,previous){
   const unit=el('span',{}),subtotal=el('td',{class:'budget-report-subtotal'});
   const priceLink=baseRow||material.itemId===null?unit:itemReference({element:el,t,id:material.itemId,content:unit,open:openItem,onError,focusPrice:true});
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
   const project=rows=>budgetAcquisitionRows(rows??[],prices,costs,priorities,names);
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
    renderPrice(cell.unit,line?(line.unitPrice==='—'?null:line.unitPrice):'—');
    renderPrice(cell.subtotal,line?(line.total==='—'?null:line.total):'—');
   }
   // The minimum-cost solver's exact expectation is authoritative. Per-row
   // displayed quantities are rounded independently and may not sum to it.
   const exact=authoritativeTotal?.();
   const amount=typeof exact==='string'&&/^\d+$/.test(exact)?formatBudgetQuantity(exact,true):result?.amount;
   total.textContent=result?t(result.missing?'q.budgetPricePartial':'q.budgetPriceTotal',{amount,missing:result.missing}):t('q.budgetUnavailable');
  }
  update();return {node:table,update};
 }
 function optimizationPrices(ids,basePrice){
  const unitPrices={},incompleteItems=[],excludedItems=[];
  for(const id of [...new Set(ids.map(String))].sort((a,b)=>a.localeCompare(b))){
   const rows=acquisitionRows(id);
   if(excluded.has(id)||rows?.some(row=>row.itemId!==null&&row.quantity!=='0'&&excluded.has(String(row.itemId))))excludedItems.push(Number(id));
   const result=rows&&budgetPriceBreakdown(rows,prices);
   if(result){unitPrices[id]=result.amount.replaceAll(',','');if(result.missing)incompleteItems.push(Number(id));}
   else incompleteItems.push(Number(id));
  }
  return {unitPrices,incompleteItems,excludedItems,basePrice:basePrice||null};
 }
 function storageChanged(event){
  if(disposed)return;
  if(event.key===BUDGET_PRICE_KEY){prices.clear();for(const [id,price] of budgetPrices())prices.set(id,price);}
  else if(event.key===BUDGET_ITEM_PRIORITIES_KEY){priorities.clear();for(const [id,value] of budgetItemPriorities())priorities.set(id,value);}
  else return;
  refresh();
 }
 globalThis.addEventListener?.('storage',storageChanged);
 function dispose(){disposed=true;globalThis.removeEventListener?.('storage',storageChanged);fields.clear();recipeFields.clear();materialCards.clear();}
 // A solved report is a receipt, not a live revaluation of past spending.
 // Snapshot only the sparse price/priority maps; immutable catalog data is shared.
 function quoteKey(ids){
  const relevant=[...new Set(ids.map(String))].sort();
  return JSON.stringify(relevant.map(id=>[id,(acquisitionRows(id)??[]).map(r=>[r.itemId,r.quantity,r.itemId===null?'1':prices.get(r.itemId)??null])]));
 }
 function quoteSnapshot(ids){return {prices:new Map(prices),priorities:new Map(priorities),costs,names,key:quoteKey(ids)};}
 return {node,render,report,dispose,configureExchange,setExclusionCandidates,optimizationPrices,quoteKey,quoteSnapshot,exclusions:()=>[...excluded].sort(),restoreExclusions:ids=>{excluded.clear();if(Array.isArray(ids))for(const id of ids)if(typeof id==='string'&&/^\d{1,20}$/.test(id))excluded.add(id);renderKey=null;},isExcluded:id=>excluded.has(String(id)),focusPrice:id=>fields.get(String(id))?.values().next().value?.focus(),priceStatus:(value,prefix='')=>{const output=el('span',{});renderPrice(output,value,prefix);return output;},purchasePrice:id=>prices.get(String(id))??'',effectivePrice:id=>budgetEffectivePrices(prices,costs,priorities).get(String(id))??''};
}
