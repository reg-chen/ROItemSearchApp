import test from 'node:test';
import assert from 'node:assert/strict';
import {createDisplayNameResolver,formatDisplayName} from '../ui/state/display-names.js';

test('exact item and monster IDs retain independent lookup caches',async()=>{
 let calls=[];
 const names=createDisplayNameResolver(()=>({
  names:async ids=>{calls.push(['item',ids]);return {'123':'物品'};},
  monsterNames:async ids=>{calls.push(['monster',ids]);return {'123':'怪物'};},
  skills:{labels:async()=>{throw Error('must not fetch a complete skill catalog');}}
 }));
 assert.equal(await names.lookup('item',123),'物品');
 assert.equal(await names.lookup('item','123'),'物品');
 assert.equal(await names.lookup('monster',123),'怪物');
 assert.equal(names.label('monster',123,{includeId:true}),'怪物 (123)');
 assert.equal(await names.lookup('monster',456),null);
 assert.equal(await names.lookup('monster',456),null);
 assert.deepEqual(calls,[['item',['123']],['monster',['123']],['monster',['456']]]);
 assert.throws(()=>names.peek('__proto__',123),TypeError);
 await assert.rejects(names.lookup('skill',123),TypeError);
});

test('concurrent overlapping requests deduplicate and one catalog generation invalidates old replies',async()=>{
 let resolve,requests=0;
 const names=createDisplayNameResolver(()=>({monsterNames:ids=>{requests++;return new Promise(r=>resolve=r);}}));
 const a=names.lookupMany('monster',[1,2,1]),b=names.lookup('monster',2);
 await Promise.resolve();assert.equal(requests,1);
 const oldEpoch=names.epoch;names.remember('item',1,'previous item');
 names.clear();assert.notEqual(names.epoch,oldEpoch);assert.equal(names.peek('item',1),null);
 resolve({'1':'old','2':'old'});
 assert.equal((await a).get('1'),null);assert.equal(await b,null);
 const c=names.lookup('monster','1');await Promise.resolve();
 names.remember('monster',1,'verified');resolve({'1':'stale'});
 assert.equal(await c,'verified');assert.equal(requests,2);
});

test('provided authoritative item names avoid lookup; requests batch under host limit',async()=>{
 let calls=[];
 const names=createDisplayNameResolver(()=>({names:async ids=>{calls.push(ids);return {};}}));
 names.remember('item','5','known');
 names.remember('item','101','101');
 await names.lookupMany('item',Array.from({length:504},(_,i)=>i+1));
 assert.deepEqual(calls.map(a=>a.length),[200,200,103]);
 assert.equal(names.peek('item',5),'known');assert.equal(names.peek('item','101'),null);
 names.remember('item',9007199254740992,'invalid');assert.equal(names.peek('item','9007199254740992'),null);
});

test('a request completing after clear cannot remove or replace a same-ID request in the new generation',async()=>{
 const resolvers=[];const names=createDisplayNameResolver(()=>({names:ids=>new Promise(r=>resolvers.push(r))}));
 const old=names.lookup('item','9007199254740993');await Promise.resolve();
 names.clear();
 const fresh=names.lookup('item','9007199254740993');await Promise.resolve();
 resolvers[0]({'9007199254740993':'old'});assert.equal(await old,null);
 const deduped=names.lookup('item','9007199254740993');await Promise.resolve();assert.equal(resolvers.length,2);
 resolvers[1]({'9007199254740993':'new'});assert.equal(await fresh,'new');assert.equal(await deduped,'new');
});

test('named DTOs use stateless formatting; actor, map and item IDs do not contaminate each other',()=>{
 assert.equal(formatDisplayName('波利',100,{includeId:true}),'波利 (100)');
 assert.equal(formatDisplayName('Player',100),'Player');
 assert.equal(formatDisplayName('某地圖','100'),'某地圖');
 assert.equal(formatDisplayName(null,100),'#100');
 assert.equal(formatDisplayName('123',123),'#123');
 assert.equal(formatDisplayName('特殊裝備','9007199254740993',{includeId:true}),'特殊裝備 (9007199254740993)');
 assert.equal(formatDisplayName('invalid',9007199254740992,{includeId:true}),'invalid');
 assert.equal(formatDisplayName('item',123,{includeId:true,idStyle:'hash'}),'item #123');
 assert.equal(formatDisplayName('item',123,{includeId:true,idStyle:'parenthesizedHash'}),'item (#123)');
});
