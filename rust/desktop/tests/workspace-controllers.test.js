import test from 'node:test';
import assert from 'node:assert/strict';
import {createWorkspaceState} from '../ui/controllers/workspace-state.js';
import {createWorkspaceUi} from '../ui/controllers/workspace-ui.js';
import {createProjectController} from '../ui/controllers/project-controller.js';
import {createToolsController} from '../ui/controllers/tools-controller.js';
import {createDamageController} from '../ui/controllers/damage-controller.js';
import {createEquipmentController} from '../ui/controllers/equipment-controller.js';
import {createProjectionController} from '../ui/controllers/projection-controller.js';

test('workspace state is owned by one application instance, not a controller module singleton',()=>{
 const a=createWorkspaceState(), b=createWorkspaceState();
 a.host.client={name:'host A'};
 a.selection.slot=35;
 a.catalog.displayNames.remember('item','1001','name');
 a.projection.character.set(1,{pending:true});
 a.sessions.search.set(1,{query:'first'});
 a.settings.layout.active.left='equipment';
 assert.equal(b.host.client,null);
 assert.equal(b.selection.slot,null);
 assert.equal(b.catalog.displayNames.peek('item','1001'),null);
 assert.equal(b.projection.character.size,0);
 assert.equal(b.sessions.search.size,0);
 assert.notEqual(a.workspace,b.workspace);
 assert.notEqual(a.settings.layout,b.settings.layout);
});
test('controllers can compose before mount and UI translation reads the current shared locale',()=>{
 const state=createWorkspaceState(), ui=createWorkspaceUi({state});
 // Rendering and IPC callbacks must not start during controller construction.
 const controllers={};
 const context={state,ui,controllers};
 controllers.project=createProjectController(context);
 controllers.tools=createToolsController(context);
 controllers.damage=createDamageController(context);
 controllers.equipment=createEquipmentController(context);
 controllers.projection=createProjectionController(context);
 assert.equal(typeof controllers.project.setNativeHost,'function');
 assert.equal(typeof controllers.tools.setQueryTransport,'function');
 assert.equal(typeof controllers.tools.setReplayAdapter,'function');
 assert.equal(typeof controllers.damage.results,'function');
 assert.equal(typeof controllers.equipment.equipment,'function');
 assert.equal(typeof controllers.projection.paintCharacterProjection,'function');
 state.settings.locale='zh-TW';const zh=ui.t('workspace.about');
 state.settings.locale='en-US';assert.notEqual(ui.t('workspace.about'),zh);
});

test('PNG export does not rebind an open JSON or mark unsaved edits as saved; Ctrl+S retains original session',async()=>{
 const {setNativeSnapshot,snapshotMatches,projectTabName}=await import('../ui/state/native-project.js');
 const {current}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(), project=current(state.workspace), calls=[];
 const original={id:'json-source',name:'original',fileName:'original.json',canSave:true,draft:structuredClone(project.draft)};
 setNativeSnapshot(project,original);
 project.coverPng=null;project.draft.stats.STR=123;
 const ui={$:()=>({inert:false}),t:key=>key};
 const host={
  saveProject:async(id,draft,name,locale,cover,format)=>{calls.push(['export',id,format]);return {...original,id:'exported-png',name:'report',fileName:'report.png',draft,replacedSource:false};},
  saveCurrent:async(id,draft)=>{calls.push(['save',id]);return {...original,id:'saved-json',draft};},
  closeProject:async id=>calls.push(['close',id])
 };
 state.host.client=host;
 const controllers={workspace:{renderToolbar(){},renderStatus(){},renderAll(){},refreshProject(){}}};
 const controller=createProjectController({state,ui,controllers});
 await controller.saveNativeProject(true,'png');
 assert.equal(project.nativeId,'json-source');
 assert.equal(project.name,'original');
 assert.equal(projectTabName(project),'original.json');
 assert.equal(snapshotMatches(project),false);
 assert.equal(state.host.message,'workspace.pngExported');
 await controller.saveNativeProject();
 assert.equal(project.nativeId,'saved-json');
 assert.equal(projectTabName(project),'original.json');
 assert.equal(snapshotMatches(project),true);
 assert.deepEqual(calls,[['export','json-source','png'],['close','exported-png'],['save','json-source'],['close','json-source']]);
 // A confirmed overwrite of the exact open PNG is the sole exception:
 // refresh the guarded source snapshot instead of leaving stale bytes.
 state.host.client.saveProject=async(id,draft)=>({...original,id:'same-png',draft,replacedSource:true});
 await controller.saveNativeProject(true,'png');
 assert.equal(project.nativeId,'same-png');
 assert.equal(calls.at(-1)[1],'saved-json');
});

