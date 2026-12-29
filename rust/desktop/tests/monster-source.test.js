import test from 'node:test';
import assert from 'node:assert/strict';
import {sourceProvider} from '../ui/views/monster-source.js';
test('attribution is fixed to the response provider, not the current preference',()=>{
 assert.equal(sourceProvider('ragnaplace_live'),'ragnaplace');
 assert.equal(sourceProvider('ragnaplace_cache'),'ragnaplace');
 assert.equal(sourceProvider('api_live'),'divine_pride');
 assert.equal(sourceProvider('api_cache'),'divine_pride');
 assert.equal(sourceProvider('local'),null);
});
