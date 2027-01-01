// Never silently round numeric identifiers. Named namespaces may also use
// exact custom IDs or map codes; official file/URL identities are numeric.
export function catalogId(value){
 if(typeof value==='number')return Number.isSafeInteger(value)&&value>0?String(value):null;
 if(typeof value==='bigint')return value>0n?String(value):null;
 return typeof value==='string'&&value!==''?value:null;
}
export function officialId(value){
 const id=catalogId(value);
 return id&&/^[1-9]\d{0,19}$/.test(id)&&BigInt(id)<=18446744073709551615n?id:null;
}
export function officialMonsterId(value){
 const id=officialId(value);
 return id&&BigInt(id)<=4294967295n?id:null;
}
