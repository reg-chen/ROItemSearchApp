// This benchmark is independent of the outgoing damage comparison. The
// authoritative saved profile and arithmetic live in native/Core storage.
export function newDefenseComparison(){
 return {baseline:null,continuous:false,busy:false,serial:0,request:null,shown:new WeakMap()};
}
export function visibleDefenseComparison(state,entry){
 if(!entry?.data?.calculation?.defense)return null;
 return state.shown.get(entry.data)??null;
}
