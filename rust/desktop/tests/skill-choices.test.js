import test from 'node:test';
import assert from 'node:assert/strict';
import {skillChoices,filterSkillChoices,firstDefaultSkill} from '../ui/state/skill-choices.js';
test('native damage choices use two explicit groups; learned max appears in both',()=>{
 const r=skillChoices([{id:'50',name:'A',maximum:10,learned:5,learnedValid:true},{id:'51',name:'B',maximum:5,learned:5,learnedValid:true},{id:'52',name:'C',maximum:3,learned:6,learnedValid:false},{id:'53',maximum:2,learned:null}],[{id:'custom:1',name:'Custom',source:'custom',spec:{max_level:3}}]);
 assert.deepEqual(r.map(b=>[b.id,b.rows.map(x=>[x.id,x.level,x.source])]),[
  ['default',[['50',10,'profession'],['51',5,'profession'],['52',3,'profession'],['53',2,'profession'],['custom:1',3,'custom']]],
  ['learned',[['50',5,'learned'],['51',5,'learned']]],
 ]);
 assert.notEqual(r[0].rows[1].key,r[1].rows[1].key);
 assert.equal(filterSkillChoices(r,'51',5,'learned','nothing').selected.group,'learned');
 assert.equal(filterSkillChoices(r,'51',5,'default','nothing').selected.group,'default');
 const f=filterSkillChoices(r,'50',5,'default','b');
 assert.equal(f.selected.group,'learned');
 assert.equal(f.maximum,10);
 assert.ok(f.blocks[1].rows.some(x=>x.id==='50'));
 assert.ok(!f.blocks[1].rows.some(x=>x.id==='52'));
});

test('default selection follows native order and preserves a saved selection',()=>{
 const rows=[{id:'9',maximum:5,formulaAvailable:false},{id:'22',maximum:10,formulaAvailable:true},{id:'1',maximum:3,formulaAvailable:true}];
 assert.equal(firstDefaultSkill(rows,null).id,'22');
 assert.equal(firstDefaultSkill(rows,'1'),null);
 assert.equal(firstDefaultSkill([],null),null);
});
