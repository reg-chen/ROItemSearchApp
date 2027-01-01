import test from 'node:test';
import assert from 'node:assert/strict';
import {createWorkspaceState} from '../ui/controllers/workspace-state.js';
import {readUpdatePreferences,writeUpdatePreference,UPDATE_PREFERENCES_KEY} from '../ui/state/update-preferences.js';
import {createProjectController} from '../ui/controllers/project-controller.js';

async function fixture(t,{restoreFails=false,confirm=false,autoClose=false}={}){
 const previousDocument=globalThis.document,previousTauri=globalThis.__TAURI__,previousStorage=globalThis.localStorage;
 t.after(()=>{globalThis.document=previousDocument;globalThis.__TAURI__=previousTauri;globalThis.localStorage=previousStorage;});
 globalThis.document={title:''};
 const storage=new Map();globalThis.localStorage={getItem:k=>storage.get(k)??null,setItem:(k,v)=>storage.set(k,v)};
 if(autoClose)writeUpdatePreference('autoClose',true);
 const listeners={},calls=[],nodes={workspace:{},projects:{}};
 globalThis.__TAURI__={event:{listen:async(k,fn)=>{listeners[k]=fn;return()=>{};}}};
 const state=createWorkspaceState();
 const ui={$:k=>nodes[k],t:k=>k};
 const noop=()=>{};
 const controllers={tools:{installQueryListeners:noop,setQueryTransport:noop,setReplayAdapter:noop},workspace:{renderToolbar:noop,renderStatus:noop,renderAll:noop}};
 const controller=createProjectController({state,ui,controllers});
 const client={
  status:async()=>({catalogReady:false}),
  restoreWorkspace:async()=>{if(restoreFails)throw Error('recovery failed');return null;},
  workspacePrompt:async kind=>{calls.push(['prompt',kind]);return confirm;},
  closeWorkspace:async(request,id)=>calls.push(['close',request,id]),
  cancelWorkspaceClose:async id=>calls.push(['cancel',id])
 };
 await controller.setNativeHost(client);
 return {state,calls,nodes,client,close:id=>listeners['ro-workspace-close']({payload:{updateId:id}})};
}

test('cancelled updater does not close or modify the workspace; normal close is unchanged',async t=>{
 const f=await fixture(t);
 await f.close('42');
 assert.deepEqual(f.calls,[['prompt','workspace_update_close'],['cancel','42']]);
 assert.equal(f.nodes.workspace.inert,false);
 f.calls.length=0;
 await f.close(null);
 assert.deepEqual(f.calls,[['prompt','workspace_close_dirty']]);
});

test('verified updater reuses the recovered-workspace save request and exact correlation ID',async t=>{
 const f=await fixture(t,{confirm:true});
 await f.close('17');
 assert.equal(f.calls[0][1],'workspace_update_close');
 assert.equal(f.calls[1][0],'close');
 assert.equal(f.calls[1][2],'17');
 assert.equal(f.calls[1][1].projects.length,1);
 assert.equal(f.nodes.workspace.inert,true);
});

test('busy or unrecovered workspace refuses update shutdown without discarding state',async t=>{
 const f=await fixture(t,{restoreFails:true,confirm:true});
 await f.close('9');
 assert.deepEqual(f.calls,[['cancel','9']]);
});


test('busy workspace cancels update even when automatic close is enabled',async t=>{
 const f=await fixture(t,{confirm:true,autoClose:true});
 f.state.host.busy=true;
 await f.close('10');
 assert.deepEqual(f.calls,[['cancel','10']]);
});
test('opted-in automatic updater close skips prompt but preserves normal close confirmation',async t=>{
 const f=await fixture(t,{autoClose:true});
 await f.close(null);
 assert.deepEqual(f.calls,[['prompt','workspace_close_dirty']]);
 f.calls.length=0;
 await f.close('approved');
 assert.equal(f.calls.length,1);
 assert.equal(f.calls[0][0],'close');
 assert.equal(f.calls[0][2],'approved');
 assert.equal(f.calls[0][1].projects.length,1);
});
test('update preferences default off, stay independent, and storage errors fail closed',()=>{
 const map=new Map();
 const storage={getItem:k=>map.get(k)??null,setItem:(k,v)=>map.set(k,v)};
 assert.deepEqual(readUpdatePreferences(storage),{autoClose:false,autoCheckProgram:false});
 for(const v of ['"true"','1','{}','invalid','{"autoClose":"true"}']){map.set(UPDATE_PREFERENCES_KEY,v);assert.equal(readUpdatePreferences(storage).autoClose,false);}
 assert.equal(writeUpdatePreference('autoClose',true,storage),true);
 assert.deepEqual(readUpdatePreferences(storage),{autoClose:true,autoCheckProgram:false});
 assert.equal(writeUpdatePreference('autoCheckProgram',true,storage),true);
 assert.deepEqual(readUpdatePreferences(storage),{autoClose:true,autoCheckProgram:true});
 assert.equal(writeUpdatePreference('autoClose',false,storage),true);
 assert.deepEqual(readUpdatePreferences(storage),{autoClose:false,autoCheckProgram:true});
 assert.equal(writeUpdatePreference('unknown',true,storage),false);
 assert.deepEqual(readUpdatePreferences({getItem(){throw Error('blocked');}}),{autoClose:false,autoCheckProgram:false});
 assert.equal(writeUpdatePreference('autoClose',true,{setItem(){throw Error('blocked');}}),false);
});
