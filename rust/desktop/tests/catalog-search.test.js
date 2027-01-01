import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,current,addProject,applyEdit,replaceEquipmentItem,undo} from '../ui/state/workspace.js';
import {searchSession,clearSearch,catalogRequest,runCatalogSearch,runCatalogChoices,matchingContext,canApplySearchRow,applyCatalogSelection,resetAppliedSearch} from '../ui/state/catalog-search.js';
const row=(id,eligible=true,level=null)=>({id,name:'name '+id,description:[],eligible,reason:null,level});
function setup(){const w=newWorkspace(),p=current(w),map=new Map(),s=searchSession(map,p);p.draft.jobId=4252;p.draft.baseLevel=260;return {w,p,s,map};}
const response=(request,rows)=>({rows,total:rows.length,offset:request.offset,truncated:false});
test('equipment search applies exact verified ID only and keeps requested +12/A across repeated selections',async()=>{
 const {p,s}=setup();
 applyEdit(p,d=>{replaceEquipmentItem(d,6,'900');d.equipment[6].refine=12;d.equipment[6].grade=4;});
 s.query='鞋';
 const first=row('100'),second=row('18446744073709551615'),notEligible=row('200',false);
 assert.equal(await runCatalogSearch(p,6,s,async request=>{assert.deepEqual(request,{kind:'equipment',query:'鞋',offset:0,limit:80,slot:6,player:{jobId:4252,baseLevel:260},placementMode:'strict',eligibleOnly:true});return response(request,[first,notEligible,second]);}),true);
 assert.equal(applyCatalogSelection(p,6,s,notEligible),false);
 assert.equal(applyCatalogSelection(p,6,s,first),true);
 assert.equal(applyCatalogSelection(p,6,s,second),true);
 assert.equal(p.draft.equipment[6].itemId,'18446744073709551615');
 assert.equal(p.draft.equipment[6].refine,12);assert.equal(p.draft.equipment[6].grade,4);
 assert.equal(applyCatalogSelection(p,4,s,first),false);
});
test('attachment search scopes exact host, slot and socket and never mutates other positions',async()=>{
 const {p,s}=setup();
 applyEdit(p,d=>{replaceEquipmentItem(d,4,'550089');d.equipment[4].cards[0]='12';});
 s.kind='enchant';s.socket=3;
 const matched=row('311224');
 await runCatalogSearch(p,4,s,async request=>{assert.equal(request.hostId,'550089');assert.equal(request.socket,3);return response(request,[matched]);});
 assert.equal(applyCatalogSelection(p,4,s,matched),true);
 assert.equal(p.draft.equipment[4].cards[0],'12');assert.equal(p.draft.equipment[4].enchants[3],'311224');
 applyEdit(p,d=>replaceEquipmentItem(d,4,'123'));
 assert.equal(matchingContext(p,4,s,s.request),false);
 assert.equal(applyCatalogSelection(p,4,s,matched),false);
});
test('skill official max versus actual learned selection and monster identity remain distinct from damage calculations',async()=>{
 const {p,s}=setup();
 p.draft.skills=[{id:'2214',level:3}];
 s.kind='skill';const skill=row('2214',true,5);
 await runCatalogSearch(p,102,s,async request=>response(request,[skill]));
 assert.equal(applyCatalogSelection(p,102,s,skill,3),true);
 assert.equal(p.draft.attackLevel,3);assert.equal(p.draft.attackSkill,'2214');
 assert.equal(applyCatalogSelection(p,102,s,skill,5),true);
 assert.deepEqual(p.draft.skills,[{id:'2214',level:3}]);
 clearSearch(s);s.kind='monster';const monster=row('21064',null);
 await runCatalogSearch(p,6,s,async request=>response(request,[monster]));
 p.draft.combatSettings={monster:{monster_id:1002},def:777};
 const snapshot={monster_id:21064,name:'dummy',size_id:0,element_id:0,element_lv:1,race_id:0,class_id:1,def_before:50,def_after:0,res:0,mdef_before:25,mdef_after:0,mres:0,monster_LUK:0};
 assert.equal(applyCatalogSelection(p,6,s,monster),false);
 assert.equal(p.draft.combatSettings.def,777);
 assert.equal(applyCatalogSelection(p,6,s,monster,null,snapshot),true);
 assert.equal(p.draft.combatSettings.def,0);
 assert.equal(p.draft.combatSettings.monster.monster_id,21064);
 assert.equal(p.draft.targetId,'21064');assert.equal(p.draft.attackSkill,'2214');
 assert.equal(p.draft.targetStats,undefined);
});
test('out-of-order search responses and cross-project selections cannot replace current context',async()=>{
 const {w,p,s,map}=setup(),pending=[];
 const invoke=request=>new Promise(resolve=>pending.push({request,resolve}));
 s.query='old';const first=runCatalogSearch(p,6,s,invoke);
 s.query='new';clearSearch(s);const second=runCatalogSearch(p,6,s,invoke);
 pending[1].resolve(response(pending[1].request,[row('2')]));
 assert.equal(await second,true);
 pending[0].resolve(response(pending[0].request,[row('1')]));
 assert.equal(await first,false);
 assert.equal(s.page.rows[0].id,'2');
 addProject(w,true);
 const p2=current(w),s2=searchSession(map,p2);
 assert.equal(s2.page,null);
 assert.equal(applyCatalogSelection(p2,6,s2,s.page.rows[0]),false);
});

