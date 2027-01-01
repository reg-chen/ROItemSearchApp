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
});

test('shared item reference uses exact IDs and never invents links for unresolved material labels',async()=>{
 assert.equal(itemReferenceId('18446744073709551615'),'18446744073709551615');
 for(const id of ['db:Jellopy','Zeny','0042','18446744073709551616',0,9007199254740992,null])assert.equal(itemReferenceId(id),null);
 const content={text:'material'},calls=[];
 const element=(tag,props,children)=>({tag,props,children});
 const options={element,t:key=>key,content,open:id=>calls.push(id)};
 assert.equal(itemReference({...options,id:null}),content);
 const link=itemReference({...options,id:909});let stopped=false;
 link.props.onclick({stopPropagation(){stopped=true;}});
 await Promise.resolve();await Promise.resolve();
 assert.ok(stopped);assert.deepEqual(calls,['909']);
});
