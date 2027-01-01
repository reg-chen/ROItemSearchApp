import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {targetConditionBuffRows as conditionRows,selectedTargetConditions as selected,setTargetCondition as setCondition} from '../ui/state/target-conditions.js';

// Only test fixtures enumerate the expected editor options.
const TARGET_CONDITIONS=['frost','cloud_poison','crimson_marker'];
const targetConditionBuffRows=rows=>conditionRows(rows,TARGET_CONDITIONS);
const selectedTargetConditions=draft=>selected(draft,TARGET_CONDITIONS);
const setTargetCondition=(draft,key,on)=>setCondition(draft,key,on,TARGET_CONDITIONS);

test('all target conditions are visible regardless of profession or catalog readiness',async()=>{
 const supplement=JSON.parse(await readFile(new URL('../../data/json/skill_rule_supplements.json',import.meta.url),'utf8'));
 const names={'2204':'凍僵術','2448':'劇毒猛擊','2566':'魔獸擺尾'};
 const rules=Object.entries(supplement).map(([id,spec])=>({id,name:names[id]??id,spec}));
 assert.deepEqual(TARGET_CONDITIONS,['frost','cloud_poison','crimson_marker']);
 const rows=targetConditionBuffRows(rules);
 assert.deepEqual(rows.map(row=>row.key),TARGET_CONDITIONS);
 for(const [index,id] of ['2204','2448','2566'].entries())
  assert.ok(rows[index].skills.some(skill=>skill.id===id&&skill.name===names[id]));
 for(const input of [undefined,[],[{id:'2566',name:names['2566'],spec:null}]]){
  assert.deepEqual(targetConditionBuffRows(input),TARGET_CONDITIONS.map(key=>({key,skills:[]})));
 }
 assert.deepEqual(targetConditionBuffRows([rules.find(row=>row.id==='2566')]).map(row=>row.key),TARGET_CONDITIONS);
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
 assert.match(projection,/targetConditionBuffRows\(state.catalog.customSkillRows,targetConditions\)/);
 assert.match(projection,/setTargetCondition\(draft,entry.condition,on,targetConditions\)/);
 const regularStart=projection.indexOf('regular.push(...describeRows(regularBuffCategory');
 assert.ok(projection.indexOf('for(const preset of order.presets')<regularStart,'concentrated presets remain at the front');
 for(const marker of ['for(const row of movementBuffRows','for(const row of conditions)'])
  assert.ok(regularStart>=0&&regularStart<projection.indexOf(marker),'supplementary controls follow the regular catalog');
 assert.doesNotMatch(monster,/conditionInputs|monster.targetConditions/);
});