test('verified slot-only stone is independent of physical item selection and replaces only its socket',async()=>{
 const {p,s}=setup();
 p.draft.slotEnchants=[{slot:42,socket:2,itemId:'100'},{slot:41,socket:1,itemId:'200'}];
 replaceEquipmentItem(p.draft,41,'430001');
 p.draft.equipment[41].enchants[0]='500';
 s.kind='enchant';s.slotOnly=true;s.socket=0;
 const stone=row('313524');
 await runCatalogSearch(p,41,s,async request=>{assert.equal(request.hostId,undefined);return response(request,[stone]);});
 assert.equal(applyCatalogSelection(p,41,s,stone),true);
 assert.equal(p.draft.equipment[41].enchants[0],null);
 assert.equal(p.draft.slotEnchants.find(e=>e.slot===41&&e.socket===0).itemId,'313524');
 assert.equal(p.draft.slotEnchants.find(e=>e.slot===42).itemId,'100');
 replaceEquipmentItem(p.draft,41,'123');
 assert.equal(p.draft.slotEnchants.find(e=>e.slot===41&&e.socket===0).itemId,'313524');
});

test('filled equipment field browses all applicable IDs, preselect is not search filter',async()=>{
 const {p,s}=setup();replaceEquipmentItem(p.draft,6,'100');s.selectedId='100';s.preferredId='100';
 const rows=Array.from({length:200},(_,i)=>({...row(String(i+1)),kind:'equipment'}));
 assert.equal(await runCatalogChoices(p,6,s,async request=>{assert.equal(request.query,'');assert.equal(request.eligibleOnly,true);return response(request,rows);}),true);
 assert.equal(s.page.rows.length,200);assert.equal(s.selectedId,'100');assert.equal(applyCatalogSelection(p,6,s,rows[150]),true);
 assert.equal(p.draft.equipment[6].itemId,'151');
});


