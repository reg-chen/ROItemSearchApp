import test from 'node:test';
import assert from 'node:assert/strict';
import {newWorkspace,addProject,applyEdit,current} from '../ui/state/workspace.js';
import {workspaceRequest,restoreWorkspace} from '../ui/state/workspace-session.js';
import {projectTabName} from '../ui/state/native-project.js';
test('session preserves tab order, active selection, baseline, and history without paths',()=>{
 const w=newWorkspace(),first=current(w);
 first.nativeId='1';first.name='first';const baseline=structuredClone(first.draft);
 applyEdit(first,d=>d.stats.STR=23);
 addProject(w);const second=current(w);second.nativeId='2';second.name='second';
 const request=workspaceRequest(w);
 assert.equal(request.active,1);assert.equal(request.projects[0].past.length,1);
 assert.equal(request.projects[0].draft.stats.STR,23);
 assert.equal(request.projects[0].path,undefined);
 const response={active:1,projects:request.projects.map((p,i)=>({...p,session:{id:String(i+10),name:p.name,fileName:i===0?'first.png':null,draft:i===0?baseline:p.draft,canSave:i===0}}))};
 const restored=newWorkspace();restoreWorkspace(restored,response);
 assert.equal(current(restored).name,'second');
 assert.equal(projectTabName(restored.projects[0]),'first.png');
 assert.equal(projectTabName(current(restored)),'second');
 assert.equal(restored.projects[0].nativeDraft.stats.STR,1);
 assert.equal(restored.projects[0].draft.stats.STR,23);
 assert.equal(restored.projects[0].nativeId,'10');
 assert.equal(restored.projects[0].past.length,1);
 assert.throws(()=>restoreWorkspace(restored,{active:0,projects:[]}));
 assert.equal(restored.projects.length,2);
});


test('per-project image recovery preserves local format, explicit removal, and native fallback',async()=>{
 const gif='R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7';
 const w=newWorkspace(),first=current(w);first.nativeId='1';
 first.coverLocal={mime:'image/gif',base64:gif,previewUrl:'data:image/gif;base64,'+gif,png:'derived-not-persisted'};
 first.coverPng=null;addProject(w);const second=current(w);second.nativeId='2';second.coverPng=null;
 addProject(w);const third=current(w);third.nativeId='3';
 // The request is the exact JSON serialization used by Native IPC.
 const request=JSON.parse(JSON.stringify(workspaceRequest(w)));
 assert.deepEqual(request.projects[0].cover,{kind:'image',mime:'image/gif',base64:gif});
 assert.deepEqual(request.projects[1].cover,{kind:'removed'});
 assert.equal(request.projects[2].cover,undefined);
 assert.equal(request.projects[0].draft.cover,undefined);
 const response={active:1,projects:request.projects.map((p,i)=>({...p,session:{id:String(i+10),name:p.name,draft:p.draft,canSave:false}}))};
 const restored=newWorkspace();restoreWorkspace(restored,response);
 const [a,b,c]=restored.projects;
 assert.equal(a.coverLocal.previewUrl,'data:image/gif;base64,'+gif);
 assert.equal(a.coverLocal.png,null);
 assert.equal(a.coverPng,null);assert.equal(b.coverPng,null);assert.equal(c.coverPng,undefined);
 assert.deepEqual(workspaceRequest(restored).projects.map(p=>p.cover),request.projects.map(p=>p.cover));
 const {projectCoverForSave,projectCoverForPreview,ensureProjectCover}=await import('../ui/presentation/project-cover.js');
 assert.deepEqual(await projectCoverForPreview(a,null),{mime:'image/gif',base64:gif});
 assert.equal(await ensureProjectCover(b,{customCover:()=>{throw Error('removed image must not be fetched');}}),null);
 const oldDecode=globalThis.createImageBitmap,oldDocument=globalThis.document;
 const tinyPng='iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGP4z8DA8J8BAAf/Af8Bf4mnAAAAAElFTkSuQmCC';
 try{
  globalThis.createImageBitmap=async blob=>{assert.equal(blob.type,'image/gif');assert.equal(Buffer.from(await blob.arrayBuffer()).toString('base64'),gif);return {width:1,height:1,close(){}};};
  globalThis.document={createElement:()=>({getContext:()=>({drawImage(){}}),toDataURL:()=>`data:image/png;base64,${tinyPng}`})};
  const render=await projectCoverForSave(a,null);assert.equal(await render(),tinyPng);
 }finally{globalThis.createImageBitmap=oldDecode;globalThis.document=oldDocument;}
});
