// Core scenario conditions are selected in the Buff panel. Eligibility comes
// from the current profession's damage choices and the effective rule catalog,
// never from job numbers, translated names, or duplicated damage formulas.
export const TARGET_CONDITIONS=Object.freeze(['frost','cloud_poison','crimson_marker']);
export function targetConditionBuffRows(damageRows,ruleRows){
 const rules=new Map((ruleRows??[]).map(row=>[String(row.id),row]));
 const skills=new Map(TARGET_CONDITIONS.map(key=>[key,[]]));
 for(const choice of damageRows??[]){
  if(!choice.formulaAvailable)continue;
  const spec=rules.get(String(choice.id))?.spec;
  if(!spec?.special_formula&&!spec?.combo?.special_formula)continue;
  for(const key of new Set(spec.special_target_conditions??[])){
   if(skills.has(key))skills.get(key).push({id:String(choice.id),name:choice.name??String(choice.id)});
  }
 }
 return TARGET_CONDITIONS.filter(key=>skills.get(key).length).map(key=>({key,skills:skills.get(key)}));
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
