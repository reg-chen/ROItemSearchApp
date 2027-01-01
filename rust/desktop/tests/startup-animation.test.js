import test from 'node:test';
import assert from 'node:assert/strict';
import {createStartupAnimation} from '../ui/presentation/startup-animation.js';

function fixture(reduced=false){
 const nodes=[],timers=new Map();let serial=0;
 const doc={body:{append:node=>nodes.push(node)},createElement(){
   const classes=[],listeners={};
   return {classes,attributes:{},classList:{add:name=>classes.push(name)},
     setAttribute(k,v){this.attributes[k]=v;},addEventListener(k,fn){listeners[k]=fn;},
     emit(propertyName,target=this){listeners.transitionend?.({target,propertyName});},
     remove(){nodes.splice(nodes.indexOf(this),1);}};
 }};
 const delay=(fn,ms)=>{const id=++serial;timers.set(id,{fn,ms});return id;};
 const cancel=id=>timers.delete(id);
 const run=ms=>{const [id,timer]=[...timers].find(([,t])=>t.ms===ms);timers.delete(id);timer.fn();};
 const animation=createStartupAnimation({document:doc,delay,cancel,reducedMotion:()=>reduced});
 return {nodes,timers,run,animation};
}

test('startup veil starts exactly once, never delays a ready projection, and cleans up',()=>{
 const {nodes,timers,animation}=fixture();
 animation.finish(); // Static mount paints before a native session exists.
 assert.equal(nodes.length,0);
 animation.start();animation.start();
 const node=nodes[0];assert.equal(nodes.length,1);assert.equal(node.attributes['aria-hidden'],'true');
 animation.finish();animation.finish();
 assert.deepEqual(node.classes,['startup-reveal']);
 assert.deepEqual([...timers.values()].map(t=>t.ms),[260]);
 node.emit('backdrop-filter');assert.equal(nodes.length,1);
 node.emit('opacity',{});assert.equal(nodes.length,1);
 node.emit('opacity');assert.equal(nodes.length,0);assert.equal(timers.size,0);
 animation.start();assert.equal(nodes.length,0);
});

test('a stuck host fails open; absent transition events do not retain resources',()=>{
 const {nodes,timers,run,animation}=fixture();
 animation.start();run(15000);
 assert.deepEqual(nodes[0].classes,['startup-reveal']);
 run(260);assert.equal(nodes.length,0);assert.equal(timers.size,0);
 animation.finish();animation.start();assert.equal(nodes.length,0);
});

test('reduced motion immediately removes the veil without a forced transition',()=>{
 const {nodes,timers,animation}=fixture(true);
 animation.start();animation.finish();
 assert.equal(nodes.length,0);assert.equal(timers.size,0);
});

test('active projection waits for the automatic skill recalculation before revealing',async t=>{
 const {createWorkspaceState}=await import('../ui/controllers/workspace-state.js');
 const {createProjectionController}=await import('../ui/controllers/projection-controller.js');
 const {current,applyEdit}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(),project=current(state.workspace),pending=[];
 const {animation,nodes}=fixture();
 animation.start();
 const previous=globalThis.document;
 const doc={getElementById:id=>id==='calculation-damage'?damage:null,querySelector:()=>null,querySelectorAll:()=>[],
   createDocumentFragment:()=>({children:[],append(c){this.children.push(c);}}),
   createTextNode:textContent=>({textContent}),
   createElement:()=>({textContent:'',className:'',classList:{contains:k=>k==='calculation-report-line'}})};
 const damage={ownerDocument:doc,textContent:'',firstElementChild:null,scrollTop:0,scrollLeft:0,attrs:{},classList:{remove(){},add(){}},dataset:{},
   setAttribute(k,v){this.attrs[k]=v;},
   replaceChildren(f){this.firstElementChild=f.children[0];this.textContent=f.children.map(c=>c.textContent).join('');}};
 globalThis.document=doc;
 t.after(()=>{state.projection.character.clear();globalThis.document=previous;});
 t.mock.timers.enable({apis:['setTimeout']});
 state.host.status={catalogReady:true};
 state.host.client={characterStats:draft=>new Promise(resolve=>pending.push({draft,resolve}))};
 project.draft.jobId=4255;
 const noop=()=>{},controllers={
  tools:{scheduleRotationSync:noop,publishLog:noop},
  workspace:{renderStatus:noop,commit(edit){applyEdit(project,edit);controllers.projection.updateCharacterProjection();}},
  equipment:{paintEquipmentNotes:noop},
  damage:{damageChoicesKey:()=>'',paintDamageChoices:noop}
 };
 const reveal={finish(){assert.match(damage.textContent,/123,456/);animation.finish();}};
 controllers.projection=createProjectionController({state,ui:{t:k=>k},controllers,startup:reveal});
 controllers.projection.updateCharacterProjection();t.mock.timers.tick(60);
 assert.equal(pending.length,1);
 const damageSkills=[{id:'123',maximum:3,formulaAvailable:true}];
 pending.shift().resolve({complete:true,damageSkills,calculation:{damageError:'no_skill_selected'}});
 await Promise.resolve();await Promise.resolve();
 assert.equal(project.draft.attackSkill,'123');
 assert.deepEqual(nodes[0].classes,[]);
 t.mock.timers.tick(60);
 assert.equal(pending.length,1);assert.equal(pending[0].draft.attackSkill,'123');
 pending.shift().resolve({complete:true,damageSkills,calculation:{damage:{skillName:'test',totalMin:'123456',totalMax:'123456',segments:[{label:'main',input:{kind:'magic',attack_element:0},hitMin:'123456',hitMax:'123456',hits:1,skillResult:'100',totalMin:'123456',totalMax:'123456',steps:[]}]}}});
 await Promise.resolve();await Promise.resolve();
 assert.deepEqual(nodes[0].classes,['startup-reveal']);
});

test('short explicitly scoped waits do not instantiate an animation layer',async()=>{
 const {createWaitAnimation}=await import('../ui/presentation/startup-animation.js');
 let timer,cancelled=false;
 const animation=createWaitAnimation({
  document:{createElement(){throw new Error('fast wait must never mount');}},
  delay:fn=>{timer=fn;return 1;},cancel:id=>{assert.equal(id,1);cancelled=true;},
  showAfter:300,scoped:true
 });
 animation.start();animation.finish();assert.equal(cancelled,true);
 timer(); // An already queued callback is harmless after completion.
});
