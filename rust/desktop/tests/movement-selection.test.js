import test from 'node:test';
import assert from 'node:assert/strict';
import {movementCancelsBuff as cancels,movementBuffRows as choices,movementBuffSelected,applyMovementBuff as applyMovement,applyLinkedBuffSelection as applyLinked,movementLinkedSelection as linked} from '../ui/state/movement-selection.js';
import {readFileSync} from 'node:fs';
// Core test asserts this exact transport fixture against serialized policy.
const policy=JSON.parse(readFileSync(new URL('./fixtures/movement-selection-policy.json',import.meta.url)));

const movementBuffRows=rows=>choices(rows,policy);
const movementCancelsBuff=(draft,row)=>cancels(draft,row,policy);
const movementLinkedSelection=(draft,row)=>linked(draft,row,policy);
const applyMovementBuff=(...args)=>applyMovement(...args,policy);
const applyLinkedBuffSelection=(...args)=>applyLinked(...args,policy);

const gene={id:'custom:gene',skillIds:[2478],category:'skill'};
const mado={id:'custom:mado',skillIds:[2255],category:'skill'};
const jelly={id:'custom:jelly',skillIds:[],category:'food',exclusiveGroups:['haste_potion'],movement:{kind:'consumable',itemId:12710,aliases:[23636]}};
const potion={id:'custom:potion',skillIds:[],category:'food',exclusiveGroups:['haste_potion'],movement:{kind:'consumable',itemId:12016,aliases:[]}};
const horse={id:'custom:horse',skillIds:[],category:'food',exclusiveGroups:['hasty_horse'],movement:{kind:'consumable',itemId:662,aliases:[12262]}};
const rows=[gene,mado,jelly,potion,horse],byId=new Map(rows.map(r=>[r.id,r]));
const make=()=>({selectedBuffs:[],dynamicSkills:[],combatSettings:{movement:{}}});
const row=(key,value)=>movementBuffRows(rows).find(r=>r.key===key&&r.value===value);
test('movement choices use existing skill identity and never duplicate normal buffs',()=>{
 const choices=movementBuffRows(rows);
 assert.ok(!choices.some(r=>r.key==='cart_boost'&&r.value==='genetic'));
 assert.ok(!choices.some(r=>r.key==='mount'&&r.value==='mado'));
 assert.ok(!choices.some(r=>r.key==='consumable_ids')); // Consumables now use normal common Buff rows.
 const d=make();
 applyLinkedBuffSelection(d,gene,true,byId,rows);
 assert.deepEqual(d.selectedBuffs,[gene.id]);
 assert.equal(d.combatSettings.movement.cart,true);
 assert.equal(movementBuffSelected(d,row('cart',true),rows),true);
 applyMovementBuff(d,row('cart',true),false,rows,byId);
 assert.deepEqual(d.selectedBuffs,[]);
 assert.equal(d.combatSettings.movement.cart,false);
});
test('one mount state and legacy movement-only selection do not double-count effects',()=>{
 const d=make();d.combatSettings.movement.cart_boost='genetic';
 assert.equal(movementLinkedSelection(d,gene),true);
 assert.deepEqual(d.selectedBuffs,[]); // read old state without adding damage buff
 applyLinkedBuffSelection(d,gene,false,byId,rows);
 assert.equal(d.combatSettings.movement.cart_boost,'none');
 applyMovementBuff(d,row('mount','mado_acceleration'),true,rows,byId);
 assert.deepEqual(d.selectedBuffs,[mado.id]);
 assert.equal(d.combatSettings.movement.mount,'mado_acceleration');
 applyMovementBuff(d,row('mount','wolf'),true,rows,byId);
 assert.equal(d.combatSettings.movement.mount,'wolf');
 assert.deepEqual(d.selectedBuffs,[]);
});
test('equipment movement is never a manually invented buff',()=>{
 const choices=movementBuffRows(rows);
 assert.ok(!choices.some(x=>x.key==='other_speed_buff'));
 assert.ok(choices.every(x=>['cart','cart_boost','mount','wind_walk','wind_elemental','debuff','posture'].includes(x.key)));
});

test('left status panel is read-only; no dropdown or movement inputs',async()=>{
 const {movementStatusView}=await import('../ui/views/movement-status.js');
 const element=(tag,attrs={},children=[])=>({tag,attrs,children});
 const node=movementStatusView({element,t:k=>k});
 const controls=[];
 function walk(n){if(n.attrs?.['data-movement-input'])controls.push(n.attrs['data-movement-input']);for(const child of n.children??[])walk(child);}
 walk(node);
 assert.deepEqual(controls,[]);
 assert.equal(node.tag,'div');
 assert.equal(node.children[1].tag,'output');
});

test('common Buff consumables clear legacy state, share exclusivity, and keep other groups',()=>{
 const d=make();d.combatSettings.movement.jelly=true;
 assert.equal(movementLinkedSelection(d,jelly),true);
 applyLinkedBuffSelection(d,potion,true,byId,rows);
 assert.equal(d.combatSettings.movement.jelly,false);
 assert.deepEqual(d.combatSettings.movement.consumable_ids,[]);
 assert.deepEqual(d.selectedBuffs,[potion.id]);
 assert.equal(movementLinkedSelection(d,jelly),false);
 applyLinkedBuffSelection(d,horse,true,byId,rows);
 assert.deepEqual(d.selectedBuffs,[potion.id,horse.id]);
 applyLinkedBuffSelection(d,jelly,true,byId,rows);
 assert.deepEqual(d.selectedBuffs,[horse.id,jelly.id]);
 applyLinkedBuffSelection(d,jelly,false,byId,rows);
 assert.deepEqual(d.selectedBuffs,[horse.id]);
});

