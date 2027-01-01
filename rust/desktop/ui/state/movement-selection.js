// Apply activation policy projected by Core, never infer movement rules
// from IDs, skill labels or the renderer's preferred controls.
import {applyBuffSelection} from './buff-selection.js';

const movement=draft=>draft.combatSettings?.movement??{};
function ensure(draft){draft.combatSettings??={};return draft.combatSettings.movement??={};}
const hasSkill=(row,id)=>row.skillIds?.includes(id)??false;
const selector=(rows,id)=>rows.find(r=>!r.dynamic&&hasSkill(r,id))??rows.find(r=>r.dynamic&&!r.stale&&hasSkill(r,id));
const active=(draft,row)=>row.dynamic?(draft.dynamicSkills??[]).includes(Number(row.id)):(draft.selectedBuffs??[]).includes(row.id);
const matches=(state,rule)=>state[rule.key]===rule.value;
function setBuff(draft,row,on,byId){
 if(row.dynamic){draft.dynamicSkills=(draft.dynamicSkills??[]).filter(v=>v!==Number(row.id));if(on)draft.dynamicSkills.push(Number(row.id));}
 else draft.selectedBuffs=applyBuffSelection(draft.selectedBuffs??[],[row.id],on,byId);
}
function applyEdits(draft,edits,rows,byId,source=null){
 for(const assignment of edits?.fields??[]){
  if(assignment.whenSkill==null||rows.some(r=>hasSkill(r,assignment.whenSkill)&&active(draft,r)))ensure(draft)[assignment.key]=assignment.value;
 }
 for(const edit of edits?.skills??[]){
  const matching=edit.all?rows.filter(r=>hasSkill(r,edit.id)&&active(draft,r)):[selector(rows,edit.id)];
  for(const row of matching)if(row&&row!==source)setBuff(draft,row,edit.selected,byId);
 }
}

export function movementCancelsBuff(draft,row,policy){
 return (policy?.cancellations??[]).some(rule=>movement(draft).debuff===rule.debuff&&rule.skillIds.some(id=>hasSkill(row,id)));
}
function clearCancelledMovementBuffs(draft,rows,byId,policy){
 for(const row of rows)if(movementCancelsBuff(draft,row,policy)&&active(draft,row))setBuff(draft,row,false,byId);
}
const itemIds=row=>[row.movement.itemId,...row.movement.aliases];
const hasLegacyConsumable=(draft,row,policy)=>{
 if(row.movement?.kind!=='consumable')return false;
 const state=movement(draft),ids=itemIds(row);
 return (state.consumable_ids??[]).some(id=>ids.includes(id))
    ||(policy?.legacyConsumables??[]).some(rule=>ids.includes(rule.itemId)&&state[rule.key]===true);
};
const linksFor=(row,policy)=>(policy?.controls??[]).filter(control=>control.fallbackSkill!=null&&hasSkill(row,control.fallbackSkill));
const linkMatches=(state,link)=>matches(state,link)||(link.also??[]).includes(state[link.key]);
export function movementLinkedSelection(draft,row,policy){
 return hasLegacyConsumable(draft,row,policy)||linksFor(row,policy).some(link=>linkMatches(movement(draft),link));
}
export function isMovementLinkedRow(row,policy){
 return row.movement?.kind==='consumable'||linksFor(row,policy).length>0;
}
export function applyLinkedBuffSelection(draft,row,on,byId,rows,policy){
 setBuff(draft,row,on,byId);
 if(row.movement?.kind==='consumable'){
  const state=ensure(draft),groups=new Set(row.exclusiveGroups??[]);
  const affected=on?rows.filter(other=>other.movement?.kind==='consumable'&&(other===row||(other.exclusiveGroups??[]).some(g=>groups.has(g)))):[row];
  const ids=new Set(affected.flatMap(itemIds));
  state.consumable_ids=(state.consumable_ids??[]).filter(id=>!ids.has(id));
  for(const rule of policy?.legacyConsumables??[])if(ids.has(rule.itemId))state[rule.key]=false;
  return;
 }
 for(const link of linksFor(row,policy)){
  const state=ensure(draft);
  if(on){
   if(!(link.preserveOn??[]).includes(state[link.key]))state[link.key]=link.off;
   applyEdits(draft,link.select,rows,byId,row);
  }else if(linkMatches(state,link))state[link.key]=link.off;
 }
}
export function movementBuffRows(rows,policy){
 return (policy?.controls??[]).filter(row=>row.fallbackSkill==null||!selector(rows,row.fallbackSkill));
}
export function movementBuffSelected(draft,row,rows){
 const state=movement(draft);
 return matches(state,row)||(row.selectedIf??[]).some(rule=>matches(state,rule))
    ||(row.selectedIfSkills??[]).some(id=>rows.some(r=>hasSkill(r,id)&&active(draft,r)));
}
export function applyMovementBuff(draft,row,on,rows,byId,policy){
 const state=ensure(draft);
 if(row.cancelsBeforeAfter)clearCancelledMovementBuffs(draft,rows,byId,policy);
 if(on)state[row.key]=row.value;
 else if(matches(state,row))state[row.key]=row.off;
 if(row.cancelsBeforeAfter)clearCancelledMovementBuffs(draft,rows,byId,policy);
 applyEdits(draft,on?row.select:row.deselect,rows,byId);
}
