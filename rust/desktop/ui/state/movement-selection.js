// Movement controls are activation state, not invented Buff IDs or formulas.
// Real Buff rows advertise their Skill IDs through the Core ordering DTO.
import {applyBuffSelection} from './buff-selection.js';

const linked = Object.freeze({
  2478:{key:'cart_boost',value:'genetic',off:'none',cart:true},
  387:{key:'cart_boost',value:'whitesmith',off:'none',cart:true},
  2255:{key:'mount',value:'mado',off:'none',also:'mado_acceleration'},
  2033:{key:'posture',value:'cloaking_exceed',off:'normal'},
  383:{key:'wind_walk',value:true,off:false},
  2459:{key:'wind_elemental',value:true,off:false},
});
const movement=draft=>draft.combatSettings?.movement??{};
function ensure(draft){draft.combatSettings??={};return draft.combatSettings.movement??={};}
const hasSkill=(row,id)=>row.skillIds?.includes(id)??false;
const selector=(rows,id)=>rows.find(r=>!r.dynamic&&hasSkill(r,id))??rows.find(r=>r.dynamic&&!r.stale&&hasSkill(r,id));
const active=(draft,row)=>row.dynamic?(draft.dynamicSkills??[]).includes(Number(row.id)):(draft.selectedBuffs??[]).includes(row.id);
function setBuff(draft,row,on,byId){
 if(row.dynamic){draft.dynamicSkills=(draft.dynamicSkills??[]).filter(v=>v!==Number(row.id));if(on)draft.dynamicSkills.push(Number(row.id));}
 else draft.selectedBuffs=applyBuffSelection(draft.selectedBuffs??[],[row.id],on,byId);
}

// A quagmire cancels the active skill, not equipment's persistent movement bonus.
export function movementCancelsBuff(draft,row){
 return movement(draft).debuff==='quagmire'&&hasSkill(row,29);
}
function clearCancelledMovementBuffs(draft,rows,byId){
 for(const row of rows)if(movementCancelsBuff(draft,row)&&active(draft,row))setBuff(draft,row,false,byId);
}

