import test from 'node:test';
import assert from 'node:assert/strict';
import {SPECIAL_DAMAGE_KEYS,targetValue,setTargetValue,visibleWeights,selectDamageSkill,betelgeuseVisible,setBetelgeuse} from '../ui/state/damage-inputs.js';
test('legacy target values and raw API identities remain distinct from editor values',()=>{
 const draft={combatSettings:{size:1,def:'105',monster:{size_id:2,def_after:120,monster_LUK:570,monster_id:3503}}};
 assert.equal(targetValue(draft.combatSettings,'size'),1);
 assert.equal(targetValue(draft.combatSettings,'def'),'105');
 assert.equal(targetValue(draft.combatSettings,'monster_luk'),57);
 setTargetValue(draft,'monster_luk',23);setTargetValue(draft,'def',88);
 assert.equal(targetValue(draft.combatSettings,'monster_luk'),23);
 assert.equal(targetValue(draft.combatSettings,'def'),88);
 assert.equal(draft.combatSettings.monster.monster_LUK,570);
 assert.equal(draft.combatSettings.monster.def_after,120);
 assert.equal(draft.combatSettings.monster.monster_id,3503);
});
test('old v3 editable nested aliases cannot shadow a new target edit',()=>{
 const draft={combatSettings:{size:1,monster:{size:2,size_id:3,luk:50}}};
 assert.equal(targetValue(draft.combatSettings,'size'),2);
 setTargetValue(draft,'size',0);setTargetValue(draft,'monster_luk',25);
 assert.equal(targetValue(draft.combatSettings,'size'),0);assert.equal(draft.combatSettings.monster.size,0);
 assert.equal(draft.combatSettings.monster.size_id,3);assert.equal(draft.combatSettings.monster.luk,25);
});
test('actual skill metadata selects source element and same skill level preserves override',()=>{
 const draft={attackSkill:'2214',attackLevel:3,formulaOverride:'123',combatSettings:{attack_element:4,attack_element_auto:false}};
 selectDamageSkill(draft,'2214',5,{element:1});
 assert.equal(draft.formulaOverride,'123');assert.equal(draft.combatSettings.attack_element,4);
 selectDamageSkill(draft,'2215',2,{element:2});
 assert.equal(draft.formulaOverride,null);assert.equal(draft.combatSettings.attack_element,2);assert.equal(draft.combatSettings.attack_element_auto,true);
 assert.deepEqual(visibleWeights({formula:'WeaponWeight',special_formula:'ShieldWeight'},'CartWeight'),['weapon','shield','cart']);
 assert.deepEqual(visibleWeights({},'NotCartWeight'),[]);
});
test('original conditional target preset and all ten unique modifier keys',()=>{
 const c={size:2,element:0,race:9,class:1,element_lv:2,def:346,defc:191,res:500,mdef:102,mdefc:105,mres:500,damage_multiplier_percent:1};
 assert.equal(betelgeuseVisible(c),true);assert.equal(betelgeuseVisible({...c,element_lv:1}),false);
 const draft={combatSettings:c};setBetelgeuse(draft,'betelgeuse_def',5,50);setBetelgeuse(draft,'betelgeuse_soul',10,99);
 assert.equal(c.betelgeuse_reduction_percent,99);assert.equal(new Set(SPECIAL_DAMAGE_KEYS).size,10);
});

test('an absent manual size shows the Core fallback while explicit small remains small',()=>{
 assert.equal(targetValue({},'size'),1);
 assert.equal(targetValue({size:0},'size'),0);
 assert.equal(targetValue({},'element_lv'),1);
});
