// Main editor owns target state; native window receives only a narrow scope.
import {applyMonsterSnapshot,clearMonster} from './damage-inputs.js';
const targetKeys=['monster','size','element','race','class','element_lv','defc','def','mdefc','mdef','res','mres','monster_luk','betelgeuse_def','betelgeuse_soul','betelgeuse_reduction_percent'];
export function monsterTargetFingerprint(draft){
 return JSON.stringify([draft.targetId??null,...targetKeys.map(k=>draft.combatSettings?.[k]??null)]);
}
export function savedMonster(draft){
 const m=draft.combatSettings?.monster;
 if(!m||String(m.monster_id)!==String(draft.targetId)||typeof m.name!=='string')return null;
 const keys=['monster_id','level','element_id','element_lv','size_id','race_id','class_id','def_before','def_after','mdef_before','mdef_after','res','mres','monster_f_atk','monster_f_matk','monster_LUK'];
 const bounds=['monster_c_atk','monster_c_matk'],base=['monster_base_atk','monster_base_matk'];
 if(keys.some(k=>!Number.isSafeInteger(m[k]))||bounds.some(k=>m[k]!==null&&!Number.isSafeInteger(m[k])))return null;
 if(base.some(k=>m[k]!==undefined&&m[k]!==null&&!Number.isSafeInteger(m[k])))return null;
 return Object.fromEntries([...keys,...bounds,...base.filter(k=>Number.isSafeInteger(m[k])),'name'].map(k=>[k,m[k]]));
}
export function monsterScope(project,pane){
 return {projectId:project.id,nativeId:project.nativeId??null,targetId:project.draft.targetId??null,pane,baseline:monsterTargetFingerprint(project.draft),currentSnapshot:savedMonster(project.draft)};
}
export function monsterScopeMatches(project,scope){
 return !!project&&scope.projectId===project.id&&(scope.nativeId??null)===(project.nativeId??null)&&monsterTargetFingerprint(project.draft)===scope.baseline;
}
export function applyMonsterWindowPatch(draft,patch){
 if(patch.monster===null){clearMonster(draft);return;}
 applyMonsterSnapshot(draft,String(patch.monster.monster_id),patch.monster);
}
