import test from 'node:test';
import assert from 'node:assert/strict';
import {createProjectController} from '../ui/controllers/project-controller.js';
import {current,newDraft} from '../ui/state/workspace.js';
import {createWorkspaceState} from '../ui/controllers/workspace-state.js';

function fixture(answer,{onlyTraits=false}={}){
 const calls=[],nodes=new Map(),state=createWorkspaceState();state.settings.locale='zh-TW';
 state.selection.slot=4;state.selection.preview={id:'old'};
 const draft={...newDraft(),jobId:4255};
 state.host.client={
  importRrf:async()=>({session:{id:'rrf-session',name:'replay',draft,rrfReviewPending:!onlyTraits,rrfWarnings:onlyTraits?[]:['raw warning']},warnings:onlyTraits?[]:['raw warning'],unobservedTraits:onlyTraits?['POW','WIS']:[]}),
  workspacePrompt:async (...args)=>{calls.push(['prompt',...args,state.host.busy]);return answer;},
  reviewRrf:async(id,value)=>calls.push(['review',id,value]),
 };
 const ui={t:x=>x,$:id=>{if(!nodes.has(id))nodes.set(id,{});return nodes.get(id);},element:()=>{throw Error('RRF review must not render an internal dialog');}};
 const controllers={workspace:{renderToolbar(){},renderStatus(){},renderAll(){},refreshProject(){}}};
 return {calls,state,controller:createProjectController({state,ui,controllers})};
}
test('RRF import opens one native compact review prompt after the import operation; later preserves warnings',async()=>{
 const f=fixture(false);await f.controller.importNativeReplay();
 assert.deepEqual(f.calls,[['prompt','rrf_review','zh-TW',false]]);
 const p=current(f.state.workspace);assert.equal(p.nativeMetadata.rrfReviewPending,true);assert.deepEqual(p.nativeMetadata.rrfWarnings,['raw warning']);assert.equal(f.state.selection.slot,null);assert.equal(f.state.selection.preview,null);
});
test('explicit native acknowledgement reviews only the same project and keeps raw Log evidence',async()=>{
 const f=fixture(true);await f.controller.importNativeReplay();
 const p=current(f.state.workspace);assert.equal(f.calls.length,2);assert.deepEqual(f.calls[1],['review','rrf-session',p.draft]);assert.equal(p.nativeMetadata.rrfReviewPending,false);assert.deepEqual(p.nativeMetadata.rrfWarnings,['raw warning']);
});
test('changing the opaque session while the warning is open cannot acknowledge a different replay',async()=>{
 let resolvePrompt;const f=fixture(new Promise(resolve=>{resolvePrompt=resolve;}));const pending=f.controller.importNativeReplay();
 await new Promise(resolve=>setTimeout(resolve,0));current(f.state.workspace).nativeId='other-session';resolvePrompt(true);await pending;
 assert.equal(f.calls.length,1);assert.equal(current(f.state.workspace).nativeMetadata.rrfReviewPending,true);
});

test('unobserved traits produce one informational status, not a review prompt',async()=>{
 const f=fixture(false,{onlyTraits:true});await f.controller.importNativeReplay();
 assert.deepEqual(f.calls,[]);
 assert.equal(current(f.state.workspace).nativeMetadata.rrfReviewPending,false);
 assert.equal(f.state.host.message,'workspace.rrfImported · workspace.rrfTraitsUnobserved (POW、WIS)');
});
