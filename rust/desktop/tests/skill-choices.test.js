import test from 'node:test';
import assert from 'node:assert/strict';
import {skillChoices} from '../ui/state/skill-choices.js';
test('official maximum and learned levels remain distinct, exact pair dedup only',()=>{
 const r=skillChoices({nodes:[{id:'50',maximum:10,code:'A'},{id:null,maximum:5}]},[{id:'50',level:5},{id:'50',level:10},{id:'99',level:2}]);
 assert.deepEqual(r.map(x=>[x.id,x.level,x.sources]),[['50',10,['profession','learned']],['50',5,['learned']],['99',2,['learned']]]);
});
