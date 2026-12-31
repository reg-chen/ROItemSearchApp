// User-facing catalog search is a projection over the native typed catalog.
// This module owns request/selection state; it never decides game eligibility.
import {applyEdit,parseOfficialId,replaceEquipmentItem,replaceEquipmentAttachment,clearOffhand} from './workspace.js';
import {applyMonsterSnapshot} from './damage-inputs.js';
import {rememberOffhand} from './native-project.js';
export const SEARCH_KINDS=Object.freeze(['equipment','card','enchant','attachment','skill','monster','rune','pet']);
export const SEARCH_PAGE_SIZE=80;
export function searchSession(map,project){
 if(!map.has(project.id))map.set(project.id,{kind:'equipment',query:'',socket:0,slotOnly:false,offset:0,page:null,error:'',loading:false,revision:0,request:null});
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
 if(['equipment','card','enchant','attachment','rune','pet'].includes(kind))request.slot=slot;
 if(['equipment','card','enchant','attachment','skill','rune','pet'].includes(kind)&&d.jobId&&Number.isInteger(d.baseLevel))
   request.player={jobId:d.jobId,baseLevel:d.baseLevel};
 if(['equipment','card','enchant','attachment'].includes(kind)){request.placementMode=d.force?'forced':'strict';request.eligibleOnly=slot!=null;}
 if(['card','enchant','attachment'].includes(kind)){
  request.socket=session.socket;
  if(kind==='attachment')request.attachmentPartBrowse=true;
  const item=d.equipment[slot]?.itemId;if(item&&!(kind==='enchant'&&session.slotOnly))request.hostId=item;
 }
 return request;
}
export function matchingContext(project,slot,session,request){
 return (!session.sharedHost||session.kind!=='equipment'||(!project.draft.equipment[slot]?.itemId&&project.draft.equipment[session.sharedHost.hostSlot]?.itemId===session.sharedHost.hostId))&&JSON.stringify(catalogRequest(project,slot,session))===JSON.stringify(request);
}
function validCatalogRow(row){
 return typeof row.id==='string'&&typeof row.name==='string'&&Array.isArray(row.description)&&[true,false,null].includes(row.eligible)&&
  (row.forced===undefined||typeof row.forced==='boolean')&&
  (row.placementIssues===undefined||Array.isArray(row.placementIssues))&&
  (row.occupiesOffhand===undefined||row.occupiesOffhand===null||typeof row.occupiesOffhand==='boolean');
}
export async function runCatalogSearch(project,slot,session,invoke){
 const request=catalogRequest(project,slot,session),revision=++session.revision;
 session.request=request;session.loading=true;session.error='';session.page=null;
 try{
   const page=await invoke(request);
   if(revision!==session.revision)return false;
   if(!matchingContext(project,slot,session,request)){clearSearch(session);return false;}
   if(!page||!Array.isArray(page.rows)||page.rows.length>SEARCH_PAGE_SIZE||!Number.isInteger(page.total)||page.total<0||page.offset!==request.offset||
      page.rows.some(row=>!validCatalogRow(row)))
     throw new TypeError('Invalid native catalog response');
   session.page=page;return true;
 }catch(error){
   if(revision===session.revision)session.error=error.message??String(error);
   return false;
 }finally{if(revision===session.revision)session.loading=false;}
}
export async function runCatalogChoices(project,slot,session,invoke){
 const request=catalogRequest(project,slot,session),revision=++session.revision;
 request.offset=0;session.offset=0;session.request=request;session.loading=true;session.error='';session.page=null;
 try{
   const page=await invoke(request);
   if(revision!==session.revision)return false;
   if(!matchingContext(project,slot,session,request)){clearSearch(session);return false;}
   if(!page||!Array.isArray(page.rows)||page.rows.length>100000||page.total!==page.rows.length||page.offset!==0||page.truncated||
      page.rows.some(row=>!validCatalogRow(row)))
     throw new TypeError('Invalid or incomplete native selector response');
   session.page=page;return true;
 }catch(error){if(revision===session.revision)session.error=error.message??String(error);return false;}
 finally{if(revision===session.revision)session.loading=false;}
}
export function learnedLevel(project,id){
 return project.draft.skills?.find(skill=>skill.id===id)?.level;
}
export function canApplySearchRow(project,request,row,level){
 try{if(typeof row.id!=='string'||parseOfficialId(row.id)!==row.id)return false;}catch{return false;}
 const kind=request.kind==='attachment'?row.kind:request.kind;
 if(row.kind&&request.kind!=='attachment'&&row.kind!==request.kind)return false;
 if(request.kind==='attachment'&&!['card','enchant'].includes(kind))return false;
 if(kind==='monster')return row.eligible!==false; // Known preset identity, not monster stats.
 if(kind==='skill')return Number.isInteger(level)&&level>0&&
   ((row.eligible===true&&row.level===level)||learnedLevel(project,row.id)===level);
 if(['equipment','card','enchant'].includes(kind)&&(request.slot==null||(row.forced===true&&request.placementMode!=='forced')))return false;
 if(kind==='equipment')return row.eligible===true&&(row.occupiesOffhand!==true||request.slot===4);
 if(kind==='rune'||kind==='pet')return row.eligible!==false;
 if(!request.hostId&&['card','enchant'].includes(kind)){
   if(kind==='enchant'&&row.forced!==true)return row.eligible===true; // Explicit legal slot-only rule.
   return row.eligible===true&&request.placementMode==='forced'&&!project.draft.equipment[request.slot]?.itemId;
 }
 if(kind==='card'||kind==='enchant')return row.eligible===true&&!!request.hostId&&
   project.draft.equipment[request.slot]?.itemId===request.hostId;
 return false; // Typed rune/pet editor has not been connected.
}
export function applyCatalogSelection(project,slot,session,row,level=row.level,monster=null){
 if(!session.request||!matchingContext(project,slot,session,session.request)||!session.page?.rows.includes(row)||
    !canApplySearchRow(project,session.request,row,level))return false;
 const request=session.request;
 if(request.kind==='monster'&&!monster)return false;
 const changed=applyEdit(project,draft=>{
  if(request.kind==='equipment'){
    const shared=session.sharedHost;
    if(shared){
      const previous=draft.equipment[shared.hostSlot];
      if(row.id===previous.itemId)return;
      const local=draft.equipment[request.slot];
      draft.equipment[request.slot]={...previous,slot:request.slot,itemId:row.id,note:local?.note??''};
      draft.equipment[shared.hostSlot]={...previous,itemId:null,cards:[null,null,null,null],enchants:[null,null,null,null]};
    }else replaceEquipmentItem(draft,request.slot,row.id);
    if(request.slot===4&&row.occupiesOffhand===true)clearOffhand(draft);
  }
  else if(['card','enchant','attachment'].includes(request.kind)){
   const selectedKind=request.kind==='attachment'?row.kind:request.kind;
   const socket=request.socket;
   draft.slotEnchants??=[];
   // An explicit selection replaces only the same physical/socket position.
   draft.slotEnchants=draft.slotEnchants.filter(e=>e.slot!==request.slot||e.socket!==socket);
   if(selectedKind==='enchant'&&!request.hostId&&row.forced!==true){
    const piece=draft.equipment[request.slot];
    if(piece){piece.cards[socket]=null;piece.enchants[socket]=null;}
    draft.slotEnchants.push({slot:request.slot,socket,itemId:row.id});
   }else{
    replaceEquipmentAttachment(draft,request.slot,socket,selectedKind==='card'?'cards':'enchants',row.id);
   }
  }else if(request.kind==='skill'){draft.attackSkill=row.id;draft.attackLevel=level;}
  else if(request.kind==='monster')applyMonsterSnapshot(draft,row.id,monster);
  else if(request.kind==='rune')draft.rune={itemId:row.id,groups:draft.rune?.groups??0,refine:draft.rune?.refine??0};
  else if(request.kind==='pet')draft.pet={itemId:row.id,intimacy:draft.pet?.intimacy??0};
  });
 if(changed&&request.kind==='equipment'&&request.slot===4)
   rememberOffhand(project,row.occupiesOffhand);
 return changed;
}
export function resetAppliedSearch(session){
 clearSearch(session);session.kind='equipment';session.query='';session.socket=0;session.slotOnly=false;
 session.sharedHost=null;session.selectedId=null;session.selectedKind=null;session.preferredId=null;
}
