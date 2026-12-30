import test from 'node:test';
import assert from 'node:assert/strict';
import {presets} from '../ui/presentation/skin-presets.js';
import {contrastRatio,readableRichColor,mixHex} from '../ui/state/theme-model.js';
import {parseRoRichText,roRichText,renderRoRichText,setRoRichTextPalette,refreshRoRichTextColors} from '../ui/presentation/ro-rich-text.js';

function fakeDOM(){
  function node(tag,text=''){
    return {tag,text,children:[],style:{},dataset:{},ownerDocument:doc,querySelectorAll(){return this.children.flatMap(c=>[...(c.dataset.roColor?[c]:[]),...c.querySelectorAll()]);},append(...children){this.children.push(...children);},replaceChildren(...children){this.children=children;}};
  }
  const doc={querySelectorAll:()=>[],createDocumentFragment:()=>node('#fragment'),createTextNode:text=>node('#text',text),createElement:tag=>node(tag)};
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


test('semantic RO colors remain readable across every palette and actual description surface',()=>{
  const sources=['#ff0000','#800000','#0000ff','#4d4dff','#333333','#999999','#ffffff','#00ff00','#ff9900','#aabbcc'];
  for(const skin of presets)for(const mode of ['light','dark']){
    const palette=skin[mode],doc=fakeDOM();
    setRoRichTextPalette(doc,palette);
    for(const surface of ['base','tooltip','window','selected']){
      const backdrop=surface==='selected'?mixHex(palette.base,palette.highlight,.15):palette[surface];
      for(const source of sources){
        const out=roRichText('^'+source.slice(1)+'text',doc,surface).children[0];
        assert.equal(out.dataset.roColor,source);
        assert.ok(contrastRatio(backdrop,out.style.color)>=4.5,skin.id+' '+mode+' '+surface+' '+source);
        if(contrastRatio(backdrop,source)>=4.5)assert.equal(out.style.color,source);
      }
    }
  }
  for(const source of sources)for(const background of ['#777777','#fefefe','#101010','#804080']){
    const adjusted=readableRichColor(background,source);
    assert.ok(contrastRatio(background,adjusted)>=4.5);
    const rgb=hex=>[1,3,5].map(i=>parseInt(hex.slice(i,i+2),16));
    const a=rgb(source),b=rgb(adjusted);
    for(let i=0;i<3;i++)for(let j=0;j<3;j++)if(a[i]>a[j])assert.ok(b[i]>=b[j],'channel ordering preserves semantic hue');
  }
});

test('prepared detached skill tooltip updates on theme switch without changing source content',()=>{
  const doc=fakeDOM(),skin=presets.find(s=>s.id==='fluent');
  setRoRichTextPalette(doc,skin.light);
  const root=roRichText('^0000FFblue^000000 default',doc,'tooltip');
  const old=root.children[0].style.color;
  setRoRichTextPalette(doc,skin.dark);
  refreshRoRichTextColors(root);
  assert.notEqual(root.children[0].style.color,old);
  assert.ok(contrastRatio(skin.dark.tooltip,root.children[0].style.color)>=4.5);
  assert.equal(flatten(root),'blue default');
  assert.equal(root.children[1].style.color,undefined);
});
