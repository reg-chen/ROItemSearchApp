import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const BUDGET_PRICE_KEY='ro-budget-zeny-prices-v1';
export const BUDGET_PRIORITY_KEY='ro-budget-price-priority-v1';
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
export function budgetPricePriority(){
 return readJsonPreference(BUDGET_PRIORITY_KEY)==='exchange'?'exchange':'direct';
}
export function setBudgetPricePriority(priority){
 return ['direct','exchange'].includes(priority)&&writeJsonPreference(BUDGET_PRIORITY_KEY,priority);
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
export function budgetEffectivePrices(prices,costs,priority='direct'){
 const effective=new Map(prices);
 for(const [id,cost] of Object.entries(costs??{})){
  const value=exchangeUnitPrice(cost,prices);
  if(value!==null&&(priority==='exchange'||!effective.has(id)))effective.set(id,value);
 }
 return effective;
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