test('forced mode keeps typed eligible-only scope, invalidates pending strict results, and cannot apply unverified rows',async()=>{
 const {p,s}=setup();
 let resolve;
 const strict=runCatalogChoices(p,4,s,request=>new Promise(done=>{assert.equal(request.placementMode,'strict');assert.equal(request.eligibleOnly,true);assert.equal(request.allItems,undefined);resolve=()=>done(response(request,[row('1')]));}));
 p.draft.force=true;
 resolve();assert.equal(await strict,false);assert.equal(s.page,null);
 const forced={...row('2'),kind:'equipment',forced:true,placementIssues:[{code:'forced_job'}]};
 const raw={...row('3',null),kind:'equipment'};
 await runCatalogChoices(p,4,s,async request=>{assert.equal(request.placementMode,'forced');assert.equal(request.eligibleOnly,true);assert.equal(request.allItems,undefined);return response(request,[forced,raw]);});
 assert.equal(canApplySearchRow(p,s.request,raw),false);
 assert.equal(canApplySearchRow(p,{...s.request,placementMode:'strict'},forced),false);
 assert.equal(applyCatalogSelection(p,4,s,forced),true);
 assert.equal(p.draft.equipment[4].itemId,'2');
 resetAppliedSearch(s);
 assert.equal(s.query,'');assert.equal(s.page,null);assert.equal(s.selectedId,null);
 assert.equal(applyCatalogSelection(p,4,s,forced),false);
 assert.equal(p.draft.force,true);
 const inspect=catalogRequest(p,null,s);
 assert.equal(inspect.eligibleOnly,false);assert.equal(inspect.allItems,undefined);
 assert.equal(canApplySearchRow(p,inspect,forced),false);
});
test('native two-handed candidate removes the physical offhand in the same undoable edit, not by weapon label',async()=>{
 const {p,s}=setup();
 replaceEquipmentItem(p.draft,3,'999');p.draft.equipment[3].cards[0]='11';p.draft.slotEnchants=[{slot:3,socket:2,itemId:'8'},{slot:42,socket:1,itemId:'9'}];
 const two={...row('100'),kind:'equipment',occupiesOffhand:true,name:'ordinary label'};
 const one={...row('101'),kind:'equipment',occupiesOffhand:false,name:'雙手 weapon label'};
 await runCatalogChoices(p,4,s,async request=>response(request,[two,one]));
 assert.equal(applyCatalogSelection(p,4,s,one),true);assert.equal(p.draft.equipment[3].itemId,'999');
 assert.equal(applyCatalogSelection(p,4,s,two),true);assert.equal(p.draft.equipment[3].itemId,null);
 assert.deepEqual(p.draft.equipment[3].cards,[null,null,null,null]);
 assert.deepEqual(p.draft.slotEnchants,[{slot:42,socket:1,itemId:'9'}]);
 assert.equal(p.offhandPreview.occupiesOffhand,true);
 undo(p);assert.equal(p.draft.equipment[3].itemId,'999');assert.equal(p.draft.equipment[3].cards[0],'11');
});

test('manual hole browsing sends part scope without authorizing incompatible placement',async()=>{
 const {p,s}=setup();replaceEquipmentItem(p.draft,10,'19482');s.kind='attachment';s.socket=3;
 const other={...row('313391',false),kind:'enchant'},valid={...row('4700'),kind:'enchant'};
 await runCatalogChoices(p,10,s,async request=>{assert.equal(request.attachmentPartBrowse,true);assert.equal(request.hostId,'19482');assert.equal(request.socket,3);return response(request,[other,valid]);});
 assert.equal(canApplySearchRow(p,s.request,other),false);
 assert.equal(canApplySearchRow(p,s.request,valid),true);
 assert.equal(applyCatalogSelection(p,10,s,valid),true);
});

test('forced hostless attachment picker retains actual card and enchant types', async()=>{
 const {p,s}=setup(); p.draft.force=true; s.kind='attachment'; s.socket=0;
 const card={...row('4005'),kind:'card',forced:true};
 await runCatalogSearch(p,4,s,async request=>{assert.equal(request.hostId,undefined);assert.equal(request.placementMode,'forced');return response(request,[card]);});
 assert.equal(applyCatalogSelection(p,4,s,card),true);
 assert.equal(p.draft.equipment[4].cards[0],'4005');
 clearSearch(s);s.socket=3;
 const enchant={...row('310853'),kind:'enchant',forced:true};
 await runCatalogSearch(p,4,s,async request=>response(request,[enchant]));
 assert.equal(applyCatalogSelection(p,4,s,enchant),true);
 assert.equal(p.draft.equipment[4].enchants[3],'310853');
 assert.deepEqual(p.draft.slotEnchants,[]);
 replaceEquipmentItem(p.draft,4,'640034');
 assert.deepEqual(p.draft.equipment[4].cards,['4005',null,null,null]);
 assert.deepEqual(p.draft.equipment[4].enchants,[null,null,null,'310853']);
});

