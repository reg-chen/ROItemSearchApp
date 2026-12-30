import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {TARGET_CONDITIONS,targetConditionBuffRows,selectedTargetConditions,setTargetCondition} from '../ui/state/target-conditions.js';

test('profession target conditions follow effective skill rules, not fixed job IDs',async()=>{
 const supplement=JSON.parse(await readFile(new URL('../../data/json/compiled/skill_rule_supplements.json',import.meta.url),'utf8'));
 const rules=Object.entries(supplement).map(([id,spec])=>({id,spec}));
 const choice=(id,name)=>({id,name,formulaAvailable:true});
 const ice=choice('2204','凍僵術'),poison=choice('2448','劇毒猛擊'),marker=choice('2566','魔獸擺尾');
 assert.deepEqual(TARGET_CONDITIONS,['frost','cloud_poison','crimson_marker']);
 assert.deepEqual(targetConditionBuffRows([ice],rules),[{key:'frost',skills:[{id:ice.id,name:ice.name}]}]);
 assert.deepEqual(targetConditionBuffRows([poison],rules).map(x=>x.key),['cloud_poison']);
 assert.deepEqual(targetConditionBuffRows([marker],rules).map(x=>x.key),['crimson_marker']);
 assert.deepEqual(targetConditionBuffRows([choice('2005','other')],rules),[]);
 assert.deepEqual(targetConditionBuffRows([{...marker,formulaAvailable:false}],rules),[]);
 assert.deepEqual(targetConditionBuffRows([marker],[]),[]);
 assert.deepEqual(targetConditionBuffRows([ice,marker],rules).map(x=>x.key),['frost','crimson_marker']);
});

test('Buff selections keep actual scenario identities independent of effect IDs and remove retired input',()=>{
 const draft={selectedBuffs:['100'],combatSettings:{target_conditions:['below_half_hp','frost'],special:{lex_aeterna:true}}};
 assert.deepEqual(selectedTargetConditions(draft),['frost']);
 setTargetCondition(draft,'crimson_marker',true);
 setTargetCondition(draft,'crimson_marker',true);
 assert.deepEqual(draft.combatSettings.target_conditions,['frost','crimson_marker']);
 setTargetCondition(draft,'frost',false);
 assert.deepEqual(draft.combatSettings.target_conditions,['crimson_marker']);
 assert.deepEqual(draft.selectedBuffs,['100']);
 assert.ok(draft.combatSettings.special.lex_aeterna);
 assert.throws(()=>setTargetCondition(draft,'below_half_hp',true));
});

test('real Buff list owns the control while monster editor no longer renders it',async()=>{
 const projection=await readFile(new URL('../ui/controllers/projection-controller.js',import.meta.url),'utf8');
 const monster=await readFile(new URL('../ui/monster-window.js',import.meta.url),'utf8');
 assert.match(projection,/targetConditionBuffRows\(damageRows,state.catalog.customSkillRows\)/);
 assert.match(projection,/setTargetCondition\(draft,entry.condition,on\)/);
 assert.doesNotMatch(monster,/conditionInputs|monster.targetConditions/);
});
