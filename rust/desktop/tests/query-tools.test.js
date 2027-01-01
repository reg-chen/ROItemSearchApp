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
  const routeCalls=[],detailCalls=[],budgetCalls=[];
  const adapter=createQueryAdapter({
    targets:()=>[{id:'42',label:'item'}],
    openBudget:(...ids)=>budgetCalls.push(ids),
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
    find(enchant,x=>x.tag==='tr'&&typeof x.onclick==='function')[0].onclick();
    const budget=find(enchant,x=>x.tag==='button'&&x.text==='q.budget')[0];assert.equal(budget.disabled,false);budget.onclick();await tick();
    assert.deepEqual(budgetCalls,[['42','r1','e1']]);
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

test('related item deep link selects exact native target and route, shows unconfigured Lapine, never substitutes another route',async()=>{
 const saved=globalThis.document;
 const node=(tag,props={},children=[])=>({tag,...props,children:[...children],style:{},inert:false,
  querySelector(){return null;},append(...rows){this.children.push(...rows);},replaceChildren(...rows){this.children=rows;},
  setAttribute(key,value){this[key]=value;},addEventListener(){},showModal(){},remove(){}});
 globalThis.document={body:node('body'),createTextNode:text=>({text}),createDocumentFragment:()=>node('#fragment'),createElement:tag=>node(tag)};
 const detail=[],routes=[],targets=[];
 const adapter=createQueryAdapter({
  targets:request=>{targets.push(request);return [{id:'1',label:'wrong'},{id:'9007199254740993',label:'exact'}];},
  routes:request=>{routes.push(request);return [{id:'other',label:'other'},{id:'reform:77',label:'exact'}];},
  detail:request=>{detail.push(request);return {title:'verified',rows:[]};}
 });
 const open=(target,route)=>new Promise(resolve=>openQueryTool('lapine',{
  element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),adapter,
  context:{initialTargetId:target,initialRouteId:route,scoped:false},hostContainer:node('main'),onReady:resolve
 }));
 try{
  await open('9007199254740993','reform:77');
  assert.deepEqual(detail,[{kind:'lapine',targetId:'9007199254740993',routeId:'reform:77'}]);
  assert.equal(targets[0].showAll,true);assert.equal(targets[0].query,'"9007199254740993"');assert.equal(routes[0].showAll,true);
  await open('9007199254740993','missing');
  await open('missing','reform:77');
  assert.equal(detail.length,1);
 }finally{globalThis.document=saved;}
});

test('enchant, reform and rune views open actual referenced item IDs through one adapter',async()=>{
 const savedDocument=globalThis.document;
 const node=(tag,props={},children=[])=>({tag,...props,children:[...children],style:{},querySelector(){return null;},append(...items){this.children.push(...items);},replaceChildren(...items){this.children=items;},addEventListener(){},setAttribute(){},showModal(){},remove(){}});
 globalThis.document={body:node('body'),createTextNode:text=>({text}),createDocumentFragment:()=>node('#fragment'),createElement:tag=>node(tag)};
 const find=(n,predicate)=>[...(predicate(n)?[n]:[]),...(n.children??[]).flatMap(child=>find(child,predicate))];
 const calls=[],tick=()=>new Promise(resolve=>setImmediate(resolve));
 try{
  for(const kind of ['enchant','reform','rune']){
   const adapter=createQueryAdapter({
    targets:()=>[{id:'42',label:'target'}],
    routes:()=>[{id:'r',label:'route'}],
    detail:()=>({title:'result',titleItemId:43,
      rows:kind==='enchant'?[{id:'row',cells:['upgrade','from → output','100%'],itemId:45,fromItem:{id:'44',label:'from'},outputItem:{id:'45',label:'output'}}]:kind==='rune'?[{id:'row',cells:['activation','material','46','1'],itemId:46}]:[],
      materials:[{cells:['material','1'],item_id:47},{cells:['Zeny','100'],item_id:null}]}),
    openItem:id=>calls.push(id)
   });
   const modal=openQueryTool(kind,{element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),adapter});
   await tick();
   const links=find(modal,n=>n.class==='item-reference-button');
   const ids=links.map(n=>n['data-item-id']);
   assert.ok(ids.includes('43'));assert.ok(ids.includes('42'));assert.ok(ids.includes('47'));
   if(kind==='enchant')assert.ok(ids.includes('44')&&ids.includes('45'));
   if(kind==='rune')assert.ok(ids.includes('46'));
   assert.ok(!ids.includes('Zeny'));
   for(const link of links)link.onclick({stopPropagation(){}});
   await tick();
   assert.deepEqual(calls.splice(0),ids);
  }
 }finally{globalThis.document=savedDocument;}
});

