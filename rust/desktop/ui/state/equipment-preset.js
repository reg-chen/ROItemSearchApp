// Standalone equipment projection. The Rust IO adapter validates the actual file format,
// catalog and placement; this model only accepts lossless, complete view data.
import {applyEdit,clearOffhand,emptyEquipment,parseOfficialId} from './workspace.js';
import {rememberOffhand} from './native-project.js';

function exactId(value,optional=false){
  if(optional&&value===null)return null;
  if(typeof value!=='string'||!value)throw new TypeError('Expected exact equipment ID string');
  const id=parseOfficialId(value);
  if(id!==value)throw new TypeError('Invalid equipment ID');
  return id;
}
export function normalizeEquipmentProjection(slot,raw){
  if(!raw||!Number.isInteger(slot)||slot<1||raw.slot!==slot||
    !Number.isInteger(raw.refine)||raw.refine<0||raw.refine>20||
    !Number.isInteger(raw.grade)||raw.grade<0||raw.grade>4||typeof raw.note!=='string')
    throw new TypeError('Invalid equipment projection');
  const attachments=value=>{
    if(!Array.isArray(value)||value.length>4)throw new TypeError('Invalid attachment positions');
    return Array.from({length:4},(_,i)=>i<value.length?exactId(value[i],true):null);
  };
  const cards=attachments(raw.cards),enchants=attachments(raw.enchants);
  if(cards.some((id,i)=>id!==null&&enchants[i]!==null))throw new TypeError('Overlapping attachments');
  return {itemId:exactId(raw.itemId),refine:raw.refine,grade:raw.grade,cards,enchants,note:raw.note};
}
export function exportEquipmentProjection(slot,piece){
  return normalizeEquipmentProjection(slot,{...piece,slot,note:piece.note??''});
}
export function equipmentBaseline(project,slot){
  return JSON.stringify(project.draft.equipment[slot]??emptyEquipment());
}
export function applyEquipmentPreset(project,slot,raw,expectedBaseline){
  const piece=normalizeEquipmentProjection(slot,raw);
  if(equipmentBaseline(project,slot)!==expectedBaseline)throw new Error('Equipment changed during import');
  if(raw.occupiesOffhand!=null&&typeof raw.occupiesOffhand!=='boolean')throw new TypeError('Invalid native offhand occupancy');
  if(raw.occupiesOffhand===true&&slot!==4)throw new TypeError('Invalid native offhand host');
  const changed=applyEdit(project,draft=>{draft.equipment[slot]=piece;if(slot===4&&raw.occupiesOffhand===true)clearOffhand(draft);});
  if(changed&&slot===4)rememberOffhand(project,raw.occupiesOffhand);
  return changed;
}
