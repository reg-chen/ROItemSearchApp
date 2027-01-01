// Optional presentation-only image, never part of the calculation draft.
// Original raster remains intact for preview (including animated GIF).
// Only an explicitly selected PNG save asks the browser for a normalized PNG.
const MAX_FILE_BYTES=16*1024*1024;
const MAX_PNG_BASE64=22369624;
const MAX_DIMENSION=4096;
const signatures=new Map([
 ['image/png','iVBORw0KGgo'],['image/jpeg','/9j/'],['image/webp','UklGR'],
 ['image/bmp','Qk'],['image/x-ms-bmp','Qk'],['image/gif','R0lGOD']
]);
const pending=new WeakMap();
const pendingLocal=new WeakMap();
export function coverDataUrl(encoded,mime='image/png'){
 const prefix=signatures.get(mime);
 return prefix&&typeof encoded==='string'&&encoded.length<=MAX_PNG_BASE64&&encoded.startsWith(prefix)&&/^[A-Za-z0-9+/]+={0,2}$/.test(encoded)?'data:'+mime+';base64,'+encoded:null;
}
export function validCoverBase64(value){return !!coverDataUrl(value);}
function localType(file){
 const extension=String(file?.name??'').split('.').pop().toLowerCase();
 return file?.type||({png:'image/png',jpg:'image/jpeg',jpeg:'image/jpeg',gif:'image/gif',bmp:'image/bmp',webp:'image/webp'}[extension]);
}
async function decodeCover(file,decode){
 if(!file||!signatures.has(localType(file))||file.size>MAX_FILE_BYTES)throw new Error('workspace.coverInvalid');
 let bitmap;
 try{bitmap=await decode(file);}
 catch{throw new Error('workspace.coverInvalid');}
 const {width,height}=bitmap;
 if(!Number.isInteger(width)||!Number.isInteger(height)||width<1||height<1||width>MAX_DIMENSION||height>MAX_DIMENSION){bitmap.close?.();throw new Error('workspace.coverInvalid');}
 return bitmap;
}
export async function readCoverSource(file,decode=globalThis.createImageBitmap){
 const bitmap=await decodeCover(file,decode);bitmap.close?.();
 const bytes=new Uint8Array(await file.arrayBuffer());let binary='';
 for(let i=0;i<bytes.length;i+=8192)binary+=String.fromCharCode(...bytes.subarray(i,i+8192));
 const mime=localType(file),base64=btoa(binary),previewUrl=coverDataUrl(base64,mime);
 if(!previewUrl)throw new Error('workspace.coverInvalid');
 return {file,mime,base64,previewUrl,png:null};
}
export async function readCoverImage(file,doc=globalThis.document,decode=globalThis.createImageBitmap){
 const bitmap=await decodeCover(file,decode);
 try{
  const canvas=doc.createElement('canvas');canvas.width=bitmap.width;canvas.height=bitmap.height;
  const ctx=canvas.getContext('2d');
  if(!ctx)throw new Error('workspace.coverInvalid');
  ctx.drawImage(bitmap,0,0);
  const encoded=canvas.toDataURL('image/png').split(',')[1];
  if(!validCoverBase64(encoded))throw new Error('workspace.coverInvalid');
  return encoded;
 }finally{bitmap.close?.();}
}
// A project may be re-rendered or switched while decoding; latest selection
// wins across every renderer instance. Clear also cancels a pending decode.
export async function loadProjectCover(project,file,decode=globalThis.createImageBitmap){
 const request=readCoverSource(file,decode);
 pendingLocal.set(project,request);
 try{
  const source=await request;
  if(pendingLocal.get(project)!==request)return false;
  project.coverLocal=source;project.coverPng=null;return true;
 }catch(error){if(pendingLocal.get(project)!==request)return false;throw error;}finally{if(pendingLocal.get(project)===request)pendingLocal.delete(project);}
}
export function removeProjectCover(project){pendingLocal.delete(project);project.coverLocal=null;project.coverPng=null;}
export async function settleWorkspaceCovers(workspace){
 await Promise.allSettled(workspace.projects.flatMap(p=>[pendingLocal.get(p),pending.get(p)]).filter(Boolean));
}
// Store only the original encoded raster and provenance, never paths, File
// objects, canvas data or application draft fields. Missing vs removed matters.
export function workspaceCoverSnapshot(project){
 const source=project.coverLocal;
 if(source){
  if(!coverDataUrl(source.base64,source.mime))throw Error('workspace.coverInvalid');
  return {kind:'image',mime:source.mime,base64:source.base64};
 }
 if(project.coverPng===undefined)return undefined;
 if(project.coverPng===null)return {kind:'removed'};
 if(!validCoverBase64(project.coverPng))throw Error('workspace.coverInvalid');
 return {kind:'image',mime:'image/png',base64:project.coverPng};
}
export function restoreProjectCover(project,cover){
 if(cover===undefined||cover===null)return;
 if(cover.kind==='removed'){removeProjectCover(project);return;}
 const previewUrl=cover.kind==='image'&&coverDataUrl(cover.base64,cover.mime);
 if(!previewUrl)throw Error('workspace.coverInvalid');
 // Decode lazily on explicit PNG export; the preview keeps GIF animation.
 project.coverLocal={mime:cover.mime,base64:cover.base64,previewUrl,png:null};
 project.coverPng=null;
}
function sourceBlob(source){
 if(source.file)return source.file;
 const binary=atob(source.base64),bytes=new Uint8Array(binary.length);
 for(let i=0;i<binary.length;i++)bytes[i]=binary.charCodeAt(i);
 return source.file=new Blob([bytes],{type:source.mime});
}
export async function ensureProjectCover(project,host){
 if(project.coverPng!==undefined)return project.coverPng;
 if(!project.nativeId||!host?.customCover){project.coverPng=null;return null;}
 if(pending.has(project))return pending.get(project);
 const id=project.nativeId;
 const request=(async()=>{
  const encoded=await host.customCover(id);
  if(encoded!==null&&encoded!==undefined&&!validCoverBase64(encoded))throw new Error('workspace.coverInvalid');
  if(project.nativeId===id&&project.coverPng===undefined)project.coverPng=encoded??null;
  return project.coverPng??null;
 })();
 pending.set(project,request);
 try{return await request;}finally{pending.delete(project);}
}
// Capture the selected immutable File, but don't convert it unless the
// native save chooser actually returns a custom-PNG token.
export async function projectCoverForSave(project,host){
 const source=project.coverLocal;
 if(source)return async()=>{if(!source.png)source.png=await readCoverImage(sourceBlob(source));return source.png;};
 return ensureProjectCover(project,host);
}
export async function projectCoverForPreview(project,host){
 const source=project.coverLocal;
 if(source)return {mime:source.mime,base64:source.base64};
 const png=await ensureProjectCover(project,host);
 return png?{mime:'image/png',base64:png}:null;
}
