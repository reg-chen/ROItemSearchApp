import test from 'node:test';
import assert from 'node:assert/strict';
import {createFunctionEditorSession,syncFunctionEditorSession,selectedFunction,chooseFunction,updateFunctionArg,updateFunctionText,appendFunctionSource,functionRequest,matchingFunctionChoices} from '../ui/state/function-editor.js';
import {functionEditorZhTW,functionEditorEnUS} from '../ui/presentation/locales/function-editor.js';
const metadata={functions:[{id:'AddExtParam',args:[{kind:'fixed',value:'1',hidden:true},{kind:'choice',choices:[{value:'2',label:'DEX'},{value:'3',label:'INT'}]},{kind:'number',value:'0'}]},{id:'get',args:[{kind:'variable',choices:[{value:'2',label:'DEX'}]}]}]};
test('function editor preserves original scope note until explicit draft apply',()=>{
 const a=createFunctionEditorSession('A()'),b=createFunctionEditorSession('B()');
 updateFunctionText(a,'unsaved');
 syncFunctionEditorSession(a,'A()');
 assert.equal(a.source,'unsaved');
 assert.equal(b.source,'B()');
 syncFunctionEditorSession(a,'undo result');
 assert.equal(a.source,'undo result');
});
test('fixed hidden and mapped parameters retain canonical native values',()=>{
 const s=createFunctionEditorSession();
 chooseFunction(s,selectedFunction(metadata,s));
 updateFunctionArg(s,1,'value','3');updateFunctionArg(s,2,'value','42');
 assert.deepEqual(functionRequest(s),{id:'AddExtParam',args:[{value:'1'},{value:'3'},{value:'42'}]});
 const before=s.revision;chooseFunction(s,selectedFunction(metadata,s));
 assert.equal(s.revision,before);
 chooseFunction(s,metadata.functions[1]);updateFunctionArg(s,0,'variable','myVar');
 assert.deepEqual(functionRequest(s),{id:'get',args:[{value:'2',variable:'myVar'}]});
});
test('native output appends without altering or interpreting input syntax',()=>{
 const s=createFunctionEditorSession('old()');
 assert.equal(appendFunctionSource(s,'new(1, 2)'),true);
 assert.equal(s.source,'old()\nnew(1, 2)');
 assert.equal(appendFunctionSource(s,''),false);
 assert.equal(s.source,'old()\nnew(1, 2)');
});
test('skill map filters actual stable value and display label',()=>{
 const arg={choices:[{value:'5075',label:'突破極限'},{value:'5076',label:'救援天使'}]};
 assert.deepEqual(matchingFunctionChoices(arg,'5075'),[arg.choices[0]]);
 assert.deepEqual(matchingFunctionChoices(arg,'救援'),[arg.choices[1]]);
 assert.deepEqual(matchingFunctionChoices(arg,'none'),[]);
 assert.deepEqual(matchingFunctionChoices(arg,''),arg.choices);
});
test('both locales expose identical stable workflow labels',()=>{
 assert.deepEqual(Object.keys(functionEditorZhTW).sort(),Object.keys(functionEditorEnUS).sort());
});
