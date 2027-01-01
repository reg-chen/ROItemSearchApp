import {formatDisplayName} from '../state/display-names.js';
// Source list shows requirements, not calculated eligibility for the user's Build.
export function formatSetRequirements(sets,t){
 return sets.map(set=>{
  const header='🧩 '+(set.name||t('workspace.setId',{id:set.id}));
  const members=(set.members??[]).map(m=>formatDisplayName(m.name,m.id));
  return header+'\n↳  '+t('workspace.setRequirement')+(members.length?members.join('、'):t('workspace.setRequirementMissing'));
 }).join('\n');
}