test('HP/SP percentage sliders are always editable; HPSP only expands maximum overrides',async()=>{
 const {current}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(),project=current(state.workspace);
 project.coverPng=null;
 const element=(tag,attrs={},children=[])=>({tag,...attrs,children,removeAttribute(){}});
 const ui={element,t:key=>key,button:(text,onclick)=>element('button',{text,onclick}),
  title:key=>element('h2',{text:key}),check:(text,checked,change)=>element('check',{text,checked,change}),
  numberField:(text,value,change)=>element('numberField',{text,value,change})};
 const controllers={workspace:{commit(change){change(project.draft);}},tools:{skillTreeDialog(){}}};
 const c=createProjectionController({state,ui,controllers});
 const flatten=rows=>rows.flatMap(row=>[row,...flatten(row.children??[])]);
 const view=()=>flatten(c.character());
 let nodes=view();
 assert.deepEqual(nodes.filter(n=>n.type==='range').map(n=>n.value),[100,100]);
 assert.ok(nodes.filter(n=>n.type==='range').every(n=>n.class==='character-pool-slider'));
 assert.equal(nodes.filter(n=>n.tag==='numberField').length,0);
 nodes.filter(n=>n.type==='range')[1].onchange({target:{value:'20'}});
 assert.equal(project.draft.spPercent,20);
 nodes.find(n=>n.text==='HPSP').change(true);
 nodes=view();
 assert.deepEqual(nodes.filter(n=>n.tag==='numberField').map(n=>n.text),['MHP','MSP']);
 assert.deepEqual(nodes.filter(n=>n.type==='range').map(n=>n.value),[100,20]);
 nodes.find(n=>n.text==='HPSP').change(false);
 nodes=view();
 assert.equal(nodes.filter(n=>n.tag==='numberField').length,0);
 assert.deepEqual(nodes.filter(n=>n.type==='range').map(n=>n.value),[100,20]);
});


test('Ctrl+S refreshes session and save status without rebuilding equivalent editor; canonical changes only refresh their tabs',async()=>{
 const {setNativeSnapshot,snapshotMatches}=await import('../ui/state/native-project.js');
 const {current}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(),project=current(state.workspace),calls=[];
 const original={id:'source',name:'original',fileName:'original.json',canSave:true,draft:structuredClone(project.draft)};
 setNativeSnapshot(project,original);project.coverPng=null;
 project.draft.stats.STR=123;
 const draft=project.draft,workspace={inert:false},projects={inert:false},focus={isConnected:true,focus(options){calls.push(['focus',options]);}};
 const doc={activeElement:focus,body:{}};globalThis.document=doc;
 const ui={$:id=>id==='workspace'?workspace:projects,t:key=>key};
 let canonicalChange=false,serial=0;
 state.host.client={
  saveCurrent:async(id,snapshot)=>{assert.equal(workspace.inert,true);assert.equal(projects.inert,true);doc.activeElement=doc.body;
   calls.push(['save',id]);const saved=structuredClone(snapshot);if(canonicalChange)saved.stats.STR=124;
   return {...original,id:'saved-'+(++serial),draft:saved};},
  closeProject:async id=>calls.push(['close',id])
 };
 const {affectedDraftTabs}=await import('../ui/state/workspace-refresh.js');
 const controllers={workspace:{renderToolbar(){},renderStatus(){},renderAll(){calls.push('full');},refreshProject(before,{tabs}){assert.equal(workspace.inert,false);calls.push(['refresh',...affectedDraftTabs(before,project.draft),...tabs]);}}};
 try{
  const c=createProjectController({state,ui,controllers});
  await c.saveNativeProject();
  assert.equal(project.draft,draft);
  assert.equal(project.nativeId,'saved-1');
  assert.equal(snapshotMatches(project),true);
  assert.deepEqual(calls,[['save','source'],['close','source'],['focus',{preventScroll:true}],['refresh']]);
  canonicalChange=true;calls.length=0;doc.activeElement=focus;
  await c.saveNativeProject();
  assert.equal(project.draft.stats.STR,124);assert.notEqual(project.draft,draft);
  assert.deepEqual(calls.at(-1),['refresh','character']);
 }finally{delete globalThis.document;}
});

