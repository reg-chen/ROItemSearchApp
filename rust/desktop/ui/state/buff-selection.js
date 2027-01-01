// A consumable preset is a selection shortcut, never an extra effect ID.
// Use the exact same group removal and deduplication for a single status or
// an item that grants several existing statuses.
export function applyBuffSelection(current,memberIds,on,byId){
 const members=new Set(memberIds);
 const groups=new Set(memberIds.flatMap(id=>byId.get(id)?.exclusiveGroups??[]));
 const kept=[...new Set(current)].filter(id=>!members.has(id)&&(!on||!(byId.get(id)?.exclusiveGroups??[]).some(group=>groups.has(group))));
 return on?[...kept,...members]:kept;
}
export function buffSelectionState(current,memberIds){
 const chosen=new Set(current);
 const count=memberIds.filter(id=>chosen.has(id)).length;
 return {checked:memberIds.length>0&&count===memberIds.length,partial:count>0&&count<memberIds.length};
}

// Report only the resolved level supplied by Core, not the learned level.
export function buffLevelLabel(name,row){return row?.levelPolicy?.max_level>1&&Number.isInteger(row.resolvedLevel)?name+" Lv."+row.resolvedLevel:name;}
