import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

test('actual item window entry opens exact ID, browses pages, and rejects missing ID instead of substituting a similar item',async()=>{
 const calls=[],events=new Map(),id='9007199254740993';let requested=id,deferredRelated=null,focusPrice=false,deferredDetail=null,focusCount=0;
 const node=(tag='node')=>({tag,children:[],style:{setProperty(){}},dataset:{},attrs:{},handlers:{},value:'',textContent:'',disabled:false,
  append(...nodes){this.children.push(...nodes);},replaceChildren(...nodes){this.children=nodes;},
  setAttribute(key,value){this.attrs[key]=value;if(key==='value')this.value=value;},hasAttribute(key){return Object.hasOwn(this.attrs,key);},
  addEventListener(name,fn){this.handlers[name]=fn;},querySelectorAll(){return [];},focus(){focusCount++;this.ownerDocument.activeElement=this;},select(){this.selectedText=true;},ownerDocument:null});
 const root=node('main'),documentElement=node('html');
 const doc={body:node('body'),documentElement,createElement(tag){const n=node(tag);n.ownerDocument=doc;return n;},createTextNode(text){return Object.assign(node('#text'),{textContent:text});},createDocumentFragment(){return node('#fragment');},getElementById:()=>root,addEventListener(){},querySelectorAll(){return [];}};
 root.ownerDocument=doc;doc.body.nodeType=1;doc.body.append(root);
 globalThis.document=doc;const stored=new Map();globalThis.localStorage={getItem:key=>stored.get(key)??null,setItem:(key,value)=>stored.set(key,value)};globalThis.matchMedia=()=>({matches:false,addEventListener(){}});
 globalThis.addEventListener=()=>{};globalThis.MutationObserver=class{observe(){}};
 globalThis.getComputedStyle=()=>({getPropertyValue:()=> '#f3f3f3'});globalThis.requestAnimationFrame=fn=>setImmediate(fn);
 globalThis.__TAURI__={event:{listen:async(name,fn)=>{events.set(name,fn);}},core:{invoke:async(name,args)=>{
  calls.push({name,args});
  if(name==='item_reference_context')return {id:requested,windowGeneration:1,focusPrice};
  if(name==='item_reference_search')return {rows:[{id,name:'Test item'}],offset:args.offset,total:101,truncated:args.offset===0};
  if(name==='item_reference_related'){const result={rows:[{kind:'reform',targetId:'501',routeId:'77',targetLabel:'Base item',routeLabel:'Reform recipe',roles:['material']}],total:1,offset:0};if(deferredRelated){await deferredRelated;}return {...result,offset:args.offset};}
  if(name==='item_reference_detail'){if(deferredDetail)await deferredDetail;return {id,name:'Test item',description:['^FF0000Ability^000000'],truncated:false,equipment:true,exchangeCost:{materials:{984:'1',1000322:'1'},zeny:'10000'},exchangeMaterialNames:{984:'神之金屬',1000322:'乙太星塵'}};}
 }}};
 await import('../ui/item-window.js');
 await new Promise(resolve=>setImmediate(resolve));
 const all=element=>[element,...element.children.flatMap(all)],find=fn=>all(root).find(fn);
 const list=find(n=>n.tag==='select'),external=find(n=>n.tag==='button'&&n.textContent.includes('外部')),next=find(n=>n.tag==='button'&&n.textContent==='下一頁');
 assert.equal(list.value,id);
 assert.equal(calls.find(c=>c.name==='item_reference_search').args.query,'"'+id+'"');
 assert.equal(external.disabled,false);
 const priceKey='ro-budget-zeny-prices-v1';
 const field=find(n=>n.tag==='input'&&n.attrs['aria-label']==='Test item +0／N 階價格（Zeny）');
 const save=find(n=>n.tag==='button'&&n.attrs['aria-label']==='儲存 Test item');
 assert.ok(field);assert.equal(focusCount,0);assert.equal(save.disabled,true);assert.equal(field.attrs.placeholder,'（未定價）');
 field.value=' 884000 ';field.handlers.input({target:field});assert.equal(field.value,'884,000');assert.equal(stored.has(priceKey),false);
 const leaf=find(n=>n.tag==='input'&&n.attrs['aria-label']==='神之金屬 單價（Zeny）');assert.ok(leaf);
 const leafSave=find(n=>n.tag==='button'&&n.attrs['aria-label']==='儲存 神之金屬');
 leaf.value='20';leaf.handlers.input({target:leaf});assert.equal(stored.has(priceKey),false);
 const enter=(input,extra={})=>{let prevented=false,stopped=false;input.handlers.keydown({key:'Enter',preventDefault(){prevented=true;},stopPropagation(){stopped=true;},...extra});return {prevented,stopped};};
 assert.deepEqual(enter(field,{isComposing:true}),{prevented:false,stopped:false});assert.equal(stored.has(priceKey),false);
 assert.deepEqual(enter(field,{key:'Escape'}),{prevented:false,stopped:false});assert.equal(stored.has(priceKey),false);
 assert.deepEqual(enter(field),{prevented:true,stopped:true});assert.deepEqual(JSON.parse(stored.get(priceKey)),{[id]:'884000'});assert.equal(save.disabled,true);
 assert.equal(leaf.value,'20');assert.equal(leafSave.disabled,false);
 enter(leaf);assert.deepEqual(JSON.parse(stored.get(priceKey)),{[id]:'884000','984':'20'});
 field.value='1';field.handlers.input({target:field});assert.equal(save.disabled,true);enter(field);assert.equal(JSON.parse(stored.get(priceKey))[id],'884000');
 field.value='0';field.handlers.input({target:field});assert.equal(JSON.parse(stored.get(priceKey))[id],'884000');
 enter(field);assert.deepEqual(JSON.parse(stored.get(priceKey)),{'984':'20'});
 field.value='50';field.handlers.input({target:field});
 const originalSet=globalThis.localStorage.setItem;globalThis.localStorage.setItem=()=>{throw Error('quota');};
 save.handlers.click();assert.equal(save.disabled,false);assert.deepEqual(JSON.parse(stored.get(priceKey)),{'984':'20'});
 globalThis.localStorage.setItem=originalSet;
 save.handlers.click();assert.equal(save.disabled,true);assert.deepEqual(JSON.parse(stored.get(priceKey)),{[id]:'50','984':'20'});
 field.value='';field.handlers.input({target:field});save.handlers.click();assert.deepEqual(JSON.parse(stored.get(priceKey)),{'984':'20'});
 
 assert.ok(calls.some(c=>c.name==='item_reference_detail'&&c.args.id===id));
 assert.ok(calls.some(c=>c.name==='item_reference_ready'));
 const related=find(n=>n.attrs['aria-label']==='相關事項');assert.equal(related.hidden,false);
 const toggle=find(n=>n.className==='item-reference-related-toggle'),body=find(n=>n.className==='item-reference-related-body');
 assert.equal(toggle.attrs['aria-expanded'],'false');assert.equal(body.hidden,true);
 assert.equal(calls.filter(c=>c.name.startsWith('item_reference_related')).length,0,'price editing must not load optional catalog');
 await toggle.handlers.click();assert.equal(toggle.attrs['aria-expanded'],'true');assert.equal(body.hidden,false);
 assert.deepEqual(calls.slice(-2),[{name:'item_reference_related_scope',args:{active:true,windowGeneration:1}},{name:'item_reference_related',args:{id,offset:0}}]);
 const link=find(n=>n.className==='item-reference-related-link');assert.ok(link);
 await link.handlers.click();assert.deepEqual(calls.at(-1),{name:'item_reference_related_open',args:{id,kind:'reform',targetId:'501',routeId:'77'}});
 toggle.handlers.click();await new Promise(resolve=>setImmediate(resolve));
 assert.equal(body.hidden,true);assert.equal(find(n=>n.className==='item-reference-related-link'),undefined);
 assert.deepEqual(calls.at(-1),{name:'item_reference_related_scope',args:{active:false,windowGeneration:1}});
 // Collapse while the catalog query is in flight. No stale content can
 // reappear; the scope is released without waiting for the query to finish.
 let finishRelated;deferredRelated=new Promise(resolve=>{finishRelated=resolve;});
 const pending=toggle.handlers.click();await new Promise(resolve=>setImmediate(resolve));
 assert.equal(calls.at(-1).name,'item_reference_related');
 toggle.handlers.click();await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(calls.at(-1),{name:'item_reference_related_scope',args:{active:false,windowGeneration:1}});
 finishRelated();await pending;deferredRelated=null;
 assert.equal(body.hidden,true);assert.equal(find(n=>n.className==='item-reference-related-link'),undefined);
 await toggle.handlers.click();assert.equal(body.hidden,false);
 assert.ok(find(n=>n.className==='item-reference-related-link'));
 await external.handlers.click();assert.deepEqual(calls.at(-1),{name:'item_reference_link',args:{id}});
 await next.handlers.click();await new Promise(resolve=>setImmediate(resolve));
 assert.equal(calls.filter(c=>c.name==='item_reference_search').at(-1).args.offset,100);
 assert.equal(related.hidden,true);assert.equal(body.hidden,true);assert.ok(calls.some(c=>c.name==='item_reference_related_scope'&&c.args.active===false));
 const card=find(n=>n.tag==='button'&&n.textContent==='卡片');card.handlers.click();await new Promise(resolve=>setImmediate(resolve));
 assert.equal(card.attrs['aria-pressed'],'true');
 const cardPart=find(n=>n.tag==='select'&&n.attrs['aria-label']==='部位');cardPart.value='upper_middle_lower';cardPart.handlers.change();await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(calls.filter(c=>c.name==='item_reference_search').at(-1).args,{query:'"'+id+'"',offset:0,category:'card',slot:'upper_middle_lower'});
 assert.ok(cardPart.children.some(n=>n.value==='upper_middle_lower'&&n.textContent==='頭具'));
 assert.ok(cardPart.children.every(n=>!['10','11','12'].includes(String(n.value))));
 cardPart.value='accessory_all';cardPart.handlers.change();await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(calls.filter(c=>c.name==='item_reference_search').at(-1).args,{query:'"'+id+'"',offset:0,category:'card',slot:'accessory_all'});
 find(n=>n.tag==='button'&&n.textContent==='裝備').handlers.click();await new Promise(resolve=>setImmediate(resolve));
 find(n=>n.tag==='button'&&n.textContent==='武器').handlers.click();await new Promise(resolve=>setImmediate(resolve));
 const weapon=find(n=>n.tag==='select'&&n.attrs['aria-label']==='武器類型');weapon.value='1';weapon.handlers.change();await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(calls.filter(c=>c.name==='item_reference_search').at(-1).args,{query:'"'+id+'"',offset:0,category:'weapon',weaponClass:1});
 find(n=>n.tag==='button'&&n.textContent==='服飾').handlers.click();await new Promise(resolve=>setImmediate(resolve));
 const costume=find(n=>n.tag==='select'&&n.attrs['aria-label']==='部位');
 assert.deepEqual(costume.children.map(n=>[String(n.value),n.textContent]),[['','全部部位'],['41','頭上'],['42','頭中'],['43','頭下'],['upper_middle','頭上中'],['middle_lower','頭中下'],['upper_lower','頭上下'],['upper_middle_lower','頭上中下'],['44','斗篷']]);
 costume.value='42';costume.handlers.change();await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(calls.filter(c=>c.name==='item_reference_search').at(-1).args,{query:'"'+id+'"',offset:0,category:'costume',slot:42});
 for(const group of ['upper_middle','middle_lower','upper_lower','upper_middle_lower']){
  assert.ok(costume.children.some(n=>n.value===group));costume.value=group;costume.handlers.change();await new Promise(resolve=>setImmediate(resolve));
  assert.deepEqual(calls.filter(c=>c.name==='item_reference_search').at(-1).args,{query:'"'+id+'"',offset:0,category:'costume',slot:group});
 }
 find(n=>n.tag==='button'&&n.textContent==='裝備').handlers.click();await new Promise(resolve=>setImmediate(resolve));
 find(n=>n.tag==='button'&&n.textContent==='防具').handlers.click();await new Promise(resolve=>setImmediate(resolve));
 const armor=find(n=>n.tag==='select'&&n.attrs['aria-label']==='部位');
 assert.ok(armor.children.some(n=>n.value==='accessory_all'&&n.textContent==='飾品（不限左右）'));
 armor.value='upper_middle_lower';armor.handlers.change();await new Promise(resolve=>setImmediate(resolve));
 assert.deepEqual(calls.filter(c=>c.name==='item_reference_search').at(-1).args,{query:'"'+id+'"',offset:0,category:'armor',slot:'upper_middle_lower'});
 requested='123';await events.get('ro-item-reference-context')();
 assert.equal(external.disabled,true);
 assert.ok(all(root).some(n=>n.textContent==='本機資料中沒有此 ID 的物品。'));
 assert.equal(calls.filter(c=>c.name==='item_reference_detail').length,1);
 // Reopening from a price control focuses the main numeric input and
 // selects the existing value, not an exchange component or search field.
 requested=id;focusPrice=true;await events.get('ro-item-reference-context')();
 await new Promise(resolve=>setImmediate(resolve));
 const focused=find(n=>n.tag==='input'&&n.attrs['aria-label']==='Test item +0／N 階價格（Zeny）');
 assert.equal(doc.activeElement,focused);assert.equal(focused.selectedText,true);assert.equal(focusCount,1);
 // Reopening the very same ID via an ordinary link is not a price edit.
 focusPrice=false;await events.get('ro-item-reference-context')();await new Promise(resolve=>setImmediate(resolve));
 assert.equal(focusCount,1);
 // A stale detail from a price link must not take focus after a later
 // ordinary open, even when the target ID happens to be identical.
 let finishDetail;deferredDetail=new Promise(resolve=>{finishDetail=resolve;});
 focusPrice=true;await events.get('ro-item-reference-context')();
 deferredDetail=null;focusPrice=false;await events.get('ro-item-reference-context')();
 finishDetail();await new Promise(resolve=>setImmediate(resolve));assert.equal(focusCount,1);

});
test('native item reference source fixes the all-item search semantics and allowed caller roles',async()=>{
 const source=await readFile(new URL('../src-tauri/src/item_window.rs',import.meta.url),'utf8');
 const core=await readFile(new URL('../../src/core/io/catalog_search.rs',import.meta.url),'utf8');
 assert.match(core,/pub fn item_reference_search[\s\S]*?all_items:\s*true/);assert.match(core,/pub fn item_reference_search[\s\S]*?eligible_only:\s*false/);
 assert.match(core,/category_matches && slot_matches && weapon_matches/);assert.match(source,/item_sources\(/);
 assert.match(source,/open_entry\(provider, "equipment", &id\)/);
 assert.match(source,/"tool-pet"/);assert.match(source,/require_child\(&window\)/);
 const opener=source.slice(source.indexOf('pub async fn item_reference_open('),source.indexOf('pub fn item_reference_context('));
 assert.doesNotMatch(opener,/open_scope\(/);
 const scope=source.slice(source.indexOf('pub fn item_reference_related_scope('),source.indexOf('pub async fn item_reference_related('));
 assert.match(scope,/require_child\(&window\)/);assert.match(scope,/open_scope\(&app, LABEL\)/);assert.match(scope,/close_scope\(&app, LABEL\)/);
});
