import test from 'node:test';
import assert from 'node:assert/strict';
import {parseRoRichText,roRichText,renderRoRichText} from '../ui/presentation/ro-rich-text.js';

function fakeDOM(){
  function node(tag,text=''){
    return {tag,text,children:[],style:{},ownerDocument:doc,append(...children){this.children.push(...children);},replaceChildren(...children){this.children=children;}};
  }
  const doc={createDocumentFragment:()=>node('#fragment'),createTextNode:text=>node('#text',text),createElement:tag=>node(tag)};
  return doc;
}
function flatten(node){
  return node.tag==='#text'?node.text:node.tag==='br'?'\n':node.children.map(flatten).join('');
}
function tags(node){
  return [node.tag,...node.children.flatMap(tags)];
}

test('RO text renders concrete original markup, nested emphasis and explicit line breaks',()=>{
  const source='<B>改造資訊說明</B><br/>精煉 ^4D4DFF+1^000000\n<I>能力 <b>值</b></I>';
  const doc=fakeDOM(), out=roRichText(source,doc);
  assert.equal(flatten(out),'改造資訊說明\n精煉 +1\n能力 值');
  assert.deepEqual(tags(out),['#fragment','strong','#text','br','#text','span','#text','br','em','#text','strong','em','#text']);
  assert.equal(out.children[3].style.color,'#4d4dff');
});

test('explicit reset restores inherited theme color, physical lines are independent',()=>{
  const rows=parseRoRichText(['^FF0000紅字^000000正常','^4D4DFF藍字','正常']);
  assert.deepEqual(rows.filter(r=>r.kind==='text').map(r=>r.color),['#ff0000',null,'#4d4dff',null]);
  const fragment=roRichText('^000000theme ^AABBCCcolor^000000 theme',fakeDOM());
  assert.deepEqual(fragment.children.map(r=>[r.tag,r.style.color??null]),[['#text',null],['span','#aabbcc'],['#text',null]]);
});

test('unknown HTML, attributes, URL payloads and invalid colors are literal text; no injected elements',()=>{
  const text='<img src=x onerror=alert(1)><script>alert(1)</script><a href="javascript:alert(1)">link</a><b onclick="alert(1)">click</b>^FFFFZZ &lt;svg&gt;';
  const doc=fakeDOM(), p=doc.createElement('p');
  assert.equal(renderRoRichText(p,text),p);
  assert.equal(flatten(p),text);
  assert.deepEqual(tags(p),['p','#fragment','#text']);
  const mixed=roRichText('<未知 ^123456><br><b>ok</b></foo>',doc);
  assert.equal(flatten(mixed),'<未知 ^123456>\nok</foo>');
  assert.deepEqual(tags(mixed),['#fragment','#text','br','strong','#text','#text']);
});

test('handles empty strings and arrays without creating phantom text',()=>{
  assert.deepEqual(parseRoRichText(null),[]);
  assert.deepEqual(parseRoRichText([]),[]);
  assert.equal(flatten(roRichText(['a','','b'],fakeDOM())),'a\n\nb');
});

test('game navigation records retain styled display labels, not client-only coordinates or links',()=>{
  const doc=fakeDOM();
  const source='^ffffff<NAVI>^4D4DFF[可至綿綿島附魔]^000000<INFO>mal_in01,19,110,0,100,0,0</INFO></NAVI>^000000';
  const result=roRichText(source,doc);
  assert.equal(flatten(result),'[可至綿綿島附魔]');
  assert.equal(result.children[0].style.color,'#4d4dff');
  assert.deepEqual(tags(result),['#fragment','span','#text']);
  assert.equal(flatten(roRichText('<TIPBOX>[Chapter 1]<INFO>4415</INFO></TIPBOX> <URL>[強化箱]<INFO>https://example.invalid,1024,768</INFO></URL>',doc)),'[Chapter 1] [強化箱]');
  assert.equal(flatten(roRichText('<NAVI>broken<INFO>data',doc)),'<NAVI>broken<INFO>data');
  assert.equal(flatten(roRichText('<NAVI onclick="evil">label<INFO>data</INFO></NAVI>',doc)),'<NAVI onclick="evil">label<INFO>data</INFO></NAVI>');
});
