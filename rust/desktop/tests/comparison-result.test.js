import test from 'node:test';
import assert from 'node:assert/strict';
import {comparisonScalar,comparisonRange,numericDelta,exactValue,exactEffect,hasExactDifference,pairedSkillDelta,unpairedSkill} from '../ui/presentation/comparison-result.js';
import {translate} from '../ui/presentation/strings.js';
const t=(key,params)=>translate('zh-TW',key,params);
test('Core decimal strings remain exact even above JS safe integer and relative states are independent',()=>{
 assert.equal(comparisonScalar('9007199254740993'),BigInt('9007199254740993').toLocaleString());
 assert.equal(comparisonRange({minimum:'9007199254740992',maximum:'9007199254740993'}),BigInt('9007199254740992').toLocaleString()+' ~ '+BigInt('9007199254740993').toLocaleString());
 const d={absolute:'18446744073709551615',relative_percent:1e-14,relative_status:'available'};
 assert.equal(numericDelta(d,t),'+'+BigInt(d.absolute).toLocaleString()+' / +1.000e-14%');
 assert.equal(numericDelta({absolute:'1',relative_percent:null,relative_status:'zero_baseline'},t),'+1 / 相對差異不適用（基準為 0）');
 assert.equal(numericDelta({absolute:0.25,relative_percent:null,relative_status:'not_applicable'},t),'+0.25');
 assert.equal(numericDelta({absolute:null,relative_percent:null,relative_status:'not_applicable'},t),'差值不可用');
 assert.equal(numericDelta(null,t),'—');
});
test('exact effect values and supplied deltas retain rational precision and percentage-point units',()=>{
 assert.equal(exactValue({numerator:'90071992547409931',divisor:10}),BigInt('9007199254740993').toLocaleString()+'.1');
 assert.equal(exactValue({numerator:'-1',divisor:10}),'-0.1');
 assert.equal(exactValue({numerator:'5',divisor:3}),'5 / 3');
 assert.equal(exactEffect({numerator:'-1',divisor:10},'Percent',t,true),'-0.1 百分點');
 assert.equal(exactEffect({numerator:'1',divisor:10},'Percent',t,false),'0.1%');
 assert.equal(exactEffect(null,'Percent',t,true),'—');
 assert.equal(hasExactDifference({numerator:'1',divisor:10}),true);
 assert.equal(hasExactDifference({numerator:'0',divisor:1}),false);
 assert.equal(hasExactDifference(null),false);
});
test('skill selection pairing uses actual Core index, current ID and level, not labels or array-order guessing',()=>{
 const pair={selection_index:1,current_skill:'99',current_level:2};
 const column={skills:[{skillId:'99',level:1},{skillId:'99',level:2}],delta:{damage:[pair],unpaired_damage:[{selection_index:0,baseline:null,current:['99',1]}]}};
 assert.equal(pairedSkillDelta(column,0),undefined);
 assert.equal(pairedSkillDelta(column,1),pair);
 assert.equal(unpairedSkill(column,0),true);
 assert.equal(unpairedSkill(column,1),false);
});
