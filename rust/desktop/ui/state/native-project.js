// Read-only host-provided preservation information. Keep it outside the
// editable Build draft; it is not equipment and cannot reach calculation.
const fields=['preservedSlotEnchants','preservedEmptySlotMetadata','dormantAttachments','occupiedSlots','confirmedLegacyAttachments','migrationCorrections','unverifiedEquipment','migrationBlockers'];
export function projectMetadata(response){
  return {...Object.fromEntries([...fields,'effectiveEnhancements'].map(key=>[key,structuredClone(Array.isArray(response?.[key])?response[key]:[])])),rrfReviewPending:response?.rrfReviewPending===true,rrfWarnings:structuredClone(response?.rrfWarnings??[]),requiresReview:response?.requiresReview===true,playerConfigured:response?.playerConfigured!==false};
}
export function setNativeSnapshot(project,response,{draft= response.draft,keepDraft=false}={}){
  if(typeof response?.id!=='string'||!response.id||!response.draft?.stats||!response.draft?.equipment)
    throw new TypeError('Invalid native project session');
  project.nativeId=response.id;
  project.nativeCanSave=response.canSave===true;
  project.nativeSaveBlockReason=typeof response.saveBlockReason==='string'?response.saveBlockReason:null;
  project.name=response.name;
  project.nativeFileName=typeof response.fileName==='string'&&response.fileName?response.fileName:null;
  project.nativeMetadata=projectMetadata(response);
  project.nativeDraft=structuredClone(response.draft);
  if(!keepDraft){project.draft=structuredClone(draft);project.offhandPreview=null;}
  return project;
}
export function projectTabName(project){return project.nativeFileName??project.name;}
export function snapshotMatches(project){
  return !!project.nativeDraft&&JSON.stringify(project.nativeDraft)===JSON.stringify(project.draft);
}
export function slotPreservation(project,slot){
  const data=project.nativeMetadata??{};
  const forSlot=key=>(data[key]??[]).filter(row=>row.slot===slot);
  return {
    hostless:forSlot('preservedSlotEnchants'),
    empty:forSlot('preservedEmptySlotMetadata'),
    dormant:forSlot('dormantAttachments'),
    confirmed:forSlot('confirmedLegacyAttachments'),
    unverified:forSlot('unverifiedEquipment')
  };
}
export function hasPreservation(project){
  return project.nativeMetadata?.requiresReview===true||fields.some(key=>(project.nativeMetadata?.[key]?.length??0)>0);
}

// Display only host-computed effective values of the exact current editor
// selection; never infer refine/grade eligibility from an item name or UI.
export function effectiveEnhancement(project,slot){
  const piece=project.draft.equipment[slot];
  if(!piece?.itemId)return null;
  const row=(project.nativeMetadata?.effectiveEnhancements??[]).find(x=>x.slot===slot&&x.itemId===piece.itemId&&x.requestedRefine===piece.refine&&x.requestedGrade===piece.grade);
  if(!row||project.nativeDraft?.jobId!==project.draft.jobId||project.nativeDraft?.baseLevel!==project.draft.baseLevel||!!project.nativeDraft?.force!==!!project.draft.force)
    return {pending:true};
  return {pending:false,requestedRefine:row.requestedRefine,requestedGrade:row.requestedGrade,effectiveRefine:row.effectiveRefine,effectiveGrade:row.effectiveGrade,occupiesOffhand:row.occupiesOffhand===true};
}

