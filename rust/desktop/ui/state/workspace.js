// UI drafts are not the Core's public Build schema or the native v3 format.
export const STAT_CODES = Object.freeze(['STR','AGI','VIT','INT','DEX','LUK','POW','STA','WIS','SPL','CON','CRT']);
export function newDraft() {
  return {
    jobId: 0, baseLevel: 275, jobLevel: 60, includeJobBonus: true,
    stats: Object.fromEntries(STAT_CODES.map((code,i)=>[code,i<6?1:0])),
    mhp: null, msp: null, hpPercent: 100, spPercent: 100,
    equipment: {}, slotEnchants: [], skills: [], attackSkill:null, attackLevel:null, force: false, region:'TWRO', rune:null, pet:null, selectedBuffs:[],selectedBuffLevels:{},attackSelections:[],dynamicSkills:[],formulaOverride:null,combatSettings:{},targetId:null
  };
}
export function parseOfficialId(value) {
  const raw = String(value).trim();
  if (raw === '') return null;
  if (!/^[1-9][0-9]{0,19}$/.test(raw) || BigInt(raw)>18446744073709551615n)
    throw new Error('ID must be a positive u64 decimal');
  return raw;
}
export function emptyEquipment() {
  return {itemId:null, refine:0, grade:0, cards:[null,null,null,null], enchants:[null,null,null,null], note:''};
}
// Selecting a different item does not erase the user's requested enhancement
// preferences. Native validation determines the effective values for that item.
export function replaceEquipmentItem(draft,slot,itemId){
  const piece=draft.equipment[slot]??=emptyEquipment();
  // Removing only the body is an explicit hypothetical loadout edit.
  // Retained sockets require the same forced placement policy as searching
  // for an attachment without a host. Do not silently erase them or send a
  // strict request that cannot calculate. The user can still turn force off.
  if(piece.itemId!==null&&itemId===null&&[...piece.cards,...piece.enchants].some(id=>id!=null))draft.force=true;
  piece.itemId=itemId;
}
// Clear the physical host and, for a shared body, the explicitly selected
// visible slot. Preserve every unrelated slot and the existing force mode.
export function clearEquipmentSlot(draft,slot,physicalSlot=slot){
  const slots=new Set([slot,physicalSlot]);
  for(const id of slots)if(draft.equipment[id])draft.equipment[id]=emptyEquipment();
  draft.slotEnchants=(draft.slotEnchants??[]).filter(row=>!slots.has(row.slot));
  draft.attackSelections=(draft.attackSelections??[]).filter(row=>!slots.has(row.slot));
}
export function clearEquipmentBody(draft,slot,wholeSlot=false,physicalSlot=slot){
  if(wholeSlot)clearEquipmentSlot(draft,slot,physicalSlot);
  else replaceEquipmentItem(draft,physicalSlot,null);
}
// Explicit two-handed selection is an atomic edit of the real left-hand slot.
export function clearOffhand(draft){clearEquipmentSlot(draft,3);}
export function replaceEquipmentAttachment(draft,slot,socket,kind,id){
  const piece=draft.equipment[slot]??=emptyEquipment();
  piece.cards[socket]=null;piece.enchants[socket]=null;piece[kind][socket]=id;
  if(id!==null)draft.slotEnchants=(draft.slotEnchants??[]).filter(row=>row.slot!==slot||row.socket!==socket);
}
export function newWorkspace() {
  return {projects:[{id:1,name:1,draft:newDraft(),past:[],future:[]}],active:1,next:2};
}
export function current(workspace) {
  return workspace.projects.find(project=>project.id===workspace.active);
}
export function applyEdit(project, edit) {
  const changed=structuredClone(project.draft);
  edit(changed);
  if (JSON.stringify(changed)===JSON.stringify(project.draft)) return false;
  project.past.push(project.draft);
  if(project.past.length>100) project.past.shift();
  project.draft=changed;
  project.future=[];
  return true;
}
export function undo(project) {
  if(!project.past.length) return false;
  project.future.push(project.draft);
  project.draft=project.past.pop();
  return true;
}
export function redo(project) {
  if(!project.future.length) return false;
  project.past.push(project.draft);
  project.draft=project.future.pop();
  return true;
}
export function duplicateProjectName(workspace,sourceName,suffix){
 const base=String(sourceName)+suffix;
 const existing=new Set(workspace.projects.map(p=>String(p.name)));
 if(!existing.has(base))return base;
 let n=2;while(existing.has(base+' ('+n+')'))n++;
 return base+' ('+n+')';
}
export function addProject(workspace, duplicate=false) {
  const id=workspace.next++;
  workspace.projects.push({id,name:id,draft:duplicate?structuredClone(current(workspace).draft):newDraft(),past:[],future:[]});
  workspace.active=id;
  return current(workspace);
}
export function addOpenedProject(workspace,draft,name,nativeId){
  if(typeof nativeId!=='string'||!nativeId||!draft?.stats||!draft?.equipment)throw new TypeError('Invalid native project projection');
  const p=addProject(workspace);p.name=name;p.nativeId=nativeId;p.draft=structuredClone(draft);return p;
}
export function closeProject(workspace,id) {
  if(workspace.projects.length<=1) return false;
  const index=workspace.projects.findIndex(project=>project.id===id);
  if(index<0) return false;
  workspace.projects.splice(index,1);
  if(workspace.active===id) workspace.active=workspace.projects[Math.min(index,workspace.projects.length-1)].id;
  return true;
}
