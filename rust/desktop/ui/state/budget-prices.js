import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const BUDGET_PRICE_KEY='ro-budget-zeny-prices-v1';
const validPrice=value=>typeof value==='string'&&/^\d{1,39}$/.test(value);
const validId=id=>/^\d{1,20}$/.test(id);
export function budgetPrices(){
 const stored=readJsonPreference(BUDGET_PRICE_KEY);
 return new Map(Object.entries(stored??{}).filter(([id,price])=>validId(id)&&validPrice(price)));
}
export function setBudgetPrice(prices,id,value){
 if(!validId(id)||value!==''&&!validPrice(value))return false;
 // Merge with the latest persisted prices before applying this one edit.
 // A material edit in the other tool must not resurrect an older map.
 const stored=readJsonPreference(BUDGET_PRICE_KEY);
 if(stored&&typeof stored==='object'&&!Array.isArray(stored)){prices.clear();for(const [key,price] of Object.entries(stored))if(validId(key)&&validPrice(price))prices.set(key,price);}
 if(value==='')prices.delete(id);
 else prices.set(id,BigInt(value).toString());
 writeJsonPreference(BUDGET_PRICE_KEY,Object.fromEntries(prices));
 return true;
}
// Native quantities are decimal strings with at most two fractional digits.
// Compute in hundredths of one Zeny, with no Number intermediates.
export function budgetPriceTotal(materials,prices,base=null){
 let total=0n;const missing=new Set();
 for(const material of materials){
  const value=material.quantity;
  if(!/^\d+(?:\.\d{1,2})?$/.test(value))return null;
  const [whole,fraction='']=value.split('.');
  const qty=BigInt(whole)*100n+BigInt(fraction.padEnd(2,'0'));
  if(qty===0n)continue;
  if(material.itemId===null){total+=qty;continue;}
  const price=prices.get(material.itemId);
  if(!validPrice(price)){missing.add(material.itemId);continue;}
  total+=qty*BigInt(price);
 }
 if(base&&/^\d+(?:\.\d{1,2})?$/.test(base.quantity)){
  const [whole,fraction='']=base.quantity.split('.');
  const copies=BigInt(whole)*100n+BigInt(fraction.padEnd(2,'0'));
  if(copies>0n){if(validPrice(base.price))total+=copies*BigInt(base.price);else missing.add('priced-base');}
 }
 const minor=(total%100n).toString().padStart(2,'0');
 return {amount:(total/100n).toLocaleString('en-US')+(minor==='00'?'':'.'+minor),missing:missing.size};
}
