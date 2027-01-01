import test from 'node:test';
import assert from 'node:assert/strict';
import {TAB_ICONS,WORKSPACE_ICONS,workspaceIcon,BUFF_CATEGORY_ICONS} from '../ui/presentation/workspace-icons.js';
test('original tab icons use theme-aware SVG, no remote assets or extra text',()=>{
 const node=(ns,tag)=>({ns,tag,attrs:{},children:[],setAttribute(k,v){this.attrs[k]=v;},append(n){this.children.push(n);}});
 const doc={createElementNS:node};
 assert.equal(Object.keys(TAB_ICONS).length,11);
 for(const id of Object.values(TAB_ICONS)){
   assert.ok(WORKSPACE_ICONS[id]);
   const icon=workspaceIcon(id,doc);
   assert.equal(icon.attrs.stroke,'currentColor');
   assert.equal(icon.attrs.width,'15');
   assert.equal(icon.attrs['aria-hidden'],'true');
   assert.ok(icon.children.length);
 }
 assert.equal(workspaceIcon('not-an-icon',doc),null);
});

test('buff skills and food have distinct local theme-aware category icons',()=>{
 const node=(ns,tag)=>({ns,tag,attrs:{},children:[],setAttribute(k,v){this.attrs[k]=v;},append(n){this.children.push(n);}});
 const doc={createElementNS:node};
 assert.equal(new Set(Object.values(BUFF_CATEGORY_ICONS)).size,3);
 for(const key of Object.values(BUFF_CATEGORY_ICONS)){
   const icon=workspaceIcon(key,doc);
   assert.equal(icon.attrs.stroke,'currentColor');
   assert.equal(icon.attrs['aria-hidden'],'true');
   assert.ok(icon.children.length);
 }
});
