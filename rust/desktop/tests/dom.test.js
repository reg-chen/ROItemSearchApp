import test from 'node:test';
import assert from 'node:assert/strict';
import {element,button} from '../ui/presentation/dom.js';

// Simulate the observable DOM interfaces used by the renderer. In particular,
// a select only accepts a value after the corresponding option was appended.
class TestNode extends EventTarget{
 constructor(tag){super();this.tag=tag;this.children=[];this.attrs={};this.textContent='';this.className='';this.valueAssignedBeforeOptions=false;this._value='';}
 append(...children){this.children.push(...children);}
 setAttribute(key,value){this.attrs[key]=String(value);}
 set value(value){
  if(this.tag==='select'&&!this.children.some(row=>row.attrs.value===value)){this.valueAssignedBeforeOptions=true;this._value='';}
  else this._value=String(value);
 }
 get value(){return this._value;}
}
test('shared builder sets live form properties instead of false/empty attribute strings',()=>{
 const original=globalThis.document;
 globalThis.document={createElement:tag=>new TestNode(tag)};
 try{
  let changed=0;
  const node=element('input',{type:'checkbox',checked:false,disabled:true,readonly:'',value:'9007199254740993','aria-checked':false,'data-example':null,title:undefined,onchange:()=>changed++});
  assert.equal(node.checked,false);
  assert.equal(node.disabled,true);
  assert.equal(node.readOnly,true);
  assert.equal(node.value,'9007199254740993');
  assert.equal(node.attrs['aria-checked'],'false');
  for(const key of ['checked','disabled','readonly','data-example','title'])assert.equal(Object.hasOwn(node.attrs,key),false);
  node.dispatchEvent(new Event('change'));
  assert.equal(changed,1);
  assert.equal(element('section',{hidden:''}).hidden,true);
  assert.equal(element('section',{hidden:false}).hidden,false);
  assert.equal(element('section',{hidden:'until-found'}).attrs.hidden,'until-found');
  assert.equal(element('details',{open:false}).open,false);
  assert.equal(element('span',{text:'<img src=x>',class:'muted'}).textContent,'<img src=x>');
  const select=element('select',{value:'9007199254740993'},[
   element('option',{value:'1',text:'First'}),
   element('option',{value:'9007199254740993',text:'Exact'})
  ]);
  assert.equal(select.value,'9007199254740993');
  assert.equal(select.valueAssignedBeforeOptions,false);
  const action=button('Run',()=>changed++,false);
  assert.equal(action.attrs.type,'button');
  assert.equal(action.disabled,false);
  action.dispatchEvent(new Event('click'));
  assert.equal(changed,2);
 }finally{
  if(original===undefined)delete globalThis.document;
  else globalThis.document=original;
 }
});
