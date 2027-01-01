// A consumable preset is a selection shortcut, never an extra effect ID.
// Use the exact same group removal and deduplication for a single status or
// an item that grants several existing statuses.
export function applyBuffSelection(current,memberIds,on,byId){
 const members=new Set(memberIds);
 const groups=new Set(memberIds.flatMap(id=>byId.get(id)?.exclusiveGroups??[]));
 const kept=[...new Set(current)].filter(id=>!members.has(id)&&(!on||!(byId.get(id)?.exclusiveGroups??[]).some(group=>groups.has(group))));
 return on?[...kept,...members]:kept;
}
// Uncheck all scenario selections, including legacy movement-only switches
// and target conditions exposed by the Buff panel. Level preferences remain
// dormant, just as when individually unchecking a buff.
export function clearAllBuffSelections(draft){
 draft.selectedBuffs=[];draft.dynamicSkills=[];
 if(draft.combatSettings){
  delete draft.combatSettings.movement;
  delete draft.combatSettings.target_conditions;
 }
}
export function buffSelectionState(current,memberIds){
 const chosen=new Set(current);
 const count=memberIds.filter(id=>chosen.has(id)).length;
 return {checked:memberIds.length>0&&count===memberIds.length,partial:count>0&&count<memberIds.length};
}

// Report only the resolved level supplied by Core, not the learned level.
export function buffLevelLabel(name,row){return row?.levelPolicy?.max_level>1&&Number.isInteger(row.resolvedLevel)?name+" Lv."+row.resolvedLevel:name;}

// The automatic option describes Core's independent automatic resolution even
// while an explicit override is selected. Do not confuse it with resolvedLevel.
export function buffLevelControlState(row,explicit,english){
 const policy=row.levelPolicy,auto=row.automaticLevel??policy.preset_level;
 return {key:JSON.stringify([policy.max_level,auto,english]),
  value:String(explicit??''),options:[{value:'',text:(english?'Auto':'自動')+' (Lv.'+auto+')'},
   ...Array.from({length:policy.max_level},(_,i)=>({value:String(i+1),text:'Lv.'+(i+1)}))]};
}
