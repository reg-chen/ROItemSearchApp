import test from 'node:test';
import assert from 'node:assert/strict';
import {signedBudgetDifference,decimalBudgetDifference,differenceNode,differenceParts} from '../ui/presentation/signed-difference.js';
const r=(n,d=1)=>({numerator:String(n),denominator:String(d)});
const el=(tag,attrs)=>({tag,...attrs});
test('signed differences retain exact arithmetic, sign, and Zeny rounding',()=>{
 assert.equal(signedBudgetDifference(r('9007199254740993000001'),r('9007199254740993000000'),true),'+1');
 assert.equal(signedBudgetDifference(r(1,3),r(2,3)),'-0.33');
 assert.equal(signedBudgetDifference(r(2,3),r(1,3)),'+0.33');
 assert.equal(signedBudgetDifference(r(1,10000),r(0)),'+ < 0.01');
 assert.equal(signedBudgetDifference(r(0),r(1,10000),true),'- < 1');
 assert.equal(decimalBudgetDifference('1','2.50'),'-1.50');
 assert.equal(decimalBudgetDifference('1000','1000.0',true),'0');
 assert.equal(differenceNode(el,'+3').class,'signed-difference positive');
 assert.equal(differenceNode(el,'-3').class,'signed-difference negative');
 assert.equal(differenceNode(el,'0').class,'signed-difference neutral');
 assert.deepEqual(differenceParts(el,'(+7 / -2.00%)').filter(n=>n.class).map(n=>[n.text,n.class]),[['+7','signed-difference positive'],['-2.00%','signed-difference negative']]);
});
