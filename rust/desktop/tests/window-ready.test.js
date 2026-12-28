import test from 'node:test';
import assert from 'node:assert/strict';
import {afterFirstPaint,windowBackground} from '../ui/presentation/window-ready.js';

test('native reveal waits for two frames and has a hidden-window timeout fallback',async()=>{
  const frames=[];let timeout,cancelled=false,resolved=false;
  const done=afterFirstPaint(fn=>frames.push(fn),fn=>{timeout=fn;return 1;},id=>{assert.equal(id,1);cancelled=true;}).then(()=>{resolved=true;});
  assert.equal(resolved,false);
  frames.shift()();await Promise.resolve();assert.equal(resolved,false);
  frames.shift()();await done;assert.equal(cancelled,true);assert.equal(resolved,true);
  const hidden=afterFirstPaint(()=>{},fn=>{timeout=fn;return 2;},()=>{});
  timeout();await hidden;
});
test('native background follows the validated current palette',()=>{
  const old=globalThis.getComputedStyle;
  try{
    globalThis.getComputedStyle=()=>({getPropertyValue:()=> '#212121 '});
    assert.deepEqual(windowBackground({}),[33,33,33]);
    globalThis.getComputedStyle=()=>({getPropertyValue:()=> 'red'});
    assert.deepEqual(windowBackground({}),[243,243,243]);
  }finally{globalThis.getComputedStyle=old;}
});
