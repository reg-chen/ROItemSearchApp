import test from 'node:test';
import assert from 'node:assert/strict';
import {element,button} from '../ui/presentation/dom.js';
import {restoreAppearance} from '../ui/state/theme-model.js';
import {presets} from '../ui/presentation/skin-presets.js';
import {translate} from '../ui/presentation/strings.js';

test('actual editor entry point opens custom picker, switches PNG page and roundtrips overrides',async()=>{
 const storage=new Map(),nodes=[];
 class Node{
  constructor(tag){this.tag=tag;this.children=[];this.dataset={};this.attrs={};this.handlers={};this.value='';this.style={setProperty:(k,v)=>{this.style[k]=v;}};this.disabled=false;this.hidden=false;nodes.push(this);}
  setAttribute(k,v){this.attrs[k]=String(v);}
  getAttribute(k){return this.attrs[k]??null;}
  getContext(){
   const paints=this.paints??=[];
   return {measureText:text=>({width:String(text).length*9}),fillRect(){paints.push(this.fillStyle);},fillText(){paints.push(this.fillStyle);},scale(){},drawImage(){}};
  }
  removeAttribute(k){delete this.attrs[k];}
  append(...items){for(const n of items){if(n.parentElement)n.parentElement.children=n.parentElement.children.filter(x=>x!==n);n.parentElement=this;this.children.push(n);}}
  replaceChildren(...items){for(const n of this.children)n.parentElement=null;this.children=[];this.append(...items);}
  get isConnected(){return !this.removed&&(this===doc.body||this===doc.documentElement||!!this.parentElement?.isConnected);}
  getBoundingClientRect(){return {left:20,top:20,right:100,bottom:40,width:80,height:20};}
  get offsetWidth(){return 200;}get offsetHeight(){return 60;}
  closest(selector){return this.tag==='dialog'&&this.open?this:this.parentElement?.closest(selector)??null;}
  querySelector(selector){return this.children.find(n=>selector.split(',').includes(n.tag))??this.children.map(n=>n.querySelector(selector)).find(Boolean)??null;}
  addEventListener(k,v){this.handlers[k]=v;}
  querySelectorAll(){return [];}
  remove(){this.removed=true;}
  showModal(){this.open=true;}
  close(){this.open=false;this.handlers.close?.();}
  click(){if(!this.disabled)this.handlers.click?.({target:this});}
  change(value){this.value=value;this.handlers.change?.({target:this});}
  input(value){this.value=value;this.handlers.input?.({target:this});}
 }
 const doc={body:new Node('body'),documentElement:new Node('html'),createElement:tag=>Object.assign(new Node(tag),{ownerDocument:doc}),querySelectorAll:()=>[],addEventListener(){},defaultView:{innerWidth:1000,innerHeight:700,requestAnimationFrame:()=>1,cancelAnimationFrame(){},addEventListener(){}}};
 globalThis.MutationObserver=class{observe(){}};
 globalThis.document=doc;globalThis.localStorage={getItem:k=>storage.get(k)??null,setItem:(k,v)=>storage.set(k,v)};globalThis.matchMedia=()=>({matches:true,addEventListener(){}});globalThis.addEventListener=()=>{};
 const {appearanceControls}=await import('../ui/views/appearance.js');
 const {currentPngPalette}=await import('../ui/state/appearance-storage.js');
 const t=(k,p)=>translate('zh-TW',k,p),controls=appearanceControls(element,t,button,()=>{});
 controls[2].click();
 const editor=nodes.find(n=>n.tag==='dialog'&&n.attrs['aria-label']==='自訂主題');
 const all=n=>[n,...n.children.flatMap(all)];
 const find=(n,fn)=>all(n).find(fn);
 const clickText=(n,text)=>find(n,x=>x.tag==='button'&&x.textContent===text).click();
 const preview=()=>find(editor,n=>n.className==='skin-preview');
 const group=find(editor,n=>n.tag==='select'&&n.attrs['aria-label']==='色票分類');
 const template=find(editor,n=>n.tag==='select'&&n.attrs['aria-label']==='主題範本');
 const originalBg=preview().style['--bg'];
 const alternative=presets.find(s=>s.dark.window!==originalBg);
 template.change(alternative.id);assert.equal(preview().style['--bg'],alternative.dark.window);
 template.change('fluent');assert.equal(preview().style['--bg'],originalBg);
 const paletteMode=find(editor,n=>n.tag==='select'&&n.attrs['aria-label']==='編輯色票');
 paletteMode.change('light');assert.equal(preview().style['--bg'],presets.find(s=>s.id==='fluent').light.window);
 paletteMode.change('dark');
 for(const [id,cls] of [['base','card selected'],['interaction','skin-demo-controls'],['pools','character-pools'],['timing','cast-tracks'],['chart','skin-demo-chart']]){
  group.change(id);
  assert.ok(find(preview(),n=>n.attrs['data-preview-group']===id));
  assert.ok(find(preview(),n=>n.className===cls),id);
 }
 find(editor,n=>n.tag==='input'&&n.attrs.type==='text').value='測試';
 group.change('pools');
 function setColor(label,color){
  const field=find(editor,n=>n.tag==='button'&&n.attrs['aria-label']===label);
  const row=field.parentElement.parentElement;row.handlers.pointerenter({clientX:100,clientY:100});
  const tip=nodes.find(n=>n.className==='effect-tooltip');assert.equal(tip.parentElement,editor);assert.equal(tip.hidden,false);
  assert.ok(tip.children.some(n=>n.className==='effect-tip-detail'&&n.textContent.length>10));
  field.click();assert.equal(tip.hidden,true);
  const dialog=nodes.filter(n=>n.tag==='dialog'&&n.open&&n.className==='skin-color-picker').at(-1);
  assert.ok(dialog);find(dialog,n=>n.attrs['aria-label']==='HEX').input(color);
  clickText(dialog,'套用色彩');
 }
 setColor('HP 長條填色','#aa3377');
 assert.equal(preview().style['--hp-fill'],'#aa3377');
 assert.notEqual(doc.documentElement.style['--hp-fill'],'#aa3377');
 clickText(editor,'PNG 匯出');
 const png=find(editor,n=>n.tag==='select'&&n.attrs['aria-label']==='匯出版型');
 const widths={classic:1320,compact:2160,wide:1960,skills:2240};
 for(const style of Object.keys(widths)){
  png.change(style);
  const canvas=find(preview(),n=>n.tag==='canvas');
  assert.equal(canvas.attrs['data-preview-style'],style);
  assert.equal(canvas.width,widths[style]);
  assert.ok(canvas.height>0);
 }
 png.change('classic');
 setColor('報表背景','#334455');
 assert.ok(find(preview(),n=>n.tag==='canvas').paints.includes('#334455'));
 clickText(editor,'另存新主題');
 const stored=restoreAppearance(JSON.parse(storage.get('ro-desktop-appearance-v1')),presets);
 assert.equal(stored.custom[0].dark.hpFill,'#aa3377');
 assert.equal(stored.custom[0].png.classic.bg,'#334455');
 assert.equal(doc.documentElement.style['--hp-fill'],'#aa3377');
 assert.equal(currentPngPalette('classic').bg,'#334455');
 assert.equal(currentPngPalette('compact').bg,'#14171d');
 assert.ok(!nodes.some(n=>n.tag==='input'&&n.attrs.type==='color'));
});
