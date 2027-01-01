import test from 'node:test';
import assert from 'node:assert/strict';
import {createCatalogScope} from '../ui/state/scoped-cache.js';

test('one cache generation protects deduplicated requests, explicit observations and retries',async()=>{
 const scope=createCatalogScope(),cache=scope.cache(2);
 let resolve,calls=0;const fetch=()=>{calls++;return new Promise(r=>resolve=r);};
 const first=cache.readMany(['a','b'],fetch),second=cache.readMany(['b'],fetch);
 await Promise.resolve();assert.equal(calls,1);
 cache.remember('b','explicit');resolve(new Map([['a',1],['b',2]]));
 assert.deepEqual(await first,new Map([['a',1],['b','explicit']]));
 assert.deepEqual(await second,new Map([['b','explicit']]));
 cache.remember('c',3);assert.equal(cache.has('b'),false);
 await assert.rejects(cache.read('missing',async()=>{throw Error('offline');}));
 assert.equal(await cache.read('missing',async()=>42),42);
});
test('clear invalidates pending reads and cannot let an old failure delete a new request',async()=>{
 const scope=createCatalogScope(),cache=scope.cache(40);
 let rejectOld,resolveNew;
 const old=cache.read('id',()=>new Promise((_,reject)=>rejectOld=reject));
 await Promise.resolve();scope.clear();
 const next=cache.read('id',()=>new Promise(resolve=>resolveNew=resolve));
 await Promise.resolve();rejectOld(Error('old transport'));await assert.rejects(old);
 assert.deepEqual(cache.missing(['id']),[]);
 resolveNew(9);assert.equal(await next,9);assert.equal(cache.get('id'),9);
});
