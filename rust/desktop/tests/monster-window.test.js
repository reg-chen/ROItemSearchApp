import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createNativeHost} from '../ui/adapters/native-host.js';
import {monsterScope,monsterScopeMatches,applyMonsterWindowPatch,savedMonster} from '../ui/state/monster-window.js';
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
 assert.match(damageController,/monsterWindow\?\.open\(monsterScope\(project,key==='defense'\?'defense':'damage'\)\)/);
 assert.doesNotMatch(damageController,/focusSearch\(selectedSlot\?\?10,'monster'\)/);
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
 await host.monsterWindow.lookup(1,'1234',false);
 await host.monsterWindow.submit(1,'1234');
 assert.deepEqual(calls,[{name:'monster_window_lookup',args:{token:1,id:'1234',fresh:false}},{name:'monster_window_submit',args:{token:1,id:'1234'}}]);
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
