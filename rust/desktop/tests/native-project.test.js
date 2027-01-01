import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,current,applyEdit,addOpenedProject,undo,replaceEquipmentItem} from '../ui/state/workspace.js';
import {projectMetadata,setNativeSnapshot,projectTabName,snapshotMatches,slotPreservation,hasPreservation,effectiveEnhancement,enhancementPreviews,normalizeEnhancementPreview,occupiedSlot,hideOffhand,offhandOccupied,rememberOffhand} from '../ui/state/native-project.js';
const setup=()=>{
 const w=newWorkspace(),d=structuredClone(current(w).draft);
 d.skills=[{id:'900',level:2}];d.attackSkill='901';d.attackLevel=5;
 const response={id:'1',name:'test.json',draft:d,requiresReview:true,
  preservedSlotEnchants:[{slot:41,socket:2,itemId:'123'}],
  dormantAttachments:[{slot:4,socket:3,itemId:'18446744073709551615',sourceName:'test',reason:'no_host'}],
  preservedEmptySlotMetadata:[{slot:4,refine:12,grade:2}],
  confirmedLegacyAttachments:[{slot:4,socket:2,hostId:'123',itemId:'99',ledgerId:'M010',programStatus:'pending',requiresReview:true}],
  migrationCorrections:[{field:'equip',from:'left',to:'right',reason:'valid side'}]};
 return {w,response};
};
test('tab displays host basename including extension, without changing the project title or duplicate',()=>{
 const {w,response}=setup(),p=current(w);
 setNativeSnapshot(p,{...response,name:'角色',fileName:'角色.json'});
 assert.equal(projectTabName(p),'角色.json');assert.equal(p.name,'角色');
 setNativeSnapshot(p,{...response,name:'角色',fileName:'角色.PNG'});
 assert.equal(projectTabName(p),'角色.PNG');assert.equal(p.name,'角色');
 setNativeSnapshot(p,{...response,name:'角色 copy',fileName:null});
 assert.equal(projectTabName(p),'角色 copy');
});
test('preserved rows are read-only metadata distinct from active equipment and phase status',()=>{
 const {w,response}=setup(),p=addOpenedProject(w,response.draft,response.name,response.id);
 setNativeSnapshot(p,response);
 assert.equal(hasPreservation(p),true);
 assert.equal(p.nativeMetadata.requiresReview,true);
 assert.equal(slotPreservation(p,4).dormant[0].itemId,'18446744073709551615');
 assert.equal(slotPreservation(p,4).empty[0].refine,12);
 assert.equal(slotPreservation(p,41).hostless.length,1);
 assert.deepEqual(p.draft.equipment,{});
 assert.equal(p.draft.dormantAttachments,undefined);
 assert.equal(p.draft.confirmedLegacyAttachments,undefined);
 assert.equal(slotPreservation(p,4).confirmed[0].ledgerId,'M010');
 assert.equal(p.draft.migrationCorrections,undefined);
 response.dormantAttachments[0].itemId='7';
 assert.equal(slotPreservation(p,4).dormant[0].itemId,'18446744073709551615');
});
test('snapshot state tracks edits, undo, canonical save, learned skill vs attack choice',()=>{
 const {w,response}=setup(),p=current(w);setNativeSnapshot(p,response);
 assert.equal(snapshotMatches(p),true);
 applyEdit(p,d=>{d.attackSkill='902';d.attackLevel=10;});
 assert.equal(snapshotMatches(p),false);
 assert.deepEqual(p.draft.skills,[{id:'900',level:2}]);
 undo(p);assert.equal(snapshotMatches(p),true);
 const canonical={...response,id:'2',draft:{...response.draft,attackSkill:'901',attackLevel:3}};
 setNativeSnapshot(p,canonical);
 assert.equal(p.nativeId,'2');assert.equal(p.draft.attackLevel,3);
 assert.deepEqual(p.draft.skills,[{id:'900',level:2}]);
 const unsaved=structuredClone(p.draft);unsaved.stats.STR=10;
 setNativeSnapshot(p,{...canonical,id:'3'},{draft:unsaved});
 assert.equal(snapshotMatches(p),false);assert.equal(p.draft.stats.STR,10);
 const duplicate=addOpenedProject(w,p.draft,'copy.json','4');
 setNativeSnapshot(duplicate,{...canonical,id:'4'},{draft:p.draft});
 assert.notEqual(duplicate.nativeMetadata,p.nativeMetadata);
 assert.deepEqual(duplicate.nativeMetadata,p.nativeMetadata);
});
test('ordinary dormant and unresolved review are not conflated; canonical saved results retain subsequent draft',()=>{
 const {w,response}=setup(),p=current(w);
 const snapshot={...response,requiresReview:false};setNativeSnapshot(p,snapshot);
 assert.equal(hasPreservation(p),true);assert.equal(p.nativeMetadata.requiresReview,false);
 applyEdit(p,d=>d.stats.INT=10);
 setNativeSnapshot(p,{...snapshot,id:'2'},{keepDraft:true});
 assert.equal(p.draft.stats.INT,10);assert.equal(snapshotMatches(p),false);
 assert.equal(projectMetadata({}).requiresReview,false);
});

