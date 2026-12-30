// Recovery is independent of ordinary project saves, and never sends paths.
import {setNativeSnapshot} from './native-project.js';
import {workspaceCoverSnapshot,restoreProjectCover} from '../presentation/project-cover.js';
const LIMIT=40;
export function workspaceRequest(workspace){
 const active=workspace.projects.findIndex(project=>project.id===workspace.active);
 if(active<0||workspace.projects.length>LIMIT)throw Error('Invalid workspace project count');
 return {active,projects:workspace.projects.map(project=>({
   nativeId:project.nativeId??null,name:String(project.name),draft:structuredClone(project.draft),
   past:structuredClone(project.past.slice(-LIMIT)),future:structuredClone(project.future.slice(-LIMIT)),cover:workspaceCoverSnapshot(project)
 }))};
}
export function restoreWorkspace(workspace,response){
 const records=response?.projects,active=response?.active;
 if(!Array.isArray(records)||records.length<1||records.length>LIMIT||!Number.isInteger(active)||active<0||active>=records.length)throw Error('Invalid workspace recovery');
 const projects=records.map((record,index)=>{
   if(!record.draft?.equipment||!record.draft?.stats||!Array.isArray(record.past)||!Array.isArray(record.future))throw Error('Invalid recovered project');
   const project={id:index+1,name:String(record.name),draft:{},past:structuredClone(record.past),future:structuredClone(record.future)};
   setNativeSnapshot(project,record.session,{draft:record.draft});
   project.name=String(record.name);
   restoreProjectCover(project,record.cover);
   return project;
 });
 workspace.projects=projects;workspace.active=projects[active].id;workspace.next=projects.length+1;
}
