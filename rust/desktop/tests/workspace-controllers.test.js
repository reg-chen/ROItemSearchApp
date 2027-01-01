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
 const controllers={workspace:{renderToolbar(){},renderStatus(){},renderAll(){}}};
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
