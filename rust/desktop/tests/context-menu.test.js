import test from 'node:test';
import assert from 'node:assert/strict';
import {openContextMenu,closeContextMenu} from '../ui/presentation/context-menu.js';

test('themed context menu clamps location, skips disabled commands and closes before action',()=>{
 let doc;
 class Node extends EventTarget {
  constructor(tag){super();this.tag=tag;this.children=[];this.style={};this.isConnected=true;}
  append(...nodes){this.children.push(...nodes);}
  setAttribute(){}
  closest(){return null;}
  contains(n){return n===this||this.children.includes(n);}
  getBoundingClientRect(){return {width:140,height:100,left:20,bottom:40};}
  remove(){this.isConnected=false;}
  focus(){doc.activeElement=this;}
 }
 const body=new Node('body'),anchor=new Node('button');doc=new EventTarget();Object.assign(doc,{body,activeElement:anchor,createElement:tag=>new Node(tag)});anchor.ownerDocument=doc;
 const old={innerWidth:globalThis.innerWidth,innerHeight:globalThis.innerHeight,addEventListener:globalThis.addEventListener,removeEventListener:globalThis.removeEventListener};
 Object.assign(globalThis,{innerWidth:320,innerHeight:200,addEventListener:()=>{},removeEventListener:()=>{}});
 try{
  const event={target:anchor,clientX:315,clientY:195,preventDefault(){this.prevented=true;},stopPropagation(){}};
  let calls=0;
  openContextMenu(event,[{label:'Current',disabled:true,action:()=>calls+=100},{separator:true},{label:'Move',action:()=>{assert.equal(menu.isConnected,false);calls++;}}]);
  const menu=body.children.at(-1);
  assert.ok(event.prevented);
  assert.equal(menu.style.left,'176px');assert.equal(menu.style.top,'96px');
  assert.equal(doc.activeElement,menu.children[2]);
  menu.children[0].dispatchEvent(new Event('click'));assert.equal(calls,0);
  menu.children[2].dispatchEvent(new Event('click'));assert.equal(calls,1);assert.equal(doc.activeElement,anchor);
  openContextMenu(event,[{label:'Other',action:()=>calls++}]);
  const second=body.children.at(-1);closeContextMenu(true);assert.equal(second.isConnected,false);assert.equal(calls,1);
 }finally{
  closeContextMenu();
  for(const [key,value] of Object.entries(old)){if(value===undefined)delete globalThis[key];else globalThis[key]=value;}
 }
});
