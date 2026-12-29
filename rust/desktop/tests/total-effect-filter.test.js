import test from 'node:test';
import assert from 'node:assert/strict';
import {filterTotalEffectLines} from '../ui/views/total-effect-filter.js';

test('total effects search matches each visible line, including source and sum',()=>{
  const lines=['MATK +5 ← 〔裝備甲〕','MATK +10 ← 〔裝備乙〕','🧮↳ MATK +15 ← 〔總計〕','ATK +2'];
  assert.deepEqual(filterTotalEffectLines(lines,' 裝備乙 '),[lines[1]]);
  assert.deepEqual(filterTotalEffectLines(lines,'MATK'),lines.slice(0,3));
  assert.deepEqual(filterTotalEffectLines(lines,'總計'),[lines[2]]);
  assert.deepEqual(filterTotalEffectLines(lines,'matk'),[]);
  assert.deepEqual(filterTotalEffectLines(lines,''),lines);
  assert.deepEqual(filterTotalEffectLines(lines,'   '),lines);
});
