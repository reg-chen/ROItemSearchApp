import {catalogId as key} from './catalog-identity.js';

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
export function createDisplayNameResolver(getClient){
 const catalogs=new Map(['item','monster'].map(kind=>[kind,{names:new Map(),pending:new Map()}]));
 let epoch=0;
 const catalog=kind=>{const entry=catalogs.get(kind);if(!entry)throw new TypeError('Unknown lookup kind: '+kind);return entry;};
 function peek(kind,id){return catalog(kind).names.get(key(id))??null;}
 function remember(kind,id,name){
   const k=key(id);if(k!==null&&validName(name,k))catalog(kind).names.set(k,name);
 }
 function clear(){
   epoch++;
   for(const entry of catalogs.values()){entry.names.clear();entry.pending.clear();}
 }
 async function lookupMany(kind,ids){
   const entry=catalog(kind),generation=epoch,client=getClient();
   const wanted=[...new Set(ids.map(key).filter(id=>id!==null))];
   const missing=wanted.filter(id=>!entry.names.has(id)&&!entry.pending.has(id));
   const waits=new Set(wanted.map(id=>entry.pending.get(id)).filter(Boolean));
   const fetch=kind==='monster'?client?.monsterNames:client?.names;
   if(fetch)for(let i=0;i<missing.length;i+=200){
     const batch=missing.slice(i,i+200);
     const request=Promise.resolve().then(()=>fetch(batch)).then(rows=>{
       if(epoch!==generation)return;
       for(const id of batch)if(!entry.names.has(id))entry.names.set(id,validName(rows?.[id],id));
     }).finally(()=>{for(const id of batch)if(entry.pending.get(id)===request)entry.pending.delete(id);});
     for(const id of batch)entry.pending.set(id,request);
     waits.add(request);
   }
   await Promise.all(waits);
   if(epoch!==generation)return new Map(wanted.map(id=>[id,null]));
   return new Map(wanted.map(id=>[id,peek(kind,id)]));
 }
 async function lookup(kind,id){return (await lookupMany(kind,[id])).get(key(id))??null;}
 const label=(kind,id,options)=>formatDisplayName(peek(kind,id),id,options);
 return {peek,remember,clear,lookup,lookupMany,label,has:(kind,id)=>catalog(kind).names.has(key(id)),get epoch(){return epoch;}};
}
