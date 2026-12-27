import test from 'node:test';
import assert from 'node:assert/strict';
import {QUERY_TOOLS,newQueryState,replaceTargets,selectTarget,replaceRoutes,selectRoute,selectRow,queryRequest,detailRequest,clearLog,unavailableQueryAdapter} from '../ui/state/query-tools.js';
test('query tool selection uses exact stable ID rather than display label or Number',()=>{
  const s=newQueryState('enchant');
  replaceTargets(s,[{id:'18446744073709551615',label:'same'},{id:'18446744073709551614',label:'same'}]);
  assert.equal(s.targetId,'18446744073709551615');
  replaceRoutes(s,[{id:'legacy-route:4',label:'route'}]);
  s.detail={rows:[{id:'option:4'}]};assert.ok(selectRow(s,'option:4'));
  assert.deepEqual(detailRequest(s),{kind:'enchant',targetId:'18446744073709551615',routeId:'legacy-route:4'});
  assert.equal(selectTarget(s,18446744073709551614),false);
  assert.ok(selectTarget(s,'18446744073709551614'));
  assert.equal(s.routeId,null);assert.equal(s.rowId,null);assert.equal(s.detail,null);
  replaceRoutes(s,[{id:'r1'},{id:'r2'}]);assert.ok(selectRoute(s,'r2'));assert.equal(s.routeId,'r2');
  replaceTargets(s,[{id:'18446744073709551614',label:'new translated label'}]);assert.equal(s.routeId,'r2');
});
test('query drafts are independent and unconnected adapter cannot produce output',()=>{
  const states=QUERY_TOOLS.map(newQueryState),lapine=states[1];lapine.query='123';lapine.showAll=true;
  assert.deepEqual(queryRequest(lapine),{kind:'lapine',query:'123',showAll:true});
  for(const state of states.filter(x=>x!==lapine)){assert.deepEqual(queryRequest(state),{kind:state.kind,query:'',showAll:false});assert.equal(state.detail,null);}
  lapine.log.push('adapter result');clearLog(lapine);assert.deepEqual(lapine.log,[]);
  assert.equal(unavailableQueryAdapter.available,false);assert.throws(()=>newQueryState('unknown'));
});

import {createQueryAdapter} from '../ui/adapters/query-tools.js';
test('query transport forwards only the Core-facing request with stable ID strings',async()=>{
  const requests=[];
  const adapter=createQueryAdapter({
    targets:request=>{requests.push(request);return [];},
    routes:request=>{requests.push(request);return [];},
    detail:request=>{requests.push(request);return null;}
  });
  const targetId='18446744073709551615',routeId='r:4';
  await adapter.listTargets({kind:'enchant',query:'name',showAll:false,unexpected:true});
  await adapter.listRoutes({kind:'enchant',targetId,routeId});
  await adapter.loadDetail({kind:'enchant',targetId,routeId});
  assert.deepEqual(requests,[{kind:'enchant',query:'name',showAll:false},{kind:'enchant',targetId},{kind:'enchant',targetId,routeId}]);
  assert.equal(adapter.available,true);assert.equal(adapter.performAction,undefined);
  assert.throws(()=>createQueryAdapter({targets:()=>[]}));
});
