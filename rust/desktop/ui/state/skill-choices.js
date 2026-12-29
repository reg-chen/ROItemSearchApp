// Merge native damage-capable choices only; learned levels are drawn from the exact same source list.
export function skillChoices(damageRows,custom=[]){
 const rows=new Map();
 const add=(id,level,source,name,formulaAvailable)=>{
  if(typeof id!=='string'||!id||!Number.isInteger(level)||level<1||level>65535)return;
  const key=JSON.stringify([id,level]);const existing=rows.get(key);
  if(existing){if(!existing.sources.includes(source))existing.sources.push(source);return;}
  rows.set(key,{key,id,level,name:name||id,sources:[source],formulaAvailable});
 };
 for(const item of damageRows??[]){
  if(!item?.id)continue;
  add(item.id,item.maximum,'profession',item.name,item.formulaAvailable);
  if(item.learnedValid&&Number.isInteger(item.learned)&&item.learned>0&&item.learned<=item.maximum)add(item.id,item.learned,'learned',item.name,item.formulaAvailable);
 }
 for(const item of custom??[])if(item.source==='custom'&&item.spec)add(item.id,item.spec.max_level,'custom',item.name);
 return [...rows.values()];
}