test('workspace structural refresh follows changed draft fields and only mounted dependent columns',async()=>{
 const {affectedDraftTabs,affectedColumns}=await import('../ui/state/workspace-refresh.js');
 const {newDraft}=await import('../ui/state/workspace.js');
 const draft=newDraft(),change=patch=>affectedDraftTabs(draft,{...draft,...patch});
 assert.deepEqual(change({}),[]);
 assert.deepEqual(change({stats:{...draft.stats,STR:10}}),['character']);
 assert.deepEqual(change({attackSkill:'123',attackLevel:3}),['damage']);
 assert.deepEqual(change({combatSettings:{hpsp_input_widget:true}}),['character']);
 assert.deepEqual(change({targetId:'1001'}),['damage','defense','search']);
 assert.deepEqual(change({selectedBuffs:['x']}),[]); // keyed projection repaint
 assert.deepEqual(change({attackSelections:[{slot:4}]}),['triggers']);
 const gear=change({equipment:{4:{itemId:'1001'}}});
 assert.deepEqual(gear,['equipment','search','function','triggers']);
 assert.deepEqual(affectedColumns({active:{left:'character',middle:'equipment',right:'damage'}},gear),['middle']);
 assert.deepEqual(affectedColumns({active:{left:'character',middle:'equipment',right:'damage'}},[]),[]);
 assert.equal(change({unrecognizedFutureField:true}).length,11);
});

test('catalog replacement rejects delayed enchant, lapine and skill responses from prior generation',async()=>{
 const {current}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(),project=current(state.workspace);
 project.draft.equipment[4]={itemId:'123'};
 state.host.status={catalogReady:true};
 const deferred=()=>{let resolve,reject;const promise=new Promise((res,rej)=>{resolve=res;reject=rej;});return {promise,resolve,reject};};
 const enchants=[deferred(),deferred()],lapines=[deferred(),deferred()],skills=[deferred(),deferred()];
 let ei=0,li=0,si=0,paints=0;
 state.host.client={enchantSlots:()=>enchants[ei++].promise,lapineTargets:()=>lapines[li++].promise,skills:{rows:()=>skills[si++].promise}};
 const controllers={workspace:{renderTabs(){paints++;},refreshProject(){paints++;}}};
 const context={state,ui:{},controllers};
 controllers.equipment=createEquipmentController(context);controllers.tools=createToolsController(context);
 const tick=()=>new Promise(resolve=>setImmediate(resolve));
 controllers.equipment.updateEnchantSlots();controllers.equipment.updateEnchantSlots();
 controllers.tools.updateLapineTargets();controllers.tools.updateLapineTargets();
 void controllers.tools.refreshSkillRules();await tick();
 assert.equal(ei,1);assert.equal(li,1);assert.equal(si,1);
 state.catalog.scope.clear();
 controllers.equipment.updateEnchantSlots();controllers.tools.updateLapineTargets();void controllers.tools.refreshSkillRules();await tick();
 enchants[1].resolve({'123':[3]});lapines[1].resolve({'123':true});skills[1].resolve([{id:'new'}]);await tick();
 const before=paints;
 enchants[0].resolve({'123':[0]});lapines[0].resolve({'123':false});skills[0].resolve([{id:'old'}]);await tick();
 assert.deepEqual(state.catalog.enchantSlots.get('123'),[3]);
 assert.equal(state.catalog.lapineTargets.get('123'),true);
 assert.deepEqual(state.catalog.customSkillRows,[{id:'new'}]);
 assert.equal(paints,before);
});

