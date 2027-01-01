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
 // A comparison is visible only after native IPC returns evaluated deltas.
 void manual; void fresh;
 return state.shown.get(data)??null;
}
// Presentation only: every difference and relative percentage comes from
// Core through native IPC. Exact integer strings never become JS Number.
const numericText=value=>typeof value==='string'&&/^-?\d+$/.test(value)?BigInt(value).toLocaleString():typeof value==='number'&&Number.isFinite(value)?value.toLocaleString(undefined,{maximumFractionDigits:4}):'—';
const signedText=(value,scale=1,suffix='')=>{
 if(typeof value==='string'&&/^-?\d+$/.test(value)){const n=BigInt(value);return (n>0n?'+':'')+n.toLocaleString()+suffix;}
 if(typeof value==='number'&&Number.isFinite(value)){const n=value*scale;return (n>0?'+':'')+numericText(n)+suffix;}
 return '—';
};
const unchanged=value=>value===0||value==='0';
export function worksheetPresentation(prefix,current,worksheet,keys,{format=numericText,scale=1,suffix='',relative=false,range=false,zeroBaseline='—',pairLabels=null}={}){
 const plain=()=>({text:prefix+current,comparison:null});
 if(!worksheet||!keys?.length)return plain();
 const rows=keys.map(k=>worksheet[k]);if(rows.some(r=>!r||r.delta?.absolute==null))return plain();
 if(rows.every(r=>unchanged(r.delta.absolute)))return plain();
 const fmt=items=>pairLabels?items.map(format).join(' + '):items.length===2&&String(items[0])!==String(items[1])?format(items[0])+' ~ '+format(items[1]):format(items[0]);
 const before=rows.map(r=>r.baseline),after=rows.map(r=>r.current);
 const bothSingle=range&&String(before[0])===String(before[1])&&String(after[0])===String(after[1]);
 const parts=(bothSingle?rows.slice(0,1):rows).map((r,index)=>{
   let text=(pairLabels?pairLabels[index]+' ':'')+signedText(r.delta.absolute,scale,suffix);
   if(relative){
     const percent=r.delta.relative_percent;
     text+=' / '+(r.delta.relative_status==='available'&&Number.isFinite(percent)?(percent>0?'+':'')+percent.toFixed(2)+'%':zeroBaseline);
   }
   return text;
 });
 const comparison={before:fmt(before),after:fmt(after),detail:'('+parts.join(pairLabels?' / ':range&&!bothSingle?' ~\n':' ~ ')+')'};
 const line=prefix+comparison.before+' → '+comparison.after;
 const indent=' '.repeat([...prefix].reduce((n,c)=>n+(c.codePointAt(0)>255?2:1),0));
 if(range&&!bothSingle)return {text:line+'\n'+indent+'('+parts.join(' ~\n'+indent+' ')+')',comparison};
 const detail='('+parts.join(pairLabels?' / ':' ~ ')+')';
 return {text:line+(range||relative&&line.length+detail.length>50?'\n'+indent:'  ')+detail,comparison};
}

export function worksheetLine(...args){return worksheetPresentation(...args).text;}
