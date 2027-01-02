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
 
 const adapter={options:async()=>({profiles:data.profiles,shadowEquipment:[{id:"8001",name:"影子測試鎧甲",armor:true,weapon:false},{id:"8002",name:"影子測試手套",armor:false,weapon:true}],gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,blessingItemId:6635,exchangeCosts:{1000332:{materials:{984:'1',1000322:'1'},zeny:'10000'},1000325:{materials:{720:'1',1000322:'15'},zeny:'400000'}},materialNames:{1000332:'乙太神之金屬',1000334:'濃縮乙太神之金屬',984:'神之金屬',1000322:'乙太星塵',6635:'鐵匠的祝福',1000325:'乙太天藍寶石',720:'天藍寶石'}}),openItem:async (id,opts)=>opened.push(opts?[id,opts]:id),budgetBegin:async()=>{calls.push(['begin']);return '1';},budgetCancel:async id=>calls.push(['cancel',id]),budget:async(request,id)=>{calls.push([request,id]);return {materials:[{name:'乙太神之金屬',itemId:'1000332',quantity:'7'}],actions:[{from:{grade:0,refine:7},method:'refine',attempts:'3',successes:'1',failures:'2',failure:{kind:'drop',refine:6},weight:40,range:100}],attempts:'3',baseEquipmentCount:'2'};}};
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
 assert.equal(get('refine.initial').value,'0');assert.equal(get('refine.initial').disabled,false);assert.equal(get('refine.initial').hidden,false);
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
 const pricedLink=find(firstUnit(),n=>n['data-item-id'])[0];assert.ok(pricedLink);
 pricedLink.onclick({stopPropagation(){}});
 await new Promise(r=>setImmediate(r));assert.deepEqual(opened.at(-1),[pricedLink['data-item-id'],{focusPrice:true}]);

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
 const priceOption=(control,value)=>control.children.find(option=>option.value===value);
 const assertCheaper=(control,cheaper)=>{
  for(const source of ['direct','exchange']){
   const option=priceOption(control,source);
   assert.equal(option.textContent,'q.budgetPriority.'+source+(source===cheaper?' ↓':''));
   assert.equal(option['aria-label'],source===cheaper?'q.budgetPriorityCheaper':'q.budgetPriority.'+source);
  }
 };
 assertCheaper(materialControl,'exchange');
 assert.equal(materialControl.value,'direct');
 assertCheaper(gemControl,null);
 set(materialPriority,'exchange');
 assert.equal(get(materialPriority),materialControl);assert.equal(gemControl.value,'direct');
 assert.deepEqual(JSON.parse(stored.get('ro-budget-item-priorities-v1')),{'1000332':'exchange'});
 changed(priceKey,{'1000332':'30000','984':'20000','1000322':'5000'});
 assertCheaper(materialControl,'direct');
 assert.equal(materialControl.value,'exchange');
 changed(priceKey,{'1000332':'35000','984':'20000','1000322':'5000'});
 assertCheaper(materialControl,null);
 assert.equal(materialControl.value,'exchange');
 changed(priceKey,{'1000332':'884000','984':'20000'});
 assertCheaper(materialControl,null);
 assert.equal(materialControl.value,'exchange');
 changed(priceKey,{'1000332':'884000','984':'20000','1000322':'5000'});
 assertCheaper(materialControl,'exchange');
 assert.equal(materialControl.value,'exchange');
 assert.deepEqual(JSON.parse(stored.get('ro-budget-item-priorities-v1')),{'1000332':'exchange'});
 const subtotals=()=>find(root,n=>n.class==='budget-report-subtotal').map(n=>n.textContent);
 const reportBody=()=>find(root,n=>n.class?.split(' ').includes('budget-material-table'))[0].children[1];
 assert.deepEqual(subtotals().slice(0,3),['140,000','35,000','70,000']);
 assert.deepEqual(find(reportBody(),n=>n['data-item-id']).map(n=>n['data-item-id']),['984','984','1000322','1000322']);
 assert.ok(find(find(root,n=>n.class==='budget-price-grid')[0],n=>n['data-item-id']==='984').length);
 const grid=()=>find(root,n=>n.class==='budget-price-grid')[0];
 const materialCard=id=>find(grid(),n=>n['data-material-id']===id)[0];
 const ids=()=>grid().children.map(n=>n['data-material-id']);
 const ingredients=id=>find(materialCard(id),n=>n.class==='budget-material-ingredients')[0];
 assert.equal(find(root,n=>n.class==='budget-material-strategies').length,0);
 assert.equal(new Set(ids()).size,ids().length);
 assert.equal(find(grid(),n=>n['data-item-id']==='1000332').length,1);
 assert.equal(materialCard('1000332')['data-acquisition'],'exchange');
 assert.ok(find(materialCard('1000332'),n=>n===materialControl).length);
 assert.match(find(materialCard('1000332'),n=>n.class==='budget-price-link-value')[0].textContent,/35,000$/);
 assert.equal(ingredients('1000332').hidden,false);
 assert.deepEqual(find(ingredients('1000332'),n=>n['data-ingredient-id']).map(n=>n['data-ingredient-id']),['984','1000322']);
 // A fallback route retains the actual exchange cost but only explicit
 // exchange priority expands ingredients or their exclusion controls.
 const fallbackValue=id=>find(materialCard(id),n=>n.class==='budget-price-fallback-value')[0];
 assert.equal(gemControl.value,'direct');
 assert.equal(materialCard('1000325')['data-acquisition'],'exchange');
 assert.equal(ingredients('1000325').hidden,true);
 assert.equal(ingredients('1000325').children.length,0);
 assert.equal(fallbackValue('1000325').text,'—q.budgetExchangeFallback');
 assert.equal(unpriced(materialCard('1000325'))[0]['aria-label'],'q.budgetMarketUnpriced');
 assert.equal(unpriced(materialCard('1000332')).length,0);
 changed(priceKey,{'1000332':'884000','984':'20000','1000322':'5000','720':'3000'});
 assert.equal(fallbackValue('1000325').text,'478,000q.budgetExchangeFallback');
 assert.equal(ingredients('1000325').hidden,true);
 assertCheaper(gemControl,null); // no market price, so no comparison
 changed(priceKey,{'1000332':'884000','984':'20000','1000322':'5000','720':'3000','1000325':'900000'});
 assert.equal(materialCard('1000325')['data-acquisition'],'direct');
 assert.equal(fallbackValue('1000325'),undefined);
 assert.equal(unpriced(materialCard('1000325')).length,0);
 assert.equal(find(materialCard('1000325'),n=>n.class==='budget-price-link-value')[0].textContent,'900,000');
 assertCheaper(gemControl,'exchange');
 assert.equal(gemControl.value,'direct');
 const childLink=find(ingredients('1000332'),n=>n['data-item-id']==='984')[0];
 childLink.onclick({stopPropagation(){}});
 await new Promise(r=>setImmediate(r));assert.deepEqual(opened.at(-1),['984',{focusPrice:true}]);
 assert.equal(calls.length,1);
 changed(priceKey,{'1000332':'884000','984':'20000'});
 assert.deepEqual(subtotals().slice(0,3),['140,000','0','70,000']);
 assert.equal(unpriced(reportBody().children[1]).length,1);
 assert.equal(unpriced(reportBody().children[0]).length,0);
 changed(priceKey,{'1000332':'884000','984':'20000','1000322':'5000'});
 set(materialPriority,'direct');
 assert.equal(subtotals()[0],'6,188,000');
 assert.equal(materialCard('1000332')['data-acquisition'],'direct');
 assert.equal(ingredients('1000332').hidden,true);assert.equal(ingredients('1000332').children.length,0);
 assert.equal(find(materialCard('1000332'),n=>n.class==='budget-price-link-value')[0].textContent,'884,000');
 assert.equal(get(materialPriority),materialControl);
 assert.equal(new Set(ids()).size,ids().length);
 changed(priceKey,{'984':'20000','1000322':'5000'});
 assert.deepEqual(subtotals().slice(0,3),['140,000','35,000','70,000']);
 assert.equal(materialCard('1000332')['data-acquisition'],'exchange');
 assert.equal(ingredients('1000332').hidden,true);
 assert.equal(fallbackValue('1000332').text,'35,000q.budgetExchangeFallback');
 assert.equal(unpriced(materialCard('1000332'))[0]['aria-label'],'q.budgetMarketUnpriced');
 assertCheaper(materialControl,null);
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
 find(find(root,n=>n.class==='refinement-shadow-info')[0],n=>n['data-item-id']==='8001')[0].onclick({stopPropagation(){}});
 await new Promise(r=>setImmediate(r));assert.deepEqual(opened.at(-1),['8001',{focusPrice:true}]);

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
 assert.ok(jump.children[1].children.some(n=>n.value===6585));assert.ok(!jump.children[1].children.some(n=>n.value===22931));assert.ok(!jump.children[1].children.some(n=>n.value===6584));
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
 const strategy=[{from:{grade:0,refine:8},method:'refineBlessed',itemId:7620},{from:{grade:0,refine:7},method:'specialRefine',itemId:6228}];
 const advancedStrategy=[
  {from:{grade:1,refine:0},method:'refine',itemId:1000332},
  {from:{grade:0,refine:9},method:'grade',itemId:1000325},
  {from:{grade:0,refine:10},method:'grade',itemId:1000325}, // valid receipt states, not reachable from chosen policy
  {from:{grade:0,refine:11},method:'grade',itemId:1000325},
  {from:{grade:0,refine:8},method:'refineBlessed',itemId:1000334},
  {from:{grade:0,refine:7},method:'refine',itemId:1000332}
 ];
 const hammerStrategy=[
  {from:{grade:0,refine:7},method:'refine',itemId:6241},
  {from:{grade:0,refine:6},method:'hammer',itemId:23436},
  {from:{grade:0,refine:0},method:'hammer',itemId:23436}
 ];
 const action=(grade,refine,method,itemId,extra={})=>({from:{grade,refine},method,selectedItemId:String(itemId),attempts:'1.00',successes:'1.00',failures:'0.00',failure:{kind:'stay'},weight:100,range:100,...extra});
 const actionsFor=profile=>profile==='weapon5'?[action(0,7,'refine',1000332),action(0,8,'refineBlessed',1000334,{attempts:'0.00'}),action(0,9,'grade',1000325),action(1,0,'refine',1000332)]:profile==='shadowArmor'?[action(0,0,'hammer',23436),action(0,7,'refine',6241)]:[action(0,7,'specialRefine',6228,{specialItemId:'6228',successRefine:9})];
 const options={profiles:data.profiles,gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,specialRules:data.special_rules,blessingItemId:6635,equipment:[],materialNames:{6228:'武器精煉能力+9券',1000332:'乙太神之金屬',984:'神之金屬'},exchangeCosts:{1000332:{materials:{984:'1',1000322:'1'},zeny:'10000'}}};
 const adapter={options:async()=>options,openItem:async()=>{},budgetBegin:async()=> 'trial',budgetCancel:async()=>{},budget:async(request)=>{requests.push(request);if(request.hammer&&request.optimization?.excludedItems.includes(request.hammer.itemId))throw Error('excludedMaterialsNoPath');return {materials:[{itemId:'6228',name:'精煉券',quantity:request.method==='simulation'?'1':'1.00'}],actions:actionsFor(request.profileId),attempts:'1',baseEquipmentCount:'0',optimization:{strategy:request.profileId==='weapon5'?advancedStrategy:request.profileId==='shadowArmor'?hammerStrategy:strategy,unpricedCandidates:1,unpricedBase:false,expectedCost:{numerator:'3001',denominator:'3',roundedZeny:'1000'}},...(request.profileId==='shadowArmor'?{hammer:{targetRefine:7,outcomes:Array(11).fill('0'),downgrades:'0',otherFailures:'0'}}:{})};}};
 await openRefinementTool({element:node,t:(key,p)=>key==='q.budgetPriceTotal'||key==='q.budgetPricePartial'?key+':'+p.amount:key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const get=key=>find(root,n=>n['aria-label']===key)[0],btn=key=>find(root,n=>n.tag==='button'&&n.text===key)[0];
 const mode=get('refine.routeMode');mode.value='minimum';mode.onchange();
 assert.equal(btn('q.budgetSimulation').disabled,true);
 assert.equal(find(root,n=>n.class==='refinement-matrix')[0].hidden,true);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[0].optimization.unitPrices['6228'],'100');assert.equal(requests[0].optimization.strategy,undefined);
 assert.equal(btn('q.budgetSimulation').disabled,false);
 const totals=()=>find(root,n=>n.class==='budget-report-total');
 assert.equal(totals()[0].textContent,'q.budgetPriceTotal:1,000');
 assert.equal(find(root,n=>n.class==='budget-report-subtotal')[0].textContent,'100');
 const policy=()=>find(root,n=>n.class==='refinement-strategy')[0];
 const rows=()=>find(policy(),n=>n.class==='refinement-matrix refinement-strategy-matrix')[0].children;
 assert.equal(policy().open,true);assert.equal(policy().hidden,false);
 assert.deepEqual(rows().map(r=>r.children[0].text),['+7 → +9']);
 assert.deepEqual(find(policy(),n=>n['data-item-id']).map(n=>n['data-item-id']),['6228']);
 assert.ok(find(root,n=>n.class==='refinement-strategy-slot')[0].children.includes(policy()));
 assert.equal(find(policy(),n=>n.tag==='select').length,0);
 btn('q.budgetSimulation').onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(requests[1].optimization.strategy,strategy);
 assert.deepEqual(requests[1].optimization.unitPrices,requests[0].optimization.unitPrices);
 assert.equal(find(root,n=>n.class==='refinement-strategy').length,1);
 assert.equal(policy().hidden,false);

 storage.set('ro-budget-zeny-prices-v1',JSON.stringify({'6228':'200'}));for(const f of listeners)f({key:'ro-budget-zeny-prices-v1'});
 assert.equal(btn('q.budgetSimulation').disabled,true);
 assert.equal(policy().hidden,true);
 assert.equal(totals()[0].textContent,'q.budgetPriceTotal:200');
 mode.value='custom';mode.onchange();assert.equal(find(root,n=>n.class==='refinement-matrix')[0].hidden,false);
 assert.equal(btn('q.budgetSimulation').disabled,false);
 storage.set('ro-budget-zeny-prices-v1',JSON.stringify({'984':'20'}));for(const f of listeners)f({key:'ro-budget-zeny-prices-v1'});
 get('refine.profile').value='weapon5';get('refine.profile').onchange();
 mode.value='minimum';mode.onchange();btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests[2].optimization.unitPrices['1000332'],'10020');
 assert.ok(requests[2].optimization.incompleteItems.includes(1000332));
 assert.deepEqual(rows().map(r=>r.children[0].text),['N +7 → N +8','N +8 → N +9','N +9 → D +0','D +0 → D +1']);
 const blessed=rows().find(r=>r['data-route-refine']===8);
 assert.equal(find(blessed,n=>n.type==='checkbox')[0].checked,true);
 assert.equal(find(blessed,n=>n.type==='checkbox')[0].disabled,true);
 assert.equal(rows().filter(r=>r['data-route-method']==='grade').length,1);
 assert.equal(rows().some(r=>r['data-route-refine']===10||r['data-route-refine']===11),false);
 assert.deepEqual(find(policy(),n=>n['data-item-id']).map(n=>n['data-item-id']),['1000332','1000334','1000325','1000332']);
 get('refine.profile').value='shadowArmor';get('refine.profile').onchange();
 const hammer=get('refine.useHammer');hammer.checked=true;hammer.onchange();
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(rows().map(r=>r.children[0].text),['+0 → refine.strategyHammerTarget','+7 → +8']);
 assert.deepEqual(find(policy(),n=>n['data-item-id']).map(n=>n['data-item-id']),['23436','6241']);

 // Material exclusions are automatic-mode constraints, not price edits.
 const exclusion=id=>find(root,n=>n['data-exclude-material']===id)[0];
 const toggle=(id,checked)=>{const field=exclusion(id);assert.ok(field);field.checked=checked;field.onchange({target:field});};
 toggle('23436',true);
 assert.equal(btn('q.budgetSimulation').disabled,true);
 assert.equal(policy(),undefined);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.ok(requests.at(-1).optimization.excludedItems.includes(23436));
 assert.equal(find(root,n=>n.role==='status')[0].textContent,'refine.error.excludedMaterialsNoPath');
 assert.equal(policy(),undefined);
 assert.equal(exclusion('23436').checked,true);
 mode.value='custom';mode.onchange();
 assert.equal(find(root,n=>n['data-exclude-material']).length,0);
 mode.value='minimum';mode.onchange();
 assert.equal(exclusion('23436').checked,true);
 get('refine.profile').value='weapon5';get('refine.profile').onchange();
 // A canonical item and its chosen recipe ingredient can both be excluded independently.
 assert.ok(exclusion('1000332'));
 assert.equal(exclusion('984'),undefined);
 const priority=get('乙太神之金屬 q.budgetPricePriority');
 priority.value='exchange';priority.onchange();
 assert.ok(exclusion('984'));
 const grid=find(root,n=>n.class==='budget-price-grid')[0];
 const card=find(grid,n=>n['data-material-id']==='1000332')[0];
 assert.ok(find(card,n=>n['data-item-id']==='1000332').length===1);
 assert.ok(find(card,n=>n['data-exclude-material']==='1000332').length===1);
 assert.ok(find(card,n=>n.tag==='select').length===1);
 assert.equal(find(root,n=>n.class==='budget-material-strategies').length,0);
 toggle('984',true);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.ok(requests.at(-1).optimization.excludedItems.includes(1000332));
 assert.equal(requests.at(-1).optimization.unitPrices['1000332'],'10020');
 // Collapsing fallback ingredients does not silently erase exclusions
 // from the actual acquisition route or change the optimization cost.
 priority.value='direct';priority.onchange();
 assert.equal(exclusion('984'),undefined);
 assert.equal(card['data-acquisition'],'exchange');
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.ok(requests.at(-1).optimization.excludedItems.includes(1000332));
 assert.equal(requests.at(-1).optimization.unitPrices['1000332'],'10020');
 priority.value='exchange';priority.onchange();
 assert.equal(exclusion('984').checked,true);
 priority.value='direct';priority.onchange();
 // Explicit direct purchase is not blocked by an excluded exchange ingredient.
 storage.set('ro-budget-zeny-prices-v1',JSON.stringify({'984':'20','1000332':'50'}));for(const f of listeners)f({key:'ro-budget-zeny-prices-v1'});
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.ok(!requests.at(-1).optimization.excludedItems.includes(1000332));
 toggle('1000332',true);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.ok(requests.at(-1).optimization.excludedItems.includes(1000332));
 assert.equal(requests.at(-1).optimization.unitPrices['1000332'],'50');
});

