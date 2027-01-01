import test from 'node:test';
import assert from 'node:assert/strict';
import {readCoverImage,ensureProjectCover,coverDataUrl,readCoverSource,projectCoverForSave,projectCoverForPreview,loadProjectCover,removeProjectCover,settleWorkspaceCovers,workspaceCoverSnapshot} from '../ui/presentation/project-cover.js';
const png='iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGP4z8DA8J8BAAf/Af8Bf4mnAAAAAElFTkSuQmCC';
test('local cover keeps original image dimensions and normalizes to PNG',async()=>{
 let bitmapClosed=false,drawn=false;
 const canvas={getContext:()=>({drawImage:()=>drawn=true}),toDataURL:()=>coverDataUrl(png)};
 const result=await readCoverImage({type:'image/jpeg',size:10},{createElement:()=>canvas},async()=>({width:400,height:200,close:()=>bitmapClosed=true}));
 assert.equal(result,png);assert.equal(canvas.width,400);assert.equal(canvas.height,200);assert.ok(bitmapClosed&&drawn);
 await assert.rejects(readCoverImage({type:'image/svg+xml',size:10}),/workspace.coverInvalid/);
 assert.equal(coverDataUrl('javascript:alert(1)'),null);
});
test('cover retrieval is scoped, lazy, and an explicit clear prevents an older request from restoring it',async()=>{
 const project={nativeId:'one'},other={nativeId:'two'};
 let calls=0,resolve;const client={customCover:()=>{calls++;return new Promise(r=>resolve=r);}};
 const waiting=ensureProjectCover(project,client);project.coverPng=null;resolve(png);
 assert.equal(await waiting,null);
 assert.equal(await ensureProjectCover(project,client),null);
 assert.equal(calls,1);assert.equal(other.coverPng,undefined);
});

test('GIF preview retains the original MIME and asks for conversion only on PNG save',async()=>{
 const data=new Uint8Array([71,73,70,56,57,97,2,0,1,0]);
 const file={type:'image/gif',size:data.length,arrayBuffer:async()=>data.buffer};
 const original=await readCoverSource(file,async()=>({width:2,height:1,close(){}}));
 assert.match(original.previewUrl,/^data:image\/gif;base64,R0lGOD/);
 const project={coverLocal:original,coverPng:null};
 assert.deepEqual(await projectCoverForPreview(project,null),{mime:'image/gif',base64:original.base64});
 const prepared=await projectCoverForSave(project,null);
 assert.equal(typeof prepared,'function');assert.equal(original.png,null);
});


test('pending local image selection is included on close and cannot resurrect after removal',async()=>{
 const data=Buffer.from(png,'base64');const file={type:'image/png',size:data.length,arrayBuffer:async()=>Uint8Array.from(data).buffer};
 let done;const decode=()=>new Promise(resolve=>done=resolve),project={};
 const loading=loadProjectCover(project,file,decode),closing=settleWorkspaceCovers({projects:[project]});
 done({width:2,height:1,close(){}});await closing;assert.equal(await loading,true);
 assert.equal(workspaceCoverSnapshot(project).base64,png);
 const pending=loadProjectCover(project,file,decode);removeProjectCover(project);
 done({width:2,height:1,close(){}});assert.equal(await pending,false);
 assert.deepEqual(workspaceCoverSnapshot(project),{kind:'removed'});
});
