import {catalogId as key} from './catalog-identity.js';
// Exact-ID display names only. Item-family IDs share one namespace; skills
// and monsters do not. The native catalog remains the source of truth.
const namespaces={item:'item',equipment:'item',card:'item',enchant:'item',attachment:'item',pet:'item',rune:'item',monster:'monster',skill:'skill',buff:'buff',job:'job',map:'map',actor:'actor',queryTarget:'queryTarget',queryRoute:'queryRoute'};
const namespace=kind=>{const value=Object.hasOwn(namespaces,kind)?namespaces[kind]:null;if(!value)throw new TypeError('Unknown display-name kind: '+kind);return value;};
const validName=(name,id)=>typeof name==='string'&&name.trim()&&name!=='#'+id&&name!==String(id)?name:null;
export function formatDisplayName(name,id,{includeId=false,fallback=null,idStyle='parentheses'}={}){
 const value=validName(name,id);
 if(!value)return fallback??(key(id)===null?'':'#'+id);
 if(!includeId||key(id)===null)return value;
 return idStyle==='hash'?value+' #'+id:idStyle==='parenthesizedHash'?value+' (#'+id+')':value+' ('+id+')';
}
export function createDisplayNameResolver(getClient=()=>null){
 const catalogs=new Map(['item','monster','skill','buff','job','map','actor','queryTarget','queryRoute'].map(kind=>[kind,{names:new Map(),pending:new Map(),epoch:0,allLoaded:false,allPending:null}]));
 const catalog=kind=>catalogs.get(namespace(kind));
 function peek(kind,id){return catalog(kind).names.get(key(id))??null;}
 function remember(kind,id,name){
   const k=key(id);if(k!==null&&validName(name,k))catalog(kind).names.set(k,name);
 }
 function seed(kind,rows){
   if(Array.isArray(rows)){for(const row of rows)remember(kind,row.id,row.name);}
   else for(const [id,name] of (rows instanceof Map?rows:Object.entries(rows??{})))remember(kind,id,name);
 }
 function clear(kind){
   for(const entry of kind==null?catalogs.values():[catalog(kind)]){
     entry.epoch++;entry.names.clear();entry.pending.clear();entry.allLoaded=false;entry.allPending=null;
   }
 }
 async function lookupMany(kind,ids){
   const type=namespace(kind),entry=catalog(type),epoch=entry.epoch,client=getClient();
   const wanted=[...new Set(ids.map(key).filter(id=>id!==null))];
   const missing=wanted.filter(id=>!entry.names.has(id)&&!entry.pending.has(id));
   const waits=new Set(wanted.map(id=>entry.pending.get(id)).filter(Boolean));
   if(type==='skill'&&missing.length&&client?.skills?.labels&&!entry.allLoaded){
     if(!entry.allPending){
       const request=Promise.resolve().then(()=>client.skills.labels()).then(rows=>{
         if(entry.epoch!==epoch)return;
         for(const row of rows??[]){const id=key(row.id);if(id!==null&&!entry.names.has(id))entry.names.set(id,validName(row.name,id));}
         entry.allLoaded=true;
       }).finally(()=>{if(entry.allPending===request)entry.allPending=null;});
       entry.allPending=request;
     }
     waits.add(entry.allPending);
   }
   if(type==='item'||type==='monster'){
     const fetch=type==='monster'?client?.monsterNames:client?.names;
     if(fetch)for(let i=0;i<missing.length;i+=200){
       const batch=missing.slice(i,i+200);
       const request=Promise.resolve().then(()=>fetch(batch)).then(rows=>{
         if(entry.epoch!==epoch)return;
         for(const id of batch)if(!entry.names.has(id))entry.names.set(id,validName(rows?.[id],id));
       }).finally(()=>{for(const id of batch)if(entry.pending.get(id)===request)entry.pending.delete(id);});
       for(const id of batch)entry.pending.set(id,request);
       waits.add(request);
     }
   }
   await Promise.all(waits);
   if(entry.epoch!==epoch)return new Map(wanted.map(id=>[id,null]));
   if(type==='skill'&&entry.allLoaded)for(const id of wanted)if(!entry.names.has(id))entry.names.set(id,null);
   return new Map(wanted.map(id=>[id,peek(type,id)]));
 }
 async function lookup(kind,id){return (await lookupMany(kind,[id])).get(key(id))??null;}
 const label=(kind,id,options)=>formatDisplayName(peek(kind,id),id,options);
 // Named DTOs are authoritative source observations, not reasons to query IO again.
 function from(kind,id,name,options){remember(kind,id,name);return key(id)===null?formatDisplayName(name,id,options):label(kind,id,options);}
 return {peek,remember,seed,clear,lookup,lookupMany,label,from,has:(kind,id)=>catalog(kind).names.has(key(id))};
}
