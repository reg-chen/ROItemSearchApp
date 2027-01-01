// Read caches share ownership rules: publish only a current generation's
// result, deduplicate in-flight keys, keep explicit observations authoritative,
// and bound retained values. An absent map entry is retryable; null is a
// legitimate cached result. No transport or gameplay policy belongs here.
export function createAsyncCache(limit=4096){
 const values=new Map(),pending=new Map();let generation=0;
 function remember(key,value){
  values.delete(key);values.set(key,value);
  while(values.size>limit)values.delete(values.keys().next().value);
 }
 function clear(){generation++;values.clear();pending.clear();}
 const missing=keys=>[...new Set(keys)].filter(key=>!values.has(key)&&!pending.has(key));
 async function readMany(keys,fetch,{batchSize=200}={}){
  const epoch=generation,wanted=[...new Set(keys)],fresh=missing(wanted);
  const waits=new Set(wanted.map(key=>pending.get(key)).filter(Boolean));
  for(let offset=0;offset<fresh.length;offset+=batchSize){
   const batch=fresh.slice(offset,offset+batchSize);
   const request=Promise.resolve().then(()=>epoch===generation?fetch(batch):new Map()).then(rows=>{
    if(epoch!==generation)return;
    for(const key of batch)if(pending.get(key)===request&&!values.has(key)&&rows.has(key))remember(key,rows.get(key));
   }).finally(()=>{for(const key of batch)if(pending.get(key)===request)pending.delete(key);});
   for(const key of batch)pending.set(key,request);
   waits.add(request);
  }
  await Promise.all(waits);
  return epoch===generation?new Map(wanted.filter(key=>values.has(key)).map(key=>[key,values.get(key)])):null;
 }
 async function read(key,fetch){
  const result=await readMany([key],async()=>new Map([[key,await fetch()]]));
  return result?.get(key);
 }
 return {get:key=>values.get(key),has:key=>values.has(key),remember,missing,read,readMany,clear,get generation(){return generation;}};
}
export function createCatalogScope(){
 const caches=new Set();let generation=0;
 return {
  cache(limit){const cache=createAsyncCache(limit);caches.add(cache);return cache;},
  clear(){generation++;for(const cache of caches)cache.clear();},
  get generation(){return generation;}
 };
}