test('equipment to card to equipment changes the mounted search scope atomically and rejects stale responses',async()=>{
 const {workspaceSearchView}=await import('../ui/views/workspace-search.js');
 const {p,s}=setup(),savedDocument=globalThis.document;
 replaceEquipmentItem(p.draft,4,'100');
 p.draft.equipment[4].cards[0]='200';
 const node=(tag,props={},children=[])=>({
  tag,...props,children:[...children],style:{},isConnected:true,value:props.value??'',
  append(...items){this.children.push(...items);},
  replaceChildren(...items){this.children=items;if(tag==='select')this.value='';},
  addEventListener(){},setAttribute(){},querySelector(){return null;}
 });
 const button=(text,onclick,disabled)=>node('button',{text,onclick,disabled});
 globalThis.document={createDocumentFragment:()=>node('fragment'),createTextNode:text=>node('text',{text}),createElement:tag=>node(tag)};
 const tick=()=>new Promise(resolve=>setImmediate(resolve)),requests=[],pending=[],selected=[];
 const invoke=request=>{requests.push(request);return new Promise(resolve=>pending.push(resolve));};
 function scope(kind,id){s.kind=kind;s.socket=0;s.selectedId=id;s.preferredId=id;s.selectedKind=null;clearSearch(s);}
 const flatten=rows=>rows.flatMap(n=>[n,...flatten(n.children??[])]);
 try{
  scope('equipment','100');
  const view=workspaceSearchView({element:node,t:key=>key,button,project:p,slot:4,session:s,ready:true,invoke,onChanged(){},isCurrent:()=>true,onSelected:r=>selected.push(r?.id??null),clearField(){}});
  const controls=flatten(view),search=controls.find(n=>n.type==='search'),select=controls.find(n=>n.tag==='select'),description=controls.find(n=>n.class==='native-textbox workspace-description');
  await tick();
  assert.equal(requests[0].kind,'equipment');
  scope('attachment','200');
  assert.equal(search.refreshSearchScope({project:p,session:s,slot:4,ready:true,active:true}),true);
  await tick();assert.equal(requests[1].kind,'attachment');assert.equal(requests[1].socket,0);
  scope('equipment','100');
  assert.equal(search.refreshSearchScope({project:p,session:s,slot:4,ready:true,active:true}),true);
  await tick();assert.equal(requests[2].kind,'equipment');
  pending[2](response(requests[2],[{...row('100'),kind:'equipment'}]));await tick();
  assert.equal(select.value,'100|equipment');
  pending[1](response(requests[1],[{...row('200'),kind:'card'}]));
  pending[0](response(requests[0],[{...row('300'),kind:'equipment'}]));await tick();
  assert.equal(select.value,'100|equipment');assert.equal(selected.at(-1),'100');
  assert.equal(flatten(view).find(n=>n.type==='search'),search);
  assert.equal(flatten(view).find(n=>n.tag==='select'),select);
  assert.equal(flatten(view).find(n=>n.class==='native-textbox workspace-description'),description);
  assert.equal(search.refreshSearchScope({project:{...p},session:s,slot:4,ready:true,active:true}),false);
  assert.equal(p.draft.equipment[4].itemId,'100');
  assert.equal(p.draft.equipment[4].cards[0],'200');
 }finally{globalThis.document=savedDocument;}
});
