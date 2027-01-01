import test from 'node:test';
import assert from 'node:assert/strict';
import {tooltipPosition} from '../ui/presentation/tooltip-position.js';
const rect={left:20,right:390,top:100};
test('pointer tooltip starts immediately to the right of the cursor, not control edge',()=>{
 assert.deepEqual(tooltipPosition({point:{x:80,y:120},rect,width:180,height:90,viewportWidth:640,viewportHeight:400}),{left:92,top:132});
});
test('pointer flips left and above near boundaries; keyboard stays at control',()=>{
 assert.deepEqual(tooltipPosition({point:{x:620,y:380},rect,width:180,height:90,viewportWidth:640,viewportHeight:400}),{left:428,top:278});
 assert.deepEqual(tooltipPosition({point:null,rect,width:180,height:90,viewportWidth:640,viewportHeight:400}),{left:402,top:100});
});