test('legacy voucher bases start at +0 with unique level-sorted vouchers and no gift packaging',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{
  const n={tag,...props,children:[...children],append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'');},addEventListener(){},setAttribute(k,v){this[k]=String(v);},remove(){}};
  if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');return n;
 };
 globalThis.localStorage={getItem:()=>null,setItem(){}};
 globalThis.addEventListener=()=>{};globalThis.removeEventListener=()=>{};
 const root=node('root'),requests=[];
 const options={profiles:data.profiles,gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,specialRules:data.special_rules,blessingItemId:data.blessing_item_id,equipment:[],materialNames:{}};
 const adapter={options:async()=>options,openItem:async()=>{},budget:async request=>{requests.push(request);return {materials:[],actions:[],attempts:'0',baseEquipmentCount:'0',...(request.optimization?{optimization:{strategy:[],unpricedCandidates:0,unpricedBase:false}}:{})};}};
 await openRefinementTool({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const get=key=>find(root,n=>n['aria-label']===key)[0];
 const set=(key,value)=>{const f=get(key);f.value=String(value);(f.oninput??f.onchange)();};
 const stage=level=>find(root,n=>n.class==='refinement-stage-row'&&n.children[0].textContent.startsWith('+'+level+' →'))[0];
 const prices=()=>find(find(root,n=>n.class==='budget-price-grid')[0],n=>n['data-item-id']).map(n=>Number(n['data-item-id']));
 const math=()=>find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0];
 for(const profile of ['weapon1','weapon2','weapon3','weapon4','armor1']){
  set('refine.profile',profile);set('refine.routeMode','custom');assert.equal(get('refine.initial').value,'0');
  const allVouchers=data.special_rules.filter(r=>r.profile_ids?.includes(profile)&&r.output.kind==='fixed');
  const giftIds=new Set([22909,22910,22911,22912,22913,22915,22916,22917,22918,22919,22920,22921,22922,22923,22924,22925,22926,22927,22928,22930,22931,22932,22933,22934,22935,22936,22937,22938,22943,22944]);
  for(let level=5;level<=19;level++){
   const rows=allVouchers.filter(r=>r.output.refine===level);
   assert.equal(rows.length,1);assert.ok(!giftIds.has(rows[0].item_id));
   assert.deepEqual(rows[0].materials,[{item_id:rows[0].item_id,quantity:1}]);
  }
  const vouchers=allVouchers.filter(r=>r.output.refine<=12).sort((a,b)=>a.output.refine-b.output.refine);
  const ids=vouchers.map(r=>r.item_id),voucher=vouchers.find(r=>r.output.refine===7).item_id;
  const starter=stage(0);assert.ok(starter);
  assert.deepEqual(starter.children[1].children.map(n=>n.value).filter(id=>ids.includes(id)),ids);
  assert.ok(starter.children[1].children.some(n=>!ids.includes(n.value)));
  assert.equal(starter.children[1].value,String(voucher));assert.equal(starter.children[0].textContent,'+0 → +7');
  math().onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).initialRefine,0);
  assert.deepEqual(requests.at(-1).selections[0],{itemId:voucher,blessing:false});
  set('refine.routeMode','minimum');assert.deepEqual(prices().filter(id=>ids.includes(id)),ids);
  assert.ok(prices().every(id=>!giftIds.has(id)));
  math().onclick();await new Promise(r=>setImmediate(r));
  assert.ok(Object.hasOwn(requests.at(-1).optimization.unitPrices,String(voucher)));
  assert.ok([...giftIds].every(id=>!Object.hasOwn(requests.at(-1).optimization.unitPrices,String(id))));
  set('refine.initial',7);assert.ok(!prices().includes(voucher));
  math().onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).initialRefine,7);
  assert.ok(!Object.hasOwn(requests.at(-1).optimization.unitPrices,String(voucher)));
  set('refine.routeMode','custom');assert.equal(stage(0),undefined);
 }
});

