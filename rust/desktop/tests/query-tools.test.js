import test from 'node:test';
import assert from 'node:assert/strict';
import {QUERY_TOOLS,newQueryState,replaceTargets,selectTarget,replaceRoutes,selectRoute,selectRow,queryRequest,routesRequest,detailRequest,clearLog,unavailableQueryAdapter} from '../ui/state/query-tools.js';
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
  replaceTargets(lapine,[{id:'123',label:'target'}]);
  assert.deepEqual(routesRequest(lapine),{kind:'lapine',targetId:'123',showAll:true});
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
  await adapter.listRoutes({kind:'lapine',targetId,showAll:true});
  await adapter.listRoutes({kind:'lapine',targetId,showAll:false});
  assert.equal(await adapter.loadDetail({kind:'lapine',targetId,routeId:null}),null);
  await adapter.loadDetail({kind:'enchant',targetId,routeId});
  assert.deepEqual(requests,[{kind:'enchant',query:'name',showAll:false},{kind:'enchant',targetId,showAll:false},{kind:'lapine',targetId,showAll:true},{kind:'lapine',targetId,showAll:false},{kind:'enchant',targetId,routeId}]);
  assert.equal(adapter.available,true);assert.equal(adapter.performAction,undefined);
  assert.throws(()=>createQueryAdapter({targets:()=>[]}));
});

import {openQueryTool} from '../ui/views/query-tools.js';
test('query view renders backend columns and conditional materials, skips empty routes',async()=>{
  const savedDocument=globalThis.document;
  const node=(tag,props={},children=[])=>({
    tag,...props,children:[...children],style:{},
    querySelector(selector){return this.children.find(child=>child.class?.split(" ").includes(selector.slice(1)))??null;},
    append(...items){this.children.push(...items);},
    replaceChildren(...items){this.children=items;},
    addEventListener(){},showModal(){},remove(){}
  });
  globalThis.document={body:node('body'),createTextNode:text=>({text}),createDocumentFragment:()=>node('#fragment'),createElement:tag=>node(tag)};
  const button=(text,onclick,disabled)=>node('button',{text,onclick,disabled});
  const find=(n,predicate)=>[...(predicate(n)?[n]:[]),...(n.children??[]).flatMap(child=>find(child,predicate))];
  const tick=()=>new Promise(resolve=>setImmediate(resolve));
  const routeCalls=[],detailCalls=[];
  const adapter=createQueryAdapter({
    targets:()=>[{id:'42',label:'item'}],
    routes:request=>{routeCalls.push(request);return request.kind==='lapine'&&!request.showAll?[]:[{id:'r1',label:'route'}];},
    detail:request=>{
      detailCalls.push(request);
      return request.kind==='lapine'?{rows:[],materials:[{cells:['reform material','5']}]}:{rows:[{id:'e1',cells:['type','enchantment','100%']}]};
    }
  });
  try{
    const lapine=openQueryTool('lapine',{element:node,t:key=>key,button,adapter});
    await tick();
    assert.deepEqual(routeCalls,[{kind:'lapine',targetId:'42',showAll:false}]);
    assert.deepEqual(detailCalls,[]);
    find(lapine,x=>x.type==='checkbox')[0].onchange({target:{checked:true}});
    await tick();
    assert.deepEqual(routeCalls[1],{kind:'lapine',targetId:'42',showAll:true});
    assert.equal(detailCalls.length,1);
    assert.ok(find(lapine,x=>x.text==='reform material').length);
    const enchant=openQueryTool('enchant',{element:node,t:key=>key,button,adapter});
    await tick();
    const headers=find(enchant,x=>x.tag==='th').map(x=>x.text);
    assert.deepEqual(headers.slice(0,3),['q.grade','q.enchantment','q.rate']);
    assert.ok(!headers.includes('q.action'));
    assert.ok(find(enchant,x=>x.text==='q.apply'&&x.disabled).length);
  }finally{globalThis.document=savedDocument;}
});

test('changing enchant target retains the prior completed pane until the latest detail arrives',async()=>{
  const savedDocument=globalThis.document;
  const node=(tag,props={},children=[])=>({
    tag,...props,children:[...children],style:{},inert:false,replacements:0,
    querySelector(selector){return this.children.find(child=>child.class?.split(" ").includes(selector.slice(1)))??null;},
    append(...items){this.children.push(...items);},
    replaceChildren(...items){this.children=items;this.replacements++;},
    setAttribute(key,value){this[key]=value;},
    addEventListener(){},showModal(){},remove(){}
  });
  globalThis.document={body:node('body'),createTextNode:text=>({text}),createDocumentFragment:()=>node('#fragment'),createElement:tag=>node(tag)};
  const button=(text,onclick,disabled)=>node('button',{text,onclick,disabled});
  const find=(n,predicate)=>[...(predicate(n)?[n]:[]),...(n.children??[]).flatMap(child=>find(child,predicate))];
  const tick=()=>new Promise(resolve=>setImmediate(resolve));
  const deferred=()=>{let resolve;const promise=new Promise(r=>resolve=r);return {promise,resolve};};
  const routes={B:deferred(),C:deferred()},details={C:deferred()};
  let ready=false;
  const adapter=createQueryAdapter({
    targets:()=>['A','B','C'].map(id=>({id,label:id})),
    routes:({targetId})=>routes[targetId]?.promise??[{id:'r',label:'route'}],
    detail:({targetId})=>details[targetId]?.promise??{rows:[{id:'shared',cells:['type','detail-'+targetId,'100%']}]}
  });
  try{
    const modal=openQueryTool('enchant',{element:node,t:key=>key,button,adapter,onReady:()=>{ready=true;}});
    await tick();
    assert.equal(ready,true);
    const pane=find(modal,x=>x.class?.includes('query-detail-pane'))[0];
    const targets=find(modal,x=>x.tag==='select'&&x.size===12)[0];
    const previous=pane.children, count=pane.replacements;
    assert.ok(find(pane,x=>x.text==='detail-A').length);
    targets.onchange({target:{value:'B'}});
    assert.equal(pane.children,previous);assert.equal(pane.inert,true);
    targets.onchange({target:{value:'C'}});
    routes.B.resolve([{id:'r',label:'obsolete'}]);await tick();
    assert.equal(pane.replacements,count);
    routes.C.resolve([{id:'r',label:'latest'}]);await tick();
    assert.equal(pane.children,previous);assert.equal(pane.inert,true);
    details.C.resolve({rows:[{id:'shared',cells:['type','detail-C','100%']}]});await tick();
    assert.equal(pane.replacements,count+1);
    assert.equal(pane.inert,false);
    assert.ok(find(pane,x=>x.text==='detail-C').length);
    assert.equal(find(pane,x=>x.text==='detail-A').length,0);
  }finally{globalThis.document=savedDocument;}
});
