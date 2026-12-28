import test from 'node:test';
import assert from 'node:assert/strict';
import {castTracks,castTrackOffsets} from '../ui/views/cast-status.js';
test('actual evaluated tracks preserve source times and only positive durations are rendered',()=>{
 const rows=castTracks({timing:{fixedMs:100,fixedBaseMs:500,variableMs:0,variableBaseMs:200,castTotalMs:100,globalPostMs:200,globalPostBaseMs:500,cooldownMs:0,cooldownBaseMs:100},aspd:{rounded:193,attacksPerSecond:5}});
 assert.deepEqual(rows.map(r=>[r.id,r.ms]),[['cast',100],['gcd',200],['aspd',200]]);
 assert.deepEqual(rows[0].parts,[100,500,0,200]);
 const offsets=castTrackOffsets(rows);
 assert.deepEqual(offsets.map(r=>r.cycle),[300,300,300]);
 assert.equal(offsets[1].start,1/3);assert.equal(offsets[2].start,1/3);
 assert.equal(offsets[0].end,1/3);assert.equal(offsets[1].end,1);
});
test('no selected skill still renders actual attack speed, missing data has no invented durations',()=>{
 assert.deepEqual(castTracks({}),[]);
 assert.deepEqual(castTracks({aspd:{rounded:190,attacksPerSecond:5}}).map(r=>r.ms),[200]);
 assert.deepEqual(castTracks({aspd:{rounded:190,attacksPerSecond:0}}),[]);
});
