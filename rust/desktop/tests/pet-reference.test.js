import test from 'node:test';
import assert from 'node:assert/strict';
import {filterPets} from '../ui/views/pet-tool.js';
import {itemReference,itemReferenceId} from '../ui/views/item-reference.js';

test('pet lookup searches official and relation names and keeps exact categories',()=>{
 const pets=[{id:'9001',name:'波利蛋',category:'normal',description:['LUK+2'],food:{name:'蘋果汁'}},{id:'9134',name:'白色騎士寵物蛋',category:'evolved',evolutionMaterials:[{name:'善行雕塑'}]},{id:'9999',name:'no metadata',category:null}];
 assert.deepEqual(filterPets(pets,'蘋果汁','').map(p=>p.id),['9001']);
 assert.deepEqual(filterPets(pets,'善行雕塑','evolved').map(p=>p.id),['9134']);
 assert.equal(filterPets(pets,'善行雕塑','normal').length,0);
 assert.equal(filterPets(pets,'','').length,3);
 assert.deepEqual(filterPets(pets,'"9001"','').map(p=>p.id),['9001']);
 assert.deepEqual(filterPets(pets,'"波利蛋"','').map(p=>p.id),['9001']);
 assert.equal(filterPets(pets,'"蘋果汁"','').length,0);
 assert.deepEqual(filterPets(pets,'白%士_','').map(p=>p.id),['9134']);
});

test('shared item reference uses exact IDs and never invents links for unresolved material labels',async()=>{
 assert.equal(itemReferenceId('18446744073709551615'),'18446744073709551615');
 for(const id of ['db:Jellopy','Zeny','0042','18446744073709551616',0,9007199254740992,null])assert.equal(itemReferenceId(id),null);
 const content={text:'material'},calls=[];
 const element=(tag,props,children)=>({tag,props,children});
 const options={element,t:key=>key,content,open:id=>calls.push(id)};
 assert.equal(itemReference({...options,id:null}),content);
 const link=itemReference({...options,id:909});let stopped=false;
 assert.equal(link.props.title,undefined);assert.equal(link.props['aria-label'],undefined);
 const icon=itemReference({...options,id:909,iconOnly:true});
 assert.equal(icon.props.title,undefined);assert.equal(icon.props['aria-label'],'item.referenceHint');
 link.props.onclick({stopPropagation(){stopped=true;}});
 await Promise.resolve();await Promise.resolve();
 assert.ok(stopped);assert.deepEqual(calls,['909']);
});

test('pet tool names unresolved candidate IDs from its supplied catalog without identity collisions or extra lookup',async()=>{
 const {openPetTool}=await import('../ui/views/pet-tool.js');
 const make=(tag,props={},children=[])=>({
  tag,props,children,value:'',hidden:false,
  append(...nodes){this.children.push(...nodes);},replaceChildren(...nodes){this.children=nodes;},
  setAttribute(key,value){this.props[key]=value;},addEventListener(){}
 });
 const old=globalThis.document;
 globalThis.document={createDocumentFragment:()=>make('fragment'),createElement:tag=>make(tag),createTextNode:text=>make('text',{text})};
 try{
  const exact='9007199254740993',other='9007199254740994',calls=[];
  const host=make('main');
  await openPetTool({element:make,t:key=>key,hostContainer:host,initialId:'1',adapter:{
   async catalog(){calls.push('catalog');return {pets:[
    {id:'1',name:'Pet egg',food:{id:null,name:'Unresolved food',candidates:[exact,other]}},
    {id:'2',name:'Second egg',food:{id:exact,name:'Exact known food'}}
   ]};},
   async openItem(id){calls.push(id);}
  }});
  const all=node=>[node,...node.children.flatMap(all)];
  const candidates=all(host).filter(n=>n.tag==='button'&&[exact,other].includes(n.props['data-item-id']));
  assert.equal(candidates.length,2);
  assert.equal(candidates[0].children[0].props.text,'Exact known food');
  assert.equal(candidates[1].children[0].props.text,'#'+other);
  candidates[0].props.onclick({stopPropagation(){}});
  await Promise.resolve();await Promise.resolve();
  assert.deepEqual(calls,['catalog',exact]);
 }finally{
  if(old===undefined)delete globalThis.document;else globalThis.document=old;
 }
});
