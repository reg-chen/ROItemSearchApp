// Merge presentation choices only; Core supplies profession tree and learned profile separately.
export function skillChoices(tree,learned,custom=[]){
 const rows=new Map(),names=new Map();
 const add=(id,level,source,name)=>{
  if(typeof id!=='string'||!id||!Number.isInteger(level)||level<1||level>65535)return;
  const key=JSON.stringify([id,level]);const existing=rows.get(key);
  if(existing){if(!existing.sources.includes(source))existing.sources.push(source);return;}
  rows.set(key,{key,id,level,name:name||id,sources:[source]});
 };
 for(const item of tree?.nodes??[])if(item.id){const name=item.name||item.code;names.set(item.id,name);add(item.id,item.maximum,'profession',name);}
 for(const item of learned??[])add(item.id,item.level,'learned',item.name||names.get(item.id));
 for(const item of custom??[])if(item.source==='custom'&&item.spec)add(item.id,item.spec.max_level,'custom',item.name);
 return [...rows.values()];
}
