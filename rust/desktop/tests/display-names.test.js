import test from 'node:test';
import assert from 'node:assert/strict';
import {createDisplayNameResolver,formatDisplayName} from '../ui/state/display-names.js';

test('exact IDs remain separated by namespace; equipment family shares one cache',async()=>{
 let calls=[];
 const names=createDisplayNameResolver(()=>({
  names:async ids=>{calls.push(['item',ids]);return {'123':'物品'};},
  monsterNames:async ids=>{calls.push(['monster',ids]);return {'123':'怪物'};},
  skills:{labels:async()=>{calls.push(['skill']);return [{id:'123',name:'技能'}];}}
 }));
 assert.equal(await names.lookup('equipment',123),'物品');
 assert.equal(await names.lookup('card','123'),'物品');
 assert.equal(await names.lookup('enchant','123'),'物品');
 assert.equal(await names.lookup('monster',123),'怪物');
 assert.equal(await names.lookup('skill',123),'技能');
 assert.equal(names.label('monster',123,{includeId:true}),'怪物 (123)');
 assert.equal(await names.lookup('monster',456),null);
 assert.equal(await names.lookup('monster',456),null);
 assert.deepEqual(calls,[['item',['123']],['monster',['123']],['skill'],['monster',['456']]]);
 assert.equal(formatDisplayName(null,456),'#456');
 assert.throws(()=>names.peek('__proto__',123),TypeError);
});

test('concurrent overlapping requests deduplicate and reset invalidates old replies',async()=>{
 let resolve,requests=0;
 const names=createDisplayNameResolver(()=>({monsterNames:ids=>{requests++;return new Promise(r=>resolve=r);}}));
 const a=names.lookupMany('monster',[1,2,1]),b=names.lookup('monster',2);
 await Promise.resolve();assert.equal(requests,1);
 names.clear();resolve({'1':'old','2':'old'});
 assert.equal((await a).get('1'),null);assert.equal(await b,null);
 const c=names.lookup('monster','1');await Promise.resolve();
 names.remember('monster',1,'verified');resolve({'1':'stale'});
 assert.equal(await c,'verified');assert.equal(requests,2);
});

test('provided skill and item names are reused without network; requests batch under host limit',async()=>{
 let calls=[];
 const names=createDisplayNameResolver(()=>({names:async ids=>{calls.push(ids);return {};},skills:{labels:async()=>{throw Error('should not call');}}}));
 names.seed('skill',[{id:'123',name:'custom skill'}]);
 assert.equal(await names.lookup('skill','123'),'custom skill');
 names.seed('item',[{id:'5',name:'known'}]);
 await names.lookupMany('item',Array.from({length:504},(_,i)=>i+1));
 assert.deepEqual(calls.map(a=>a.length),[200,200,103]);
 assert.equal(names.peek('item',5),'known');
});

test('source maps and source rows share the resolver without extra IO',()=>{
 const names=createDisplayNameResolver();
 names.seed('skill',{'100':'官方技能'});
 names.seed('monster',new Map([['100','另一個怪物']]));
 names.seed('item',[{id:'100',name:'裝備'},{id:'101',name:'101'}]);
 assert.equal(names.label('skill','100'),'官方技能');
 assert.equal(names.label('monster','100'),'另一個怪物');
 assert.equal(names.label('item','100'),'裝備');
 assert.equal(names.peek('item','101'),null);
});

test('standalone named DTOs use same resolver and keep actor/monster and map identities separate',()=>{
 const names=createDisplayNameResolver(()=>{throw Error('named DTO must not need IO');});
 assert.equal(names.from('monster',100,'波利',{includeId:true}),'波利 (100)');
 assert.equal(names.from('actor',100,'Player'),'Player');
 assert.equal(names.from('map','100','某地圖'),'某地圖');
 assert.equal(names.from('monster',100,null),'波利');
 assert.equal(names.from('equipment','9007199254740993','特殊裝備'),'特殊裝備');
 assert.equal(names.from('item',9007199254740992,'invalid'), 'invalid');
 assert.equal(names.peek('item','9007199254740992'),null);
});
