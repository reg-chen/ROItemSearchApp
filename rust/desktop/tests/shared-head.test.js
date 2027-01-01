import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,current,replaceEquipmentItem} from '../ui/state/workspace.js';
import {enhancementPreviews,occupiedSlot,normalizeEnhancementPreview} from '../ui/state/native-project.js';
import {searchSession,runCatalogChoices,applyCatalogSelection} from '../ui/state/catalog-search.js';

const setup=()=>{const p=current(newWorkspace());p.draft.jobId=4255;p.draft.baseLevel=275;return p;};
const response=(request,slots)=>({slot:request.slot,itemId:request.itemId,requestedRefine:request.refine,requestedGrade:request.grade,effectiveRefine:request.refine,effectiveGrade:request.grade,occupiedSlots:slots});
const row=(id,kind='equipment')=>({id,kind,name:id,eligible:true,description:[]});
const choices=(rows)=>async()=>({rows,total:rows.length,offset:0,truncated:false});
test('normal and costume occupancy are exact native previews in disjoint families',async()=>{
 const p=setup(),cache=enhancementPreviews();replaceEquipmentItem(p.draft,10,'2264');
 await cache.get(p,10,q=>response(q,[11]));
 assert.equal(occupiedSlot(p,11,cache).hostId,'2264');
 const q={slot:10,itemId:'2264',refine:0,grade:0};
 assert.throws(()=>normalizeEnhancementPreview(q,response(q,[42])),/occupancy/);
 replaceEquipmentItem(p.draft,41,'430001');
 await cache.get(p,41,q=>response(q,[42]));
 assert.equal(occupiedSlot(p,42,cache).hostId,'430001');
 assert.equal(p.draft.equipment[42]?.itemId??null,null);
});
test('secondary costume socket edit does not create a duplicate physical piece or overwrite upper slot stone',async()=>{
 const p=setup(),s=searchSession(new Map(),p);replaceEquipmentItem(p.draft,41,'430001');
 p.draft.slotEnchants=[{slot:41,socket:1,itemId:'100'},{slot:42,socket:1,itemId:'200'}];
 s.kind='enchant';s.socket=1;s.slotOnly=true;const item=row('4807','enchant');
 await runCatalogChoices(p,42,s,choices([item]));
 assert.equal(s.request.slot,42);assert.equal(s.request.hostId,undefined);
 assert.equal(applyCatalogSelection(p,42,s,item),true);
 assert.equal(p.draft.equipment[41].itemId,'430001');
 assert.equal(p.draft.equipment[42]?.itemId??null,null);
 assert.deepEqual(p.draft.slotEnchants,[{slot:41,socket:1,itemId:'100'},{slot:42,socket:1,itemId:'4807'}]);
});
test('explicit secondary name replacement moves only one physical item while preserving per-slot data',async()=>{
 const p=setup(),s=searchSession(new Map(),p);replaceEquipmentItem(p.draft,41,'430001');
 p.draft.equipment[41].note='upper note';p.draft.slotEnchants=[{slot:42,socket:1,itemId:'200'}];
 s.sharedHost={hostSlot:41,hostId:'430001'};const item=row('20517');
 await runCatalogChoices(p,42,s,choices([item]));
 assert.equal(applyCatalogSelection(p,42,s,item),true);
 assert.equal(p.draft.equipment[41].itemId,null);assert.equal(p.draft.equipment[41].note,'upper note');
 assert.equal(p.draft.equipment[42].itemId,'20517');assert.equal(p.draft.slotEnchants[0].itemId,'200');
});
