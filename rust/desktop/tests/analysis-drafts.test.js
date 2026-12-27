import {test} from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,addProject,current,emptyEquipment} from '../ui/state/workspace.js';
import {analysisSession,captureComparison,comparisonEntries,normalizeBaseline,removeComparison,equipmentRows,syncRotation,addRotationCard,moveRotationCard,removeRotationCard,setAutoTarget,autoTargets,unavailableAnalysisAdapter} from '../ui/state/analysis-drafts.js';
test('comparison captures independent copies and stable baseline selection',()=>{
  const w=newWorkspace(),sessions=new Map(),p=current(w),s=analysisSession(sessions,p).comparison;
  p.draft.equipment[10]=emptyEquipment();p.draft.equipment[10].itemId='100';
  const a=captureComparison(s,p);
  addProject(w,true);const q=current(w);q.draft.equipment[10].itemId='101';
  const b=captureComparison(s,q);
  q.draft.equipment[10].itemId='102';
  assert.equal(s.entries[1].draft.equipment[10].itemId,'101');
  const rows=equipmentRows(s.entries,[{id:10},{id:11}],a,true);
  assert.deepEqual(rows.map(x=>x.id),[10]);assert.deepEqual(rows[0].differs,[false,true]);
  s.baseline=b;s.showCurrent=false;
  normalizeBaseline(s,comparisonEntries(s,q.id));assert.equal(s.baseline,a);
  s.entries[0].selected=false;removeComparison(s);assert.equal(s.entries.length,1);
  assert.equal(captureComparison(s,p,{replace:true}),a);
  assert.equal(analysisSession(sessions,q).comparison.entries.length,0);
});
test('rotation card identity, target rules, ordering, sync and project isolation',()=>{
  const w=newWorkspace(),sessions=new Map(),p=current(w),r=analysisSession(sessions,p).rotation;
  const a=addRotationCard(r,'100',2),b=addRotationCard(r,'101',3),c=addRotationCard(r,'100',4);
  assert.deepEqual(autoTargets(r,r.cards[0]).map(x=>x.id),[b]);
  assert.equal(setAutoTarget(r,a,c),false);assert.ok(setAutoTarget(r,a,b));
  assert.ok(moveRotationCard(r,b,a));assert.deepEqual(r.cards.map(c=>c.id),[b,a,c]);
  assert.equal(r.cards[1].autoTarget,b);
  removeRotationCard(r,b);assert.equal(r.cards[0].autoTarget,null);
  syncRotation(r,p);p.draft.stats.STR=9;assert.equal(r.character.draft.stats.STR,1);
  assert.throws(()=>addRotationCard(r,'4294967296',1));assert.throws(()=>addRotationCard(r,'1',0));
  addProject(w,true);assert.equal(analysisSession(sessions,current(w)).rotation.cards.length,0);
  assert.equal(unavailableAnalysisAdapter.available,false);
});
test('custom stable IDs remain distinct from official numeric IDs',()=>{
 const r=analysisSession(new Map(),current(newWorkspace())).rotation;
 addRotationCard(r,'custom:1234567890abcdef1234567890abcdef',1);
 assert.equal(r.cards[0].skillId,'custom:1234567890abcdef1234567890abcdef');
});
