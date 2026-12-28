import test from 'node:test';
import assert from 'node:assert/strict';
import {newDamageComparison,readComparison,saveComparison,maximizeComparison,compareDamageReport,compareVisible,MAXIMUM_BUFFS} from '../ui/state/damage-comparison.js';

test('save enables exact maximum buffs, stores an immutable evaluated report globally',()=>{
 const draft={selectedBuffs:['other',MAXIMUM_BUFFS[0]]};maximizeComparison(draft);
 assert.deepEqual(draft.selectedBuffs,['other',...MAXIMUM_BUFFS]);
 const memory=new Map(),store={getItem:k=>memory.get(k),setItem:(k,v)=>memory.set(k,v)};
 const actual={damage:{segments:[{totalMax:'90071992547409935'}],totalMax:'90071992547409935'}};
 const baseline=saveComparison(store,actual,true);actual.damage.totalMax='1';
 assert.equal(baseline.calculation.damage.totalMax,'90071992547409935');
 assert.deepEqual(readComparison(store),baseline);
 assert.throws(()=>saveComparison(store,{},false));assert.deepEqual(readComparison(store),baseline);
});
test('continuous follows evaluated reports, manual remains annotated until next calculation',()=>{
 const baseline={calculation:{damage:{segments:[{}]}}};
 const c=newDamageComparison(baseline),data={calculation:{damage:{}}},entry={data};
 assert.equal(compareVisible(c,entry),null);
 assert.equal(compareVisible(c,entry,true),baseline);
 assert.equal(compareVisible(c,entry),baseline);
 assert.equal(compareVisible(c,{data:{calculation:{damage:{}}}}),null);
 c.continuous=true;
 assert.equal(compareVisible(c,{data,pending:true}),baseline);
 const fresh={data:{calculation:{damage:{}}}};
 assert.equal(compareVisible(c,fresh),baseline);
 c.continuous=false;assert.equal(compareVisible(c,fresh),baseline);
 assert.equal(compareVisible(c,{data:{calculation:{damage:{}}}}),null);
});
test('actual report rows get signed deltas, preserve range and skip formulas',()=>{
 const base='使用技能: 技能 #5460\n單次傷害: 100 ~ 200\n總傷害: 1,000\nMATK%: 20%\n技能倍率: 100%\n技能公式: 100*2\n前MATK: 90071992547409935';
 const current='使用技能: 技能 #9999\n單次傷害: 120 ~ 180\n總傷害: 900\nMATK%: 25%\n技能倍率: 150%\n技能公式: 300*2\n前MATK: 90071992547409936';
 const result=compareDamageReport(base,current);
 assert.match(result,/100 ~ 200 → 120 ~ 180\n          \(\+20 \/ \+20\.00% ~\n           -20 \/ -10\.00%\)/);
 assert.match(result,/1,000 → 900  \(-100 \/ -10\.00%\)/);
 assert.match(result,/20% → 25%  \(\+5%\)/);
 assert.match(result,/100% → 150%  \(\+50% \/ \+50\.00%\)/);
 assert.match(result,/技能公式: 300\*2/);
 assert.match(result,/90071992547409935 → 90071992547409936  \(\+1\)/);
 assert.match(result,/使用技能: 技能 #9999/);
});

test('sync is opt-in and does not replace frozen report or auto-annotate without an actual synchronized result',()=>{
 const baseline={calculation:{damage:{segments:[{}]}},syncAvailable:true};
 const c=newDamageComparison(baseline);assert.equal(c.sync,false);
 c.continuous=true;c.sync=true;
 const entry={data:{calculation:{damage:{}}}};assert.equal(compareVisible(c,entry),null);
 const sameSkill={calculation:{damage:{segments:[{skillId:'5460'}]}},current:{}};
 c.shown.set(entry.data,sameSkill);assert.equal(compareVisible(c,entry),sameSkill);
 c.sync=false;c.shown.delete(entry.data);
 assert.equal(compareVisible(c,entry,true),baseline);assert.equal(c.baseline,baseline);
});

test('comparison collapses identical endpoints and retains mixed floating ranges',()=>{
 const base='總傷害: 11,503,354,562 ~ 11,503,354,562';
 const current='總傷害: 1,157,596,454 ~ 1,157,596,454';
 const output=compareDamageReport(base,current);
 assert.equal(output,'總傷害: 11,503,354,562 → 1,157,596,454\n        (-10,345,758,108 / -89.94%)');
 assert.match(compareDamageReport('總傷害: 100','總傷害: 90 ~ 110'),/100 → 90 ~ 110\n        \(-10 \/ -10.00% ~\n         \+10 \/ \+10.00%\)/);
});
