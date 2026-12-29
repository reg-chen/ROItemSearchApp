import test from 'node:test';
import assert from 'node:assert/strict';
import {completionContext,applyCompletion,numericLineEnd,argumentAt} from '../ui/state/function-completion.js';
import fs from 'node:fs';
const catalog=JSON.parse(fs.readFileSync(new URL('../host-core/data/function_editor.json',import.meta.url),'utf8'));
const context=(text,start=text.length,end=start)=>completionContext(text,start,end,catalog);
test('substring and Chinese search offer real catalog template; fixed parameters retained',()=>{
  const ctx=context('增加基礎能力'),row=ctx.rows.find(x=>x.id==='AddExtParam');
  assert.ok(row);
  const result=applyCompletion('增加基礎能力',ctx,row);
  assert.equal(result.value,'AddExtParam(1, 能力, n)');
  assert.equal(result.value.slice(result.start,result.end),'能力');
  assert.ok(context('ExtParam').rows.some(x=>x.id==='AddExtParam'));
});
test('map selection writes canonical ID then selects next numeric argument',()=>{
  const text='AddExtParam(1, 能力, n)';
  const start=text.indexOf('能力'),ctx=context(text,start,start+2);
  assert.equal(ctx.kind,'arg');
  const result=applyCompletion(text,ctx,ctx.rows.find(x=>x.insert==='41'));
  assert.equal(result.value,'AddExtParam(1, 41, n)');
  assert.equal(result.value.slice(result.start,result.end),'n');
  assert.equal(context(result.value,result.start,result.end),null);
  assert.equal(numericLineEnd('AddExtParam(1, 41, 7)',20,catalog),21);
});
test('editing a function identifier preserves existing args',()=>{
  const text='SubExtParam(1, 41, 7)',ctx=context(text,3);
  const result=applyCompletion(text,ctx,ctx.rows.find(x=>x.id==='SubExtParam'));
  assert.equal(result.value,text);
});
test('condition source and operator completion yields real Lua expressions',()=>{
  let text='if',ctx=context(text),result=applyCompletion(text,ctx,ctx.rows.find(x=>x.id==='if'));
  assert.equal(result.value,'if 條件 then\n    \nend');
  ctx=context(result.value,result.start,result.end);
  result=applyCompletion(result.value,ctx,ctx.rows.find(x=>x.insert==='get(11)'));
  ctx=context(result.value,result.start,result.end);
  result=applyCompletion(result.value,ctx,ctx.rows.find(x=>x.insert===' >= '));
  assert.equal(result.value,'if get(11) >=  then\n    \nend');
});
test('clicking a mapped parameter selects entire token; nested expression ranges are intact',()=>{
  const text='AddExtParam(1, 41, get(11))';
  assert.deepEqual(argumentAt(text,15,catalog),{start:15,end:17});
  assert.equal(context(text,19),null);
});
