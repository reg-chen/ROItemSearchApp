import test from 'node:test';
import assert from 'node:assert/strict';
import {reconcileKeyedRows} from '../ui/presentation/keyed-rows.js';
class Container {
 constructor(){this.children=[];this.mutations=0;}
 get firstChild(){return this.children[0]??null;}
 insertBefore(node,cursor){if(node.parent===this)this.children.splice(this.children.indexOf(node),1);else node.parent=this;this.children.splice(cursor?this.children.indexOf(cursor):this.children.length,0,node);this.mutations++;}
}
class Node {
 constructor(key){this.key=key;this.parent=null;}
 get nextSibling(){return this.parent?.children[this.parent.children.indexOf(this)+1]??null;}
 remove(){if(this.parent){this.parent.children.splice(this.parent.children.indexOf(this),1);this.parent.mutations++;this.parent=null;}}
}
const create=e=>new Node(e.key),update=(record,e)=>{record.node.checked=e.checked;};
test('checkbox/preset/auxiliary-state edits and a new equivalent Core response never remount rows',()=>{
 const host=new Container();
 const source=[{key:'buff:one',checked:false},{key:'preset:2',checked:false},{key:'movement:cart:true',checked:false}];
 let records=reconcileKeyedRows(host,source,new Map(),create,update);
 const nodes=[...host.children],mutations=host.mutations;
 records=reconcileKeyedRows(host,source.map(e=>({...e,checked:true})),records,create,update);
 assert.equal(host.mutations,mutations);
 assert.deepEqual(host.children,nodes);
 assert.ok(host.children.every(n=>n.checked));
 const only=source.slice(1);
 records=reconcileKeyedRows(host,only,records,create,update);
 assert.equal(host.children[0],nodes[1]);assert.equal(host.children[1],nodes[2]);
 assert.equal(host.mutations,mutations+1);
 records=reconcileKeyedRows(host,[only[1],only[0]],records,create,update);
 assert.equal(host.children[0],nodes[2]);assert.equal(host.children[1],nodes[1]);
 assert.equal(host.mutations,mutations+2);
});
