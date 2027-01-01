import test from 'node:test';
import assert from 'node:assert/strict';
import {tooltipPosition,pairedTooltipPosition} from '../ui/presentation/tooltip-position.js';
const rect={left:20,right:390,top:100};
test('pointer tooltip starts immediately to the right of the cursor, not control edge',()=>{
 assert.deepEqual(tooltipPosition({point:{x:80,y:120},rect,width:180,height:90,viewportWidth:640,viewportHeight:400}),{left:92,top:132});
});
test('pointer flips left and above near boundaries; keyboard stays at control',()=>{
 assert.deepEqual(tooltipPosition({point:{x:620,y:380},rect,width:180,height:90,viewportWidth:640,viewportHeight:400}),{left:428,top:278});
 assert.deepEqual(tooltipPosition({point:null,rect,width:180,height:90,viewportWidth:640,viewportHeight:400}),{left:402,top:100});
});

test('paired tooltip stays adjacent and within the viewport at both edges',()=>{
 const size={rect:{left:100,right:150,top:100},width:300,height:180,secondaryWidth:250,secondaryHeight:100,viewportWidth:800,viewportHeight:500};
 const nearLeft=pairedTooltipPosition({...size,point:{x:40,y:30}});
 assert.equal(nearLeft.secondary.left,nearLeft.primary.left+size.width+8);
 const nearRight=pairedTooltipPosition({...size,point:{x:790,y:480}});
 assert.equal(nearRight.primary.left,nearRight.secondary.left+size.secondaryWidth+8);
 for(const pair of [nearLeft,nearRight]){
  assert.ok(pair.primary.left>=8&&pair.primary.left+size.width<=792);
  assert.ok(pair.secondary.left>=8&&pair.secondary.left+size.secondaryWidth<=792);
  assert.ok(pair.primary.top>=8&&pair.primary.top+size.height<=492);
 }
});
test('narrow windows stack the independent panels without overlap and bound tall content',()=>{
 const size={point:{x:160,y:290},rect:{left:140,right:180,top:270},width:300,height:400,secondaryWidth:250,secondaryHeight:100,viewportWidth:350,viewportHeight:300};
 const {primary,secondary}=pairedTooltipPosition(size);
 assert.equal(primary.left,secondary.left);
 assert.equal(secondary.maxHeight,100);
 assert.ok(primary.top>=8&&secondary.top>=8);
 assert.ok(primary.top+primary.maxHeight<=292&&secondary.top+secondary.maxHeight<=292);
 assert.ok(primary.top+primary.maxHeight+8<=secondary.top||secondary.top+secondary.maxHeight+8<=primary.top);
});
