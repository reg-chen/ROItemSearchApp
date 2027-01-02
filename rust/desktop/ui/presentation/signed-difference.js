import {formatBudgetExact} from '../state/budget-prices.js';

// A difference is directional, not a judgement of whether cost/damage is good.
export function signedBudgetDifference(current,baseline,integer=false){
 try{
  const a=BigInt(current.numerator),b=BigInt(baseline.numerator),d=BigInt(current.denominator),e=BigInt(baseline.denominator);
  if(d<=0n||e<=0n)return '—';
  const n=a*e-b*d;
  const value=formatBudgetExact({numerator:String(n<0n?-n:n),denominator:String(d*e)},integer);
  if(n===0n)return value;
  return (n<0n?'-':'+')+(/^0(?:\.0+)?$/.test(value)?' < '+(integer?'1':'0.01'):value);
 }catch{return '—';}
}
export function differenceNode(el,text){
 const sign=String(text).startsWith('+')?'positive':String(text).startsWith('-')?'negative':'neutral';
 return el('span',{class:'signed-difference '+sign,text});
}
// Only use this for already-labelled comparison deltas, not arbitrary names,
// equipment refine labels, or risk/luck icons.
export function differenceParts(el,text){
 return String(text).split(/([+-](?:\d[\d,]*(?:\.\d+)?(?:e[+-]?\d+)?|\s*<\s*\d+(?:\.\d+)?)(?:%|\s*pp)?)/gi).filter(Boolean).map(part=>/^[+-]/.test(part)?differenceNode(el,part):el('span',{text:part}));
}

export function decimalBudgetDifference(current,baseline,integer=false){
 const exact=value=>{
  const match=/^(\d+)(?:\.(\d+))?$/.exec(value);
  if(!match)return null;
  return {numerator:match[1]+(match[2]??''),denominator:'1'+'0'.repeat(match[2]?.length??0)};
 };
 return signedBudgetDifference(exact(current),exact(baseline),integer);
}