test('item replacement retains requested refine/grade; effective values remain separate until native validation',()=>{
 const {w,response}=setup(),p=current(w);
 replaceEquipmentItem(response.draft,4,'123');
 response.draft.equipment[4].refine=12;
 response.draft.equipment[4].grade=4;
 const effective={slot:4,itemId:'123',requestedRefine:12,requestedGrade:4,effectiveRefine:0,effectiveGrade:0};
 setNativeSnapshot(p,{...response,effectiveEnhancements:[effective]});
 assert.deepEqual(effectiveEnhancement(p,4),{pending:false,requestedRefine:12,requestedGrade:4,effectiveRefine:0,effectiveGrade:0,occupiesOffhand:false});
 applyEdit(p,d=>replaceEquipmentItem(d,4,'456'));
 assert.equal(p.draft.equipment[4].itemId,'456');
 assert.equal(p.draft.equipment[4].refine,12);assert.equal(p.draft.equipment[4].grade,4);
 assert.deepEqual(effectiveEnhancement(p,4),{pending:true});
 undo(p);
 assert.equal(effectiveEnhancement(p,4).effectiveRefine,0);
 applyEdit(p,d=>d.equipment[4].grade=2);
 assert.deepEqual(effectiveEnhancement(p,4),{pending:true});
 assert.equal(p.draft.equipment[4].grade,2);
});

test('level-2 → level-1 → level-2 selection retains +12/A and refreshes native preview, with no stale substitution',async()=>{
 const {w,response}=setup(),p=current(w),cache=enhancementPreviews(),pending=[];
 setNativeSnapshot(p,response);
 const invoke=request=>new Promise(resolve=>pending.push({request,resolve}));
 const choose=id=>{applyEdit(p,d=>replaceEquipmentItem(d,6,id));return cache.get(p,6,invoke);};
 applyEdit(p,d=>{replaceEquipmentItem(d,6,'200');d.equipment[6].refine=12;d.equipment[6].grade=4;});
 const first=cache.get(p,6,invoke);await Promise.resolve();
 const second=choose('100');await Promise.resolve();
 const third=choose('201');await Promise.resolve();
 const result=(entry,grade)=>({...entry.request,requestedRefine:12,requestedGrade:4,effectiveRefine:12,effectiveGrade:grade});
 pending[1].resolve(result(pending[1],0));
 assert.equal((await second).effectiveGrade,0);
 pending[2].resolve(result(pending[2],4));
 assert.equal((await third).effectiveGrade,4);
 pending[0].resolve(result(pending[0],4));
 await first;
 assert.equal(cache.get(p,6,invoke),third);
 assert.equal(p.draft.equipment[6].refine,12);assert.equal(p.draft.equipment[6].grade,4);
 assert.equal(p.draft.equipment[6].itemId,'201');
 assert.throws(()=>normalizeEnhancementPreview(pending[2].request,result(pending[1],0)));
});

test('secondary occupied slot does not create a duplicate equipment item and releases on host replacement',()=>{
 const {w,response}=setup(),p=current(w);
 replaceEquipmentItem(response.draft,41,'430001');
 const occupied={slot:42,hostSlot:41,hostId:'430001',sourceName:'legacy costume',requestedRefine:0,requestedGrade:0};
 setNativeSnapshot(p,{...response,occupiedSlots:[occupied]});
 assert.deepEqual(occupiedSlot(p,42),occupied);
 assert.equal(p.draft.equipment[42],undefined);
 applyEdit(p,d=>replaceEquipmentItem(d,41,'200'));
 assert.equal(occupiedSlot(p,42),null);
 assert.equal(p.nativeMetadata.occupiedSlots.length,1);
 undo(p);
 assert.deepEqual(occupiedSlot(p,42),occupied);
});

test('live native occupancy updates without waiting for Save and stale native snapshots cannot lock a released slot',async()=>{
 const {w,response}=setup(),p=current(w),cache=enhancementPreviews();
 replaceEquipmentItem(response.draft,41,'430001');
 setNativeSnapshot(p,response);
 const preview=occupiedSlots=>request=>({...request,requestedRefine:request.refine,requestedGrade:request.grade,effectiveRefine:request.refine,effectiveGrade:request.grade,occupiedSlots});
 await cache.get(p,41,preview([42,43]));
 assert.equal(occupiedSlot(p,42,cache).hostId,'430001');
 assert.equal(occupiedSlot(p,43,cache).hostSlot,41);
 applyEdit(p,d=>replaceEquipmentItem(d,41,'200'));
 assert.equal(occupiedSlot(p,42,cache),null);
 await cache.get(p,41,preview([]));
 assert.equal(occupiedSlot(p,43,cache),null);
});


test('only exact native two-handed metadata hides empty offhand and imported conflicts remain visible',async()=>{
 const {response,w}=setup(),p=current(w),cache=enhancementPreviews();
 replaceEquipmentItem(p.draft,4,'100');
 rememberOffhand(p,true);
 assert.equal(hideOffhand(p,cache),true);
 p.draft.force=true;assert.equal(hideOffhand(p,cache),false);
 p.draft.force=false;p.draft.jobId++;assert.equal(hideOffhand(p,cache),false);p.draft.jobId--;
 p.draft.baseLevel++;assert.equal(hideOffhand(p,cache),false);p.draft.baseLevel--;
 replaceEquipmentItem(p.draft,3,'900');
 assert.equal(offhandOccupied(p,cache),true);assert.equal(hideOffhand(p,cache),false);
 replaceEquipmentItem(p.draft,3,null);assert.equal(hideOffhand(p,cache),true);
 replaceEquipmentItem(p.draft,4,'101');assert.equal(hideOffhand(p,cache),false);
 await cache.get(p,4,request=>({...request,effectiveRefine:request.refine,effectiveGrade:request.grade,requestedRefine:request.refine,requestedGrade:request.grade,occupiesOffhand:true}));
 assert.equal(hideOffhand(p,cache),true);
 replaceEquipmentItem(p.draft,4,'102');assert.equal(hideOffhand(p,cache),false);
});