test('legacy lower base price follows selected refine and no blessing unlocks actual recovery candidates',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{const n={tag,...props,children:[...children],append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'');},addEventListener(){},setAttribute(k,v){this[k]=String(v);},remove(){}};if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');return n;};
 globalThis.localStorage={getItem:()=>null,setItem(){}};globalThis.addEventListener=()=>{};globalThis.removeEventListener=()=>{};
 const root=node('root'),requests=[];
 const options={profiles:data.profiles,gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,specialRules:data.special_rules,blessingItemId:data.blessing_item_id,equipment:[],materialNames:{}};
 const adapter={options:async()=>options,openItem:async()=>{},budget:async request=>{requests.push(request);const actions=request.optimization?.excludedItems.includes(data.blessing_item_id)?[{from:{grade:0,refine:10},method:'refine',attempts:'6.00',successes:'1.00',failures:'5.00',stayFailures:'0.00',dropFailures:'2.50',breakFailures:'2.50',otherFailures:'0.00',failure:{kind:'mixed',refine:7,breakWeight:1,range:2},weight:16,range:200}]:[];return {materials:[],actions,attempts:actions.length?'6.00':'0',baseEquipmentCount:actions.length?'3.50':'0',optimization:{strategy:[],unpricedCandidates:0,unpricedBase:false}};}};
 await openRefinementTool({element:node,t:(key,p)=>key==='refine.mixedFailureAssumption'?JSON.stringify(p):key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const get=key=>find(root,n=>n['aria-label']===key)[0];
 const set=(key,value)=>{const f=get(key);f.value=String(value);(f.oninput??f.onchange)();};
 const math=()=>find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0];
 const exclusions=id=>find(root,n=>n['data-exclude-material']===String(id))[0];
 set('refine.profile','armor1');set('refine.initial',5);set('refine.goal',14);set('refine.routeMode','minimum');
 const price=get('refine.legacyBaseState');assert.ok(price);price.value='12345';price.oninput({target:price});assert.equal(price.value,'12,345');
 math().onclick();await new Promise(r=>setImmediate(r));assert.equal(requests.at(-1).initialRefine,5);assert.equal(requests.at(-1).optimization.basePrice,'12345');
 set('refine.initial',8);assert.equal(price.value,'');assert.ok(!exclusions(6234));
 const bless=exclusions(data.blessing_item_id);assert.ok(bless);bless.checked=true;bless.onchange({target:bless});
 assert.ok(exclusions(6234)); // downgrade to +6 can require a +7 voucher.
 math().onclick();await new Promise(r=>setImmediate(r));assert.ok(requests.at(-1).optimization.excludedItems.includes(data.blessing_item_id));assert.equal(requests.at(-1).initialRefine,8);
 const mixedRow=find(root,n=>n.tag==='table'&&n.class.includes('enchant-budget-actions'))[0].children[1].children[0];
 assert.deepEqual(mixedRow.children.slice(-3).map(n=>n.text),['0.00','2.50','2.50']);
 assert.ok(find(root,n=>n.tag==='p'&&n.text===JSON.stringify({levels:3,breakRate:'50',dropRate:'50'})).length);
 set('refine.routeMode','custom');
 const row=find(root,n=>n.class==='refinement-stage-row'&&n.children[0].textContent==='+8 → +9')[0];
 assert.ok(row);assert.equal(row.children[3].children[0].disabled,false);
});

