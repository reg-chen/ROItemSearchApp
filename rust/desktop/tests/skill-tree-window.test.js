import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {translate} from '../ui/presentation/strings.js';
import {skillTreeScopeMatches,skillPointBalance,stageName,applySkillIcon} from '../ui/presentation/skill-tree.js';
test('all actual skill-tree lineage groups are localized without changing stable codes',async()=>{
 const profile=JSON.parse(await readFile(new URL('../../data/json/skill_tree_profile.json',import.meta.url),'utf8'));
 for(const job of Object.values(profile.jobs))for(const group of job.groups)for(const code of group){
  assert.notEqual(translate('zh-TW','skillJob.'+code),'skillJob.'+code);
  assert.notEqual(translate('en-US','skillJob.'+code),'skillJob.'+code);
 }
 assert.equal(stageName(['Supernovice2'],key=>translate('zh-TW',key),1),'超級初學者（等級擴充）');
 assert.deepEqual(skillPointBalance({maximum:49,skill_cost:51,used:49}),{raw:'-2',funded:'+0'});
});
test('skill-tree edits are scoped to exact originating project/session and levels',()=>{
 const draft={jobId:4307,skills:[{id:'1',level:2}]};
 const p={id:1,nativeId:'p1',draft},scope={projectId:1,nativeId:'p1',jobId:4307,levels:[{id:'1',level:2}]};
 assert.ok(skillTreeScopeMatches(p,scope));
 assert.ok(!skillTreeScopeMatches({...p,id:2},scope));
 assert.ok(!skillTreeScopeMatches({...p,nativeId:'p2'},scope));
 assert.ok(!skillTreeScopeMatches({...p,draft:{...draft,jobId:4252}},scope));
 assert.ok(!skillTreeScopeMatches({...p,draft:{...draft,skills:[{id:'1',level:3}]}},scope));
});

test('local skill icons accept only bounded PNG bytes and scoped stable IDs',async()=>{
 const {skillIconDataUrl,skillIconIds}=await import('../ui/presentation/skill-tree.js');
 const bytes=[137,80,78,71,13,10,26,10,...Array(37).fill(0)];
 assert.match(skillIconDataUrl(bytes),/^data:image\/png;base64,/);
 assert.equal(skillIconDataUrl('https://example.net/icon.png'),null);
 assert.equal(skillIconDataUrl([137,80]),null);
 assert.equal(skillIconDataUrl([...bytes,300]),null);
 assert.equal(skillIconDataUrl([...bytes,...Array(65536).fill(0)]),null);
 assert.deepEqual(skillIconIds({tree:{nodes:[{id:'123'},{id:'123'},{id:'0'},{id:'../123'},{id:'4294967296'}]},scope:{levels:[{id:'456'},{id:'789'},{id:'1'},{id:'142'},{id:'681'}]},names:{456:'resolved',1:'基本技能',142:'緊急治療',681:'負重量上升R'}}),[123,456,1,142,681]);
});

test('skill icon is text-only until a real local image decodes successfully',()=>{
 const listeners={};
 const image={hidden:true,addEventListener:(name,fn)=>listeners[name]=fn,removeAttribute:name=>delete image[name]};
 assert.equal(applySkillIcon(image,null),false);
 assert.equal(image.hidden,true);
 assert.equal(image.src,undefined);
 const bytes=[137,80,78,71,13,10,26,10,...Array(37).fill(0)];
 assert.equal(applySkillIcon(image,bytes),true);
 assert.equal(image.hidden,true);
 listeners.load();
 assert.equal(image.hidden,false);
 listeners.error();
 assert.equal(image.hidden,true);
 assert.equal(image.src,undefined);
});

test('read-only common skills participate in bounded icon lookup without duplicates',async()=>{
 const {skillIconIds}=await import('../ui/presentation/skill-tree.js');
 const view={tree:{nodes:[{id:'6'}],common_nodes:[{id:'1'},{id:'142'},{id:'143'}]},scope:{levels:[{id:'1'},{id:'142'},{id:'681'}]},names:{1:'基本技能',142:'緊急治療',681:'負重量上升R'}};
 assert.deepEqual(skillIconIds(view),[6,1,142,143,681]);
 for(const lang of ['zh-TW','en-US'])for(const key of ['skills.commonNovice','skills.commonInherited','skills.noviceOnly'])assert.notEqual(translate(lang,key),key);
});

