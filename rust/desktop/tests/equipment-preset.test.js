import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,current,addProject,applyEdit,undo,emptyEquipment} from '../ui/state/workspace.js';
import {normalizeEquipmentProjection,equipmentBaseline,applyEquipmentPreset} from '../ui/state/equipment-preset.js';
import {createEquipmentTransport,unavailableEquipmentTransport} from '../ui/adapters/equipment-preset.js';
import {openEquipmentPreset} from '../ui/views/equipment-preset.js';

const sample='{"equip":"黯淡冰晶法杖 [1]","cards":["可波卡片","雪花魔力(魔法等級) 5Lv","雪花魔力(幻影靈魂魔法)","雪花魔力(毀滅彗星)"],"note":"","refine":"14","grade":"A"}';
const projection={slot:4,itemId:'550089',refine:14,grade:4,cards:['300455',null,null,null],enchants:[null,'311458','311294','311224'],note:'備註\nsecond line'};
test('equipment preset import replaces exactly one slot, preserves positions, notes and undo',()=>{
  const workspace=newWorkspace(),p=current(workspace);
  applyEdit(p,d=>{d.stats.STR=120;d.equipment[4]={...emptyEquipment(),itemId:'123'};d.equipment[10]={...emptyEquipment(),itemId:'456'};});
  addProject(workspace,true);
  const baseline=equipmentBaseline(p,4),unrelated=structuredClone(p.draft.equipment[10]);
  assert.ok(applyEquipmentPreset(p,4,projection,baseline));
  assert.deepEqual(p.draft.equipment[4],normalizeEquipmentProjection(4,projection));
  assert.deepEqual(p.draft.equipment[10],unrelated);assert.equal(p.draft.stats.STR,120);
  assert.equal(current(workspace).draft.equipment[4].itemId,'123');
  assert.equal(undo(p),true);assert.equal(p.draft.equipment[4].itemId,'123');
});
test('invalid projection or changed destination cannot partially update draft or history',()=>{
  const p=current(newWorkspace()),before=structuredClone(p);
  for(const raw of [{...projection,slot:10},{...projection,itemId:550089},{...projection,itemId:'custom:'+('0'.repeat(32))},{...projection,cards:['1'],enchants:['2']},{...projection,grade:5},{...projection,refine:null},{...projection,cards:Array(5).fill(null)},{...projection,note:null}]){
    assert.throws(()=>applyEquipmentPreset(p,4,raw,equipmentBaseline(p,4)));
    assert.deepEqual(p,before);
  }
  assert.ok(applyEquipmentPreset(p,4,projection,equipmentBaseline(p,4)));
  assert.throws(()=>applyEquipmentPreset(p,4,{...projection,note:'other'},equipmentBaseline(before,4)));
  assert.equal(p.draft.equipment[4].note,projection.note);
  const exact=normalizeEquipmentProjection(4,{...projection,itemId:'18446744073709551615',cards:['5'],enchants:[null,'7']});
  assert.equal(exact.itemId,'18446744073709551615');assert.deepEqual(exact.enchants,[null,'7',null,null]);
});
test('transport forwards raw JSON and validated stable strings without JS file parsing',async()=>{
  const calls=[],adapter=createEquipmentTransport({
    decode:request=>{calls.push(request);return projection;},
    encode:request=>{calls.push(request);return '{"validated":"rust encoder output"}';}
  });
  const decoded=await adapter.decode(4,sample);assert.deepEqual(decoded,projection);
  assert.equal(await adapter.encode(4,decoded),'{"validated":"rust encoder output"}');
  assert.deepEqual(calls,[{slot:4,text:sample},{slot:4,piece:normalizeEquipmentProjection(4,projection)}]);
  assert.equal(unavailableEquipmentTransport.available,false);
  const bad=createEquipmentTransport({decode:()=>({...projection,slot:3}),encode:()=>''});
  await assert.rejects(bad.decode(4,sample));await assert.rejects(bad.encode(4,projection));
});
test('dialog requires explicit confirmation, blocks a stale target and downloads encoded text only',async()=>{
  const savedDocument=globalThis.document;
  const node=(tag,props={},children=[])=>({tag,...props,children:[...children],
    append(...items){this.children.push(...items);},addEventListener(){},showModal(){},close(){this.closed=true;},remove(){}});
  globalThis.document={body:node('body')};
  const button=(text,onclick,disabled)=>node('button',{text,onclick,disabled});
  const find=(n,predicate)=>[...(predicate(n)?[n]:[]),...(n.children??[]).flatMap(child=>find(child,predicate))];
  const p=current(newWorkspace()),saved=[];
  const adapter=createEquipmentTransport({decode:()=>projection,encode:()=>'{ "native": true }'});
  let active=true,changed=0;
  const props={project:p,slot:4,element:node,t:key=>key,button,adapter,isActive:()=>active,onChanged:()=>changed++,saveText:(text,slot)=>saved.push({text,slot})};
  try{
    const pending=openEquipmentPreset('import',{...props,adapter:unavailableEquipmentTransport});
    assert.ok(find(pending,x=>x.type==='file')[0].disabled);
    const dialog=openEquipmentPreset('import',props);
    const pick=find(dialog,x=>x.type==='file')[0],apply=find(dialog,x=>x.text==='preset.apply')[0];
    assert.ok(apply.disabled);await pick.onchange({target:{files:[{arrayBuffer:async()=>new Uint8Array([0xff]).buffer}]}});
    assert.ok(apply.disabled);assert.equal(p.draft.equipment[4],undefined);await pick.onchange({target:{files:[{arrayBuffer:async()=>new TextEncoder().encode(sample).buffer}]}});
    assert.equal(p.draft.equipment[4],undefined);assert.equal(apply.disabled,false);
    active=false;apply.onclick();assert.equal(p.draft.equipment[4],undefined);
    active=true;apply.onclick();assert.equal(p.draft.equipment[4].itemId,'550089');assert.equal(changed,1);
    const exp=openEquipmentPreset('export',props);
    await find(exp,x=>x.text==='preset.download')[0].onclick();
    assert.deepEqual(saved,[{text:'{ "native": true }',slot:4}]);
  }finally{globalThis.document=savedDocument;}
});

