// Scenario conditions are always selectable in the Buff panel. The complete
// effective rule catalog describes affected skills; Core decides applicability.
export const TARGET_CONDITIONS=Object.freeze(['frost','cloud_poison','crimson_marker']);
export function targetConditionBuffRows(ruleRows){
 const skills=new Map(TARGET_CONDITIONS.map(key=>[key,[]]));
 for(const row of ruleRows??[]){
  const spec=row.spec;
  if(!spec?.special_formula&&!spec?.combo?.special_formula)continue;
  for(const key of new Set(spec.special_target_conditions??[])){
   if(skills.has(key))skills.get(key).push({id:String(row.id),name:row.name??String(row.id)});
  }
 }
 return TARGET_CONDITIONS.map(key=>({key,skills:skills.get(key)}));
}
export function selectedTargetConditions(draft){
 const values=draft.combatSettings?.target_conditions;
 return Array.isArray(values)?[...new Set(values.filter(key=>TARGET_CONDITIONS.includes(key)))]:[];
}
export function setTargetCondition(draft,key,on){
 if(!TARGET_CONDITIONS.includes(key))throw Error('Unknown target condition');
 const values=selectedTargetConditions(draft).filter(value=>value!==key);
 if(on)values.push(key);
 (draft.combatSettings??={}).target_conditions=values;
}
