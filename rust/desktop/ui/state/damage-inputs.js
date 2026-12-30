// Original editor controls; no formula execution or damage evaluation.
export const SPECIAL_DAMAGE_KEYS=['wanzih','poison_weak','magic_poison','attribute_seal','sneak_attack','spore_attack','dark_crow','rush_attack','oleum_attack','lex_aeterna'];
export const WEIGHT_FIELDS={weapon:'WeaponWeight',shield:'ShieldWeight',cart:'CartWeight'};
const sourceKeys={size:'size_id',element:'element_id',race:'race_id',class:'class_id',element_lv:'element_lv',defc:'def_before',def:'def_after',mdefc:'mdef_before',mdef:'mdef_after',res:'res',mres:'mres'};
// Typed local snapshot from Core. Replacing the monster also replaces every
// target-specific input; failed/missing sources never inherit a prior target.
export function clearMonster(draft){
 const c=draft.combatSettings??={};
 for(const key of [...Object.keys(sourceKeys),'monster_luk','enemy_luck','enemy_flee','enemy_required_cri','target_conditions','monster','betelgeuse_def','betelgeuse_soul','betelgeuse_reduction_percent'])delete c[key];
 draft.targetId=null;
}
export function applyMonsterSnapshot(draft,id,snapshot){
 if(!snapshot||String(snapshot.monster_id)!==id)throw Error('Monster snapshot identity mismatch');
 for(const key of [...Object.values(sourceKeys),'monster_LUK'])if(!Number.isSafeInteger(snapshot[key]))throw Error('Incomplete monster snapshot');
 clearMonster(draft);
 const c=draft.combatSettings;
 draft.targetId=id;
 c.monster=structuredClone(snapshot);
 for(const [key,source] of Object.entries(sourceKeys))c[key]=snapshot[source];
 c.monster_luk=snapshot.monster_LUK/10;
}
export function targetValue(combat,key){
 const m=combat.monster??{};
 if(key==='enemy_flee'||key==='enemy_required_cri'||key==='enemy_luck'){
  if(Object.hasOwn(combat,key))return combat[key];
  return key==='enemy_flee'?m.flee??null:key==='enemy_luck'?m.raw_luck??null:null;
 }
 if(key==='monster_luk')return combat.monster_luk??m.luk??(m.monster_LUK==null?0:Number(m.monster_LUK)/10);
 return m[key]??combat[key]??m[sourceKeys[key]]??(key==='element_lv'||key==='size'?1:0);
}
export function setTargetValue(draft,key,value){
 const c=draft.combatSettings??={};
 c[key]=value;
 // Preserve the API source snapshot, but keep any previous desktop editable
 // aliases in sync so older v3 files do not mask the new flat setting.
 const alias=key==='monster_luk'?'luk':key;
 if(c.monster&&Object.hasOwn(c.monster,alias))c.monster[alias]=value;
}
export function skillMetadata(skillRows,id){return skillRows?.find(row=>row.id===String(id))?.spec??null;}
export function visibleWeights(spec,formula){
 const sources=[formula,spec?.formula,spec?.critical_formula,spec?.special_formula,spec?.special_atk_formula,spec?.combo?.formula,spec?.combo?.special_formula].filter(Boolean).join(' ');
 return Object.entries(WEIGHT_FIELDS).filter(([,name])=>new RegExp('\\b'+name+'\\b').test(sources)).map(([key])=>key);
}
export function selectDamageSkill(draft,id,level,spec){
 const changed=String(draft.attackSkill??'')!==String(id??'');
 draft.attackSkill=id;draft.attackLevel=level;
 if(changed){
  draft.formulaOverride=null;
  const c=draft.combatSettings??={};
  c.attack_element_auto=true;
  if(Number.isInteger(spec?.element)&&spec.element>=0&&spec.element<=9)c.attack_element=spec.element;
 }
}
export function betelgeuseVisible(combat){
 return ['size','element','race','class','element_lv','def','defc','res','mdef','mdefc','mres'].map(k=>Number(targetValue(combat,k))).join('|')==='2|0|9|1|2|346|191|500|102|105|500'&&Number(combat.damage_multiplier_percent??100)===1;
}
export function setBetelgeuse(draft,key,value,reduction){
 if(!['betelgeuse_def','betelgeuse_soul'].includes(key)||!Number.isInteger(reduction)||reduction<0||reduction>99)throw Error('Invalid Core reduction response');
 const c=draft.combatSettings??={};c[key]=value;c.betelgeuse_reduction_percent=reduction;
}
