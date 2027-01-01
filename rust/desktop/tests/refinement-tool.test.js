import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {openRefinementTool} from '../ui/views/refinement-tool.js';
import {budgetPriceTotal} from '../ui/state/budget-prices.js';

test('priced equipment copies are separate from material IDs, including decimal expectation',()=>{
 const materials=[{itemId:'6635',quantity:'2.50'},{itemId:null,quantity:'1000.00'}];
 assert.deepEqual(budgetPriceTotal(materials,new Map([['6635','10']]),{quantity:'10.00',price:'1000000000000000000'}),{amount:'10,000,000,000,000,001,025',missing:0});
 assert.deepEqual(budgetPriceTotal(materials,new Map([['6635','10']]),{quantity:'10.00',price:''}),{amount:'1,025',missing:1});
});

test('independent refinement tool uses only official stage choices and scoped trial receipts',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{
  const n={tag,...props,children:[...children],listeners:{},append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'');},addEventListener(name,fn){this.listeners[name]=fn;},setAttribute(k,v){this[k]=String(v);},dispatchEvent(){},remove(){}};
  if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');
  return n;
 };
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const root=node('root'),calls=[],opened=[];
 const stored=new Map(),listeners=new Set();
 globalThis.localStorage={getItem:key=>stored.get(key)??null,setItem:(key,value)=>stored.set(key,value)};
 globalThis.addEventListener=(type,fn)=>{if(type==='storage')listeners.add(fn);};
 globalThis.removeEventListener=(type,fn)=>{if(type==='storage')listeners.delete(fn);};
 const changed=(key,value)=>{stored.set(key,JSON.stringify(value));for(const listener of listeners)listener({key});};
 const priceKey='ro-budget-zeny-prices-v1';
 
 const adapter={options:async()=>({profiles:data.profiles,shadowEquipment:[{id:"8001",name:"影子測試鎧甲",armor:true,weapon:false},{id:"8002",name:"影子測試手套",armor:false,weapon:true}],gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,blessingItemId:6635,exchangeCosts:{1000332:{materials:{984:'1',1000322:'1'},zeny:'10000'},1000325:{materials:{720:'1',1000322:'15'},zeny:'400000'}},materialNames:{1000332:'乙太神之金屬',1000334:'濃縮乙太神之金屬',984:'神之金屬',1000322:'乙太星塵',6635:'鐵匠的祝福',1000325:'乙太天藍寶石',720:'天藍寶石'}}),openItem:async id=>opened.push(id),budgetBegin:async()=>{calls.push(['begin']);return '1';},budgetCancel:async id=>calls.push(['cancel',id]),budget:async(request,id)=>{calls.push([request,id]);return {materials:[{name:'乙太神之金屬',itemId:'1000332',quantity:'7'}],actions:[{from:{grade:0,refine:7},method:'refine',attempts:'3',successes:'1',failures:'2',failure:{kind:'drop',refine:6},weight:40,range:100}],attempts:'3',baseEquipmentCount:'2'};}};
 await openRefinementTool({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 assert.equal(find(root,n=>n.class==='budget-workspace').length,1);
 const get=key=>find(root,n=>(n.tag==='select'||n.type==='range')&&n['aria-label']===key)[0];
 const set=(key,value)=>{const n=get(key);n.value=String(value);(n.oninput??n.onchange)();};
 assert.deepEqual(get('refine.profile').children.map(g=>[g.label,g.children.map(o=>o.value)]),[
  ['refine.group.legacy',['weapon1','weapon2','weapon3','weapon4','armor1']],
  ['refine.group.advanced',['armor2','weapon5']],
  ['refine.group.shadow',['shadowArmor','shadowWeapon']]
 ]);
 assert.equal(get('refine.initial').type,'range');assert.equal(get('refine.goal').type,'range');
 assert.equal(find(root,n=>n.class==='enchant-budget-pricing')[0].hidden,false);
 assert.equal(calls.length,0);
 assert.ok(find(root,n=>n['data-item-id']==='6635').length);assert.equal(find(root,n=>n.type==='text'&&n['aria-label']==='鐵匠的祝福 q.budgetUnitPrice').length,0);
 assert.equal(get('refine.initial').value,'7');assert.equal(get('refine.initial').disabled,true);assert.equal(get('refine.initial').hidden,true);
 set('refine.profile','shadowArmor');assert.equal(get('refine.initial').value,'4');assert.equal(get('refine.initial').hidden,true);assert.equal(get('refine.goal').max,'10');assert.equal(find(root,n=>n['aria-label']==='refine.blessing').length,0);
 set('refine.profile','weapon5');assert.equal(get('refine.initial').value,'0');
 set('refine.goalGrade',2);set('refine.goal',0);set('refine.initial',9);assert.equal(get('refine.initial').value,'9');
 set('refine.goal',12);set('refine.initial',0);const pickGrade=(i,refine)=>{const radio=find(root,n=>n.type==='radio'&&n.name==='refine-grade-'+i&&String(n.value)===String(refine))[0];assert.ok(radio);radio.onchange({target:{checked:true}});};pickGrade(0,9);pickGrade(1,10);assert.equal(find(root,n=>n.type==='radio'&&['refine-grade-2','refine-grade-3'].includes(n.name)).length,0);
 const rows=find(root,n=>n.class==='refinement-stage-row');
 const seven=rows.find(row=>row.children[0].textContent==='+7 → +8');
 assert.ok(seven);const ore=seven.children[1];
 assert.ok(ore.children.some(item=>item.value===1000332));
 ore.value='1000332';ore.onchange();
 const blessing=seven.children[3].children[0];assert.equal(blessing.disabled,false);
 blessing.onchange({target:{checked:true}});
 seven.children[2].children[0].onclick({stopPropagation(){}});
 await new Promise(r=>setImmediate(r));assert.deepEqual(opened,['1000332']);
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(calls[0][0].gradeAt,[9,10,11,11]);assert.equal(calls[0][0].goalGrade,2);
 assert.deepEqual(calls[0][0].selections[7],{itemId:1000332,blessing:true});
 assert.ok(find(root,n=>n.class==='budget-report-total').length);
 assert.ok(find(root,n=>n['data-item-id']==='1000332').length>=2);
 assert.equal(find(root,n=>n.class==='budget-report-subtotal')[0].textContent,'0');
 const firstUnit=()=>find(root,n=>n.class==='budget-report-unit')[0];
 const unpriced=n=>find(n,x=>x.class==='budget-unpriced-icon');
 assert.equal(unpriced(firstUnit())[0]['aria-label'],'q.budgetUnpriced');
 assert.equal(unpriced(firstUnit())[0].title,'q.budgetUnpriced');
 assert.ok(unpriced(find(root,n=>n.class==='budget-price-grid')[0]).length);
 changed(priceKey,{'1000332':'884000'});
 assert.equal(find(root,n=>n.class==='budget-report-subtotal')[0].textContent,'6,188,000');
 assert.equal(unpriced(firstUnit()).length,0);
 assert.equal(find(firstUnit(),n=>n.tag==='span')[0].textContent,'884,000');
 changed(priceKey,{'1000332':'884000','984':'20000','1000322':'5000'});
 const materialPriority='乙太神之金屬 q.budgetPricePriority';
 assert.equal(get('q.budgetPricePriority'),undefined);
 const materialControl=get(materialPriority);const gemControl=get('乙太天藍寶石 q.budgetPricePriority');
 assert.ok(materialControl);assert.ok(gemControl);
 set(materialPriority,'exchange');
 assert.equal(get(materialPriority),materialControl);assert.equal(gemControl.value,'direct');
 assert.deepEqual(JSON.parse(stored.get('ro-budget-item-priorities-v1')),{'1000332':'exchange'});
 const subtotals=()=>find(root,n=>n.class==='budget-report-subtotal').map(n=>n.textContent);
 const reportBody=()=>find(root,n=>n.class?.split(' ').includes('budget-material-table'))[0].children[1];
 assert.deepEqual(subtotals().slice(0,3),['140,000','35,000','70,000']);
 assert.deepEqual(find(reportBody(),n=>n['data-item-id']).map(n=>n['data-item-id']),['984','984','1000322','1000322']);
 assert.ok(find(find(root,n=>n.class==='budget-price-grid')[0],n=>n['data-item-id']==='984').length);
 assert.equal(find(find(root,n=>n.class==='budget-price-grid')[0],n=>n['data-item-id']==='1000332').length,0);
 assert.equal(calls.length,1);
 changed(priceKey,{'1000332':'884000','984':'20000'});
 assert.deepEqual(subtotals().slice(0,3),['140,000','0','70,000']);
 assert.equal(unpriced(reportBody().children[1]).length,1);
 assert.equal(unpriced(reportBody().children[0]).length,0);
 changed(priceKey,{'1000332':'884000','984':'20000','1000322':'5000'});
 set(materialPriority,'direct');
 assert.equal(subtotals()[0],'6,188,000');
 changed(priceKey,{'984':'20000','1000322':'5000'});
 assert.deepEqual(subtotals().slice(0,3),['140,000','35,000','70,000']);
  set('refine.goal',16);assert.equal(get('refine.initial').value,'14');assert.equal(get('refine.initialGrade').value,'2');
 find(root,n=>n.tag==='button'&&n.text==='q.budgetSimulation')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(find(root,n=>n.class?.includes('budget-action-luck')&&n.text==='🌚').length,1);
 assert.deepEqual(calls.slice(1,4).map(x=>typeof x[0]==='object'?[x[0].initialRefine,x[0].initialGrade,x[0].goalRefine,x[1]]:x),[['begin'],[14,2,16,'1'],['cancel','1']]);
 set('refine.profile','shadowArmor');
 const shadow=get('refine.shadowEquipment');
 assert.deepEqual(shadow.children.map(n=>n.value),['','8001']);
 assert.equal(shadow.value,'');
 const search=find(root,n=>n.type==='search'&&n['aria-label']==='refine.shadowSearch')[0];
 search.value='8001';search.oninput();assert.deepEqual(shadow.children.map(n=>n.value),['','8001']);
 shadow.value='8001';shadow.onchange();
 changed(priceKey,{'1000332':'884000','8001':'4000'});
 const toggle=find(root,n=>n.type==='checkbox'&&n['aria-label']==='refine.useHammer')[0];
 assert.equal(toggle.checked,false);assert.equal(toggle.disabled,false);
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(calls.at(-1)[0].initialRefine,4);assert.equal(calls.at(-1)[0].hammer,undefined);assert.equal(find(root,n=>n.class==='budget-report-subtotal').at(-1).textContent,'0');
 changed(priceKey,{'1000332':'884000','8001':'4000','985':'100'});assert.equal(find(root,n=>n.class==='budget-report-subtotal').at(-1).textContent,'8,800');
 toggle.checked=true;toggle.onchange();assert.equal(find(root,n=>n.class==='refinement-stage-row')[0].children[0].textContent,'+7 → +8');
 assert.ok(find(root,n=>n['data-item-id']==='23436').length);
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(calls.at(-1)[0].initialRefine,0);assert.equal(find(root,n=>n.class==='budget-report-subtotal').at(-1).textContent,'8,000');assert.deepEqual(calls.at(-1)[0].hammer,{itemId:23436,targetRefine:7});assert.equal(calls.at(-1)[0].goalRefine,10);
 set('refine.goal',5);assert.equal(toggle.checked,false);assert.equal(toggle.disabled,true);
 assert.equal(find(root,n=>n.class==='refinement-stage-row')[0].children[0].textContent,'+4 → +5');
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(calls.at(-1)[0].hammer,undefined);assert.equal(calls.at(-1)[0].initialRefine,4);
 set('refine.goal',7);assert.equal(toggle.disabled,false);toggle.checked=true;toggle.onchange();
 assert.equal(find(root,n=>n.class==='refinement-stage-row').length,0);
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(calls.at(-1)[0].hammer,{itemId:23436,targetRefine:7});assert.equal(calls.at(-1)[0].goalRefine,7);

});

