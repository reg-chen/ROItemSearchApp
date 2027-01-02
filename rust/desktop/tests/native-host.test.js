import test from 'node:test';
import assert from 'node:assert/strict';
import {createNativeHost} from '../ui/adapters/native-host.js';
import {createEquipmentTransport} from '../ui/adapters/equipment-preset.js';
import {addOpenedProject,newWorkspace,current} from '../ui/state/workspace.js';

test('native bridge has a finite scoped command map and never accepts renderer paths',async()=>{
  const calls=[];
  const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
  await host.status();await host.selectCatalog();await host.openProject();await host.diagnoseProject();await host.saveProject(null,{jobId:1},'裝備.json複製');
  await host.duplicateProject('id');await host.closeProject('id');
  await host.jobTree(4252);await host.search({kind:'equipment',query:'example',slot:4});await host.skills.rows();await host.skills.labels();await host.skills.official('1');await host.skills.set('1','name',{});await host.skills.remove('1');await host.skills.restore('1');
  await host.query.targets({kind:'enchant',query:'x',showAll:false});
  await host.query.routes({kind:'enchant',targetId:'9007199254740993',showAll:true});
  await host.query.detail({kind:'enchant',targetId:'x',routeId:'y'});
  await host.replay.open();await host.replay.refresh({file:'id',latest:true});await host.replay.query({file:'id'});await host.replay.packetDetail({file:'id',id:'4'});await host.replay.close('id');
  await host.equipment.preview({slot:4,itemId:"123",refine:12,grade:4,player:{jobId:4252,baseLevel:260}});await host.equipment.open(4);await host.equipment.save(4,{itemId:'9007199254740993'});
  assert.deepEqual(calls.map(x=>x.name),['host_status','catalog_select','project_open','project_diagnose','project_save','project_duplicate','project_close','job_tree','catalog_search','skill_rows','skill_labels','skill_official','skill_set','skill_remove','skill_restore','catalog_targets','catalog_routes','catalog_detail','replay_open','replay_refresh','replay_query','replay_packet','replay_close','equipment_enhancement_preview','equipment_open','equipment_save']);
  for(const name of ['catalog_select','project_open','replay_open'])assert.deepEqual(calls.find(x=>x.name===name).args,{});
  assert.equal(calls.find(x=>x.name==='project_save').args.preferredName,'裝備.json複製');
  assert.equal(calls.at(-1).args.piece.itemId,'9007199254740993');
  assert.equal(host.invoke,undefined);assert.equal(host.readFile,undefined);assert.equal(host.execute,undefined);
  assert.equal(host.query.action,undefined);
});
test('native errors and chooser cancellation are not reported as success',async()=>{
  const host=createNativeHost(async name=>{if(name==='project_save')throw 'Invalid project';return null;});
  await assert.rejects(host.saveProject(null,{}),/Invalid project/);
  assert.equal(await host.openProject(),null);
  const adapter=createEquipmentTransport({open:async()=>null,save:async()=>false});
  assert.equal(await adapter.open(4),null);
  assert.equal(await adapter.save(4,{itemId:'9007199254740993',refine:14,grade:4,cards:[],enchants:[],note:''}),false);
});
test('native structured diagnostic errors preserve issue payload without parsing message',async()=>{
  const payload={message:'Calculation rejected',issues:[{code:'missing_roc_skill',severity:'error',impact:'rejected',location:{field:'selected_skills[0]'},facts:{kind:'none'},message:null}]};
  const host=createNativeHost(async()=>{throw payload;});
  await assert.rejects(host.exportRoc(null,{}),error=>error.message===payload.message&&error.issues===payload.issues);
});
test('opened project is independent from existing draft and retains scoped opaque ID',()=>{
  const workspace=newWorkspace(),old=current(workspace);
  const projection=structuredClone(old.draft);
  projection.stats.STR=120;
  const added=addOpenedProject(workspace,projection,'Character.json','project-2');
  assert.equal(workspace.projects.length,2);
  assert.equal(added.nativeId,'project-2');assert.equal(current(workspace),added);
  projection.stats.STR=54;assert.equal(added.draft.stats.STR,120);assert.equal(old.draft.stats.STR,1);
  assert.throws(()=>addOpenedProject(workspace,{},'bad','bad'));
  assert.equal(workspace.projects.length,2);
});

