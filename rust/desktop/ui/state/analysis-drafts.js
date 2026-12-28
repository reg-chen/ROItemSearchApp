// Session-only presentation state, deliberately not a persisted Build or Core command.
export function newComparison(){return {next:1,entries:[],baseline:null,onlyDiff:true,force:false,showCurrent:true};}
export function captureComparison(state,project,{replace=false}={}){
  const existing=replace&&state.entries.find(entry=>entry.projectId===project.id);
  if(existing){existing.draft=structuredClone(project.draft);existing.nativeId=project.nativeId??null;return existing.id;}
  const entry={id:state.next++,projectId:project.id,name:project.name,nativeId:project.nativeId??null,draft:structuredClone(project.draft),selected:true};
  state.entries.push(entry);
  state.baseline??=entry.id;
  return entry.id;
}
export function comparisonEntries(state,currentId){
  return state.entries.filter(entry=>state.showCurrent||entry.projectId!==currentId);
}
export function normalizeBaseline(state,visible=state.entries){
  if(!visible.some(e=>e.id===state.baseline))state.baseline=visible[0]?.id??null;
}
export function removeComparison(state){
  state.entries=state.entries.filter(entry=>!entry.selected);normalizeBaseline(state);
}
export function equipmentRows(entries,slots,baseline,onlyDiff){
  if(!entries.length)return [];
  const piece=(draft,id)=>{const p=draft.equipment[id];return p?.itemId?{itemId:p.itemId,refine:p.refine,grade:p.grade,cards:p.cards,enchants:p.enchants}:null;};
  return slots.map(slot=>{
    const values=entries.map(entry=>piece(entry.draft,slot.id));
    const base=values[entries.findIndex(e=>e.id===baseline)];
    const differs=values.map(value=>JSON.stringify(value)!==JSON.stringify(base));
    return {id:slot.id,values,differs};
  }).filter(row=>!onlyDiff||row.differs.some(Boolean));
}
export function newRotation(){return {next:1,cards:[],duration:10,mode:'priority',motionGender:'male',character:null};}
export function syncRotation(state,project){state.character={projectId:project.id,nativeId:project.nativeId??null,draft:structuredClone(project.draft)};}
export function parseSkillId(value){
  const id=String(value).trim();
  if(/^custom:[0-9a-f]{32}$/.test(id)&&!/^custom:0{32}$/.test(id))return id;
  if(!/^[1-9][0-9]{0,9}$/.test(id)||BigInt(id)>4294967295n)throw new Error('invalid skill ID');
  return Number(id);
}
export function addRotationCard(state,skillId,level){
  if(state.cards.length>=12)throw Error('Maximum 12 cards');
  skillId=parseSkillId(skillId);
  if(!Number.isInteger(level)||level<1||level>65535)throw new Error('invalid level');
  const card={id:state.next++,skillId,level,element:null,autoTarget:null,autoOnly:false,showMotion:false,motion:null};
  state.cards.push(card);return card.id;
}
export function moveRotationCard(state,id,before){
  if(id===before)return false;
  const from=state.cards.findIndex(c=>c.id===id);
  if(from<0||(before!==null&&!state.cards.some(c=>c.id===before)))return false;
  const [card]=state.cards.splice(from,1);
  const index=before===null?state.cards.length:state.cards.findIndex(c=>c.id===before);
  state.cards.splice(index,0,card);return true;
}
export function removeRotationCard(state,id){
  state.cards=state.cards.filter(card=>card.id!==id);
  for(const card of state.cards)if(card.autoTarget===id)card.autoTarget=null;
}
export function autoTargets(state,card){return state.cards.filter(target=>target.id!==card.id&&target.skillId!==card.skillId);}
export function setAutoTarget(state,id,target){
  const card=state.cards.find(c=>c.id===id);
  if(!card||card.autoOnly||target!==null&&!autoTargets(state,card).some(c=>c.id===target))return false;
  card.autoTarget=target;return true;
}
// Project-local sessions never share mutable card/snapshot objects on switching.
export function analysisSession(sessions,project){
  if(!sessions.has(project.id))sessions.set(project.id,{comparison:newComparison(),rotation:newRotation()});
  return sessions.get(project.id);
}
// Integration seam: Core contract remains undefined; do not fabricate values.
// A future adapter may consume copies, validate IDs, and return authoritative results.
export const unavailableAnalysisAdapter=Object.freeze({available:false});


export const comparisonSource=e=>({nativeId:e.nativeId??null,draft:structuredClone(e.draft)});
export function comparisonRequest(state,entries,baselineMonster){
  return {entries:entries.map(e=>({entryId:e.id,source:comparisonSource(e)})),baseline:state.baseline,baselineMonster:Boolean(baselineMonster)};
}
export function rotationRequest(state){
  if(!state.character)throw Error('No synchronized character');
  return {source:comparisonSource(state.character),durationMs:Math.round(state.duration*1000),mode:state.mode,cards:state.cards.map(c=>({
    entryId:c.id,skillId:String(c.skillId),level:c.level,elementOverride:c.element,
    autoCastTarget:c.autoOnly?null:c.autoTarget,autoOnly:c.autoOnly,motionMs:c.showMotion&&c.motion!==null?Math.round(c.motion*1000):null
  }))};
}
export function analysisSessionIds(session){
 return [session?.comparison?.entries?.map(e=>e.nativeId)??[],session?.rotation?.character?.nativeId,session?.damageCompare?.baseline?.nativeId].flat().filter(Boolean);
}
