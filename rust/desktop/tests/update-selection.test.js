import test from 'node:test';
import assert from 'node:assert/strict';
import {updateSelectionView} from '../ui/views/update-selection.js';
test('native dependency tree is rendered with checked, mixed and disabled states only',()=>{
 const checked=(id,change,extra={})=>({id,label:id,change,atomic:false,checked:true,indeterminate:false,disabled:false,children:[],...extra});
 const rows=[checked('root',null,{checked:false,indeterminate:true,children:[
  checked('program','changed'),
  checked('ruleset',null,{atomic:true,children:[checked('manifest','changed'),checked('rule','missing'),checked('unchanged','current',{checked:false,disabled:true})]})
 ]})];
 const el=(tag,attrs={},children=[])=>({tag,attrs,children});
 const calls=[];
 const tree=updateSelectionView({rows,el,t:k=>k,onToggle:(id,on)=>calls.push([id,on])});
 const controls=new Map();
 function walk(n){if(n.tag==='input')controls.set(n.attrs['data-update-id'],n);for(const c of n.children??[])walk(c);}
 walk(tree);
 assert.equal(controls.get('root').indeterminate,true);
 assert.equal(controls.get('ruleset').attrs.checked,true);
 assert.equal(controls.get('unchanged').attrs.disabled,true);
 controls.get('manifest').attrs.onchange({target:{checked:false}});
 assert.deepEqual(calls,[['manifest',false]]);
 // Renderer does not invent the resulting dependency selection.
 assert.equal(controls.get('rule').attrs.checked,true);
});
