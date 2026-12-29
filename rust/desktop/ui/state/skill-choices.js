// Presentation-only groups of the same native damage-capable skill rows.
// Level selection still uses the exact Skill ID / level in the Core draft.
export function skillChoices(damageRows,custom=[]){
 const blocks=[
  {id:'default',rows:[]},
  {id:'learned',rows:[]},
 ];
 const seen=new Set();
 const add=(block,id,level,source,name,formulaAvailable)=>{
  if(typeof id!=='string'||!id||!Number.isInteger(level)||level<1||level>65535)return;
  const key=JSON.stringify([id,level,block.id]);
  if(seen.has(key))return;
  seen.add(key);
  block.rows.push({key,id,level,name:name||id,source,group:block.id,formulaAvailable});
 };
 for(const item of damageRows??[]){
  if(!item?.id)continue;
  add(blocks[0],item.id,item.maximum,'profession',item.name,item.formulaAvailable);
  if(item.learnedValid&&Number.isInteger(item.learned)&&item.learned>0&&item.learned<=item.maximum)
    add(blocks[1],item.id,item.learned,'learned',item.name,item.formulaAvailable);
 }
 for(const item of custom??[])if(item.source==='custom'&&item.spec)
  add(blocks[0],item.id,item.spec.max_level,'custom',item.name,true);
 return blocks;
}
export function filterSkillChoices(blocks,id,level,preferredGroup,query=''){
 const rows=blocks.flatMap(block=>block.rows);
 const matches=rows.filter(row=>row.id===String(id??''));
 const exact=matches.find(row=>row.level===level&&row.group===preferredGroup)??matches.find(row=>row.level===level);
 const sameSkill=matches.find(row=>row.group===preferredGroup)??matches[0];
 const selected=exact??sameSkill??null;
 const needle=query.trim().toLocaleLowerCase();
 const filtered=blocks.map(block=>({...block,rows:block.rows.filter(row=>row===selected||!needle||(row.name+' '+row.id).toLocaleLowerCase().includes(needle))}));
 return {blocks:filtered,selected,available:!!selected,maximum:matches.length?Math.max(...matches.map(row=>row.level)):65535};
}

// Native ordering is the original CSV profession order. Do not overwrite a
// saved/explicit selection or select a skill without a supported formula.
export function firstDefaultSkill(damageRows,currentSkill){
 if(currentSkill)return null;
 return (damageRows??[]).find(row=>row.id&&row.formulaAvailable&&Number.isInteger(row.maximum)&&row.maximum>0)??null;
}