test('closing a project releases every registered project and slot cache without touching another project',async()=>{
 const {current,addProject}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(),closed=current(state.workspace),other=addProject(state.workspace);
 const controllers={workspace:{renderAll(){},refreshProject(){},renderStatus(){}}};
 state.host.client={workspacePrompt:async()=>true};
 for(const map of [state.sessions.analysis,state.sessions.search,state.projection.buffOrder,state.projection.character,state.projection.damageChoice,state.projection.damageFilters,state.projection.damageGroups,state.projection.triggers]){
  map.set(closed.id,{rows:['old']});map.set(other.id,{rows:['keep']});
 }
 for(const map of [state.sessions.functions,state.catalog.presetNames,state.catalog.legacyPresetOrigins]){
  map.set(closed.id+':4',{old:true});map.set(other.id+':4',{keep:true});
 }
 state.catalog.generatedNotes.set(closed,new Map());state.catalog.activeEnchant={project:closed};
 state.projection.effectPreview={project:closed};state.selection.effectFocus={projectId:closed.id};
 const controller=createProjectController({state,ui:{},controllers});
 await controller.closeCurrentProject(closed);
 assert.deepEqual(state.workspace.projects,[other]);
 for(const map of [state.sessions.analysis,state.sessions.search,state.projection.buffOrder,state.projection.character,state.projection.damageChoice,state.projection.damageFilters,state.projection.damageGroups,state.projection.triggers]){
  assert.equal(map.has(closed.id),false);assert.equal(map.has(other.id),true);
 }
 for(const map of [state.sessions.functions,state.catalog.presetNames,state.catalog.legacyPresetOrigins]){
  assert.equal(map.has(closed.id+':4'),false);assert.equal(map.has(other.id+':4'),true);
 }
 assert.equal(state.catalog.generatedNotes.has(closed),false);assert.equal(state.catalog.activeEnchant,null);
 assert.equal(state.projection.effectPreview,null);assert.equal(state.selection.effectFocus,null);
});

test('switching catalog supersedes an unfinished rune list and an item-source report for the same ID',async()=>{
 const state=createWorkspaceState(),runes=[],sources=[];
 const pending=list=>new Promise(resolve=>list.push(resolve));
 const tick=()=>new Promise(resolve=>setImmediate(resolve));
 state.host.status={catalogReady:true};
 state.host.client={selectCatalog:async()=>({catalogReady:true}),runeChoices:()=>pending(runes),itemSources:()=>pending(sources)};
 const ui={t:key=>key,$:()=>({inert:false})};
 const controllers={workspace:{renderToolbar(){},renderStatus(){},renderAll(){},refreshProject(){},renderTabs(){}},tools:{setQueryTransport(){},setReplayAdapter(){}}};
 const ctx={state,ui,controllers};
 controllers.project=createProjectController(ctx);controllers.projection=createProjectionController(ctx);
 const previousDocument=globalThis.document,raw={isConnected:true,textContent:''};
 globalThis.document={getElementById:id=>id==='raw-item'?raw:null};
 try{
  await controllers.project.selectCatalog();await tick();
  state.selection.preview={kind:'equipment',id:'123'};controllers.projection.refreshSourceView();await tick();
  await controllers.project.selectCatalog();await tick();
  state.selection.preview={kind:'equipment',id:'123'};controllers.projection.refreshSourceView();await tick();
  runes[1]([{id:'new'}]);sources[1]({items:[{rawProgram:['new']}],sets:[]});await tick();
  assert.deepEqual(state.catalog.runeRows,[{id:'new'}]);assert.equal(raw.textContent,'new');
  runes[0]([{id:'old'}]);sources[0]({items:[{rawProgram:['old']}],sets:[]});await tick();
  assert.deepEqual(state.catalog.runeRows,[{id:'new'}]);assert.equal(raw.textContent,'new');
 }finally{globalThis.document=previousDocument;}
});