import {openEnchantBudget,budgetLuck} from '../ui/views/enchant-budget.js';
import {budgetActionLuck} from '../ui/state/budget-results.js';
test('luck is assessed per material with an inclusive two percent deadband',()=>{
 assert.equal(budgetLuck('103','100.00'),'unlucky');
 assert.equal(budgetLuck('97','100.00'),'lucky');
 assert.equal(budgetLuck('102','100.00'),'neutral');
 assert.equal(budgetLuck('98','100.00'),'neutral');
 assert.equal(budgetLuck('0','0.00'),'neutral');
 assert.equal(budgetLuck('1','0.00'),'unlucky');
 assert.equal(budgetLuck('0','0.01'),'lucky');
 assert.equal(budgetLuck('900719925474099300','900719925474099300.00'),'neutral');
 assert.equal(budgetLuck('1','?'),null);
});
test('per-action luck compares observed rate exactly and ignores extra visits',()=>{
 const luck=(attempts,successes,weight=50,range=100)=>budgetActionLuck({attempts,successes,weight,range});
 assert.equal(luck('100','50'),'neutral');
 assert.equal(luck('100','51'),'neutral');
 assert.equal(luck('100','49'),'neutral');
 assert.equal(luck('100','52'),'lucky');
 assert.equal(luck('100','48'),'unlucky');
 assert.equal(luck('100000000000000000000','50000000000000000000'),'neutral');
 assert.equal(luck('3','1',80000,100000),'unlucky');
 assert.equal(luck('1','1',50000,100000),'lucky');
 assert.equal(luck('1','0',5,100),'unlucky');
 assert.equal(luck('1','1',100,100),null);
 assert.equal(luck('0','0'),null);
 assert.equal(luck('1','2'),null);
 assert.equal(luck('1.00','1'),null);
});
test('enchant budget uses current baseline inputs, compares only native available cases, and runs on explicit click',async()=>{
 const previous=globalThis.document;
 const node=(tag,props={},children=[])=>({tag,...props,children:[...children],listeners:{},
  append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;},
  addEventListener(name,fn){this.listeners[name]=fn;},setAttribute(){},showModal(){},close(){this.listeners.close?.();},remove(){}
 });
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 globalThis.document={body:node('body')};
 const calls=[];
 const adapter={
   loadDetail:async()=>({rows:[{outputItem:{id:'100',label:'goal'},fromItem:{id:'99',label:'initial'}},{outputItem:{id:'101',label:'alternative'}}]}),
   budget:async request=>{calls.push(request);return {cases:[{baseline:'current',method:request.method,materials:[{itemId:'22',name:'Material',quantity:'7'}],steps:[],actions:request.method==='direct'?[]:[{socket:null,attempts:'3',successes:'1',failures:'2',weight:80000,range:100000}],simulation:request.method==='simulation'?{enchantAttempts:1,wrongEnchants:0,resetAttempts:0,successfulResets:0}:null,acquired:request.method==='mathematical'?[{socket:3,itemId:'99',label:'initial',probability:.4},{socket:3,itemId:'100',label:'goal',probability:.6}]:[{socket:3,itemId:'100',label:'goal',probability:1}],upgradeBases:[{socket:3,itemId:'100',label:'goal',suggested:request.method!=='mathematical'},{socket:3,itemId:'99',label:'initial',suggested:request.method==='mathematical'}],upgradeOptions:[{socket:3,sourceItemId:'100',sourceLabel:'goal',targetItemId:'102',label:'Upgrade Lv2',path:[{itemId:'100',label:'goal'},{itemId:'102',label:'Upgrade Lv2'}],materials:[{itemId:'22',name:'Material',quantity:'3'},{itemId:'23',name:'Upgrade token',quantity:'1'}]},{socket:3,sourceItemId:'99',sourceLabel:'initial',targetItemId:'100',label:'goal',path:[{itemId:'99',label:'initial'},{itemId:'100',label:'goal'}],materials:[{itemId:'22',name:'Material',quantity:'2'}]},{socket:3,sourceItemId:'99',sourceLabel:'initial',targetItemId:'102',label:'Upgrade Lv2',path:[{itemId:'99',label:'initial'},{itemId:'100',label:'goal'},{itemId:'102',label:'Upgrade Lv2'}],materials:[{itemId:'22',name:'Material',quantity:'5'},{itemId:'23',name:'Upgrade token',quantity:'1'}]}]}],unavailable:[]};}
 };
 try{
  await openEnchantBudget({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),adapter,
    targetId:'42',targetLabel:'Equipment',routes:[{id:'1:3',groupId:'1',label:'Fourth socket'}],
    modeOptions:{gradeSensitive:true,grades:{4:{3:{'':{'100':[{mode:'random',materials:['22']},{mode:'direct',materials:['23']}],'101':[{mode:'random',materials:['22']}]}}}},materialNames:{22:'Material',23:'Direct material'}},context:{initialTargetId:'42',budgetInitial:{grade:4,enchants:{3:'99'}}},selectedRow:{outputItem:{id:'100'}},selectedRoute:'1:3'});
  const dialog=globalThis.document.body.children[0];const run=find(dialog,n=>n.tag==='button'&&n.text==='q.budgetSimulation')[0];
  assert.equal(find(dialog,n=>n.tag==='table'&&n.class?.split(' ').includes('enchant-budget-targets')).length,1);
  const controls=find(dialog,n=>n.tag==='select');assert.equal(controls[0].value,'4');assert.equal(controls[1].value,'99');const picker=find(dialog,n=>n.class==='budget-goal-picker')[0];const radios=find(dialog,n=>n.type==='radio');assert.equal(radios.length,2);assert.equal(radios[0].checked,true);assert.equal(radios[1].checked,false);const checks=find(picker,n=>n.type==='checkbox');assert.equal(checks[0].checked,true);assert.equal(checks[1].checked,false);
  assert.equal(calls.length,0);assert.equal(find(dialog,n=>n.class==='budget-price-grid').length,1);
  controls[1].value='100';controls[1].listeners.change();assert.equal(calls.length,0);
  run.onclick();await new Promise(resolve=>setImmediate(resolve));
  assert.deepEqual(calls,[{targetId:'42',tableId:'1',grade:4,method:'simulation',includeCurrent:true,slots:[{socket:3,initialItemId:'100',mode:'random',goalItemId:'100'}]}]);
  assert.equal(find(dialog,n=>n.tag==='h4').length,1);
  assert.equal(find(dialog,n=>n.class==='budget-price-grid').length,1);
  assert.equal(find(dialog,n=>n.text==='q.budgetTrialStats').length,1);
  assert.equal(find(dialog,n=>n.text==='q.budgetResetAction').length,1);
  assert.equal(find(dialog,n=>n.text==='q.budgetActions').length,1);
  assert.equal(find(dialog,n=>n.class?.includes('budget-action-luck')&&n.text==='🌚').length,1);
  const panel=find(dialog,n=>n.class==='budget-upgrade-panel')[0];
  const [upgradeBase,upgrade]=find(panel,n=>n.tag==='select'),upgradeButton=find(panel,n=>n.tag==='button')[0];
  assert.equal(upgradeBase.value,'100');assert.match(find(panel,n=>n.class==='muted budget-upgrade-bases')[0].textContent,/goal/);
  assert.equal(upgradeButton.disabled,true);
  assert.equal(find(panel,n=>n.class?.includes('budget-material-table')).length,0);
  upgrade.value='102';upgrade.onchange();assert.equal(upgradeButton.disabled,false);
  assert.equal(find(panel,n=>n.class?.includes('budget-material-table')).length,0);
  upgradeButton.onclick();
  assert.equal(calls.length,1);
  const upgradeTables=find(panel,n=>n.class?.includes('budget-material-table'));
  assert.equal(upgradeTables.length,2);
  assert.equal(find(upgradeTables[0],n=>n.tag==='td'&&n.text==='3').length,1);
  assert.equal(find(upgradeTables[1],n=>n.tag==='td'&&n.text==='10').length,1);
  upgradeBase.value='99';upgradeBase.onchange();assert.equal(upgrade.value,'');
  assert.equal(upgradeButton.disabled,true);assert.match(find(panel,n=>n.class==='muted budget-upgrade-bases')[0].textContent,/initial/);
  assert.deepEqual(upgrade.children.map(n=>n.value),['','100','102']);
  upgrade.value='100';upgrade.onchange();upgradeButton.onclick();
  assert.equal(calls.length,1);assert.equal(find(panel,n=>n.class?.includes('budget-material-table')).length,1);
  assert.equal(find(panel,n=>n.text==='q.budgetUpgradeCustomBase').length,1);


  const math=find(dialog,n=>n.tag==='button'&&n.text==='q.budgetMath')[0];
  math.onclick();await new Promise(resolve=>setImmediate(resolve));
  assert.deepEqual(calls.map(c=>c.method),['simulation','mathematical']);
  assert.equal(find(dialog,n=>n.class==='enchant-budget-case').length,2);
  const baseline=find(dialog,n=>n.class==='enchant-budget-baseline')[0];
  assert.deepEqual(baseline.children.slice(1).map(c=>c.children[0].text),['q.budgetMath','q.budgetSimulation']);
  const mathPanel=find(baseline.children[1],n=>n.class==='budget-upgrade-panel')[0];
  const [mathBase,mathTarget]=find(mathPanel,n=>n.tag==='select');
  assert.equal(mathBase.value,'99');assert.deepEqual(mathTarget.children.map(n=>n.value),['','100','102']);
  mathTarget.value='100';mathTarget.onchange();find(mathPanel,n=>n.tag==='button')[0].onclick();
  assert.equal(find(mathPanel,n=>n.class?.includes('budget-material-table')).length,2);
  assert.equal(find(mathPanel,n=>n.text==='q.budgetUpgradeCombinedMath').length,1);

  assert.equal(find(dialog,n=>n.text==='😳').length,1);
  run.onclick();await new Promise(resolve=>setImmediate(resolve));
  assert.deepEqual(calls.map(c=>c.method),['simulation','mathematical','simulation']);
  assert.equal(find(dialog,n=>n.text==='q.budgetPrevious').length,1);
  checks[1].onchange({target:{checked:true}});assert.equal(calls.length,3);assert.equal(find(dialog,n=>n.tag==='h4').length,0);
  assert.equal(picker.children[0].textContent,'goal, alternative');assert.equal(picker.children[0].title,'goal, alternative');
  math.onclick();await new Promise(resolve=>setImmediate(resolve));assert.deepEqual(calls.at(-1).slots,[{socket:3,initialItemId:'100',mode:'random',goalItemId:null,goalItemIds:['100','101']}]);
  radios[1].onchange({target:{checked:true}});assert.equal(find(dialog,n=>n.tag==='h4').length,0);assert.equal(radios[1].checked,true);
  math.onclick();await new Promise(resolve=>setImmediate(resolve));assert.equal(calls.at(-1).slots[0].mode,'direct');
  run.onclick();await new Promise(resolve=>setImmediate(resolve));assert.equal(calls.at(-1).slots[0].mode,'direct');
  assert.equal(find(dialog,n=>n.text==='q.budgetDirect').length,0);
  checks[0].onchange({target:{checked:false}});assert.equal(find(dialog,n=>n.type==='radio').length,0);
  assert.equal(find(dialog,n=>n.text==='q.budgetMode.random').length,1);
  math.onclick();await new Promise(resolve=>setImmediate(resolve));assert.equal(calls.at(-1).slots[0].mode,'random');
 }finally{globalThis.document=previous;}
});

