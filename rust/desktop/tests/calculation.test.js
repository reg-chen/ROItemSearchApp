import test from 'node:test';
import assert from 'node:assert/strict';
import {damageText,defenseText} from '../ui/views/calculation.js';
const t=k=>k;
test('canonical damage displays exact i64 strings, no JS recomputation and explicit errors',()=>{
 const view={damage:{level:3,totalMin:'9007199254740993',totalMax:'9007199254740994',segments:[{
  label:'main',input:{attack_element:0},hitMin:'100',hitMax:'200',hits:3,skillResult:'3100',totalMin:'300',totalMax:'600',steps:[]
 }]}};
 const result=damageText(view,t,true);
 assert.match(result,/9,007,199,254,740,993/);
 assert.match(result,/9,007,199,254,740,994/);
 assert.equal(damageText({damageError:'formula unavailable'},t),'formula unavailable');
 assert.equal(damageText({damageError:'no_skill_selected'},t),'calc.noSkill');
 assert.equal(defenseText({defenseError:'unresolved'},t),'unresolved');
});
