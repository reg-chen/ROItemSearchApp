import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,current,applyEdit,undo,redo,addProject,duplicateProjectName,closeProject,parseOfficialId,emptyEquipment} from '../ui/state/workspace.js';
import {catalog} from '../ui/presentation/catalog.js';
import {zhTW} from '../ui/presentation/strings.js';

test('official IDs remain exact beyond JS safe integer',()=>{
  assert.equal(parseOfficialId('18446744073709551615'),'18446744073709551615');
  assert.equal(parseOfficialId(''),null);
  for(const input of ['0','-1','1.2','1e3','18446744073709551616','0001','文字'])assert.throws(()=>parseOfficialId(input));
});
test('projects isolate drafts, duplicate without sharing mutable state',()=>{
  const w=newWorkspace();
  applyEdit(current(w),d=>{d.stats.STR=120;d.equipment[10]=emptyEquipment();d.equipment[10].itemId='12345';});
  addProject(w,true);
  applyEdit(current(w),d=>{d.equipment[10].cards[0]='999';d.stats.STR=10;});
  assert.equal(w.projects[0].draft.stats.STR,120);
  assert.equal(w.projects[0].draft.equipment[10].cards[0],null);
  assert.equal(current(w).draft.equipment[10].cards[0],'999');
  assert.equal(closeProject(w,2),true);
  assert.equal(current(w).id,1);
  assert.equal(closeProject(w,1),false);
});
test('undo and redo are per-project and new edits discard future',()=>{
  const w=newWorkspace(),p=current(w);
  applyEdit(p,d=>d.stats.INT=99);
  assert.equal(undo(p),true);assert.equal(p.draft.stats.INT,1);
  assert.equal(redo(p),true);assert.equal(p.draft.stats.INT,99);
  undo(p);applyEdit(p,d=>d.stats.INT=50);assert.equal(redo(p),false);
  addProject(w);assert.equal(current(w).draft.stats.INT,1);
  assert.equal(undo(current(w)),false);
});
test('display slots and job identifiers are unique and translated',()=>{
  assert.equal(new Set(catalog.slots.map(s=>s.id)).size,catalog.slots.length);
  for(const s of catalog.slots)assert.ok(zhTW['slot.'+s.id]);
  for(const id of catalog.jobs.filter(Boolean))assert.ok(zhTW['job.'+id]);
});

test('duplicate labels are localized, unique, and do not rename the original',()=>{
 const w=newWorkspace(),source=current(w);source.name='裝備.json';
 let name=duplicateProjectName(w,source.name,'複製');assert.equal(name,'裝備.json複製');
 addProject(w,true).name=name;
 assert.equal(duplicateProjectName(w,source.name,'複製'),'裝備.json複製 (2)');
 assert.equal(source.name,'裝備.json');
});