import {readFile} from 'node:fs/promises';
test('renderer command map, Rust registration and main-webview ACL match exactly',async()=>{
  const root=new URL('../',import.meta.url);
  const read=name=>readFile(new URL(name,root),'utf8');
  const bridge=await read('ui/adapters/native-host.js');
  const build=await read('src-tauri/build.rs');
  const main=await read('src-tauri/src/main.rs');
  const acl=JSON.parse(await read('src-tauri/capabilities/main-window.json'));
  const child=JSON.parse(await read('src-tauri/capabilities/query-windows.json'));
  const lapine=JSON.parse(await read('src-tauri/capabilities/lapine-window.json'));
  const toolCaps=await Promise.all(["compare-tool","rotation-tool","replay-tool","skills-tool","batch-tool","log-tool","trace-tool","skill-tree-tool","monster-tool","about-tool","diagnostic-tool","project-image-tool","preferences-tool","item-reference-tool","pet-tool","refinement-tool","enchant-budget-tool","updater-tool"].map(async name=>JSON.parse(await read("src-tauri/capabilities/"+name+".json"))));
  const enchantQuery=JSON.parse(await read('src-tauri/capabilities/enchant-query-window.json'));
  const config=JSON.parse(await read('src-tauri/tauri.conf.json'));
  const commands=[...bridge.matchAll(/call\('([a-z_]+)'/g)].map(x=>x[1]).sort();
  const registrations=[...main.matchAll(/(?:commands::[a-z_]+|query_windows|standalone_windows|skill_tree_window|monster_window|item_window|updater)::([a-z_]+),/g)].map(x=>x[1]).sort();
  const manifest=[...build.matchAll(/"([a-z_]+)"/g)].map(x=>x[1]).sort();
  assert.deepEqual(commands,registrations);
  // Every feature handler is registered from its defining module, not via a
  // facade/re-export that could hide a renamed or unregistered IPC command.
  const commandRoot=await read('src-tauri/src/commands/mod.rs');
  const featureModules=[...commandRoot.matchAll(/^pub mod ([a-z_]+);$/gm)].map(x=>x[1]);
  const definitions=(await Promise.all(featureModules.map(async feature=>{
    const source=await read('src-tauri/src/commands/'+feature+'.rs');
    return [...source.matchAll(/#\[tauri::command\]\s*pub (?:async )?fn ([a-z_]+)\(/g)].map(x=>feature+'::'+x[1]);
  }))).flat().sort();
  const featureRegistrations=[...main.matchAll(/commands::([a-z_]+::[a-z_]+),/g)].map(x=>x[1]).sort();
  assert.deepEqual(definitions,featureRegistrations);
  assert.equal(new Set(definitions.map(path=>path.split('::')[1])).size,definitions.length);

  assert.deepEqual(commands,manifest);
  const all=new Set([...acl.permissions,...child.permissions,...lapine.permissions,...enchantQuery.permissions,...toolCaps.flatMap(cap=>cap.permissions)].filter(p=>p.startsWith('allow-')));
  assert.deepEqual([...all].sort(),commands.map(name=>'allow-'+name.replaceAll('_','-')).sort());
  assert.deepEqual(child.permissions.filter(p=>p.startsWith('allow-')).sort(),['allow-catalog-targets','allow-catalog-routes','allow-catalog-detail','allow-query-window-context','allow-query-window-ready','allow-query-window-close','allow-query-window-submit','allow-item-reference-open'].sort());
  assert.deepEqual(child.windows,['query-enchant','query-lapine','query-reform','query-rune']);assert.equal(child.remote,undefined);assert.deepEqual(lapine.windows,['query-lapine']);assert.ok(lapine.permissions.every(p=>p.startsWith('allow-lapine-')));
  assert.deepEqual(enchantQuery.windows,['query-enchant']);assert.deepEqual(enchantQuery.permissions,['allow-enchant-budget-open']);
  assert.ok(!acl.permissions.includes('allow-catalog-enchant-budget'));
  for(const command of ['toggle','apply','cancel'])assert.ok(!acl.permissions.includes('allow-updater-'+command));
  assert.ok(!acl.permissions.includes('allow-budget-trial-begin'));
  assert.ok(!acl.permissions.includes('allow-query-window-submit'));
  assert.deepEqual(acl.windows,['main']);assert.equal(acl.remote,undefined);
  assert.deepEqual(config.app.security.capabilities,['main-window','query-windows','lapine-window',...toolCaps.filter(cap=>cap.identifier!=="updater-tool").map(cap=>cap.identifier),enchantQuery.identifier,"updater-tool"]);
  assert.match(config.app.security.csp,/connect-src ipc: http:\/\/ipc\.localhost;/);
  assert.equal(config.app.withGlobalTauri,true);
  assert.equal(config.app.windows.find(w=>w.label==='main').visible,false);
  assert.ok(acl.permissions.includes('allow-main-window-ready'));
  assert.ok(!child.permissions.includes('allow-main-window-ready'));
  assert.equal(config.bundle.active,false);
  const scoped={
    'compare-tool':['tool-window-request-refresh','project-compare','project-open','project-duplicate','project-close','catalog-search'],
    'rotation-tool':['tool-window-request-refresh','project-rotation','rotation-catalog','project-duplicate','project-close','catalog-search'],
    'replay-tool':['replay-open','replay-refresh','replay-query','replay-packet','replay-close'],
    'skills-tool':['skill-rows','skill-labels','skill-official','skill-set','skill-remove','skill-restore'],
    'batch-tool':['batch-scan','batch-execute','batch-cancel'],
    'log-tool':[],
    'trace-tool':[],
    'about-tool':[],
    'diagnostic-tool':[],
    'project-image-tool':[],
    'preferences-tool':['divine-pride-preferences','divine-pride-config'],
    'pet-tool':['pet-catalog','item-reference-open'],'refinement-tool':['refinement-options','refinement-rules','refinement-candidates','refinement-budget','budget-trial-begin','budget-trial-cancel','item-reference-open'],
    'updater-tool':['updater-check','updater-toggle','updater-apply','updater-cancel'],
    'enchant-budget-tool':['catalog-detail','catalog-enchant-budget','budget-trial-begin','budget-trial-cancel','item-reference-open']
  };
  for(const cap of toolCaps){
    assert.deepEqual(cap.windows,['tool-'+cap.identifier.replace('-tool','')]);
    if(cap.identifier==='item-reference-tool'){
      assert.deepEqual(cap.permissions.filter(s=>s.startsWith('allow-')).sort(),['context','search','detail','link','related','related-open','related-scope','ready'].map(s=>'allow-item-reference-'+s).sort());
      assert.equal(cap.remote,undefined);continue;
    }
    if(cap.identifier==='monster-tool'){
      assert.deepEqual(cap.permissions.filter(s=>s.startsWith('allow-')).sort(),['allow-monster-window-context','allow-monster-window-mode','allow-monster-window-search','allow-monster-window-locations','allow-monster-window-presets','allow-monster-window-lookup','allow-monster-window-drops','allow-item-reference-open','allow-monster-window-save','allow-monster-window-link','allow-monster-window-submit','allow-monster-window-ready','allow-monster-window-close'].sort());
      assert.equal(cap.remote,undefined);continue;
    }
    if(cap.identifier==='skill-tree-tool'){
      assert.deepEqual(cap.permissions.filter(s=>s.startsWith('allow-')).sort(),['allow-skill-tree-window-context','allow-skill-tree-window-icons','allow-skill-tree-window-edit','allow-skill-tree-window-export','allow-skill-tree-window-finish-export','allow-skill-tree-window-import','allow-skill-tree-window-apply-import','allow-skill-tree-window-ready','allow-skill-tree-window-close'].sort());
      assert.equal(cap.remote,undefined);continue;
    }
    assert.deepEqual(cap.permissions.filter(s=>s.startsWith('allow-')).sort(),['tool-window-context' ,'tool-window-ready','tool-window-close',...scoped[cap.identifier]].map(s=>'allow-'+s).sort());
    assert.equal(cap.remote,undefined);
  }
  assert.ok(!acl.permissions.some(s=>s.startsWith('allow-replay-')||s.startsWith('allow-batch-')));
  assert.ok(!acl.permissions.includes('allow-tool-window-context'));
  assert.ok(!acl.permissions.includes('allow-divine-pride-preferences'));
  assert.ok(!acl.permissions.includes('allow-divine-pride-config'));

});

test('Divine Pride bridge is explicit fixed-purpose and credential is never returned by adapter',async()=>{
  const calls=[];
  const host=createNativeHost(async(name,args)=>{calls.push({name,args});return name==='divine_pride_config'?true:null;});
  await host.database.open({kind:'equipment',id:'9007199254740993'});
  await host.database.lookup('21064',true);
  assert.equal(await host.database.config(),true);
  assert.deepEqual(calls,[
    {name:'divine_pride_open',args:{kind:'equipment',id:'9007199254740993',provider:null}},
    {name:'divine_pride_monster',args:{id:'21064',fresh:true}},
    {name:'divine_pride_config',args:{}}
  ]);
  assert.equal(host.database.getKey,undefined);
  assert.equal(host.database.key,undefined);
});

test('native preferences uses explicit key write or clear and returns only status',async()=>{
 const calls=[];
 const host=createNativeHost(async(name,args)=>{calls.push({name,args});return {configured:true,remembered:true};});
 assert.deepEqual(await host.database.preferences('status'),{configured:true,remembered:true});
 await host.database.preferences('save','synthetic-key',true);
 await host.database.preferences('clear');
 await host.database.preferences('save','ragna-test-key',true,'ragnaplace');
 await host.database.preferences('select',null,null,'ragnaplace');
 assert.deepEqual(calls,[
  {name:'divine_pride_preferences',args:{action:'status',key:null,remember:null,provider:null}},
  {name:'divine_pride_preferences',args:{action:'save',key:'synthetic-key',remember:true,provider:null}},
  {name:'divine_pride_preferences',args:{action:'clear',key:null,remember:null,provider:null}},
  {name:'divine_pride_preferences',args:{action:'save',key:'ragna-test-key',remember:true,provider:'ragnaplace'}},
  {name:'divine_pride_preferences',args:{action:'select',key:null,remember:null,provider:'ragnaplace'}},
 ]);
});

test('PNG Save As and Current complete the native-selected token; cancel on render failure',async()=>{
 const calls=[],report={title:'report',view:{complete:true}};
 const host=createNativeHost(async(name,args)=>{
   calls.push({name,args});
   return name==='project_finish_png'?{id:'saved',canSave:true}:{token:'42',report};
 },async (actual,locale)=>{assert.equal(actual,report);assert.equal(locale,'en-US');return 'PNG';},async()=> 'classic');
 assert.equal((await host.saveProject('existing',{},'report','en-US',null,'png')).id,'saved');
 assert.equal((await host.saveCurrent('saved',{},'en-US')).id,'saved');
 assert.deepEqual(calls.map(c=>c.name),['project_save','project_finish_png','project_save_current','project_finish_png']);
 assert.equal(calls[0].args.format,'png');
 assert.deepEqual(calls[1].args,{token:'42',image:'PNG'});
 const failing=createNativeHost(async(name,args)=>{
   calls.push({name,args});
   return name==='project_finish_png'?null:{token:'43',report};
 },async()=>{throw new Error('render failed');},async()=> 'classic');
 await assert.rejects(failing.saveProject('existing',{},'report','zh-TW',null,'png'),/render failed/);
 assert.deepEqual(calls.at(-1).args,{token:'43',image:null});
});

test('PNG save never reports a token or empty completion as a saved project',async()=>{
 const calls=[];
 const missing=createNativeHost(async(name,args)=>{calls.push({name,args});return name==='project_save'?{token:'missing'}:null;},undefined,async()=> 'classic');
 await assert.rejects(missing.saveProject('existing',{},'report','en-US',null,'png'),/Missing project image report/);
 assert.deepEqual(calls.at(-1).args,{token:'missing',image:null});
 const empty=createNativeHost(async(name)=>name==='project_save'?{token:'empty',report:{}}:null,async()=>'PNG',async()=> 'classic');
 await assert.rejects(empty.saveProject('existing',{},'report','en-US',null,'png'),/Project PNG was not saved/);
});

test('skill allocation file bridge carries only a bound token and acceptance',async()=>{
  const calls=[];
  const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
  await host.skillTreeWindow.exportAllocation(7);
  await host.skillTreeWindow.finishExport(7,'png','RASTER');
  await host.skillTreeWindow.importAllocation(7);
  await host.skillTreeWindow.applyImport(7,false);
  assert.deepEqual(calls,[
    {name:'skill_tree_window_export',args:{token:7}},
    {name:'skill_tree_window_finish_export',args:{token:7,pngToken:'png',image:'RASTER'}},
    {name:'skill_tree_window_import',args:{token:7}},
    {name:'skill_tree_window_apply_import',args:{token:7,accepted:false}}
  ]);
});

test('custom cover uses the bound native save token and the selected raster, not the report renderer',async()=>{
 const calls=[];
 const host=createNativeHost(async(name,args)=>{
  calls.push({name,args});
  return name==='project_finish_png'?{id:'saved'}:{token:'77',report:null,custom_cover:true};
 },async()=>{throw new Error('must not render report')},async()=>({mode:'custom',style:'classic'}));
 let converted=0;
 assert.equal((await host.saveProject('existing',{},'character','zh-TW',async()=>{converted++;return 'COVER';},'png')).id,'saved');
 assert.equal(converted,1);
 assert.deepEqual(calls[0],{name:'project_save',args:{id:'existing',draft:{},preferredName:'character',format:'png',customCover:true}});
 assert.deepEqual(calls[1],{name:'project_finish_png',args:{token:'77',image:'COVER',customOnly:true}});
});

test('choosing JSON never converts a selected original image',async()=>{
 const host=createNativeHost(async(name)=>name==='project_save'?{id:'saved-json'}:null);
 assert.equal((await host.saveProject('existing',{},'character','zh-TW',()=>{throw new Error('unexpected raster conversion');})).id,'saved-json');
});

test('PNG report style selection is cancellable and forwarded only to default image renderer',async()=>{
 const calls=[],report={title:'report'};
 const invoke=async(name,args)=>{calls.push({name,args});return name==='project_finish_png'?{id:'saved'}:{token:'layout',report};};
 let chosen=[];
 const host=createNativeHost(invoke,async(r,l,style)=>{chosen.push(style);return 'PNG';},async()=> 'compact');
 assert.equal((await host.saveCurrent('saved',{},'zh-TW')).id,'saved');
 assert.deepEqual(chosen,['compact']);
 const cancel=createNativeHost(invoke,async()=>{throw Error('must not render');},async()=>null);
 const before=calls.length;
 assert.equal(await cancel.saveProject(null,{},'report','zh-TW',null,'png'),null);
 assert.equal(calls.length,before,'cancel before native file dialog');
});


test('a selected cover offers all export modes without forcing conversion',async()=>{
 const calls=[],report={title:'report'},renders=[];
 const invoke=async(name,args)=>{calls.push({name,args});return name==='project_finish_png'?{id:'saved'}:{token:'cover',report,custom_cover:true};};
 let converted=0,choice={mode:'combined',style:'compact'};
 const host=createNativeHost(invoke,async(r,l,style,cover)=>{renders.push({style,cover});return 'REPORT';},async(l,hasCover)=>{assert.equal(hasCover,true);return choice;});
 const cover=async()=>{converted++;return 'ORIGINAL';};
 await host.saveProject(null,{},'report','zh-TW',cover,'png');
 assert.deepEqual(renders,[{style:'compact',cover:'ORIGINAL'}]);
 assert.deepEqual(calls.at(-1).args,{token:'cover',image:'REPORT',originalCover:'ORIGINAL'});
 choice={mode:'report',style:'classic'};
 await host.saveCurrent('saved',{},'zh-TW',cover);
 assert.deepEqual(renders.at(-1),{style:'classic',cover:null});
 assert.deepEqual(calls.at(-1).args,{token:'cover',image:'REPORT'});
 assert.equal(converted,1);
 choice=null;
 assert.equal(await host.saveCurrent('saved',{},'zh-TW',cover),null);
 assert.deepEqual(calls.at(-1).args,{token:'cover',image:null});
 assert.equal(converted,1);
});


test('PNG Save As presents the content choice before opening the native file dialog',async()=>{
 const steps=[];
 const host=createNativeHost(async(name,args)=>{
   steps.push(name);
   if(name==='project_save')return {token:'same',report:{title:'report'}};
   return {id:'saved'};
 },async()=>{steps.push('render');return 'PNG';},async()=>{steps.push('choose');return 'classic';});
 await host.saveProject('existing',{},'same','zh-TW',null,'png');
 assert.deepEqual(steps,['choose','project_save','render','project_finish_png']);
 const cancelFile=createNativeHost(async(name)=>{steps.push(name);return null;},async()=>{throw Error('must not render');},async()=> 'classic');
 assert.equal(await cancelFile.saveProject('existing',{},'same','zh-TW',null,'png'),null);
});

test('item reference has fixed narrow commands and preserves exact string IDs',async()=>{
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
 await host.itemReference.open();await host.itemReference.open('9007199254740993');await host.itemReference.open('9007199254740993',{focusPrice:true});await host.itemReference.search('描述',100);await host.itemReference.detail('9007199254740993');await host.database.open({kind:'item',id:'9007199254740993',scope:'itemReference'});
 assert.deepEqual(calls,[{name:'item_reference_open',args:{id:null}},{name:'item_reference_open',args:{id:'9007199254740993'}},{name:'item_reference_open',args:{id:'9007199254740993',focusPrice:true}},{name:'item_reference_search',args:{query:'描述',offset:100,category:null}},{name:'item_reference_detail',args:{id:'9007199254740993'}},{name:'item_reference_link',args:{id:'9007199254740993'}}]);
 assert.equal(host.itemReference.openUrl,undefined);
});


test('shared external database API retains exact IDs and scoped native operations', async()=>{
 const calls=[]; const host=createNativeHost(async(name,args)=>{calls.push({name,args});});
 await host.database.open({kind:'monster',id:'22383',provider:'ragnaplace',scope:'monsterWindow',token:7});
 await host.database.open({kind:'item',id:'9007199254740993',scope:'itemReference'});
 await host.database.open({kind:'equipment',id:'9007199254740993'});
 assert.deepEqual(calls,[
  {name:'monster_window_link',args:{token:7,id:'22383',provider:'ragnaplace'}},
  {name:'item_reference_link',args:{id:'9007199254740993'}},
  {name:'divine_pride_open',args:{kind:'equipment',id:'9007199254740993',provider:null}}
 ]);
 assert.throws(()=>host.database.open({kind:'monster',id:'22383',scope:'itemReference'}),TypeError);
 assert.throws(()=>host.database.open({kind:'monster',id:'22383',scope:'monsterWindow'}),TypeError);
});

test('updater close correlation remains scoped to the existing workspace lifecycle',async()=>{
  const calls=[];
  const host=createNativeHost(async(name,args)=>{calls.push({name,args});return null;});
  const request={active:0,projects:[]};
  await host.closeWorkspace(request);
  await host.closeWorkspace(request,'42');
  await host.cancelWorkspaceClose('42');
  assert.deepEqual(calls,[
    {name:'workspace_close',args:{request,updateId:null}},
    {name:'workspace_close',args:{request,updateId:'42'}},
    {name:'workspace_close_cancel',args:{updateId:'42'}}
  ]);
  assert.equal(host.startUpdater,undefined);
});

test('enchant budget is a read-only explicit native request, not an automatic calculation',async()=>{
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return {cases:[]};});
 assert.equal(calls.length,0);
 const request={targetId:'9007199254740993',tableId:'1',grade:2,method:'simulation',slots:[{socket:3,initialItemId:'123',goalItemId:'456'},{socket:2,initialItemId:null,goalItemId:null}]};
 assert.deepEqual(await host.query.budget(request),{cases:[]});
 assert.deepEqual(calls,[{name:'catalog_enchant_budget',args:{request}}]);
});

test('native real trial has a scoped reservation and cancellation ticket',async()=>{
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return name.endsWith('_begin')?'73':null;});
 const id=await host.query.budgetBegin();
 await host.query.budget({method:'simulation'},id);
 await host.query.budgetCancel(id);
 assert.deepEqual(calls,[{name:'budget_trial_begin',args:{}},{name:'catalog_enchant_budget',args:{request:{method:'simulation'},runId:'73'}},{name:'budget_trial_cancel',args:{runId:'73'}}]);
});

test('enchant budget opens with only stable selected identities, never a renderer scope snapshot',async()=>{
 const calls=[];const host=createNativeHost(async(name,args)=>{calls.push({name,args});return true;});
 await host.query.openBudget('9007199254740993','10002:3','row:4');
 assert.deepEqual(calls,[{name:'enchant_budget_open',args:{targetId:'9007199254740993',routeId:'10002:3',rowId:'row:4'}}]);
});