test('unit prices multiply exact native decimal quantities without JS number loss',async()=>{
 const {budgetPriceTotal}=await import('../ui/state/budget-prices.js');
 const prices=new Map([['1','9007199254740993'],['2','0']]);
 const materials=[{itemId:'1',quantity:'2.50'},{itemId:null,quantity:'12.34'},{itemId:'2',quantity:'100000000000000000000'},{itemId:'3',quantity:'1'},{itemId:'4',quantity:'0.00'}];
 assert.deepEqual(budgetPriceTotal(materials,prices),{amount:'22,517,998,136,852,495',missing:1});
 assert.equal(budgetPriceTotal([{itemId:'5',quantity:'?'}],prices),null);
});

test('budget price inputs group exact integer digits and preserve raw value',async()=>{
 const {normalizeBudgetPrice,formatBudgetPrice}=await import('../ui/state/budget-prices.js');
 const {budgetPriceInput}=await import('../ui/views/budget-price-editor.js');
 assert.equal(normalizeBudgetPrice('884,000'),'884000');
 assert.equal(normalizeBudgetPrice(' 884, 000 '),'884000');
 assert.equal(formatBudgetPrice('884000'),'884,000');
 assert.equal(formatBudgetPrice('123456789012345678901234567890123456789'),'123,456,789,012,345,678,901,234,567,890,123,456,789');
 assert.equal(normalizeBudgetPrice('1e8'),null);
 assert.equal(normalizeBudgetPrice('1'.repeat(40)),null);
 let raw='';
 const field=budgetPriceInput({element:(tag,props)=>({tag,...props,setSelectionRange(start,end){this.selectionStart=start;this.selectionEnd=end;}}),label:'Price',current:()=>raw,onChange:v=>{raw=v;}});
 field.value='884000';field.selectionStart=6;field.oninput({target:field});
 assert.equal(field.value,'884,000');assert.equal(raw,'884000');assert.equal(field.selectionStart,7);
 field.value=' 884, 000 ';field.selectionStart=10;field.oninput({target:field});assert.equal(raw,'884000');assert.equal(field.value,'884,000');
 field.value='88,4000';field.selectionStart=3;field.oninput({target:field});assert.equal(field.value,'884,000');assert.equal(field.selectionStart,2);
 field.value='x';field.selectionStart=1;field.oninput({target:field});assert.equal(raw,'884000');assert.equal(field.value,'884,000');
 field.value='';field.selectionStart=0;field.oninput({target:field});assert.equal(raw,'');assert.equal(field.value,'');
});