test('posture checkboxes are mutually exclusive with real Cloaking Exceed buff',()=>{
 const cloak={id:'custom:cloak',skillIds:[2033],category:'skill'};
 const all=[...rows,cloak],allById=new Map(all.map(r=>[r.id,r]));
 const choice=value=>movementBuffRows(all).find(r=>r.key==='posture'&&r.value===value);
 assert.ok(!choice('cloaking_exceed'));
 const d=make();
 d.combatSettings.movement.posture='cloaking_exceed';
 assert.equal(movementLinkedSelection(d,cloak),true); // Legacy posture state remains visible.
 applyMovementBuff(d,choice('hiding'),true,all,allById);
 assert.equal(d.combatSettings.movement.posture,'hiding');
 applyMovementBuff(d,choice('cloaking_wall'),true,all,allById);
 assert.equal(movementBuffSelected(d,choice('hiding'),all),false);
 applyMovementBuff(d,choice('cloaking_wall'),false,all,allById);
 assert.equal(d.combatSettings.movement.posture,'normal');
 applyLinkedBuffSelection(d,cloak,true,allById,all);
 assert.deepEqual(d.selectedBuffs,[cloak.id]);
 applyMovementBuff(d,choice('camouflage'),true,all,allById);
 assert.deepEqual(d.selectedBuffs,[]);
 assert.equal(d.combatSettings.movement.posture,'camouflage');
 applyLinkedBuffSelection(d,cloak,true,allById,all);
 assert.equal(d.combatSettings.movement.posture,'normal');
 assert.deepEqual(d.selectedBuffs,[cloak.id]);
 const fallback=row('posture','cloaking_exceed');
 assert.ok(fallback);
 const old=make();
 applyMovementBuff(old,fallback,true,rows,byId);
 assert.equal(old.combatSettings.movement.posture,'cloaking_exceed');
 applyMovementBuff(old,fallback,false,rows,byId);
 assert.equal(old.combatSettings.movement.posture,'normal');
 assert.deepEqual(old.selectedBuffs,[]);
});

test('quagmire clears active temporary Increase Agility, never equipped items',()=>{
 const agi={id:'custom:agi',skillIds:[29],category:'skill'};
 const dynamic={id:'29',skillIds:[29],dynamic:true,category:'skill'};
 const all=[...rows,agi,dynamic],byId=new Map(all.filter(r=>!r.dynamic).map(r=>[r.id,r]));
 const d=make();
 d.selectedBuffs=[agi.id,horse.id];d.dynamicSkills=[29];
 d.equipment={6:{itemId:'2410'}};
 const quagmire=movementBuffRows(all).find(r=>r.key==='debuff'&&r.value==='quagmire');
 applyMovementBuff(d,quagmire,true,all,byId);
 assert.deepEqual(d.selectedBuffs,[horse.id]);assert.deepEqual(d.dynamicSkills,[]);
 assert.equal(d.equipment[6].itemId,'2410');
 assert.ok(movementCancelsBuff(d,agi));
 assert.ok(!movementCancelsBuff(d,horse));
 applyMovementBuff(d,quagmire,false,all,byId);
 assert.deepEqual(d.selectedBuffs,[horse.id]);assert.ok(!movementCancelsBuff(d,agi));
 // Contradictory older project is cleared rather than resurrected when leaving the mud.
 d.selectedBuffs.push(agi.id);d.combatSettings.movement.debuff='quagmire';
 applyMovementBuff(d,quagmire,false,all,byId);
 assert.deepEqual(d.selectedBuffs,[horse.id]);
});

test('buff report level is taken only from the evaluated Core row',async()=>{
 const {buffLevelLabel}=await import('../ui/state/buff-selection.js');
 assert.equal(buffLevelLabel('手推車加速',{levelPolicy:{max_level:5},resolvedLevel:3}),'手推車加速 Lv.3');
 assert.equal(buffLevelLabel('手推車加速',{levelPolicy:{max_level:5}}),'手推車加速');
 assert.equal(buffLevelLabel('能量外套',{levelPolicy:{max_level:1},resolvedLevel:1}),'能量外套');
});

test('buff automatic level label is stable while selecting and clearing overrides',async()=>{
 const {buffLevelControlState}=await import('../ui/state/buff-selection.js');
 const policy={max_level:5,preset_level:5},row={levelPolicy:policy,automaticLevel:3,resolvedLevel:3};
 const auto=buffLevelControlState(row,null,false);
 const manual=buffLevelControlState({...row,resolvedLevel:1},1,false);
 const back=buffLevelControlState({...row,resolvedLevel:1},null,false);
 assert.equal(auto.options[0].text,'自動 (Lv.3)');
 assert.deepEqual(manual.options,auto.options);
 assert.equal(manual.key,auto.key);
 assert.equal(manual.value,'1');
 assert.deepEqual(back,auto); // pending projection still contains the old manual result
 assert.equal(buffLevelControlState({...row,automaticLevel:4},1,true).options[0].text,'Auto (Lv.4)');
 assert.equal(buffLevelControlState({levelPolicy:policy},null,false).options[0].text,'自動 (Lv.5)');
});
