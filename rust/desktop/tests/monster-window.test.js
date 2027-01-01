import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createNativeHost} from '../ui/adapters/native-host.js';
import {monsterScope,monsterScopeMatches,applyMonsterWindowPatch,savedMonster,manualTarget,validManualTarget,partialManualTarget,lookupTargetDraft,lookupTargetSubmission} from '../ui/state/monster-window.js';
test('independent monster window binds to exact project/session and original target only',()=>{
 const p={id:1,nativeId:'session',draft:{targetId:'21064',combatSettings:{def:100},stats:{STR:10}}};
 const s=monsterScope(p,'defense');
 assert.ok(monsterScopeMatches(p,s));
 assert.ok(monsterScopeMatches({...p,draft:{...p.draft,stats:{STR:20}}},s));
 assert.ok(!monsterScopeMatches({...p,id:2},s));
 assert.ok(!monsterScopeMatches({...p,nativeId:'other'},s));
 assert.ok(!monsterScopeMatches({...p,draft:{...p.draft,combatSettings:{def:200}}},s));
 assert.equal(savedMonster(p.draft),null);
 const draft=structuredClone(p.draft);
 const monster={monster_id:1234,name:'test',level:100,size_id:2,element_id:3,element_lv:4,race_id:5,class_id:1,def_before:10,def_after:20,mdef_before:30,mdef_after:40,res:50,mres:60,monster_LUK:70,monster_f_atk:80,monster_c_atk:90,monster_f_matk:100,monster_c_matk:110};
 applyMonsterWindowPatch(draft,{monster});
 assert.equal(draft.targetId,'1234');assert.equal(draft.combatSettings.def,20);assert.equal(draft.combatSettings.monster_luk,7);assert.equal(savedMonster(draft).name,'test');
 applyMonsterWindowPatch(draft,{monster:null});assert.equal(draft.targetId,null);assert.deepEqual(draft.stats,p.draft.stats);
});
test('damage/defense entrypoint opens native monster window and cannot redirect middle search',async()=>{
 const damageController=await readFile(new URL('../ui/controllers/damage-controller.js',import.meta.url),'utf8');
 assert.match(damageController,/monsterWindow\?\.open\(monsterScope\(project,key==='defense'\?'defense':'damage',mode\)\)/);
 assert.match(damageController,/enemyBar,summary,details/);
 assert.match(damageController,/controls.push\(enemyBar,/);
 assert.doesNotMatch(damageController,/targetControls\(/);
 assert.doesNotMatch(damageController,/focusSearch\(selectedSlot\?\?10,'monster'\)/);
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
 await host.monsterWindow.lookup(1,'1234',false);
 await host.monsterWindow.submit(1,'1234');
 await host.monsterWindow.drops(1,'1234');
 assert.deepEqual(calls,[{name:'monster_window_lookup',args:{token:1,id:'1234',fresh:false,locale:'zh-TW'}},{name:'monster_window_submit',args:{token:1,id:'1234'}},{name:'monster_window_drops',args:{token:1,id:'1234',fresh:false}}]);
});

test('RagnaPlace unknown attack bounds persist without fabricating zero or rejecting usable target',()=>{
 const draft={combatSettings:{},targetId:null};
 const monster={monster_id:21981,name:'終極拉斯甘德',level:215,size_id:2,element_id:5,element_lv:4,race_id:1,class_id:1,def_before:161,def_after:527,mdef_before:86,mdef_after:286,res:424,mres:321,monster_LUK:1070,monster_f_atk:327,monster_c_atk:null,monster_f_matk:327,monster_c_matk:null,monster_base_atk:20380,monster_base_matk:7313};
 applyMonsterWindowPatch(draft,{monster});
 assert.equal(draft.targetId,'21981');
 assert.equal(draft.combatSettings.class,1);
 assert.equal(savedMonster(draft).monster_c_atk,null);
 assert.equal(savedMonster(draft).monster_c_matk,null);
 assert.equal(savedMonster(draft).monster_base_atk,20380);
 assert.equal(savedMonster(draft).monster_base_matk,7313);
});

test('manual target editor uses a single scoped patch and preserves official snapshot and unrelated combat inputs',async()=>{
 const monster={monster_id:1234,name:'test',level:100,size_id:2,element_id:3,element_lv:4,race_id:5,class_id:1,def_before:10,def_after:20,mdef_before:30,mdef_after:40,res:50,mres:60,monster_LUK:75,monster_f_atk:80,monster_c_atk:90,monster_f_matk:100,monster_c_matk:110};
 const p={id:1,draft:{targetId:null,combatSettings:{attack_element:7,monster_attack_element:4,damage_multiplier_percent:10,special:{lex_aeterna:true}}}};
 applyMonsterWindowPatch(p.draft,{monster});
 const scope=monsterScope(p,'defense','edit');
 assert.equal(scope.mode,'edit');assert.equal(scope.manual.monster_luk,7.5);
 assert.equal(scope.manual.def,20);assert.equal(scope.manual.monster_attack_element,4);
 const manual={...scope.manual,def:123,mdef:456,monster_attack_element:2};
 assert.ok(validManualTarget(manual));
 assert.ok(!validManualTarget({...manual,def:-1}));
 assert.ok(!validManualTarget({...manual,element_lv:5}));
 assert.ok(!validManualTarget({...manual,mdef:1.5}));
 assert.ok(!validManualTarget({...manual,monster_luk:NaN}));
 assert.ok(!validManualTarget({...manual,attack_element:0}));
 const previous=structuredClone(p.draft.combatSettings.monster);
 assert.throws(()=>applyMonsterWindowPatch(p.draft,{monster:null,manual:{...manual,def:-1}}));
 assert.ok(monsterScopeMatches(p,scope));
 applyMonsterWindowPatch(p.draft,{monster:null,manual});
 assert.equal(p.draft.targetId,'1234');assert.deepEqual(p.draft.combatSettings.monster,previous);
 assert.equal(p.draft.combatSettings.def,123);assert.equal(p.draft.combatSettings.mdef,456);
 assert.equal(p.draft.combatSettings.attack_element,7);assert.equal(p.draft.combatSettings.monster_attack_element,2);
 assert.equal(p.draft.combatSettings.damage_multiplier_percent,10);assert.ok(p.draft.combatSettings.special.lex_aeterna);
 assert.ok(!monsterScopeMatches(p,scope));
 const newScope=monsterScope(p,'damage','edit');
 p.draft.combatSettings.monster_attack_element=1;assert.ok(!monsterScopeMatches(p,newScope));
 const replacement={...monster,monster_id:4321,name:'other'};
 applyMonsterWindowPatch(p.draft,{monster:replacement,manual:{...manual,def:999}});
 assert.equal(p.draft.targetId,'4321');assert.equal(p.draft.combatSettings.monster.def_after,20);assert.equal(p.draft.combatSettings.def,999);
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
 await host.monsterWindow.submit(2,null,manual);
 assert.deepEqual(calls,[{name:'monster_window_submit',args:{token:2,id:null,manual}}]);
 assert.ok(validManualTarget(manualTarget({})));
});

test('partial API data remains visible and manual editing never assigns a previous monster identity',()=>{
 const values=partialManualTarget({monster_id:22371,name:'被侵蝕的坦',size_id:1,element_id:0,def_after:123},4);
 assert.equal(values.size,1);assert.equal(values.element,0);assert.equal(values.def,123);
 assert.equal(values.defc,null);assert.equal(values.class,null);assert.equal(values.monster_luk,null);
 assert.ok(!validManualTarget(values));
 const draft={targetId:'1002',combatSettings:{monster:{monster_id:1002},special:{lex_aeterna:true}}};
 applyMonsterWindowPatch(draft,{monster:null,detach:true,manual:{...manualTarget(),size:1,element:0,def:123}});
 assert.equal(draft.targetId,null);assert.equal(draft.combatSettings.monster,undefined);
 assert.equal(draft.combatSettings.def,123);assert.equal(draft.combatSettings.special.lex_aeterna,true);
});

test('inline lookup edits preserve verified source and only submit complete manual values',()=>{
 const partial={monster_id:22371,name:'被侵蝕的坦',size_id:1,element_id:0,luk:11};
 const draft=lookupTargetDraft({partial},4);
 assert.equal(draft.values.monster_luk,11);
 assert.equal(draft.values.class,null);
 assert.equal(lookupTargetSubmission(draft),null);
 Object.assign(draft.values,manualTarget(),{size:1,element:0,def:123,monster_attack_element:4});
 const request=lookupTargetSubmission(draft);
 assert.equal(request.id,null);assert.equal(request.detach,true);assert.equal(request.manual.def,123);
 assert.equal(partial.def_after,undefined);
 const full={monster_id:123,name:'official',size_id:1,element_id:0,element_lv:1,race_id:0,class_id:0,def_before:1,def_after:2,mdef_before:3,mdef_after:4,mres:5,res:6,monster_LUK:70};
 const complete=lookupTargetDraft({monster:full},4);
 assert.deepEqual(lookupTargetSubmission(complete),{id:'123',manual:null,detach:false});
 complete.values.def=99;
 assert.equal(lookupTargetSubmission(complete).manual.def,99);
 assert.equal(lookupTargetSubmission(complete).id,'123');
 assert.equal(full.def_after,2);
 complete.values.def=NaN;
 assert.equal(lookupTargetSubmission(complete),null);
});

test('optional enemy evidence and profession Buff conditions have independent scopes',()=>{
 const p={id:1,draft:{targetId:null,combatSettings:{monster_luk:13,target_conditions:['below_half_hp','frost']}}};
 const manual=manualTarget(p.draft.combatSettings);
 assert.equal(manual.enemy_luck,undefined);
 assert.equal(manual.target_conditions,undefined);
 assert.ok(validManualTarget(manual));
 const scope=monsterScope(p,'damage','edit');
 p.draft.combatSettings.target_conditions=['frost','crimson_marker'];
 assert.ok(monsterScopeMatches(p,scope));
 const edit={...manual,enemy_flee:210,enemy_luck:0,enemy_required_cri:120};
 assert.ok(validManualTarget(edit));
 assert.ok(!validManualTarget({...edit,enemy_required_cri:99}));
 assert.ok(!validManualTarget({...edit,target_conditions:['frost']}));
 applyMonsterWindowPatch(p.draft,{manual:edit,monster:null,detach:false});
 assert.equal(p.draft.combatSettings.enemy_luck,0);
 assert.equal(p.draft.combatSettings.enemy_flee,210);
 assert.deepEqual(p.draft.combatSettings.target_conditions,['frost','crimson_marker']);
 applyMonsterWindowPatch(p.draft,{monster:null});
 assert.equal(p.draft.combatSettings.enemy_flee,undefined);
 assert.deepEqual(p.draft.combatSettings.target_conditions,['frost','crimson_marker']);
});

test('monster name, search, preset and location requests follow the current display locale',async()=>{
 const calls=[];
 const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
 const previous=Object.getOwnPropertyDescriptor(globalThis,'localStorage');
 let locale='en-US';
 Object.defineProperty(globalThis,'localStorage',{configurable:true,value:{getItem:()=>locale}});
 try{
  for(const language of ['zh-TW','en-US']){
   locale=language;
   await host.monsterNames(['21981']);
   await host.monsterWindow.search(1,'拉斯甘德');
   await host.monsterWindow.presets(1);
   await host.monsterWindow.locations(1,'monster','21981');
   await host.monsterWindow.lookup(1,'21981',false);
   assert.ok(calls.slice(-5).every(call=>call.args.locale===language));
   assert.equal(calls.at(-4).args.query,'拉斯甘德');
  }
 }finally{if(previous)Object.defineProperty(globalThis,'localStorage',previous);else delete globalThis.localStorage;}
});
