import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {zhTW,enUS} from '../ui/presentation/strings.js';
import {rotationPickerRows} from '../ui/views/rotation-tool.js';
import {newRotation,addRotationCard,rotationRequest,syncRotation,setAutoTarget,removeRotationCard} from '../ui/state/analysis-drafts.js';
const rows=[
 {id:'2214',name:'連鎖電擊',code:'WL_CHAINLIGHTNING',maximum:5,profession:true,attack:true,formulaAvailable:true},
 {id:'5460',name:'跨職業技能',code:'ABC_X',maximum:10,profession:false,attack:true,formulaAvailable:true},
 {id:'1',name:'基本技能',code:'NV_BASIC',maximum:1,profession:false,attack:false,formulaAvailable:false}
];
test('rotation picker defaults to job, retains exact learned variant, searches all IDs/codes/names with explicit attack filter',()=>{
 const d={skills:[{id:'2214',level:3},{id:'1',level:3}]};
 assert.deepEqual(rotationPickerRows(rows,d,'',true).map(r=>[r.name,r.level]),[['連鎖電擊',5],['連鎖電擊',3]]);
 assert.deepEqual(rotationPickerRows(rows,d,'abc_x',true).map(r=>r.id),['5460']);
 assert.deepEqual(rotationPickerRows(rows,d,'基本',true),[]);
 assert.deepEqual(rotationPickerRows(rows,d,'NV_BASIC',false).map(r=>[r.id,r.level,r.formulaAvailable]),[['1',1,false],['1',3,false]]);
});
test('original 12 stable cards, motion stays reference-only and auto target is scoped by entry ID',()=>{
 const s=newRotation();syncRotation(s,{id:1,nativeId:'snapshot',draft:{}});
 const a=addRotationCard(s,'2214',3),b=addRotationCard(s,'5460',5);
 setAutoTarget(s,a,b);s.cards[1].showMotion=true;s.cards[1].motion=.125;
 const r=rotationRequest(s);assert.equal(r.cards[0].autoCastTarget,b);assert.equal(r.cards[1].motionMs,125);
 s.cards[1].showMotion=false;assert.equal(rotationRequest(s).cards[1].motionMs,null);
 removeRotationCard(s,b);assert.equal(s.cards[0].autoTarget,null);
 for(let i=0;i<11;i++)addRotationCard(s,'2214',3);
 assert.throws(()=>addRotationCard(s,'2214',3),/12/);
});

test('all rotation labels in the actual view have both locale entries',async()=>{
 const source=await readFile(new URL('../ui/views/rotation-tool.js',import.meta.url),'utf8');
 const keys=new Set(source.match(/rotation\.[a-zA-Z0-9]+/g));
 for(const key of keys){assert.ok(Object.hasOwn(zhTW,key),key+' (zh-TW)');assert.ok(Object.hasOwn(enUS,key),key+' (en-US)');}
});
