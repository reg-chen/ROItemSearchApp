// Original single, application-wide benchmark. Retain the exact evaluated report,
// not a mutable build or an instruction to re-evaluate old formulas.
export const BASELINE_KEY='ro-damage-comparison-v1';
export const MAXIMUM_BUFFS=Object.freeze([
 'custom:a754ffd78b155e0195dd0e08016766c4', // 武器值最大化
 'custom:15414a5970ce582d87b4b9b47e6b3e4e'  // 魔法省悟
]);
export function maximizeComparison(draft){
 draft.selectedBuffs=[...new Set([...(draft.selectedBuffs??[]),...MAXIMUM_BUFFS])];
}
export function readComparison(storage){
 try{const v=JSON.parse(storage.getItem(BASELINE_KEY));return v?.version===1&&v.calculation?.damage?.segments?.length?v:null;}catch{return null;}
}
export function saveComparison(storage,calculation,complete){
 if(!calculation?.damage?.segments?.length)throw Error('No evaluated damage report');
 const report={damage:structuredClone(calculation.damage),...(calculation.targetSource!=null?{targetSource:calculation.targetSource}:{})};
 // The worksheet uses segment rows, not full trace history, and never stores
 // project input, session handles, defense reports or character pools.
 delete report.damage.traceSegments;
 const value={version:1,calculation:report,complete:complete===true};
 storage.setItem(BASELINE_KEY,JSON.stringify(value));
 return value;
}
export function newDamageComparison(baseline=null){return {baseline,continuous:false,busy:false,sync:false,syncSerial:0,shown:new WeakMap(),observed:new WeakSet()};}
export function compareVisible(state,entry,manual=false){
 if(!entry?.data?.calculation?.damage)return null;
 const data=entry.data;
 const fresh=!state.observed.has(data);
 if(!entry.pending)state.observed.add(data);
 if(state.baseline&&(manual||fresh&&state.continuous&&!state.sync&&!entry.pending))state.shown.set(data,state.baseline);
 return state.shown.get(data)??null;
}
// Numeric differences here operate exclusively on the values already produced
// by the Core report; no combat formulas, damage calculations or stage logic.
const numberToken=/[-+]?\d[\d,]*(?:\.\d+)?/g;
const numberParts=value=>[...value.matchAll(numberToken)].map(m=>m[0]);
const signed=(value,decimalPlaces=0)=>typeof value==='bigint'?
 (value>0n?'+':'')+value.toLocaleString():
 (value>0?'+':'')+value.toFixed(decimalPlaces);
function difference(a,b,relative,suffix){
 const x=a.replaceAll(',',''),y=b.replaceAll(',','');
 const integer=/^[-+]?\d+$/.test(x)&&/^[-+]?\d+$/.test(y);
 const delta=integer?BigInt(y)-BigInt(x):Number(y)-Number(x);
 if(delta===0||delta===0n)return null;
 const precision=integer?0:Math.max(x.split('.')[1]?.length??0,y.split('.')[1]?.length??0);
 const absolute=signed(delta,precision)+suffix;
 if(!relative)return absolute;
 const old=Math.abs(Number(x)),percent=old?Number(delta)/old*100:0;
 return absolute+' / '+signed(percent,2)+'%';
}
function reportRows(text){
 const counts=new Map();
 return text.split('\n').map(line=>{
   const colon=line.indexOf(':');if(colon<0)return {line};
   const label=line.slice(0,colon).trim(),raw=line.slice(colon+1);
   const n=counts.get(label)??0;counts.set(label,n+1);
   if(!label||/^(使用技能|技能公式|技能說明|Skill used|Skill formula|Skill description)$/i.test(label))return {line};
   const value=raw.trim(),range=/^[-+]?\d[\d,.]*\s*~\s*[-+]?\d[\d,.]*$/.test(value);
   // Only numeric worksheet rows. Never compare numbers embedded in formulas,
   // descriptions, IDs, warnings or labels.
   if(!range&&!/^[-+]?\d[\d,.]*(?:%|\s*(?:次|段|hits|segments))?$/.test(value))return {line};
   return {line,key:label+'\0'+n,label,value,prefix:line.slice(0,colon+1)+raw.match(/^\s*/)[0],range};
 });
}
export function compareDamageReport(baseText,currentText){
 const base=new Map(reportRows(baseText).filter(r=>r.key).map(r=>[r.key,r]));
 return reportRows(currentText).map(row=>{
  const previous=base.get(row.key);if(!previous)return row.line;
  let a=numberParts(previous.value),b=numberParts(row.value);
  const range=previous.range||row.range;
  if(range){if(a.length===1)a=[a[0],a[0]];if(b.length===1)b=[b[0],b[0]];}
  if(a.length!==b.length)return row.line;
  const relative=/傷害|技能倍率|damage|skill multiplier/i.test(row.label);
  const suffix=row.value.includes('%')?'%':'';
  const deltas=a.map((x,i)=>difference(x,b[i],relative,suffix));
  const equal=(xs)=>xs.length===2&&xs[0].replaceAll(',','')===xs[1].replaceAll(',','');
  const compact=(r,xs)=>r.range&&equal(xs)?xs[0]:r.value;
  if(deltas.every(x=>x===null))return row.prefix+compact(row,b);
  const from=compact(previous,a),to=compact(row,b);
  const onlyOne=range&&equal(a)&&equal(b);
  const diff=(onlyOne?deltas.slice(0,1):deltas).map(x=>x??'0');
  const line=row.prefix+from+' → '+to;
  const indent=' '.repeat([...row.prefix].reduce((n,c)=>n+(c.codePointAt(0)>255?2:1),0));
  if(range&&!onlyOne)return line+'\n'+indent+'('+diff.join(' ~\n'+indent+' ')+')';
  const detail='('+diff.join(' ~ ')+')';
  return line+(range||relative&&line.length+detail.length>50?'\n'+indent:'  ')+detail;
 }).join('\n');
}
