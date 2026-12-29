import test from 'node:test';
import assert from 'node:assert/strict';
import {completionPopupGeometry} from '../ui/views/function-completion-popup.js';
test('suggestions remain at caret inside actual clipped pane, instead of below the textarea',()=>{
  const editor={top:150,bottom:650},viewport={width:1000,height:700};
  assert.deepEqual(completionPopupGeometry({left:480,top:174,bottom:190},editor,viewport,200,350),{left:480,top:190,maxHeight:200,visible:true});
  assert.deepEqual(completionPopupGeometry({left:800,top:640,bottom:655},editor,viewport,200,350),{left:650,top:440,maxHeight:200,visible:true});
});
test('suggestions close when the editor scrolls the caret out of view',()=>{
  assert.equal(completionPopupGeometry({left:10,top:30,bottom:44},{top:60,bottom:150},{width:600,height:400},200,250).visible,false);
});
