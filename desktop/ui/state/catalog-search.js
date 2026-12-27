// User-facing catalog search is a projection over the native typed catalog.
// This module owns request/selection state; it never decides game eligibility.
import {applyEdit,parseOfficialId,replaceEquipmentItem,replaceEquipmentAttachment} from './workspace.js';
export const SEARCH_KINDS=Object.freeze(['equipment','card','enchant','skill','monster','rune','pet']);
export const SEARCH_PAGE_SIZE=80;
export function searchSession(map,project){
 if(!map.has(project.id))map.set(project.id,{kind:'equipment',query:'',socket:0,slotOnly:false,includeOther:false,offset:0,page:null,error:'',loading:false,revision:0,request:null});
 return map.get(project.id);
}
export function searchKindForSlot(slot){
 return slot===100?'rune':slot===101?'pet':slot===102?'skill':'equipment';
}
export function clearSearch(session){
 session.revision++;session.page=null;session.error='';session.loading=false;session.request=null;session.offset=0;
}
export function catalogRequest(project,slot,session){
 const d=project.draft,kind=session.kind;
 if(!SEARCH_KINDS.includes(kind))throw new TypeError('Unknown search kind');
 const request={kind,query:session.query.trim(),offset:session.offset,limit:SEARCH_PAGE_SIZE};
 if(['equipment','card','enchant','rune','pet'].includes(kind))request.slot=slot;
 if(['equipment','card','enchant','skill','rune','pet'].includes(kind)&&d.jobId&&Number.isInteger(d.baseLevel))
   request.player={jobId:d.jobId,baseLevel:d.baseLevel};
 if(['equipment','card','enchant'].includes(kind)&&request.player)request.eligibleOnly=!session.includeOther;
 if(['card','enchant'].includes(kind)){
  request.socket=session.socket;
  const item=d.equipment[slot]?.itemId;if(item&&!(kind==='enchant'&&session.slotOnly))request.hostId=item;
 }
 return request;
}
export function matchingContext(project,slot,session,request){
 return JSON.stringify(catalogRequest(project,slot,session))===JSON.stringify(request);
}
export async function runCatalogSearch(project,slot,session,invoke){
 const request=catalogRequest(project,slot,session),revision=++session.revision;
 session.request=request;session.loading=true;session.error='';session.page=null;
 try{
   const page=await invoke(request);
   if(revision!==session.revision)return false;
   if(!matchingContext(project,slot,session,request)){clearSearch(session);return false;}
   if(!page||!Array.isArray(page.rows)||page.rows.length>SEARCH_PAGE_SIZE||!Number.isInteger(page.total)||page.total<0||page.offset!==request.offset||
      page.rows.some(row=>typeof row.id!=='string'||typeof row.name!=='string'||!Array.isArray(row.description)||![true,false,null].includes(row.eligible)))
     throw new TypeError('Invalid native catalog response');
   session.page=page;return true;
 }catch(error){
   if(revision===session.revision)session.error=error.message??String(error);
   return false;
 }finally{if(revision===session.revision)session.loading=false;}
}
export function learnedLevel(project,id){
 return project.draft.skills?.find(skill=>skill.id===id)?.level;
}
export function canApplySearchRow(project,request,row,level){
 try{if(typeof row.id!=='string'||parseOfficialId(row.id)!==row.id)return false;}catch{return false;}
 const kind=request.kind;
 if(kind==='monster')return row.eligible!==false; // Known preset identity, not monster stats.
 if(kind==='skill')return Number.isInteger(level)&&level>0&&
   ((row.eligible===true&&row.level===level)||learnedLevel(project,row.id)===level);
 if(kind==='equipment')return row.eligible===true;
 if(kind==='enchant'&&!request.hostId)return row.eligible===true; // Explicit Core slot-only rule, independent of host.
 if(kind==='card'||kind==='enchant')return row.eligible===true&&!!request.hostId&&
   project.draft.equipment[request.slot]?.itemId===request.hostId;
 return false; // Typed rune/pet editor has not been connected.
}
export function applyCatalogSelection(project,slot,session,row,level=row.level){
 if(!session.request||!matchingContext(project,slot,session,session.request)||!session.page?.rows.includes(row)||
    !canApplySearchRow(project,session.request,row,level))return false;
 const request=session.request;
 return applyEdit(project,draft=>{
  if(request.kind==='equipment')replaceEquipmentItem(draft,request.slot,row.id);
  else if(request.kind==='card'||request.kind==='enchant'){
   const socket=request.socket;
   draft.slotEnchants??=[];
   // An explicit selection replaces only the same physical/socket position.
   draft.slotEnchants=draft.slotEnchants.filter(e=>e.slot!==request.slot||e.socket!==socket);
   if(request.kind==='enchant'&&!request.hostId){
    const piece=draft.equipment[request.slot];
    if(piece){piece.cards[socket]=null;piece.enchants[socket]=null;}
    draft.slotEnchants.push({slot:request.slot,socket,itemId:row.id});
   }else{
    replaceEquipmentAttachment(draft,request.slot,socket,request.kind==='card'?'cards':'enchants',row.id);
   }
  }else if(request.kind==='skill'){draft.attackSkill=row.id;draft.attackLevel=level;}
  else if(request.kind==='monster')draft.targetId=row.id;
 });
}