const hasLegacyConsumable=(draft,row)=>{
 if(row.movement?.kind!=='consumable')return false;
 const state=movement(draft),ids=[row.movement.itemId,...row.movement.aliases];
 return (state.consumable_ids??[]).some(id=>ids.includes(id))||ids.includes(12710)&&state.jelly===true;
};
export function movementLinkedSelection(draft,row){
 return hasLegacyConsumable(draft,row)||Object.entries(linked).some(([id,l])=>hasSkill(row,Number(id))&&(movement(draft)[l.key]===l.value||l.also!==undefined&&movement(draft)[l.key]===l.also));
}
export function isMovementLinkedRow(row){
 return row.movement?.kind==="consumable"||Object.keys(linked).some(id=>hasSkill(row,Number(id)));
}
export function applyLinkedBuffSelection(draft,row,on,byId,rows=[...byId.values()]){
 setBuff(draft,row,on,byId);
 if(row.movement?.kind==='consumable'){
  // The common Buff ID and exclusivity remain authoritative. On editing an
  // old saved movement-only selection, remove its legacy item identity.
  const state=ensure(draft),groups=new Set(row.exclusiveGroups??[]);
  const affected=on?rows.filter(other=>other.movement?.kind==='consumable'&&(other===row||(other.exclusiveGroups??[]).some(g=>groups.has(g)))):[row];
  const ids=new Set(affected.flatMap(other=>[other.movement.itemId,...other.movement.aliases]));
  state.consumable_ids=(state.consumable_ids??[]).filter(id=>!ids.has(id));
  if(ids.has(12710))state.jelly=false;
  return;
 }
 for(const [id,l] of Object.entries(linked)){
  if(!hasSkill(row,Number(id)))continue;
  const state=ensure(draft);
  if(on){
   // Normal buff selection already feeds the Core; reset any conflicting
   // legacy movement-only state. Mado acceleration may remain active.
   if(l.key!=='mount'||state.mount!=='mado_acceleration')state[l.key]=l.off;
   if(l.key==='posture'){
    for(const other of rows)if(other!==row&&hasSkill(other,2033)&&active(draft,other))setBuff(draft,other,false,byId);
   }
   if(l.cart){
    state.cart=true;
    const conflict=selector(rows,Number(id)===2478?387:2478);
    if(conflict&&conflict!==row)setBuff(draft,conflict,false,byId);
   }
  }else if(state[l.key]===l.value||l.also!==undefined&&state[l.key]===l.also){
   state[l.key]=l.off;
  }
 }
}
const aux=(key,value,label,category='skill')=>({key,value,label,category});
export function movementBuffRows(rows){
 const fallback=(id,row)=>selector(rows,id)?[]:[row];
 return [
   aux('cart',true,'movement.control.cart'),
   ...fallback(387,aux('cart_boost','whitesmith','movement.buff.whitesmith')),
   ...fallback(2478,aux('cart_boost','genetic','movement.buff.genetic')),
   aux('mount','standard','movement.option.standard'),
   aux('mount','wolf','movement.option.wolf'),
   ...fallback(2255,aux('mount','mado','movement.option.mado')),
   aux('mount','mado_acceleration','movement.option.mado_acceleration'),
   ...fallback(383,aux('wind_walk',true,'movement.control.wind_walk')),
   ...fallback(2459,aux('wind_elemental',true,'movement.control.wind_elemental')),
   aux('debuff','decrease_agility','movement.option.decrease_agility'),
   aux('debuff','quagmire','movement.option.quagmire'),
   aux('posture','hiding','movement.option.hiding'),
   aux('posture','cloaking','movement.option.cloaking'),
   aux('posture','cloaking_wall','movement.option.cloaking_wall'),
   ...fallback(2033,aux('posture','cloaking_exceed','movement.option.cloaking_exceed')),
   aux('posture','camouflage','movement.option.camouflage'),
 ];
}
export function movementBuffSelected(draft,row,rows){
 if(row.key==='cart'){
  return movement(draft).cart===true||['whitesmith','genetic'].includes(movement(draft).cart_boost)||[387,2478].some(id=>rows.some(r=>hasSkill(r,id)&&active(draft,r)));
 }
 return movement(draft)[row.key]===row.value;
}
export function applyMovementBuff(draft,row,on,rows,byId){
 const state=ensure(draft);
 if(row.key==='debuff')clearCancelledMovementBuffs(draft,rows,byId);
 const unset=typeof row.value==='boolean'?false:row.key==='posture'?'normal':'none';
 if(on)state[row.key]=row.value;
 else if(state[row.key]===row.value)state[row.key]=unset;
 if(row.key==='debuff')clearCancelledMovementBuffs(draft,rows,byId);
 const toggleSkill=(id,value)=>{const real=selector(rows,id);if(real)setBuff(draft,real,value,byId);};
 if(row.key==='posture'&&on){
  for(const real of rows)if(hasSkill(real,2033)&&active(draft,real))setBuff(draft,real,false,byId);
 }else if(row.key==='cart'&&!on){
  state.cart=false;state.cart_boost='none';toggleSkill(387,false);toggleSkill(2478,false);
 }else if(row.key==='cart_boost'&&on){
  state.cart=true;
  toggleSkill(row.value==='genetic'?387:2478,false);
 }else if(row.key==='mount'){
  if(on){
   if(row.value==='standard'||row.value==='wolf')toggleSkill(2255,false);
   else if(row.value==='mado_acceleration')toggleSkill(2255,true);
  }else if(row.value==='mado_acceleration'&&rows.some(r=>hasSkill(r,2255)&&active(draft,r))){
   // Stop acceleration while staying in the existing selected mount.
   state.mount='none';
  }
 }
}
