import test from 'node:test';
import assert from 'node:assert/strict';
import {PART_NAV_ROWS} from '../ui/views/part-navigation.js';
import {catalog} from '../ui/presentation/catalog.js';
test('original equipment locator keeps the six game-oriented rows and each stable slot once',()=>{
 assert.deepEqual(PART_NAV_ROWS,[[10,11,41,42],[12,2,43,30],[4,3,31,32],[5,6,44,33],[7,8,34,35],[100,101,102,110]]);
 assert.deepEqual([...PART_NAV_ROWS.flat()].sort((a,b)=>a-b),catalog.slots.map(x=>x.id).sort((a,b)=>a-b));
});
