import test from 'node:test';
import assert from 'node:assert/strict';
import {saveNamedPreset} from '../ui/views/preset-manager.js';
const t=(key,p)=>key+JSON.stringify(p??{});
test('same-name replacement prompts before native migration, cancellation does not write',async()=>{
 const calls=[],save=async(...args)=>{calls.push(args);if(!args[1])throw Error('preset already exists');return true};
 assert.equal(await saveNamedPreset('name',save,t,()=>false),false);
 assert.deepEqual(calls,[['name',false,null]]);
 calls.length=0;
 assert.equal(await saveNamedPreset('name',save,t,()=>true),true);
 assert.deepEqual(calls,[['name',false,null],['name',true,null]]);
});
test('dotted legacy source requires explicit valid rename and confirmation',async()=>{
 const calls=[],save=async(...args)=>{calls.push(args);return true};
 await assert.rejects(saveNamedPreset('old.v1',save,t,()=>true,'old.v1'),/preset.noDot/);
 assert.equal(await saveNamedPreset('old_v1',save,t,()=>false,'old.v1'),false);
 assert.equal(calls.length,0);
 assert.equal(await saveNamedPreset('old_v1',save,t,()=>true,'old.v1'),true);
 assert.deepEqual(calls,[['old_v1',false,'old.v1']]);
});

test('renaming a loaded non-dotted legacy preset confirms exact origin; same-name uses duplicate flow',async()=>{
 const calls=[],save=async(...args)=>{calls.push(args);return true};
 assert.equal(await saveNamedPreset('new',save,t,()=>false,'old'),false);
 assert.equal(await saveNamedPreset('new',save,t,()=>true,'old'),true);
 assert.deepEqual(calls,[['new',false,'old']]);
 calls.length=0;
 assert.equal(await saveNamedPreset('old',save,t,()=>{throw Error('same-name prompt must occur only on conflict')},'old'),true);
 assert.deepEqual(calls,[['old',false,null]]);
});
