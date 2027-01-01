import {readPreference,writePreference} from '../state/ui-preferences.js';
// Skills use stable lineage codes; translations are display-only.
export function stageName(codes,t,index){
 return codes?.length?codes.map(code=>t('skillJob.'+code)).join(' / '):t('skills.stage',{stage:index+1});
}
export function skillPointBalance(point){
 const signed=n=>(n>=0?'+':'')+String(n);
 return {raw:signed(Number(point.maximum)-Number(point.skill_cost)),funded:signed(Number(point.maximum)-Number(point.used))};
}
export function skillTreeScopeMatches(project,scope){
 return project?.id===scope.projectId&&(project.nativeId??null)===(scope.nativeId??null)&&project.draft.jobId===scope.jobId&&JSON.stringify(project.draft.skills??[])===JSON.stringify(scope.levels);
}

// Only native-validated PNG bytes enter a data URL, never renderer-supplied
// strings/URLs. This keeps the CSP at bundled resources + data images only.
export function skillIconDataUrl(bytes){
 if(!Array.isArray(bytes)||bytes.length<45||bytes.length>65536||bytes.some(x=>!Number.isInteger(x)||x<0||x>255)||![137,80,78,71,13,10,26,10].every((x,i)=>bytes[i]===x))return null;
 let binary='';for(let i=0;i<bytes.length;i+=8192)binary+=String.fromCharCode(...bytes.slice(i,i+8192));
 return 'data:image/png;base64,'+btoa(binary);
}
export function skillIconIds(view){
 const ids=new Set();
 for(const row of [...(view?.tree?.nodes??[]),...(view?.tree?.common_nodes??[])])if(/^[1-9][0-9]*$/.test(row.id??'')&&Number(row.id)<=4294967295)ids.add(Number(row.id));
 for(const row of view?.scope?.levels??[])if(Object.hasOwn(view?.names??{},row.id)&&/^[1-9][0-9]*$/.test(row.id??'')&&Number(row.id)<=4294967295)ids.add(Number(row.id));
 return [...ids];
}

// Missing or invalid local assets never occupy layout space.
export function applySkillIcon(image,bytes){
 const url=skillIconDataUrl(bytes);
 image.hidden=true;
 if(!url)return false;
 image.addEventListener('load',()=>{image.hidden=false;},{once:true});
 image.addEventListener('error',()=>{image.hidden=true;image.removeAttribute('src');},{once:true});
 image.src=url;
 return true;
}

// Group only consecutive levels with identical official milliseconds.
// Missing skills have no timing record; zero in a record is a real value.
export function skillTimingRows(rows){
 const groups=[];
 for(const row of rows??[]){
  const values=[row.fixed_ms,row.variable_ms,row.global_post_ms,row.cooldown_ms],previous=groups.at(-1);
  if(previous&&row.level===previous.last+1&&values.every((v,i)=>v===previous.values[i]))previous.last=row.level;
  else groups.push({first:row.level,last:row.level,values});
 }
 return groups;
}


// A display preference, independent of character/skill allocation files.
export const SKILL_TIMING_KEY='ro-desktop-skill-timing-v1';
export function readSkillTiming(storage){return readPreference(SKILL_TIMING_KEY,storage)==='true';}
export function writeSkillTiming(enabled,storage){writePreference(SKILL_TIMING_KEY,String(enabled===true),storage);}
