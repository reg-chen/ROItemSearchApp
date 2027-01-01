import test from 'node:test';
import assert from 'node:assert/strict';
import {showConfirmation,workspacePrompt} from '../ui/presentation/confirmation.js';
import {readFile} from 'node:fs/promises';

test('confirmation is one modal, safe cancel focus, no duplicate action and restores trigger',async()=>{
 class Node extends EventTarget{
  constructor(tag){super();this.tag=tag;this.children=[];this.style={};this.open=false;this.isConnected=true;}
  append(...nodes){this.children.push(...nodes);}
  setAttribute(){}
  closest(){return null;}
  getBoundingClientRect(){return this.tag==='section'?{width:320,height:140}:{left:50,top:30,right:150,bottom:60,width:100,height:30};}
  showModal(){this.open=true;}
  close(){this.open=false;this.dispatchEvent(new Event('close'));}
  remove(){this.isConnected=false;}
  focus(){document.activeElement=this;}
 }
 const body=new Node('body'),anchor=new Node('button');anchor.textContent='Project ×';
 const old={document:globalThis.document,innerWidth:globalThis.innerWidth,innerHeight:globalThis.innerHeight,addEventListener:globalThis.addEventListener,removeEventListener:globalThis.removeEventListener};
 Object.assign(globalThis,{document:{activeElement:anchor,body,createElement:tag=>new Node(tag)},innerWidth:800,innerHeight:600,addEventListener:()=>{},removeEventListener:()=>{}});
 try{
  const answer=workspacePrompt('close_tab','zh-TW',{name:'<b>Test</b>',anchor,highlight:true});
  const dialog=body.children.at(-1),card=dialog.children[0],actions=card.children[2],cancel=actions.children[0],ok=actions.children[1];
  assert.equal(dialog.open,true);
  assert.match(card.children[1].textContent,/<b>Test<\/b>/);
  assert.equal(document.activeElement,cancel);
  assert.equal(await showConfirmation({title:'another',message:'another'}),false);
  dialog.dispatchEvent(new Event('cancel',{cancelable:true}));
  ok.dispatchEvent(new Event('click'));
  assert.equal(await answer,false);assert.equal(document.activeElement,anchor);assert.equal(dialog.isConnected,false);
  const accepted=workspacePrompt('save_baseline','en-US',{anchor});
  const dialog2=body.children.at(-1);dialog2.children[0].children[2].children[1].dispatchEvent(new Event('click'));
  assert.equal(await accepted,true);assert.equal(document.activeElement,anchor);
  await assert.rejects(workspacePrompt('unknown','zh-TW'),/unsupported/);
 }finally{for(const [key,value] of Object.entries(old)){if(value===undefined)delete globalThis[key];else globalThis[key]=value;}}
});

test('shared confirmation uses themed rounded surface and backdrop blur',async()=>{
 const css=await readFile(new URL('../ui/presentation/style.css',import.meta.url),'utf8');
 assert.match(css,/confirmation-layer::backdrop[^}]*backdrop-filter:blur/);
 assert.match(css,/\.confirmation-card[^}]*border-radius:12px/);
 assert.match(css,/\.confirmation-card[^}]*background:var\(--surface\)/);
});

test('PNG choices remember confirmed content and layout, without overwriting cover mode on coverless projects',async()=>{
 const {choosePngReportStyle}=await import('../ui/presentation/confirmation.js');
 const {PNG_EXPORT_PREFERENCES_KEY,readPngExportPreferences}=await import('../ui/state/png-export-preferences.js');
 class Node extends EventTarget{
  constructor(tag){super();this.tag=tag;this.children=[];this.style={};this.open=false;this.isConnected=true;}
  append(...nodes){this.children.push(...nodes);}
  setAttribute(){}
  closest(){return null;}
  getBoundingClientRect(){return {width:320,height:140};}
  showModal(){this.open=true;}
  close(){this.open=false;this.dispatchEvent(new Event('close'));}
  remove(){this.isConnected=false;}
  focus(){document.activeElement=this;}
 }
 const body=new Node('body'),stored=new Map();
 const storage={getItem:key=>stored.get(key)??null,setItem:(key,value)=>stored.set(key,value)};
 const old={document:globalThis.document,localStorage:globalThis.localStorage,innerWidth:globalThis.innerWidth,innerHeight:globalThis.innerHeight,addEventListener:globalThis.addEventListener,removeEventListener:globalThis.removeEventListener};
 Object.assign(globalThis,{document:{activeElement:null,body,createElement:tag=>new Node(tag)},localStorage:storage,innerWidth:800,innerHeight:600,addEventListener:()=>{},removeEventListener:()=>{}});
 const open=hasCover=>{
  const result=choosePngReportStyle('zh-TW',hasCover);
  const card=body.children.at(-1).children[0];
  return {result,selects:card.children[2].children.map(label=>label.children[1]),cancel:()=>card.children[3].children[0].dispatchEvent(new Event('click')),confirm:()=>card.children[3].children[1].dispatchEvent(new Event('click'))};
 };
 try{
  let dialog=open(true);
  assert.deepEqual(dialog.selects.map(n=>n.value),['report','classic']);
  dialog.selects[0].value='combined';dialog.selects[1].value='wide';dialog.confirm();
  assert.deepEqual(await dialog.result,{mode:'combined',style:'wide'});
  assert.deepEqual(readPngExportPreferences(),{mode:'combined',style:'wide'});
  dialog=open(false);
  assert.equal(dialog.selects.length,1);assert.equal(dialog.selects[0].value,'wide');
  dialog.selects[0].value='compact';dialog.confirm();
  assert.deepEqual(await dialog.result,{mode:'report',style:'compact'});
  dialog=open(true);
  assert.deepEqual(dialog.selects.map(n=>n.value),['combined','compact']);
  dialog.selects[0].value='custom';dialog.selects[0].dispatchEvent(new Event('change'));assert.equal(dialog.selects[1].disabled,true);
  dialog.cancel();assert.equal(await dialog.result,null);
  assert.deepEqual(readPngExportPreferences(),{mode:'combined',style:'compact'});
  dialog=open(true);dialog.selects[0].value='custom';dialog.selects[0].dispatchEvent(new Event('change'));dialog.confirm();
  assert.deepEqual(await dialog.result,{mode:'custom',style:'compact'});
  assert.deepEqual(readPngExportPreferences(),{mode:'custom',style:'compact'});
  stored.set(PNG_EXPORT_PREFERENCES_KEY,JSON.stringify({mode:'broken',style:'bad'}));
  assert.deepEqual(readPngExportPreferences(),{mode:'report',style:'classic'});
 }finally{for(const [key,value] of Object.entries(old)){if(value===undefined)delete globalThis[key];else globalThis[key]=value;}}
});
