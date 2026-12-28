import test from 'node:test';
import assert from 'node:assert/strict';
import {skillChoices} from '../ui/state/skill-choices.js';
test('native damage list only; exact maximum and learned variants deduplicate',()=>{
 const r=skillChoices([{id:'50',name:'A',maximum:10,learned:5,learnedValid:true},{id:'51',name:'B',maximum:5,learned:5,learnedValid:true},{id:'52',name:'C',maximum:3,learned:6,learnedValid:false},{id:'53',maximum:2,learned:null}]);
 assert.deepEqual(r.map(x=>[x.id,x.level,x.sources]),[['50',10,['profession']],['50',5,['learned']],['51',5,['profession','learned']],['52',3,['profession']],['53',2,['profession']]]);
 assert.ok(!r.some(x=>x.id==='99'));
});
