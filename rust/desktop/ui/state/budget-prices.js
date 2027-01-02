import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const BUDGET_PRICE_KEY='ro-budget-zeny-prices-v1';
export const BUDGET_ITEM_PRIORITIES_KEY='ro-budget-item-priorities-v1';
const validPrice=value=>typeof value==='string'&&/^\d{1,39}$/.test(value)&&BigInt(value)>1n;
const validId=id=>/^\d{1,20}$/.test(id);
// Display grouping never changes the exact integer identity or value.
export function normalizeBudgetPrice(value){
 if(typeof value!=='string')return null;
 const text=value.trim().replace(/\s/g,'');
 if(!/^[0-9,]*$/.test(text))return null;
 const digits=text.replaceAll(',','');
 if(digits.length>39)return null;
 return digits?BigInt(digits).toString():'';
}
export function formatBudgetPrice(value){
 const digits=normalizeBudgetPrice(value);
 return digits===null?'':digits.replace(/\B(?=(\d{3})+(?!\d))/g,',');
}

export function budgetPrices(){
 const stored=readJsonPreference(BUDGET_PRICE_KEY);
 return new Map(Object.entries(stored??{}).filter(([id,price])=>validId(id)&&validPrice(price)));
}
export function setBudgetPrice(prices,id,value){
 value=normalizeBudgetPrice(value);
 if(!validId(id)||value===null||value==='1')return false;
 // Merge with the latest persisted prices before applying this one edit.
 // A material edit in the other tool must not resurrect an older map.
 const stored=readJsonPreference(BUDGET_PRICE_KEY);
 const latest=stored&&typeof stored==='object'&&!Array.isArray(stored)?new Map(Object.entries(stored).filter(([key,price])=>validId(key)&&validPrice(price))):new Map(prices);
 if(value===''||value==='0')latest.delete(id);
 else latest.set(id,value);
 if(!writeJsonPreference(BUDGET_PRICE_KEY,Object.fromEntries(latest)))return false;
 prices.clear();for(const [key,price] of latest)prices.set(key,price);
 return true;
}
const validPriority=value=>value==='direct'||value==='exchange';
export function budgetItemPriorities(){
 const stored=readJsonPreference(BUDGET_ITEM_PRIORITIES_KEY);
 return new Map(Object.entries(stored??{}).filter(([id,value])=>validId(id)&&validPriority(value)));
}
export function setBudgetItemPriority(priorities,id,priority){
 id=String(id);
 if(!validId(id)||!validPriority(priority))return false;
 // Save only this material's preference, not a global strategy.
 const latest=budgetItemPriorities();
 if(priority==='direct')latest.delete(id);else latest.set(id,priority);
 if(!writeJsonPreference(BUDGET_ITEM_PRIORITIES_KEY,Object.fromEntries(latest)))return false;
 priorities.clear();for(const [item,value] of latest)priorities.set(item,value);
 return true;
}
export function exchangeUnitPrice(cost,prices){
 if(!cost||typeof cost.zeny!=='string'||!/^\d+$/.test(cost.zeny))return null;
 let total=BigInt(cost.zeny);
 for(const [id,qty] of Object.entries(cost.materials??{})){
  const price=prices.get(id);
  if(!validPrice(price)||typeof qty!=='string'||!/^\d+$/.test(qty))return null;
  total+=BigInt(price)*BigInt(qty);
 }
 return total.toString();
}
// Priority selects the acquisition route, not merely the displayed unit price.
// An incomplete recipe stays selected; its unpriced leaves are counted as
// zero by the shared breakdown, while known prices and fees are retained.
function useExchange(id,prices,costs,priorities){
 const cost=costs[id];
 return !!cost&&typeof cost.zeny==='string'&&/^\d+$/.test(cost.zeny)&&
  (priorities.get(id)==='exchange'||!prices.has(id));
}
export function budgetEffectivePrices(prices,costs,priorities=new Map()){
 const effective=new Map(prices);
 for(const [id,cost] of Object.entries(costs??{})){
  if(!useExchange(id,prices,costs,priorities))continue;
  const value=exchangeUnitPrice(cost,prices);
  if(value===null)effective.delete(id);else effective.set(id,value);
 }
 return effective;
}
// ExchangeCatalog supplies flattened recipes (all ingredients are leaf IDs).
// Project once for all reports and the price list, merging shared ingredients
// and native fees. Quantities stay exact hundredths, never floating point.
export function budgetAcquisitionRows(materials,prices,costs={},priorities=new Map(),names={}){
 const rows=new Map();
 let decimal=false;
 function add(id,name,quantity){
  const old=rows.get(id);
  if(old)old.quantity+=quantity;
  else rows.set(id,{itemId:id,name,quantity});
 }
 for(const material of materials){
  const qty=quantityHundredths(material.quantity);
  if(qty===null)return null;
  decimal ||= material.quantity.includes('.');
  const id=material.itemId===null?null:String(material.itemId);
  if(id!==null&&useExchange(id,prices,costs,priorities)){
   const cost=costs[id];
   for(const [leaf,count] of Object.entries(cost.materials??{})){
    if(typeof count!=='string'||!/^\d+$/.test(count))return null;
    add(leaf,names[leaf]??'#'+leaf,qty*BigInt(count));
   }
   if(cost.zeny!=='0')add(null,'Zeny',qty*BigInt(cost.zeny));
  }else add(id,material.name??(id===null?'Zeny':'#'+id),qty);
 }
 return [...rows.values()].map(({itemId,name,quantity})=>({
  itemId,name,quantity:(quantity/100n).toString()+(decimal?'.'+(quantity%100n).toString().padStart(2,'0'):'')
 }));
}
// Native quantities are decimal strings with at most two fractional digits.
// Preserve exact hundredths until converting each Zeny line to an integer.
// The integer footer is the sum of the displayed lines, never a second
// independently rounded floating-point calculation.
function quantityHundredths(value){
 if(typeof value!=='string'||!/^\d+(?:\.\d{1,2})?$/.test(value))return null;
 const [whole,fraction='']=value.split('.');
 return BigInt(whole)*100n+BigInt(fraction.padEnd(2,'0'));
}
const wholeZeny=hundredths=>(hundredths+50n)/100n;
const grouped=value=>value.toLocaleString('en-US');
export function formatBudgetQuantity(value,zeny=false){
 const qty=quantityHundredths(value);
 if(qty===null)return '—';
 if(zeny)return grouped(wholeZeny(qty));
 const [whole,fraction]=value.split('.');
 return grouped(BigInt(whole))+(fraction===undefined?'':'.'+fraction);
}
export function budgetPriceBreakdown(materials,prices,base=null){
 let total=0n;const missing=new Set(),lines=[];
 function add(id,quantity,price){
  const qty=quantityHundredths(quantity);
  if(qty===null)return false;
  const valid=typeof price==='string'&&/^\d+$/.test(price);
  const row={quantity:formatBudgetQuantity(quantity,id===null),unitPrice:valid?grouped(BigInt(price)):'—',total:'—'};
  if(qty===0n)row.total='0';
  else if(valid){
   const amount=wholeZeny(qty*BigInt(price));
   total+=amount;row.total=grouped(amount);
  }else{missing.add(id);row.total='0';}
  lines.push(row);return true;
 }
 for(const material of materials){
  if(!add(material.itemId,material.quantity,material.itemId===null?'1':prices.get(material.itemId)))return null;
 }
 if(base&&!add('priced-base',base.quantity,base.price))return null;
 return {lines,amount:grouped(total),missing:missing.size};
}
export function budgetPriceTotal(materials,prices,base=null){
 const report=budgetPriceBreakdown(materials,prices,base);
 return report?{amount:report.amount,missing:report.missing}:null;
}

