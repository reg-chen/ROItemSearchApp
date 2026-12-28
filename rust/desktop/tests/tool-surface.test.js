import {test} from 'node:test';
import assert from 'node:assert/strict';
import {toolSurface} from '../ui/views/tool-surface.js';

test('native tool mounts one ordinary section, never a modal dialog',()=>{
 const events=[],root={replaceChildren(node){this.node=node;}};
 const element=(tag,props)=>({tag,props,dispatchEvent:e=>events.push(e.type),showModal:()=>assert.fail('native tool must not use modal'),close:()=>assert.fail('native tool must close actual window')});
 let closed=0;
 const surface=toolSurface(element,{hostContainer:root,onClose:()=>closed++,label:'Log'});
 surface.mount();surface.show();
 assert.equal(root.node.tag,'section');
 assert.match(root.node.props.class,/native-tool-surface/);
 surface.close();
 assert.deepEqual(events,['close']);
 assert.equal(closed,1);
});

test('preview dialog remains separate from native window path',()=>{
 const element=(tag)=>({tag,showModal(){this.shown=true;},close(){this.closed=true;}});
 const surface=toolSurface(element,{label:'Preview'});
 assert.equal(surface.node.tag,'dialog');
 surface.show();surface.close();
 assert.equal(surface.node.shown,true);
 assert.equal(surface.node.closed,true);
});
