// Browser-local presentation preferences only. Native project/credential
// persistence belongs to Host. All windows use the same safe storage access;
// a blocked storage getter, missing key or invalid JSON is nonfatal.
export function readPreference(key,storage){
 try{return (storage===undefined?globalThis.localStorage:storage)?.getItem(key)??null;}
 catch{return null;}
}
export function writePreference(key,value,storage){
 try{const target=storage===undefined?globalThis.localStorage:storage;if(!target)return false;target.setItem(key,value);return true;}
 catch{return false;}
}
export function readJsonPreference(key,storage){
 try{return JSON.parse(readPreference(key,storage));}catch{return null;}
}
export function writeJsonPreference(key,value,storage){
 try{return writePreference(key,JSON.stringify(value),storage);}catch{return false;}
}
