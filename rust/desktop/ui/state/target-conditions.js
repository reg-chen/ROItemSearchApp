// Scenario conditions are always selectable in the Buff panel. Core defines
// the interactive option list and owns applicability; UI only displays it.
export function targetConditionBuffRows(ruleRows,conditions=[]){
 const skills=new Map(conditions.map(key=>[key,[]]));
 for(const row of ruleRows??[]){
  const spec=row.spec;
  if(!spec?.special_formula&&!spec?.combo?.special_formula)continue;
  for(const key of new Set(spec.special_target_conditions??[])){
   if(skills.has(key))skills.get(key).push({id:String(row.id),name:row.name??String(row.id)});
  }
 }
 return conditions.map(key=>({key,skills:skills.get(key)}));
}
export function selectedTargetConditions(draft,conditions=[]){
 const values=draft.combatSettings?.target_conditions;
 return Array.isArray(values)?[...new Set(values.filter(key=>conditions.includes(key)))]:[];
}
export function setTargetCondition(draft,key,on,conditions=[]){
 if(!conditions.includes(key))throw Error('Unknown target condition');
 const values=selectedTargetConditions(draft,conditions).filter(value=>value!==key);
 if(on)values.push(key);
 (draft.combatSettings??={}).target_conditions=values;
}
