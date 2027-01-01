import {catalogId as key} from './catalog-identity.js';
import {createCatalogScope} from './scoped-cache.js';

// Display formatting also works for named DTOs without a lookup cache.
const validName=(name,id)=>typeof name==='string'&&name.trim()&&name!=='#'+id&&name!==String(id)?name:null;
export function formatDisplayName(name,id,{includeId=false,fallback=null,idStyle='parentheses'}={}){
 const value=validName(name,id);
 if(!value)return fallback??(key(id)===null?'':'#'+id);
 if(!includeId||key(id)===null)return value;
 return idStyle==='hash'?value+' #'+id:idStyle==='parenthesizedHash'?value+' (#'+id+')':value+' ('+id+')';
}

// Only the main workspace needs cross-request name lookups. Both caches
// belong to the same runtime catalog generation; other views format their DTOs.
export function createDisplayNameResolver(getClient,scope=createCatalogScope()){
 const catalogs=new Map(['item','monster'].map(kind=>[kind,scope.cache()]));
 const catalog=kind=>{const entry=catalogs.get(kind);if(!entry)throw new TypeError('Unknown lookup kind: '+kind);return entry;};
 const peek=(kind,id)=>catalog(kind).get(key(id))??null;
 function remember(kind,id,name){
   const k=key(id);if(k!==null&&validName(name,k))catalog(kind).remember(k,name);
 }
 function clear(){for(const entry of catalogs.values())entry.clear();}
 async function lookupMany(kind,ids){
   const entry=catalog(kind),client=getClient();
   const wanted=[...new Set(ids.map(key).filter(id=>id!==null))];
   const fetch=kind==='monster'?client?.monsterNames:client?.names;
   const rows=fetch?await entry.readMany(wanted,async batch=>{
     const result=await fetch(batch);
     return new Map(batch.map(id=>[id,validName(result?.[id],id)]));
   }):new Map(wanted.map(id=>[id,peek(kind,id)]));
   return new Map(wanted.map(id=>[id,rows?.get(id)??null]));
 }
 async function lookup(kind,id){return (await lookupMany(kind,[id])).get(key(id))??null;}
 const label=(kind,id,options)=>formatDisplayName(peek(kind,id),id,options);
 return {peek,remember,clear,lookup,lookupMany,label,has:(kind,id)=>catalog(kind).has(key(id)),get epoch(){return catalog('item').generation;}};
}