test('equipment selects its native refinement profile and fixed methods include every recipe material',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{
  const n={tag,...props,children:[...children],append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'');},addEventListener(){},setAttribute(k,v){this[k]=String(v);},remove(){}};
  if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');return n;
 };
 globalThis.localStorage={getItem:()=>null,setItem(){}};
 globalThis.addEventListener=()=>{};globalThis.removeEventListener=()=>{};
 const root=node('root'),requests=[];
 const options={profiles:data.profiles,gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,specialRules:data.special_rules,blessingItemId:6635,equipment:[
  {id:'550152',name:'時間裂縫終極法杖',profileId:'weapon5'},
  {id:'18971',name:'戰死頭冠',profileId:'armor1'}
 ],materialNames:{103308:'時間裂縫武器精煉錘',6635:'鐵匠的祝福',1001556:'時空魔力符文',100270:'戰死者頭盔精煉寶箱'}};
 const adapter={options:async()=>options,openItem:async()=>{},budget:async(request)=>{requests.push(request);return {materials:[],actions:[],attempts:'0',baseEquipmentCount:'0'};}};
 await openRefinementTool({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const get=key=>find(root,n=>n['aria-label']===key)[0];
 const pick=id=>{const search=get('refine.equipmentSearch');search.value='"'+id+'"';search.oninput();const select=get('refine.equipment');select.value=id;select.onchange();};
 pick('550152');assert.equal(get('refine.profile').value,'weapon5');
 const row=find(root,n=>n.class==='refinement-stage-row'&&n.children[0].textContent==='+9 → +10')[0];
 assert.ok(row.children[1].children.some(n=>n.value===103308));
 row.children[1].value='103308';row.children[1].onchange();
 assert.equal(row.children[3].children[0].hidden,true);
 assert.match(row.children[3].children[1].textContent,/時空魔力符文 ×2/);
 for(const id of ['103308','6635','1001556'])assert.ok(find(root,n=>n['data-item-id']===id).length,id);
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[0].equipmentId,'550152');assert.deepEqual(requests[0].selections[9],{itemId:103308,blessing:false});
 pick('18971');assert.equal(get('refine.profile').value,'armor1');
 const initial=get('refine.initial');initial.value='0';initial.oninput();
 const jump=find(root,n=>n.class==='refinement-stage-row'&&n.children[0].textContent==='+0 → +12')[0];
 assert.ok(jump);assert.equal(jump.children[1].value,'100270');
 assert.ok(jump.children[1].children.some(n=>n.value===6585));assert.ok(jump.children[1].children.some(n=>n.value===22931));assert.ok(!jump.children[1].children.some(n=>n.value===6584));
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[1].initialRefine,0);assert.equal(requests[1].equipmentId,'18971');assert.deepEqual(requests[1].selections[0],{itemId:100270,blessing:false});
 const picker=get('refine.equipment');picker.value='';picker.onchange();
 const starter=get('refine.initial');starter.value='0';starter.oninput();
 const row0=find(root,n=>n.class==='refinement-stage-row'&&n.children[0].textContent.startsWith('+0 →'))[0];
 assert.ok(row0);assert.ok(row0.children[1].children.some(n=>n.value===6585));assert.ok(!row0.children[1].children.some(n=>n.value===100270));
 row0.children[1].value='6585';row0.children[1].onchange();
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[2].equipmentId,undefined);assert.deepEqual(requests[2].selections[0],{itemId:6585,blessing:false});
});