test('budget wildcard accepts any result and an unenchanting stop disables later holes',async()=>{
 const previous=globalThis.document;
 const node=(tag,props={},children=[])=>({tag,...props,children:[...children],listeners:{},
  append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;},
  addEventListener(name,fn){this.listeners[name]=fn;},setAttribute(){},showModal(){},close(){this.listeners.close?.();},remove(){}
 });
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 globalThis.document={body:node('body')};const calls=[];
 try{
  await openEnchantBudget({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),
   adapter:{loadDetail:async()=>({rows:[{outputItem:{id:'100',label:'goal'}}]}),budget:async request=>{calls.push(request);return {cases:[],unavailable:[]};}},
   targetId:'42',targetLabel:'Equipment',routes:[1,2,3].map(i=>({id:'1:'+i,groupId:'1',label:'Socket '+i})),
   modeOptions:{gradeSensitive:false,grades:{0:{3:{'':{'*':[{mode:'random',materials:['22']}],'100':[{mode:'random',materials:['22']}]}},2:{'':{'*':[{mode:'direct',materials:['23']}],'100':[{mode:'direct',materials:['23']}]}},1:{'':{'100':[{mode:'random',materials:['22']},{mode:'direct',materials:['23']}]}}}}},context:{},selectedRow:{outputItem:{id:'100'}},selectedRoute:'1:1'});
  const dialog=globalThis.document.body.children[0],goals=find(dialog,n=>n.class==='budget-goal-picker');
  assert.deepEqual(goals.slice(0,2).map(g=>g.children[0].textContent),['q.budgetAnyGoal','q.budgetAnyGoal']);assert.equal(find(goals[2],n=>n.type==='checkbox')[0].checked,true);
  const modeFields=find(dialog,n=>n.class==='budget-mode-options');
  assert.equal(find(modeFields[0],n=>n.type==='radio').length,0);assert.equal(find(modeFields[1],n=>n.type==='radio').length,0);assert.equal(find(modeFields[2],n=>n.type==='radio').length,2);
  assert.ok(!find(goals[0],n=>n.text==='q.budgetNoGoal').length);
  find(goals[1],n=>n.text==='q.budgetNoGoal')[0].onclick();assert.equal(goals[2].inert,true);assert.equal(goals[2].children[0].textContent,'q.budgetNoGoal');
  find(goals[1],n=>n.text==='q.budgetAnyGoal')[0].onclick();assert.equal(goals[2].inert,false);
  find(dialog,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(resolve=>setImmediate(resolve));
  assert.deepEqual(calls[0].slots.map(s=>[s.socket,s.mode,s.anyGoal??false,s.goalItemId]),[[3,'random',true,null],[2,'direct',true,null],[1,undefined,false,null]]);
  assert.equal(calls[0].includeCurrent,false);
  const switcher=find(dialog,n=>n.type==='checkbox'&&n['aria-label']==='q.budgetSetBaseline')[0];
  assert.ok(switcher);assert.equal(switcher.checked,false);
  assert.equal(find(dialog,n=>n['aria-label']==='grade').length,0);
  const table=find(dialog,n=>n.class==='analysis-table enchant-budget-targets')[0];
  assert.equal(table.children[0].children[0].children[1].hidden,true);
  switcher.onchange({target:{checked:true}});assert.equal(table.children[0].children[0].children[1].hidden,false);
  const start=find(table,n=>n.tag==='select')[0];start.value='100';start.listeners.change();
  find(dialog,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(resolve=>setImmediate(resolve));
  assert.equal(calls.at(-1).includeCurrent,true);assert.equal(calls.at(-1).slots[0].initialItemId,'100');
  switcher.onchange({target:{checked:false}});assert.equal(table.children[0].children[0].children[1].hidden,true);
  find(dialog,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(resolve=>setImmediate(resolve));
  assert.equal(calls.at(-1).includeCurrent,false);assert.equal(calls.at(-1).slots[0].initialItemId,null);

 }finally{globalThis.document=previous;}
});

test('integer Zeny line totals and footer agree, including exact integer simulation',async()=>{
 const {budgetPriceBreakdown}=await import('../ui/state/budget-prices.js');
 const r=budgetPriceBreakdown([{itemId:'1',quantity:'2.50'},{itemId:null,quantity:'1.49'},{itemId:'2',quantity:'0'},{itemId:'3',quantity:'1'}],new Map([['1','3']]),{quantity:'1.50',price:'11'});
 assert.deepEqual(r,{lines:[{quantity:'2.50',unitPrice:'3',total:'8'},{quantity:'1',unitPrice:'1',total:'1'},{quantity:'0',unitPrice:'—',total:'0'},{quantity:'1',unitPrice:'—',total:'0'},{quantity:'1.50',unitPrice:'11',total:'17'}],amount:'26',missing:1});
 assert.deepEqual(budgetPriceBreakdown([{itemId:'1',quantity:'7'}],new Map([['1','884000']])),{lines:[{quantity:'7',unitPrice:'884,000',total:'6,188,000'}],amount:'6,188,000',missing:0});
});

test('exchange price derives exact integer leaves and never replaces saved market price',async()=>{
 const {exchangeUnitPrice,budgetEffectivePrices,budgetPriceTotal}=await import('../ui/state/budget-prices.js');
 const recipes={'1000328':{materials:{1000321:'1',1000322:'75'},zeny:'2000000'}};
 const prices=new Map([['1000328','123'],['1000321','10'],['1000322','1000']]);
 assert.equal(exchangeUnitPrice(recipes['1000328'],prices),'2075010');
 assert.equal(budgetEffectivePrices(prices,recipes,new Map()).get('1000328'),'123');
 assert.equal(budgetEffectivePrices(prices,recipes,new Map([["1000328","exchange"]])).get('1000328'),'2075010');
 assert.equal(prices.get('1000328'),'123');
 prices.delete('1000321');
 assert.equal(budgetEffectivePrices(prices,recipes,new Map([["1000328","exchange"]])).has('1000328'),false);
 prices.delete('1000328');assert.equal(budgetEffectivePrices(prices,recipes,new Map([["1000328","exchange"]])).has('1000328'),false);
 prices.set('1000321','10');prices.set('1000322','9'.repeat(39));
 const effective=budgetEffectivePrices(prices,recipes,new Map([["1000328","exchange"]]));
 const result=budgetPriceTotal([{itemId:'1000328',quantity:'2'}],effective);
 assert.equal(result.amount,(2n*(BigInt('9'.repeat(39))*75n+2000010n)).toLocaleString('en-US'));
});


test('acquisition projection selects recipes without collapsing missing ingredient prices, merges leaves and fees exactly',async()=>{
 const {budgetAcquisitionRows,budgetPriceBreakdown}=await import('../ui/state/budget-prices.js');
 const costs={'10':{materials:{1:'3',2:'2'},zeny:'10000'},'20':{materials:{1:'2'},zeny:'5000'}};
 const names={'1':'A','2':'B'};
 const materials=[{itemId:'10',name:'Product',quantity:'2.50'},{itemId:'20',name:'Other',quantity:'1.00'},{itemId:'1',name:'A',quantity:'3.00'},{itemId:null,name:'Zeny',quantity:'500.00'}];
 const prices=new Map([['10','99999'],['1','10']]);
 const rows=budgetAcquisitionRows(materials,prices,costs,new Map([['10','exchange'],['20','exchange']]),names);
 assert.deepEqual(rows,[{itemId:'1',name:'A',quantity:'12.50'},{itemId:'2',name:'B',quantity:'5.00'},{itemId:null,name:'Zeny',quantity:'30500.00'}]);
 assert.deepEqual(budgetPriceBreakdown(rows,prices),{lines:[
  {quantity:'12.50',unitPrice:'10',total:'125'},
  {quantity:'5.00',unitPrice:'—',total:'0'},
  {quantity:'30,500',unitPrice:'1',total:'30,500'}
 ],amount:'30,625',missing:1});
 const direct=budgetAcquisitionRows(materials,prices,costs,new Map(),names);
 assert.deepEqual(direct.map(({itemId,quantity})=>[itemId,quantity]),[['10','2.50'],['1','5.00'],[null,'5500.00']]);
 assert.deepEqual(budgetAcquisitionRows([{itemId:'10',quantity:'2'},{itemId:'1',quantity:'3'}],prices,costs,new Map([['10','exchange'],['20','exchange']]),names).map(({itemId,quantity})=>[itemId,quantity]),[['1','9'],['2','4'],[null,'20000']]);
});


test('both budget tools center single results and pair only adjacent method cards in wide containers',async()=>{
 const {readFile}=await import('node:fs/promises');
 const css=await readFile(new URL('../ui/presentation/style.css',import.meta.url),'utf8');
 assert.match(css,/\.budget-results,\.enchant-budget-baseline\{[^}]*grid-template-columns:minmax\(0,1fr\)/);
 assert.match(css,/@container budget-workspace \(min-width:1012px\)\{\s*:is\(\.refinement-results,\.enchant-budget-baseline\):has\(>\.enchant-budget-case\+\.enchant-budget-case\)\{grid-template-columns:repeat\(2,minmax\(0,1fr\)\)/);
 assert.match(css,/\.enchant-budget-baseline>h3\{grid-column:1\/-1/);
 assert.match(css,/\.refinement-results>\.enchant-budget-case,\.enchant-budget-baseline>\.enchant-budget-case\{[^}]*justify-self:center/);
 assert.match(css,/:is\(\.refinement-results,\.enchant-budget-baseline\):has\(>\.enchant-budget-case\+\.enchant-budget-case\)>\.enchant-budget-case\{justify-self:start/);

 assert.doesNotMatch(css,/@container budget-workspace \(min-width:1012px\)\{\s*\.budget-results\{/);
});


test('material acquisition preferences persist independently and never override a different price ID',async()=>{
 const {budgetAcquisitionRows,budgetItemPriorities,setBudgetItemPriority,BUDGET_ITEM_PRIORITIES_KEY}=await import('../ui/state/budget-prices.js');
 const old=globalThis.localStorage,stored=new Map();
 globalThis.localStorage={getItem:key=>stored.get(key)??null,setItem:(key,value)=>stored.set(key,value)};
 try{
  const prices=new Map([['10','1000'],['20','2000'],['1','25']]);
  const costs={'10':{materials:{1:'3'},zeny:'100'},'20':{materials:{1:'2'},zeny:'200'}};
  const rows=[{itemId:'10',quantity:'2'},{itemId:'20',quantity:'3'}];
  const first=budgetItemPriorities(),otherWindow=budgetItemPriorities();
  assert.equal(setBudgetItemPriority(first,'10','exchange'),true);
  assert.deepEqual(budgetAcquisitionRows(rows,prices,costs,first).map(m=>[m.itemId,m.quantity]),[['1','6'],[null,'200'],['20','3']]);
  assert.equal(setBudgetItemPriority(otherWindow,'20','exchange'),true);
  assert.deepEqual(JSON.parse(stored.get(BUDGET_ITEM_PRIORITIES_KEY)),{'10':'exchange','20':'exchange'});
  assert.deepEqual(budgetAcquisitionRows(rows,prices,costs,budgetItemPriorities()).map(m=>[m.itemId,m.quantity]),[['1','12'],[null,'800']]);
  assert.equal(setBudgetItemPriority(first,'10','direct'),true);
  assert.deepEqual(JSON.parse(stored.get(BUDGET_ITEM_PRIORITIES_KEY)),{'20':'exchange'});
  assert.deepEqual(budgetAcquisitionRows(rows,prices,costs,budgetItemPriorities()).map(m=>[m.itemId,m.quantity]),[['10','2'],['1','6'],[null,'600']]);
 }finally{if(old===undefined)delete globalThis.localStorage;else globalThis.localStorage=old;}
});

test('price editor links request numeric focus, while ordinary item references do not',async()=>{
 const {budgetPriceEditor}=await import('../ui/views/budget-price-editor.js');
 const {itemReference}=await import('../ui/views/item-reference.js');
 const node=(tag,props={},children=[])=>({tag,...props,children:[...children],append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;},setAttribute(key,value){this[key]=String(value);}});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const openCalls=[],open=(...args)=>{openCalls.push(args);};
 const editor=budgetPriceEditor({element:node,t:key=>key,onChange:()=>{},openItem:open});
 const id='9007199254740993',material={itemId:id,name:'M',quantity:'1'};
 editor.render([{materials:[material]}]);
 const link=find(editor.node,n=>n['data-item-id']===id)[0];
 const click=n=>n.onclick({stopPropagation(){}});
 click(link);await new Promise(r=>setImmediate(r));
 assert.deepEqual(openCalls,[[id,{focusPrice:true}]]);
 const report=editor.report({materials:[material],materialCell:m=>node('td',{},[itemReference({element:node,t:key=>key,id:m.itemId,content:node('span',{text:m.name}),open})]),quantityCell:m=>node('td',{text:m.quantity})});
 const refs=find(report.node,n=>n['data-item-id']===id);
 assert.equal(refs.length,2);
 click(refs[0]);click(refs[1]);await new Promise(r=>setImmediate(r));
 assert.deepEqual(openCalls,[[id,{focusPrice:true}],[id],[id,{focusPrice:true}]]);
 editor.dispose();
});
