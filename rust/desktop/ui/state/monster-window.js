// Main editor owns target state; native window receives only a narrow scope.
import {applyMonsterSnapshot,clearMonster,setTargetValue,targetValue} from './damage-inputs.js';
const targetKeys=['monster','size','element','race','class','element_lv','defc','def','mdefc','mdef','res','mres','monster_luk','enemy_flee','enemy_required_cri','enemy_luck','target_conditions','monster_attack_element','betelgeuse_def','betelgeuse_soul','betelgeuse_reduction_percent'];
export function monsterTargetFingerprint(draft){
 return JSON.stringify([draft.targetId??null,...targetKeys.map(k=>draft.combatSettings?.[k]??null)]);
}
export function savedMonster(draft){
 const m=draft.combatSettings?.monster;
 if(!m||String(m.monster_id)!==String(draft.targetId)||typeof m.name!=='string')return null;
 const keys=['monster_id','level','element_id','element_lv','size_id','race_id','class_id','def_before','def_after','mdef_before','mdef_after','res','mres','monster_f_atk','monster_f_matk','monster_LUK'];
 const bounds=['monster_c_atk','monster_c_matk'],base=['monster_base_atk','monster_base_matk','raw_luck','agility','flee'];
 if(keys.some(k=>!Number.isSafeInteger(m[k]))||bounds.some(k=>m[k]!==null&&!Number.isSafeInteger(m[k])))return null;
 if(base.some(k=>m[k]!==undefined&&m[k]!==null&&!Number.isSafeInteger(m[k])))return null;
 return Object.fromEntries([...keys,...bounds,...base.filter(k=>Number.isSafeInteger(m[k])),'name'].map(k=>[k,m[k]]));
}
// The editor and both result panes share one typed scenario, not another
// persisted model. Category choices are stable Core indices; names are UI only.
export const TARGET_CATEGORIES=Object.freeze({
 size:['small','medium','large'],element:['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'],
 race:['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'],class:['normal','boss','guardian']
});
const fields=['size','element','element_lv','race','class','defc','def','res','mdefc','mdef','mres','monster_luk','monster_attack_element'];
export const TARGET_CONDITIONS=['frost','cloud_poison','crimson_marker'];
export const OPTIONAL_TARGET_FIELDS=['enemy_flee','enemy_luck','enemy_required_cri'];
export function manualTarget(combat={}){
 const values=Object.fromEntries(fields.map(k=>[k,Number(k==='monster_attack_element'?combat[k]??0:targetValue(combat,k))]));
 for(const key of OPTIONAL_TARGET_FIELDS){const value=targetValue(combat,key);if(value!=null)values[key]=Number(value);}
 // Older files may contain a retired, non-operative HP condition.
 if(Array.isArray(combat.target_conditions)&&combat.target_conditions.length){
  const conditions=combat.target_conditions.filter(v=>v!=='below_half_hp');
  if(conditions.length)values.target_conditions=conditions;
 }
 return values;
}
export function partialManualTarget(partial,incomingElement){
 const map={size:'size_id',element:'element_id',element_lv:'element_lv',race:'race_id',class:'class_id',defc:'def_before',def:'def_after',res:'res',mdefc:'mdef_before',mdef:'mdef_after',mres:'mres',monster_luk:'luk'};
 return {...Object.fromEntries(Object.entries(map).map(([k,v])=>[k,Number.isFinite(partial[v])?partial[v]:null])),monster_attack_element:incomingElement,...(Number.isFinite(partial.flee)?{enemy_flee:partial.flee}:{}),...(Number.isFinite(partial.luk)?{enemy_luck:partial.luk}:{})};
}
export function validManualTarget(values){
 return !!values&&Object.keys(values).every(k=>fields.includes(k)||OPTIONAL_TARGET_FIELDS.includes(k)||k==="target_conditions")&&(!Object.hasOwn(values,"target_conditions")||Array.isArray(values.target_conditions)&&values.target_conditions.length<=TARGET_CONDITIONS.length&&new Set(values.target_conditions).size===values.target_conditions.length&&values.target_conditions.every(v=>TARGET_CONDITIONS.includes(v)))&&OPTIONAL_TARGET_FIELDS.every(k=>values[k]==null||Number.isFinite(values[k])&&values[k]>=(k==="enemy_required_cri"?100:0)&&values[k]<=1000000)&&fields.every(k=>{
  const n=values[k],categories=TARGET_CATEGORIES[k]??(k==='monster_attack_element'?TARGET_CATEGORIES.element:null);
  if(k==="monster_luk"&&n==null)return true;
  if(!Number.isFinite(n)||n<0)return false;
  if(categories)return Number.isInteger(n)&&n<categories.length;
  if(k==='element_lv')return Number.isInteger(n)&&n>=1&&n<=4;
  return n<=1000000&&(k==='monster_luk'||Number.isInteger(n));
 });
}
// A query result is immutable provenance, not an editable API cache.
export function lookupTargetDraft(result,incomingElement,projectManual=null){
 const monster=result.monster??result.partial;
 const values=result.partial?partialManualTarget(monster,incomingElement):
  projectManual?{...projectManual}:manualTarget({monster,monster_attack_element:incomingElement});
 return {values,original:{...values},candidate:result.monster&&!projectManual?String(monster.monster_id):null,detach:!!result.partial};
}
export function lookupTargetSubmission(draft){
 if(!draft||!validManualTarget(draft.values))return null;
 const changed=[...fields,...OPTIONAL_TARGET_FIELDS].some(k=>draft.values[k]!==draft.original[k]);
 if(!changed&&!draft.detach&&!draft.candidate)return null;
 return {id:draft.candidate,manual:changed||draft.detach?{...draft.values}:null,detach:draft.detach};
}
export function monsterScope(project,pane,mode='lookup'){
 return {mode,manual:manualTarget(project.draft.combatSettings),projectId:project.id,nativeId:project.nativeId??null,targetId:project.draft.targetId??null,pane,baseline:monsterTargetFingerprint(project.draft),currentSnapshot:savedMonster(project.draft)};
}
export function monsterScopeMatches(project,scope){
 return !!project&&scope.projectId===project.id&&(scope.nativeId??null)===(project.nativeId??null)&&monsterTargetFingerprint(project.draft)===scope.baseline;
}
export function applyMonsterWindowPatch(draft,patch){
 if(patch.manual!=null){
  if(!validManualTarget(patch.manual))throw Error('Invalid target editor values');
  if(patch.detach)clearMonster(draft);
  if(patch.monster)applyMonsterSnapshot(draft,String(patch.monster.monster_id),patch.monster);
  // A manual edit retains the original official snapshot and identity.
  for(const key of fields){
   if(key==='monster_attack_element'){(draft.combatSettings??={})[key]=patch.manual[key];}
   else setTargetValue(draft,key,patch.manual[key]??null);
  }
  draft.combatSettings.target_conditions=[...(patch.manual.target_conditions??[])];
  for(const key of OPTIONAL_TARGET_FIELDS){
   if(patch.manual[key]!=null)setTargetValue(draft,key,patch.manual[key]);
   else delete draft.combatSettings[key];
  }
  return;
 }
 if(patch.monster===null){clearMonster(draft);return;}
 applyMonsterSnapshot(draft,String(patch.monster.monster_id),patch.monster);
}