test('minimum no-break guard is independent of prices and invalidates the strategy receipt',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{const n={tag,...props,children:[...children],append(...v){this.children.push(...v)},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'')},addEventListener(){},setAttribute(k,v){this[k]=String(v)},remove(){}};if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');return n;};
 globalThis.localStorage={getItem:()=>null,setItem(){}};
 globalThis.addEventListener=()=>{};globalThis.removeEventListener=()=>{};
 const root=node('root'),requests=[];
 const options={profiles:data.profiles,gradeSteps:data.grade_steps,shadowHammers:data.shadow_hammers,specialRules:data.special_rules,blessingItemId:6635,equipment:[],materialNames:{}};
 const strategy=[{from:{grade:0,refine:4},method:'specialRefine',itemId:6456}];
 const adapter={options:async()=>options,openItem:async()=>{},budgetBegin:async()=> 'trial',budgetCancel:async()=>{},budget:async request=>{
  requests.push(request);
  if(request.optimization?.forbidBreak&&request.goalRefine>14&&request.profileId!=='weapon5')throw Error('noBreakPath');
  return {materials:[],actions:[],attempts:'0',baseEquipmentCount:'0',...(request.optimization?{optimization:{strategy,unpricedCandidates:1,unpricedBase:true}}:{})};
 }};
 await openRefinementTool({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const get=key=>find(root,n=>n['aria-label']===key)[0],btn=key=>find(root,n=>n.tag==='button'&&n.text===key)[0];
 const set=(key,value)=>{const n=get(key);n.value=String(value);(n.oninput??n.onchange)();};
 const guard=get('refine.noBreak');
 assert.equal(find(root,n=>n.class==='check refinement-no-break')[0].hidden,true);
 assert.equal(guard.checked,false);
 set('refine.routeMode','minimum');
 assert.equal(guard.disabled,false);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests.at(-1).optimization.forbidBreak,false);
 assert.equal(requests.at(-1).optimization.basePrice,null);
 assert.equal(btn('q.budgetSimulation').disabled,false);
 guard.checked=true;guard.onchange({target:guard});
 assert.equal(btn('q.budgetSimulation').disabled,true);
 assert.equal(find(root,n=>n.class==='refinement-strategy').length,0);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests.at(-1).optimization.forbidBreak,true);
 assert.equal(requests.at(-1).optimization.basePrice,null);
 assert.equal(btn('q.budgetSimulation').disabled,false);
 btn('q.budgetSimulation').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests.at(-1).optimization.forbidBreak,true);
 assert.deepEqual(requests.at(-1).optimization.strategy,strategy);
 set('refine.goal',15);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(find(root,n=>n.role==='status')[0].textContent,'refine.error.noBreakPath');
 assert.equal(guard.checked,true);assert.equal(btn('q.budgetSimulation').disabled,true);
 assert.equal(get('refine.initial').value,'14'); // legacy high basis is also +14
 const warning=find(root,n=>n.class==='muted refinement-high-warning')[0];
 for(const id of ['weapon1','weapon2','weapon3','weapon4','armor1']){
  set('refine.profile',id);set('refine.goal',15);
  assert.equal(warning.hidden,false);
  assert.equal(warning.textContent,'refine.highMixedRiskWarning');
  assert.equal(get('refine.initial').value,'14');
 }
 for(const id of ['shadowArmor','shadowWeapon']){
  set('refine.profile',id);set('refine.goal',7);
  assert.equal(warning.hidden,false);assert.equal(warning.textContent,'refine.shadowBreakWarning');
  assert.equal(guard.disabled,true);assert.equal(find(root,n=>n.class==='check refinement-no-break')[0].hidden,true);
  btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).optimization.forbidBreak,false);
  const hammer=get('refine.useHammer');hammer.checked=true;hammer.onchange();
  assert.equal(guard.disabled,true);assert.equal(find(root,n=>n.class==='check refinement-no-break')[0].hidden,true);
  btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).optimization.forbidBreak,false);
  assert.equal(requests.at(-1).hammer.targetRefine,7);
  set('refine.goal',10);
  assert.equal(guard.disabled,false);assert.equal(find(root,n=>n.class==='check refinement-no-break')[0].hidden,false);
  btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).optimization.forbidBreak,true);
  assert.equal(requests.at(-1).hammer.targetRefine,7);
  guard.checked=false;guard.onchange({target:guard});
  assert.equal(btn('q.budgetSimulation').disabled,true);
  btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).optimization.forbidBreak,false);
  guard.checked=true;guard.onchange({target:guard});
  btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
  btn('q.budgetSimulation').onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).optimization.forbidBreak,true);
  assert.deepEqual(requests.at(-1).optimization.strategy,strategy);
  hammer.checked=false;hammer.onchange();
  assert.equal(guard.disabled,true);
  btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
  assert.equal(requests.at(-1).optimization.forbidBreak,false);
  set('refine.goal',4);assert.equal(warning.hidden,true);
  assert.equal(guard.disabled,true);
 }
 set('refine.profile','armor2');set('refine.goal',15);
 assert.equal(warning.hidden,false);assert.match(warning.textContent,/refine.highBreakWaiver/);
 set('refine.profile','weapon5');set('refine.goal',15);
 assert.equal(get('refine.initial').value,'14');
 assert.equal(warning.hidden,false);
 assert.match(warning.textContent,/refine.highBreakWaiver/);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests.at(-1).initialRefine,14);
 assert.equal(requests.at(-1).optimization.forbidBreak,true); // receipt records user choice
 assert.equal(btn('q.budgetSimulation').disabled,false);
 set('refine.goal',14);assert.equal(warning.hidden,true);
 set('refine.routeMode','custom');
 assert.equal(guard.disabled,true);assert.equal(find(root,n=>n.class==='check refinement-no-break')[0].hidden,true);
 btn('q.budgetMath').onclick();await new Promise(r=>setImmediate(r));
 assert.equal(requests.at(-1).optimization,undefined);
});
