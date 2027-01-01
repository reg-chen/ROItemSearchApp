import test from 'node:test';
import assert from 'node:assert/strict';
import {movementLines,movementSpeedText} from '../ui/views/movement-status.js';
const t=(key,vars={})=>key+(vars.percent==null?(vars.ms==null?'':':'+vars.ms):':'+vars.percent);
test('movement tooltip distinguishes delay reduction and descriptive speed from actual result',()=>{
 const lines=movementLines({movementItemNames:{12710:'蒟蒻果凍'},movement:{delayMs:60,modifierPercent:160,speedPercent:250,sources:[{kind:'item_buff',id:12710,delayReduction:60,documentedPercentage:200,state:'active',reason:'rrf_jelly'}]}},t);
 assert.equal(lines.some(row=>row.text==='movement.delayReduction:60'),true);
 assert.equal(lines.some(row=>row.text==='movement.modifier:160'),true);
 assert.equal(lines.some(row=>row.text==='movement.relativeSpeed:250'),true);
 assert.equal(lines.some(row=>row.text==='movement.delay:60'),true);
 assert.equal(lines.some(row=>row.text==='movement.documented:200'),true);
 assert.equal(lines.some(row=>row.text.includes('蒟蒻果凍')),true);
 const unknown=movementLines({movement:{delayMs:null,speedPercent:null,reason:'numeric_missing',sources:[{kind:'skill',id:135,documentedPercentage:79,state:'unknown',reason:'open_cell'}]}},t);
 assert.equal(unknown[0].text,'movement.reason.numeric_missing');
 assert.equal(unknown.some(row=>row.text==='movement.documented:79'),true);
});

test('compact movement shows the Core additive modifier, not the physical reciprocal',()=>{
 assert.equal(movementSpeedText({modifierPercent:125,speedPercent:133.9,delayMs:112},t),'125%');
 assert.equal(movementSpeedText({modifierPercent:160,speedPercent:250,delayMs:60},t),'160%');
 assert.equal(movementSpeedText({modifierPercent:0,speedPercent:0},t),'0%');
 assert.equal(movementSpeedText({modifierPercent:null,speedPercent:null},t),'movement.incomplete');
 assert.equal(movementSpeedText({speedPercent:133.9},t),'movement.incomplete');
 assert.equal(movementSpeedText(null,t),'—');
});
