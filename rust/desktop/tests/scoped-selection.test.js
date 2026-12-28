import test from 'node:test';
import assert from 'node:assert/strict';
import {selectOutputPane} from '../ui/presentation/scoped-selection.js';

function harness(kind){
 const pane={id:'output'},range={selectNodeContents(node){this.selected=node;}};
 const selection={removeAllRanges(){this.cleared=true;},addRange(r){this.range=r;}};
 const active={closest(selector){return selector.includes('textarea')?(kind==='input'?this:null):(kind==='pane'?pane:null);}};
 const doc={activeElement:active,getSelection:()=>selection,createRange:()=>range};
 const event={key:'a',ctrlKey:true,preventDefault(){this.defaultPrevented=true;}};
 return {doc,event,pane,selection};
}
test('Ctrl+A selects only the focused output pane and native copy retains selection',()=>{
 const {doc,event,pane,selection}=harness('pane');
 assert.equal(selectOutputPane(event,doc),true);
 assert.equal(selection.range.selected,pane);
 assert.equal(event.defaultPrevented,true);
});
test('Ctrl+A is untouched in controls and outside output; modified shortcuts are untouched',()=>{
 for(const kind of ['input','outside']){
  const {doc,event,selection}=harness(kind);
  assert.equal(selectOutputPane(event,doc),false);
  assert.equal(event.defaultPrevented,undefined);
  assert.equal(selection.range,undefined);
 }
 const {doc,event}=harness('pane');event.shiftKey=true;
 assert.equal(selectOutputPane(event,doc),false);
});
