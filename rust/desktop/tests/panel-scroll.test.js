import test from 'node:test';
import assert from 'node:assert/strict';
import {captureEquipmentScroll,restoreEquipmentScroll,updateEquipmentSearchScope} from '../ui/presentation/panel-scroll.js';
function panel(positions,scrollTop=0,height=250){
 const p={dataset:{tab:'equipment'},scrollTop,clientTop:1,clientHeight:height,scrollHeight:1000,getBoundingClientRect:()=>({top:100})};
 const rows=positions.map(([id,top,bottom])=>({id,getBoundingClientRect:()=>({top:101+top-p.scrollTop,bottom:101+bottom-p.scrollTop})}));
 p.querySelectorAll=()=>rows;
 return p;
}
test('lower equipment viewport anchor survives height change above it, independent of new pane height',()=>{
 const before=panel([['equip-10',0,180],['equip-35',180,420],['equip-41',420,660]],242);
 assert.deepEqual(captureEquipmentScroll(before),{top:242,id:'equip-35',offset:-62});
 const after=panel([['equip-10',0,260],['equip-35',260,500],['equip-41',500,740]],200);
 restoreEquipmentScroll(after,captureEquipmentScroll(before));
 assert.equal(after.scrollTop,322);
 assert.equal(after.querySelectorAll()[1].getBoundingClientRect().top,101-62);
});
test('top, missing row, other tabs and already anchored smooth scroll are preserved',()=>{
 const p=panel([['equip-35',200,500]],250);
 const anchor=captureEquipmentScroll(p);
 let writes=0,top=p.scrollTop;Object.defineProperty(p,'scrollTop',{get:()=>top,set:v=>{writes++;top=v}});
 restoreEquipmentScroll(p,anchor);assert.equal(writes,0);
 const vanished=panel([['equip-41',420,660]],0);restoreEquipmentScroll(vanished,anchor);assert.equal(vanished.scrollTop,250);
 const other={dataset:{tab:'search'},scrollTop:123};assert.equal(captureEquipmentScroll(other),null);restoreEquipmentScroll(other,anchor);assert.equal(other.scrollTop,123);
 const first=panel([['equip-35',20,250]],0);assert.deepEqual(captureEquipmentScroll(first),{top:0});
});
test('linked search only toggles matching field classes, including occupied-slot aliases, never scrolls or replaces the left form',()=>{
 const make=(slot,socket)=>{const classes=new Set();return {dataset:{searchSlot:String(slot),searchSocket:socket==null?'':String(socket)},classes,classList:{toggle:(name,active)=>active?classes.add(name):classes.delete(name)}}};
 const fields=[make(35,null),make(35,2),make(35,2),make(35,3),make(41,null)];
 const p={dataset:{tab:'equipment'},scrollTop:439,querySelectorAll:()=>fields};
 updateEquipmentSearchScope(p,35,2);assert.equal(p.scrollTop,439);assert.deepEqual(fields.map(x=>x.classes.has('active')),[false,true,true,false,false]);
 updateEquipmentSearchScope(p,41,null);assert.deepEqual(fields.map(x=>x.classes.has('active')),[false,false,false,false,true]);
 updateEquipmentSearchScope(p,null,null);assert.ok(fields.every(x=>!x.classes.has('active')));
});
