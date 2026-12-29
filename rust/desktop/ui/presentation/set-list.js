// Source list shows requirements, not calculated eligibility for the user's Build.
export function formatSetRequirements(sets,t){
 return sets.map(set=>{
  const header='🧩 '+(set.name||t('workspace.setId',{id:set.id}));
  const members=(set.members??[]).map(m=>m.name??'#'+m.id);
  return header+'\n\n↳  '+t('workspace.setRequirement')+(members.length?members.join('、'):t('workspace.setRequirementMissing'));
 }).join('\n\n');
}
