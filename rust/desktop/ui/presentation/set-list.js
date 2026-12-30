import {formatDisplayName} from '../state/display-names.js';
// Source list shows requirements, not calculated eligibility for the user's Build.
export function formatSetRequirements(sets,t){
 return sets.map(set=>{
  const header='🧩 '+(set.name||t('workspace.setId',{id:set.id}));
  const members=(set.members??[]).map(m=>formatDisplayName(m.name,m.id));
  return header+'\n↳  '+t('workspace.setRequirement')+(members.length?members.join('、'):t('workspace.setRequirementMissing'));
 }).join('\n');
}

// Evaluated groups only. Membership by stable item ID, never by a name or slot.
export function activeSetGroups(sets,itemId=null){
 return (sets??[]).filter(set=>set.rows?.length&&(itemId===null||set.members?.some(member=>String(member.id)===String(itemId))));
}
export function activeSetTitle(set,t){
 return t('workspace.activeSet',{name:set.name||t('workspace.setId',{id:set.id})});
}

// An individual item means the exact evaluated occurrence, even when IDs repeat.
export function findItemEffect(items,{slot,socket,id,kind}){
 if(slot===null||slot===undefined||id===null||id===undefined)return undefined;
 return items?.find(item=>Number(item.slot)===slot&&String(item.itemId)===String(id)&&
  (item.socket==null?socket===null:item.socket===socket)&&
  (!['card','enchant','equipment'].includes(kind)||item.position===kind));
}
