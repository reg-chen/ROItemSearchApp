import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const BUDGET_PRICE_KEY='ro-budget-zeny-prices-v1';
const validPrice=value=>typeof value==='string'&&/^\d{1,39}$/.test(value);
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
 if(!validId(id)||value===null)return false;
 // Merge with the latest persisted prices before applying this one edit.
 // A material edit in the other tool must not resurrect an older map.
 const stored=readJsonPreference(BUDGET_PRICE_KEY);
 if(stored&&typeof stored==='object'&&!Array.isArray(stored)){prices.clear();for(const [key,price] of Object.entries(stored))if(validId(key)&&validPrice(price))prices.set(key,price);}
 if(value==='')prices.delete(id);
 else prices.set(id,value);
 writeJsonPreference(BUDGET_PRICE_KEY,Object.fromEntries(prices));
 return true;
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
  const valid=validPrice(price);
  const row={quantity:formatBudgetQuantity(quantity,id===null),unitPrice:valid?grouped(BigInt(price)):'—',total:'—'};
  if(qty===0n)row.total='0';
  else if(valid){
   const amount=wholeZeny(qty*BigInt(price));
   total+=amount;row.total=grouped(amount);
  }else missing.add(id);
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
