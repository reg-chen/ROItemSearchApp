import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,current,applyEdit,undo,redo,addProject,duplicateProjectName,closeProject,parseOfficialId,emptyEquipment,replaceEquipmentItem,clearEquipmentBody} from '../ui/state/workspace.js';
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

test('clearing a physical body retains attachments and enables forced calculation atomically',()=>{
 const p=current(newWorkspace());
 replaceEquipmentItem(p.draft,4,'640034');
 p.draft.equipment[4].cards[0]='300455';
 p.draft.equipment[4].enchants[3]='310853';
 p.draft.equipment[4].refine=12;
 assert.equal(p.draft.force,false);
 assert.equal(applyEdit(p,d=>replaceEquipmentItem(d,4,null)),true);
 assert.equal(p.draft.force,true);
 assert.deepEqual(p.draft.equipment[4],{itemId:null,refine:12,grade:0,cards:['300455',null,null,null],enchants:[null,null,null,'310853'],note:''});
 undo(p);assert.equal(p.draft.force,false);assert.equal(p.draft.equipment[4].itemId,'640034');
 redo(p);assert.equal(p.draft.force,true);assert.equal(p.draft.equipment[4].itemId,null);
 // User may explicitly return to strict mode; clearing an already empty body
 // or a body with no attached items must not enable force.
 p.draft.force=false;replaceEquipmentItem(p.draft,4,null);assert.equal(p.draft.force,false);
 replaceEquipmentItem(p.draft,6,'100');replaceEquipmentItem(p.draft,6,null);assert.equal(p.draft.force,false);
});

test('Ctrl body clear removes every enhancement and attached trigger in one undo, without touching other slots',()=>{
 const p=current(newWorkspace()),d=p.draft;
 d.equipment[4]={...emptyEquipment(),itemId:'640034',refine:12,grade:3,cards:['300455',null,null,null],enchants:[null,null,null,'310853'],note:'affix'};
 d.equipment[6]={...emptyEquipment(),itemId:'123'};
 d.slotEnchants=[{slot:4,socket:2,itemId:'111'},{slot:6,socket:3,itemId:'222'}];
 d.attackSelections=[{slot:4},{slot:6}];
 const before=structuredClone(d);
 assert.equal(applyEdit(p,x=>clearEquipmentBody(x,4,true)),true);
 assert.deepEqual(p.draft.equipment[4],emptyEquipment());
 assert.deepEqual(p.draft.equipment[6],before.equipment[6]);
 assert.deepEqual(p.draft.slotEnchants,[before.slotEnchants[1]]);
 assert.deepEqual(p.draft.attackSelections,[before.attackSelections[1]]);
 assert.equal(p.draft.force,false);
 assert.equal(p.past.length,1);undo(p);assert.deepEqual(p.draft,before);
 redo(p);assert.equal(applyEdit(p,x=>clearEquipmentBody(x,4,true)),false);
});
test('Ctrl clearing a shared equipment row removes its physical host and only selected visible slot',()=>{
 const d=current(newWorkspace()).draft;
 d.equipment[1]={...emptyEquipment(),itemId:'123'};
 d.slotEnchants=[{slot:1,itemId:'111'},{slot:2,itemId:'222'},{slot:3,itemId:'333'}];
 clearEquipmentBody(d,2,true,1);
 assert.deepEqual(d.equipment[1],emptyEquipment());assert.deepEqual(d.slotEnchants,[{slot:3,itemId:'333'}]);
});