// The refinement optimizer returns exact fractions. Never derive a subtotal
// or an exchange ingredient count from a previously rounded display value.
export const exactZero=()=>({numerator:'0',denominator:'1'});
function exactParts(value){
 const n=BigInt(value.numerator),d=BigInt(value.denominator);
 if(n<0n||d<=0n)throw Error('invalidRefinementQuantity');
 return [n,d];
}
function exactReduced(n,d){
 let a=n,b=d;while(b){const r=a%b;a=b;b=r;}
 const divisor=a||1n;return {numerator:String(n/divisor),denominator:String(d/divisor)};
}
export function addBudgetExact(a,b){
 const [n,d]=exactParts(a),[m,e]=exactParts(b);
 return exactReduced(n*e+m*d,d*e);
}
export function scaleBudgetExact(value,factor){
 const [n,d]=exactParts(value);return exactReduced(n*BigInt(factor),d);
}
export function formatBudgetExact(value,integer=false){
 const [n,d]=exactParts(value),scale=integer?1n:100n;
 const rounded=(2n*n*scale+d)/(2n*d);
 return grouped(rounded/scale)+(integer?'':'.'+String(rounded%scale).padStart(2,'0'));
}
// Use the exact same route decision as the price editor, with the prices
// and priorities captured at solve time. Direct fees remain Zeny rows.
export function budgetExactAcquisitionRows(materials,{prices,costs,priorities,names}){
 const rows=new Map();
 const add=(id,quantity)=>{
  if(BigInt(quantity.numerator)===0n)return;
  const old=rows.get(id);
  if(old)old.quantity=addBudgetExact(old.quantity,quantity);
  else rows.set(id,{itemId:id,name:id===null?'Zeny':names[id]??'#'+id,quantity});
 };
 for(const material of materials){
  const id=material.itemId===null?null:String(material.itemId);
  if(id!==null&&useExchange(id,prices,costs,priorities)){
   const cost=costs[id];
   for(const [leaf,count] of Object.entries(cost.materials??{}))add(leaf,scaleBudgetExact(material.quantity,count));
   if(cost.zeny!=='0')add(null,scaleBudgetExact(material.quantity,cost.zeny));
  }else add(id,material.quantity);
 }
 return [...rows.values()];
}
