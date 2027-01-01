import test from 'node:test';
import assert from 'node:assert/strict';
import {newDamageComparison,maximizeComparison,worksheetLine,compareVisible,displayedDamageComparison,MAXIMUM_BUFFS} from '../ui/state/damage-comparison.js';

test('save selects exact maximum buffs; startup ignores unusable browser-only baselines',()=>{
 const draft={selectedBuffs:['other',MAXIMUM_BUFFS[0]]};maximizeComparison(draft);
 assert.deepEqual(draft.selectedBuffs,['other',...MAXIMUM_BUFFS]);
 // Older snapshots stored report values but never a NativeProject; native
 // restore is the only way to obtain a usable immutable benchmark.
 assert.equal(newDamageComparison().baseline,null);
});
test('workspace cannot claim a legacy localStorage report is a usable native baseline',async()=>{
 const previous=globalThis.localStorage,key='ro-damage-comparison-v1';
 const legacy=JSON.stringify({version:1,calculation:{damage:{segments:[{totalMax:'90071992547409935'}]}}});
 const memory=new Map([[key,legacy]]);
 globalThis.localStorage={getItem:k=>memory.get(k)??null,setItem:(k,v)=>memory.set(k,v),removeItem:k=>memory.delete(k)};
 try{
   const {createWorkspaceState}=await import('../ui/controllers/workspace-state.js');
   assert.equal(createWorkspaceState().comparison.baseline,null);
   assert.equal(memory.get(key),legacy); // never destroy a historical snapshot
 }finally{if(previous===undefined)delete globalThis.localStorage;else globalThis.localStorage=previous;}
});
test('manual and continuous projections cannot display an unevaluated baseline',()=>{
 const c=newDamageComparison();c.baseline={calculation:{damage:{segments:[{}]}},syncAvailable:true};
 const data={calculation:{damage:{}}},entry={data};
 assert.equal(compareVisible(c,entry),null);
 c.continuous=true;assert.equal(compareVisible(c,entry),null);
 const pair={current:{},worksheet:{totalMax:{}}};c.shown.set(data,pair);
 assert.equal(compareVisible(c,entry),pair);
 assert.equal(compareVisible(c,{data:{calculation:{damage:{}}}}),null);
 c.continuous=false;assert.equal(compareVisible(c,entry),pair);
});
const row=(baseline,current,absolute,relative_percent=null,relative_status=relative_percent===null?'not_applicable':'available')=>({baseline,current,delta:{absolute,relative_percent,relative_status}});
test('worksheet uses exact native deltas and stable row IDs, not translated labels',()=>{
 const w={ min:row('100','120','20',20),max:row('200','180','-20',-10),
 total:row('1000','900','-100',-10),matk:row(20,25,5),multiplier:row('100','150','50',50),
 front:row('90071992547409935','90071992547409936','1'),zero:row('0','100','100',null,'zero_baseline')};
 assert.match(worksheetLine('單次傷害: ','120 ~ 180',w,['min','max'],{relative:true,range:true}),/100 ~ 200 → 120 ~ 180\n          \(\+20 \/ \+20\.00% ~\n           -20 \/ -10\.00%\)/);
 assert.equal(worksheetLine('總傷害: ','900',w,['total'],{relative:true}),'總傷害: 1,000 → 900  (-100 / -10.00%)');
 assert.equal(worksheetLine('前MATK: ','90,071,992,547,409,936',w,['front']),'前MATK: 90,071,992,547,409,935 → 90,071,992,547,409,936  (+1)');
 assert.match(worksheetLine('MATK%: ','25%',w,['matk'],{format:v=>v+'%',suffix:'%'}),/20% → 25%  \(\+5%\)/);
 assert.match(worksheetLine('技能倍率: ','150%',w,['multiplier'],{format:v=>v+'%',suffix:'%',relative:true}),/100% → 150%  \(\+50% \/ \+50\.00%\)/);
 assert.match(worksheetLine('總傷害: ','100',w,['zero'],{relative:true,zeroBaseline:'基準為零'}),/\+100 \/ 基準為零/);
 assert.equal(worksheetLine('技能公式: ','300*2',w,null),'技能公式: 300*2');
});
test('native ranges collapse equal endpoints and retain floating ranges',()=>{
 const a=row('11503354562','1157596454','-10345758108',-89.94);
 assert.equal(worksheetLine('總傷害: ','1,157,596,454',{min:a,max:a},['min','max'],{relative:true,range:true}),'總傷害: 11,503,354,562 → 1,157,596,454\n        (-10,345,758,108 / -89.94%)');
 assert.match(worksheetLine('總傷害: ','90 ~ 110',{min:row('100','90','-10',-10),max:row('100','110','10',10)},['min','max'],{relative:true,range:true}),/100 → 90 ~ 110\n        \(-10 \/ -10\.00% ~\n         \+10 \/ \+10\.00%\)/);
});

test('worksheet renderer binds actual display rows to native typed keys',async()=>{
 const {damageText}=await import('../ui/views/calculation.js');
 const report={damage:{skillId:'5460',skillName:'技能',level:10,totalMin:'90071992547409936',totalMax:'90071992547409936',segments:[{label:'main',input:{kind:'magic',attack_element:0},hitMin:'2',hitMax:'2',hits:1,totalMin:'90071992547409936',totalMax:'90071992547409936',skillResult:'100',formula:'raw*2',steps:[{stage:'size',operation:'add_percent',max:{bonus:25}}]}],attack:{matkf:'90071992547409936'}}};
 const worksheet={
  totalMin:row('90071992547409935','90071992547409936','1',0.01),
  totalMax:row('90071992547409935','90071992547409936','1',0.01),
  'segment.main.0.step.magic.size.add_percent.0':row(20,25,5),
  'attack.matkf':row('90071992547409935','90071992547409936','1')
 };
 const text=damageText(report,k=>k,false,worksheet);
 assert.match(text,/總傷害: +90,071,992,547,409,935 → 90,071,992,547,409,936/);
 assert.match(text,/魔法體型: +20% → 25% +\(\+5%\)/);
 assert.match(text,/前MATK: +90,071,992,547,409,935 → 90,071,992,547,409,936 +\(\+1\)/);
 assert.match(text,/技能公式: +raw\*2/);
});

test('continuous comparison keeps last painted pair until new native comparison is ready',()=>{
 const c=newDamageComparison(),old={calculation:{damage:{}}},next={calculation:{damage:{}}},pair={worksheet:{old:true}},updated={worksheet:{new:true}};
 c.continuous=true;c.shown.set(old,pair);
 const entry={data:next,previous:{data:old}};
 assert.equal(displayedDamageComparison(c,entry),null);
 c.syncSerial=1;c.syncRequest={data:next,serial:1};
 assert.equal(displayedDamageComparison(c,entry),pair);
 assert.equal(compareVisible(c,entry),null);
 c.shown.set(next,updated);
 assert.equal(displayedDamageComparison(c,entry),updated);
 c.shown.delete(next);c.syncRequest=null;
 assert.equal(displayedDamageComparison(c,entry),null);
});