export function enhancementRequest(project,slot){
  const piece=project.draft.equipment[slot];
  if(!piece?.itemId||!Number.isInteger(project.draft.jobId)||!Number.isInteger(project.draft.baseLevel))return null;
  return {slot,itemId:piece.itemId,refine:piece.refine,grade:piece.grade,player:{jobId:project.draft.jobId,baseLevel:project.draft.baseLevel},placementMode:project.draft.force?'forced':'strict'};
}
export function normalizeEnhancementPreview(request,row){
  if(!row||row.slot!==request.slot||row.itemId!==request.itemId||
    row.requestedRefine!==request.refine||row.requestedGrade!==request.grade||
    !Number.isInteger(row.effectiveRefine)||row.effectiveRefine<0||row.effectiveRefine>request.refine||
    !Number.isInteger(row.effectiveGrade)||row.effectiveGrade<0||row.effectiveGrade>request.grade)
    throw new TypeError('Mismatched native enhancement preview');
  if(row.occupiesOffhand!=null&&typeof row.occupiesOffhand!=='boolean')throw new TypeError('Invalid native offhand occupancy');
  if(row.occupiesOffhand===true&&request.slot!==4)throw new TypeError('Invalid native offhand host');
  const occupiedSlots=row.occupiedSlots??[];
  if(!Array.isArray(occupiedSlots)||occupiedSlots.some(slot=>!Number.isInteger(slot)||!((request.slot>=10&&request.slot<=12&&slot>=10&&slot<=12)||(request.slot>=41&&request.slot<=43&&slot>=41&&slot<=43))||slot===request.slot)||new Set(occupiedSlots).size!==occupiedSlots.length)
    throw new TypeError('Invalid native occupancy preview');
  return {pending:false,requestedRefine:row.requestedRefine,requestedGrade:row.requestedGrade,effectiveRefine:row.effectiveRefine,effectiveGrade:row.effectiveGrade,occupiedSlots,occupiesOffhand:row.occupiesOffhand===true};
}
// Keep at most one request per project/slot. Out-of-order responses never
// replace the current cached request; the renderer checks the exact selection.
export function enhancementPreviews(){
 const slots=new Map();
 const lookup=(project,slot)=>{
  const request=enhancementRequest(project,slot),cached=slots.get(project.id+':'+slot);
  return request&&cached?.key===JSON.stringify(request)?cached:null;
 };
 return {
  clear:()=>slots.clear(),
  release:projectId=>{for(const key of slots.keys())if(key.startsWith(projectId+':'))slots.delete(key);},
  result:(project,slot)=>lookup(project,slot)?.value??null,
  occupied:(project,slot)=>{
    for(const rawSlot of Object.keys(project.draft.equipment)){
      const hostSlot=Number(rawSlot),entry=lookup(project,hostSlot);
      if(entry?.value?.occupiedSlots.includes(slot))return {slot,hostSlot,hostId:entry.request.itemId,requestedRefine:entry.request.refine,requestedGrade:entry.request.grade};
    }
    return null;
  },
  get(project,slot,invoke,onResolved=()=>{}){
    const request=enhancementRequest(project,slot);
    if(!request)return null;
    const id=project.id+':'+slot,key=JSON.stringify(request),cached=slots.get(id);
    if(cached?.key===key)return cached.promise;
    const record={key,request,value:null};
    record.promise=Promise.resolve().then(()=>invoke(request)).then(row=>{
      const value=normalizeEnhancementPreview(request,row);
      if(slots.get(id)===record&&lookup(project,slot)===record){
        record.value=value;
        onResolved(value);
      }
      return value;
    });
    slots.set(id,record);
    return record.promise;
  }
 };
}
// Native occupancy records refer to a single physical equipment occurrence.
// A previous record cannot keep a secondary editor locked when the user has
// replaced the original host; the candidate is revalidated by Core on save.
export function occupiedSlot(project,slot,previews=null){
 const live=previews?.occupied(project,slot);
 if(live)return live;
 const row=(project.nativeMetadata?.occupiedSlots??[]).find(x=>x.slot===slot);
 if(!row||row.hostSlot===slot||previews?.result(project,row.hostSlot))return null;
 return project.draft.equipment[row.hostSlot]?.itemId===row.hostId?row:null;
}


// Actual two-handed occupancy is transport evidence, never derived from
// localized display names, classes, or requested placement mode.
const offhandKey=draft=>JSON.stringify([draft.equipment?.[4]?.itemId,draft.jobId,draft.baseLevel,!!draft.force]);
export function rememberOffhand(project,occupiesOffhand){
 project.offhandPreview=typeof occupiesOffhand==='boolean'?{key:offhandKey(project.draft),occupiesOffhand}:null;
}
export function offhandOccupied(project,previews=null){
 const itemId=project.draft.equipment[4]?.itemId;
 if(!itemId)return false;
 const live=previews?.result(project,4);
 if(live)return live.occupiesOffhand===true;
 const key=offhandKey(project.draft),candidate=project.offhandPreview;
 if(candidate?.key===key)return candidate.occupiesOffhand===true;
 if(!project.nativeDraft||offhandKey(project.nativeDraft)!==key)return false;
 const row=(project.nativeMetadata?.effectiveEnhancements??[]).find(r=>r.slot===4&&r.itemId===itemId);
 return row?.occupiesOffhand===true;
}
export function hideOffhand(project,previews=null){
 const piece=project.draft.equipment[3];
 // Do not conceal or silently erase an imported incompatible occurrence.
 const existing=piece?.itemId||piece?.cards?.some(Boolean)||piece?.enchants?.some(Boolean)||piece?.note||
    project.draft.slotEnchants?.some(row=>row.slot===3);
 return !existing&&offhandOccupied(project,previews);
}
