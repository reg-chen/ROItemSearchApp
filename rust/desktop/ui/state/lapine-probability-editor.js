// Presentation draft only; group and row ordering/probability semantics are
// interpreted by the existing native Lapine service, never computed here.
const clone=value=>structuredClone(value);
const isObject=x=>!!x&&typeof x==='object'&&!Array.isArray(x);
const groupName=x=>String(x??'').trim()||'1';
export function createProbabilityDraft(profile={}){
  if(!isObject(profile)||!Array.isArray(profile.rows??[]))throw Error('Invalid probability profile');
  const result=clone(profile);result.title=String(result.title??'');result.rows??=[];
  let groups=[];
  if(Array.isArray(result.groups)){
    groups=result.groups.map(g=>{
      if(!isObject(g)||typeof(g.name??g.group)!=='string'||!String(g.name??g.group).trim())throw Error('Invalid probability group');
      return {...g,name:groupName(g.name??g.group),probability:g.probability??100};
    });
  }else if(isObject(result.groups)){
    groups=Object.entries(result.groups).map(([name,probability])=>({name:groupName(name),probability}));
  }else if(result.groups!=null)throw Error('Invalid probability groups');
  const names=new Set();
  for(const group of groups){if(names.has(group.name))throw Error('Duplicate probability group');names.add(group.name);}
  for(const row of result.rows){
    if(!isObject(row))throw Error('Invalid probability row');
    row.group=groupName(row.group);
    if(!names.has(row.group)){groups.push({name:row.group,probability:100});names.add(row.group);}
  }
  if(!groups.length)groups.push({name:'1',probability:100});
  result.groups=groups;
  return result;
}
export const rowsInGroup=(profile,name)=>profile.rows.filter(row=>row.group===name);
export function addProbabilityGroup(profile){
  let index=1;const names=new Set(profile.groups.map(group=>group.name));
  while(names.has(String(index)))index++;
  const group={name:String(index),probability:100};
  profile.groups.push(group);return group.name;
}
export function renameProbabilityGroup(profile,previous,name){
  name=String(name??'').trim();
  const group=profile.groups.find(row=>row.name===previous);
  if(!group||!name||profile.groups.some(row=>row!==group&&row.name===name))return false;
  group.name=name;
  if(Object.hasOwn(group,'group'))group.group=name;
  for(const row of profile.rows)if(row.group===previous)row.group=name;
  return true;
}
export function removeProbabilityGroup(profile,name){
  const i=profile.groups.findIndex(x=>x.name===name);if(i<0)return null;
  profile.groups.splice(i,1);profile.rows=profile.rows.filter(row=>row.group!==name);
  return profile.groups[Math.min(i,profile.groups.length-1)]?.name??addProbabilityGroup(profile);
}
export function addProbabilityRow(profile,group){
  if(!profile.groups.some(row=>row.name===group))return null;
  const row={group,option_code:'',min_value:0,max_value:0,value_choices:[],probability:0,raw_effect:'',note:''};
  profile.rows.push(row);return row;
}
export function duplicateProbabilityRows(profile,selected){
  const rows=profile.rows.filter(row=>selected.has(row)).map(clone);
  profile.rows.push(...rows);return rows;
}
export function removeProbabilityRows(profile,selected){
  profile.rows=profile.rows.filter(row=>!selected.has(row));
}
export function clearProbabilityGroup(profile,group){
  profile.rows=profile.rows.filter(row=>row.group!==group);
}
export function parseProbabilityChoices(value){
  if(!String(value).trim())return [];
  const parts=String(value).split(/[,，、]/).map(x=>x.trim());
  if(parts.some(x=>!/^[-+]?\d+$/.test(x)))return null;
  const numbers=parts.map(Number);
  return numbers.every(Number.isSafeInteger)?numbers:null;
}
const knownRowKeys=new Set(['group','option_code','min_value','max_value','value_choices','probability','raw_effect','note']);
const blankRow=r=>!r.option_code&&!r.raw_effect&&!r.note&&r.min_value===0&&r.max_value===0&&r.probability===0&&Array.isArray(r.value_choices)&&!r.value_choices.length&&Object.keys(r).every(k=>knownRowKeys.has(k));
const integer=v=>Number.isSafeInteger(v)&&v>=-999999999&&v<=999999999;
const percent=v=>typeof v==='number'&&Number.isFinite(v)&&v>=0&&v<=100;
export function prepareProbabilityProfile(profile){
  // A blank editor row is only a temporary UI affordance. Unknown fields
  // mean an existing record is not blank and must never be dropped silently.
  const result=clone(profile);result.rows=result.rows.filter(row=>!blankRow(row));
  if(result.groups.some(g=>!g.name?.trim()||!percent(g.probability)))throw Error('lapine.invalidGroup');
  if(new Set(result.groups.map(g=>g.name)).size!==result.groups.length)throw Error('lapine.invalidGroup');
  for(const row of result.rows){
    if(!row.option_code?.trim())throw Error('lapine.invalidCode');
    if(!result.groups.some(g=>g.name===row.group))throw Error('lapine.invalidGroup');
    if(!integer(row.min_value)||!integer(row.max_value)||row.min_value>row.max_value||!Array.isArray(row.value_choices)||!row.value_choices.every(integer))throw Error('lapine.invalidValue');
    if(!percent(row.probability))throw Error('lapine.invalidProbability');
  }
  return result;
}