test('automatic route uses mathematical receipt for simulation and invalidates on candidate price changes',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{
  const n={tag,...props,children:[...children],append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'');},addEventListener(){},setAttribute(k,v){this[k]=String(v);},remove(){}};
  if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');return n;
 };
 const storage=new Map([['ro-budget-zeny-prices-v1',JSON.stringify({'6228':'100','984':'20'})]]),listeners=new Set();
 globalThis.localStorage={getItem:key=>storage.get(key)??null,setItem:(key,value)=>storage.set(key,value)};
 globalThis.addEventListener=(type,fn)=>{if(type==='storage')listeners.add(fn);};globalThis.removeEventListener=(type,fn)=>listeners.delete(fn);
 const root=node('root'),requests=[];
 const strategy=[{from:{grade:0,refine:7},method:'specialRefine',itemId:6228}];
 const options={profiles:data.profiles,gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,specialRules:data.special_rules,blessingItemId:6635,equipment:[],materialNames:{6228:'武器精煉能力+9券',1000332:'乙太神之金屬',984:'神之金屬'},exchangeCosts:{1000332:{materials:{984:'1',1000322:'1'},zeny:'10000'}}};
 const adapter={options:async()=>options,openItem:async()=>{},budgetBegin:async()=> 'trial',budgetCancel:async()=>{},budget:async(request)=>{requests.push(request);return {materials:[{itemId:'6228',name:'精煉券',quantity:request.method==='simulation'?'1':'1.00'}],actions:[{from:{grade:0,refine:7},method:'specialRefine',specialItemId:'6228',successRefine:9,attempts:'1',successes:'1',failures:'0',failure:{kind:'stay'},weight:100,range:100}],attempts:'1',baseEquipmentCount:'0',optimization:{strategy,unpricedCandidates:1,unpricedBase:false}};}};
 await openRefinementTool({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const get=key=>find(root,n=>n['aria-label']===key)[0],btn=key=>find(root,n=>n.tag==='button'&&n.text===key)[0];
 const mode=get('refine.routeMode');mode.value='minimum';mode.onchange();
 assert.equal(btn('q.budgetSimulation').disabled,true);
 assert.equal(find(root,n=>n.class==='refinement-matrix')[0].hidden,true);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[0].optimization.unitPrices['6228'],'100');assert.equal(requests[0].optimization.strategy,undefined);
 assert.equal(btn('q.budgetSimulation').disabled,false);
 btn('q.budgetSimulation').onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(requests[1].optimization.strategy,strategy);
 assert.deepEqual(requests[1].optimization.unitPrices,requests[0].optimization.unitPrices);
 storage.set('ro-budget-zeny-prices-v1',JSON.stringify({'6228':'200'}));for(const f of listeners)f({key:'ro-budget-zeny-prices-v1'});
 assert.equal(btn('q.budgetSimulation').disabled,true);
 mode.value='custom';mode.onchange();assert.equal(find(root,n=>n.class==='refinement-matrix')[0].hidden,false);
 assert.equal(btn('q.budgetSimulation').disabled,false);
 storage.set('ro-budget-zeny-prices-v1',JSON.stringify({'984':'20'}));for(const f of listeners)f({key:'ro-budget-zeny-prices-v1'});
 get('refine.profile').value='weapon5';get('refine.profile').onchange();
 mode.value='minimum';mode.onchange();btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[2].optimization.unitPrices['1000332'],'10020');
 assert.ok(requests[2].optimization.incompleteItems.includes(1000332));
});
