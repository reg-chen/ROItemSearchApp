import {officialId} from './catalog-identity.js';

export function exactItemQuery(id){
 const value=officialId(id);
 return value?'"'+value+'"':'';
}
function wildcardMatcher(text){
 if(!/[%_]/.test(text))return value=>String(value).toLocaleLowerCase().includes(text);
 // Implicit leading/trailing % preserves the existing substring behavior.
 // Greedy matching over Unicode code points avoids regexp backtracking.
 const tokens=[...('%'+text+'%').replace(/%+/g,'%')];
 return value=>{
  const chars=[...String(value).toLocaleLowerCase()];
  let i=0,j=0,star=-1,retry=0;
  while(i<chars.length){
   if(j<tokens.length&&tokens[j]==='%'){star=j++;retry=i;}
   else if(j<tokens.length&&(tokens[j]==='_'||tokens[j]===chars[i])){i++;j++;}
   else if(star>=0){j=star+1;i=++retry;}
   else return false;
  }
  while(tokens[j]==='%')j++;
  return j===tokens.length;
 };
}
export function itemSearch(query,{split=true}={}){
 const text=String(query??'').trim().toLocaleLowerCase();
 const exact=text.length>=2&&text.startsWith('"')&&text.endsWith('"');
 if(exact){
  const value=text.slice(1,-1);
  const number=/^\d+$/.test(value)?BigInt(value).toString():null;
  return (id,name)=>value!==''&&(number!==null?String(id)===number:String(name).toLocaleLowerCase()===value);
 }
 const patterns=(split?text.split(/\s+/).filter(Boolean):[text]).map(wildcardMatcher);
 return (id,name,extras=[])=>patterns.every(match=>[id,name,...extras].some(match));
}