test('official timing display groups identical consecutive levels, retains real zero and variable delay',async()=>{
 const {skillTimingRows}=await import('../ui/presentation/skill-tree.js');
 const row=(level,fixed_ms,variable_ms,global_post_ms=0,cooldown_ms=0)=>({level,fixed_ms,variable_ms,global_post_ms,cooldown_ms});
 assert.deepEqual(skillTimingRows([row(1,200,800,400),row(2,200,800,400),row(3,200,800,500),row(4,0,0),row(5,200,800,400)]),[
  {first:1,last:2,values:[200,800,400,0]},{first:3,last:3,values:[200,800,500,0]},{first:4,last:4,values:[0,0,0,0]},{first:5,last:5,values:[200,800,400,0]}
 ]);
 assert.deepEqual(skillTimingRows(undefined),[]);
 for(const lang of ['zh-TW','en-US'])for(const key of ['skills.showTiming','skills.officialTiming'])assert.notEqual(translate(lang,key),key);
});

test('skill-tree entry point defaults to normal tooltip and shows adjacent timing throughout the card without IPC',async()=>{
 const calls=[];
 class Node{
  constructor(tag){this.tag=tag;this.children=[];this.dataset={};this.attrs={};this.handlers={};this.style={setProperty(){}};this.className='';this.nodeType=1;this.hidden=false;this.classList={toggle:(key,on)=>{const set=new Set(this.className.split(' ').filter(Boolean));if(on)set.add(key);else set.delete(key);this.className=[...set].join(' ');}};}
  setAttribute(k,v){this.attrs[k]=String(v);if(k.startsWith('data-'))this.dataset[k.slice(5).replace(/-([a-z])/g,(_,c)=>c.toUpperCase())]=String(v);}
  getAttribute(k){return this.attrs[k]??null;}hasAttribute(k){return Object.hasOwn(this.attrs,k);}removeAttribute(k){delete this.attrs[k];}
  append(...items){for(const n of items){if(n.parentElement)n.parentElement.children=n.parentElement.children.filter(x=>x!==n);n.parentElement=this;this.children.push(n);}}
  replaceChildren(...items){for(const n of this.children)n.parentElement=null;this.children=[];this.append(...items);}
  contains(node){return this===node||this.children.some(x=>x.contains(node));}
  get isConnected(){return this===doc.body||this===doc.documentElement||!!this.parentElement?.isConnected;}
  getBoundingClientRect(){return {left:4,right:60,top:4,bottom:50};}
  get offsetWidth(){return 200;}get offsetHeight(){return 100;}
  closest(){return null;}
  matches(selector){return selector.split(',').some(s=>{if(s.startsWith('.'))return this.className.split(' ').includes(s.slice(1));const a=s.match(/^\[([^=\]]+)(?:="([^"]+)")?\]$/);if(a)return Object.hasOwn(this.attrs,a[1])&&(a[2]==null||this.attrs[a[1]]===a[2]);return this.tag===s;});}
  querySelectorAll(selector){return this.children.flatMap(n=>[...(n.matches(selector)?[n]:[]),...n.querySelectorAll(selector)]);}
  querySelector(selector){return this.querySelectorAll(selector)[0]??null;}
  addEventListener(k,v){this.handlers[k]=v;}
  fire(k,event={}){this.handlers[k]?.({target:this,clientX:50,clientY:50,...event});}
 }
 const doc={body:new Node('body'),documentElement:new Node('html'),createElement:tag=>Object.assign(new Node(tag),{ownerDocument:doc}),createDocumentFragment:()=>new Node('fragment'),createTextNode:text=>Object.assign(new Node('text'),{textContent:text,nodeType:3}),querySelectorAll:s=>doc.body.querySelectorAll(s),addEventListener(){},defaultView:{innerWidth:900,innerHeight:650,requestAnimationFrame:()=>1,cancelAnimationFrame(){},addEventListener(){}}};
 const root=doc.createElement('main');doc.body.append(root);doc.getElementById=()=>root;
 const events=new EventTarget();doc.defaultView.addEventListener=events.addEventListener.bind(events);globalThis.dispatchEvent=events.dispatchEvent.bind(events);
 const storage=new Map();
 globalThis.document=doc;globalThis.MutationObserver=class{observe(){}};globalThis.matchMedia=()=>({matches:true,addEventListener(){}});globalThis.addEventListener=()=>{};globalThis.localStorage={getItem:k=>storage.get(k)??null,setItem:(k,v)=>storage.set(k,v)};globalThis.getComputedStyle=()=>({getPropertyValue:()=> '#222222'});
 const view={token:1,scope:{jobId:4256,levels:[{id:'54',level:1},{id:'148',level:1}]},tree:{nodes:[{code:'ALL_RESURRECTION',id:'54',name:'復活術',maximum:2,requires:[]}],common_nodes:[],groups:[['Priest']],layout:[{code:'ALL_RESURRECTION',group:0,index:0}]},names:{148:'衝鋒箭'},descriptions:{ALL_RESURRECTION:['復活術','官方技能說明']},extraDescriptions:{148:['衝鋒箭']},timings:{54:[{level:1,fixed_ms:1200,variable_ms:4800,global_post_ms:0,cooldown_ms:0},{level:2,fixed_ms:800,variable_ms:3200,global_post_ms:1000,cooldown_ms:0}],148:[{level:1,fixed_ms:800,variable_ms:400,global_post_ms:0,cooldown_ms:0}]},result:{report:{points:[{maximum:49,skill_cost:1,used:1}],violations:[]},outside:[{id:'148',level:1}]}};
 globalThis.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name)=>{calls.push(name);if(name==='skill_tree_window_context')return view;if(name==='skill_tree_window_icons')return {};if(name==='skill_tree_window_ready')return null;throw Error(name);}}};
 await import('../ui/skill-tree-window.js');
 const card=root.querySelector('[data-skill-id="54"]'),level=card.querySelector('output'),toggle=root.querySelector('[type="checkbox"]'),tip=doc.body.querySelector('.effect-tooltip');
 assert.ok(card&&level&&toggle&&tip);
 assert.equal(toggle.checked,false);
 assert.equal(root.querySelector('.notice').textContent,'');
 card.fire('pointerenter',{target:card});
 assert.equal(tip.querySelector('table'),null);
 assert.equal(doc.body.querySelector('.effect-tooltip-companion'),null);
 assert.equal(root.querySelectorAll('[type="checkbox"]').length,1); // Only timing remains here.
 const before=calls.length;
 toggle.checked=true;toggle.fire('change');assert.equal(storage.get('ro-desktop-skill-timing-v1'),'true');card.fire('pointerenter',{target:card});
 const second=doc.body.querySelector('.effect-tooltip-companion'),table=second.querySelector('table');
 assert.ok(table);assert.equal(table.querySelectorAll('td')[0].textContent,'1.2');
 assert.equal(second.hidden,false);assert.equal(tip.hidden,false);
 assert.equal(tip.querySelector('table'),null);
 card.fire('pointermove',{target:level});assert.equal(second.hidden,false);assert.equal(second.querySelector('table'),table);
 card.fire('pointermove',{target:card});assert.equal(second.hidden,false);assert.equal(second.querySelector('table'),table);
 toggle.checked=false;toggle.fire('change');assert.equal(storage.get('ro-desktop-skill-timing-v1'),'false');card.fire('pointerenter',{target:card});
 assert.equal(tip.hidden,false);assert.equal(second.hidden,true);
 // Preferences owns the group state. Disabling skill tips immediately
 // dismisses both panels without changing the timing preference.
 toggle.checked=true;toggle.fire('change');card.fire('pointerenter',{target:card});
 assert.equal(second.hidden,false);
 const groupsChange=groups=>{const value=JSON.stringify(groups);storage.set('ro-desktop-tooltip-groups-v1',value);events.dispatchEvent(Object.assign(new Event('storage'),{key:'ro-desktop-tooltip-groups-v1',newValue:value}));};
 groupsChange(['skillTable']);
 assert.equal(storage.get('ro-desktop-skill-timing-v1'),'true');
 assert.equal(tip.hidden,true);assert.equal(second.hidden,true);
 card.fire('pointerenter',{target:card});assert.equal(tip.hidden,true);
 groupsChange(['workspace']);card.fire('pointerenter',{target:card});assert.equal(tip.hidden,false);assert.equal(second.hidden,false);
 groupsChange(['workspace','skillTable','itemLookup','monster','tools']);card.fire('focusin');assert.equal(tip.hidden,true);
 groupsChange([]);card.fire('pointerenter',{target:card});assert.equal(tip.hidden,false);assert.equal(second.hidden,false);
 assert.equal(calls.length,before);
});


test('timing checkbox restores the last browser preference and defaults off when storage is missing or invalid',async()=>{
 const {SKILL_TIMING_KEY,readSkillTiming,writeSkillTiming}=await import('../ui/presentation/skill-tree.js');
 const values=new Map(),storage={getItem:k=>values.get(k)??null,setItem:(k,v)=>values.set(k,v)};
 assert.equal(readSkillTiming(storage),false);
 writeSkillTiming(true,storage);assert.equal(readSkillTiming(storage),true);
 writeSkillTiming(false,storage);assert.equal(readSkillTiming(storage),false);
 values.set(SKILL_TIMING_KEY,'garbage');assert.equal(readSkillTiming(storage),false);
 const blocked={getItem(){throw Error('blocked');},setItem(){throw Error('blocked');}};
 assert.equal(readSkillTiming(blocked),false);assert.doesNotThrow(()=>writeSkillTiming(true,blocked));
});
