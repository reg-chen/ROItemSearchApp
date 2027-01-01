// Format already-calculated Core values. No deltas, relative percentages,
// comparisons of unlike skills, or damage arithmetic are derived here.
export const UNKNOWN='—';
const integer=value=>typeof value==='string'&&/^-?\d+$/.test(value);
const decimal=value=>typeof value==='number'&&Number.isFinite(value);
export function comparisonScalar(value){
  if(integer(value))return BigInt(value).toLocaleString();
  if(!decimal(value))return UNKNOWN;
  // Keep a tiny nonzero relative contribution distinguishable from zero.
  if(value!==0&&Math.abs(value)<0.0005)return value.toExponential(3);
  return value.toLocaleString(undefined,{maximumFractionDigits:3});
}
export function signedScalar(value){
  if(!integer(value)&&!decimal(value))return UNKNOWN;
  const negative=integer(value)?value.startsWith('-'):value<0;
  return (negative?'':'+')+comparisonScalar(value);
}
export function comparisonRange(range){
  if(!range)return UNKNOWN;
  return range.minimum===range.maximum?comparisonScalar(range.maximum):comparisonScalar(range.minimum)+' ~ '+comparisonScalar(range.maximum);
}
export function numericDelta(delta,t){
  if(!delta)return UNKNOWN;
  const amount=signedScalar(delta.absolute);
  if(amount===UNKNOWN)return t('compare.deltaUnavailable');
  if(delta.relative_status==='zero_baseline')return amount+' / '+t('compare.zeroBaseline');
  if(delta.relative_status==='available')return amount+' / '+(decimal(delta.relative_percent)?signedScalar(delta.relative_percent)+'%':t('compare.deltaUnavailable'));
  // A decimal stat/stage or percentage-point effect has no relative ratio.
  return amount;
}
export function exactValue(value){
  if(!value||!integer(value.numerator)||!Number.isSafeInteger(value.divisor)||value.divisor<=0)return UNKNOWN;
  if(value.divisor===1)return comparisonScalar(value.numerator);
  // Exact is currently integer/tenths. Format the already-computed rational
  // without converting its numerator to Number. Future non-decimal units
  // remain a visible exact fraction rather than an invented rounded number.
  if(value.divisor===10){
    const n=BigInt(value.numerator),negative=n<0n,digits=(negative?-n:n).toString().padStart(2,'0');
    return (negative?'-':'')+BigInt(digits.slice(0,-1)).toLocaleString()+'.'+digits.slice(-1);
  }
  return comparisonScalar(value.numerator)+' / '+comparisonScalar(value.divisor);
}
export function exactEffect(value,unit,t,delta=false){
  const text=exactValue(value);
  if(text===UNKNOWN)return text;
  const signed=delta&&!value.numerator.startsWith('-')?'+'+text:text;
  const suffix=unit==='Percent'?(delta?' '+t('compare.percentagePoints'):'%'):unit==='Milliseconds'?' ms':'';
  return signed+suffix;
}
export function hasExactDifference(value){
  return !!value&&integer(value.numerator)&&BigInt(value.numerator)!==0n;
}
export function pairedSkillDelta(column,index){
  const skill=column.skills?.[index];
  return skill?column.delta?.damage?.find(d=>d.selection_index===index&&d.current_skill===skill.skillId&&d.current_level===skill.level):undefined;
}
export function unpairedSkill(column,index){
  return column.delta?.unpaired_damage?.some(row=>row.selection_index===index)??false;
}