test('native preset transport retains requested enhancement values independent of effective preview',async()=>{
 const p=current(newWorkspace());
 const raw={slot:6,itemId:'470129',refine:12,grade:4,cards:[null,null,null,null],enchants:[null,null,null,null],note:''};
 const calls=[];
 const adapter=createEquipmentTransport({
   open:async()=>raw,
   save:async(slot,piece,player)=>{calls.push({slot,piece,player});return true;}
 });
 const imported=await adapter.open(6,{jobId:4252,baseLevel:260});
 assert.ok(applyEquipmentPreset(p,6,imported,equipmentBaseline(p,6)));
 assert.equal(p.draft.equipment[6].refine,12);assert.equal(p.draft.equipment[6].grade,4);
 assert.equal(await adapter.save(6,p.draft.equipment[6],{jobId:4252,baseLevel:260}),true);
 assert.equal(calls[0].piece.refine,12);assert.equal(calls[0].piece.grade,4);
 assert.equal(calls[0].piece.effectiveGrade,undefined);
});

test('native two-handed preset removes offhand in one undoable edit',()=>{
 const p=current(newWorkspace());p.draft.equipment[3]={itemId:'900',refine:9,grade:0,cards:[null,null,null,null],enchants:[null,null,null,null],note:'shield'};
 const preset={slot:4,itemId:'501',refine:0,grade:0,cards:[],enchants:[],note:'',occupiesOffhand:true};
 assert.ok(applyEquipmentPreset(p,4,preset,equipmentBaseline(p,4)));
 assert.equal(p.draft.equipment[3].itemId,null);assert.equal(p.offhandPreview.occupiesOffhand,true);
 assert.equal(p.past.length,1);
});
