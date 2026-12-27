// Presentation-only selection state. Core owns all query, probability and material logic.
export const QUERY_TOOLS=Object.freeze(['enchant','lapine','reform','rune']);
export const unavailableQueryAdapter=Object.freeze({available:false});
export function newQueryState(kind){
  if(!QUERY_TOOLS.includes(kind))throw new RangeError('Unknown query tool');
  return {kind,query:'',showAll:false,targetId:null,routeId:null,rowId:null,targets:[],routes:[],detail:null,log:[],busy:false,error:false};
}
function stableId(value){return typeof value==='string'&&value.length>0?value:null;}
export function replaceTargets(state,targets){
  state.targets=targets.slice();
  const previous=state.targetId;
  state.targetId=targets.some(x=>stableId(x.id)===previous)?previous:stableId(targets[0]?.id);
  if(state.targetId!==previous){state.routeId=null;state.routes=[];state.detail=null;state.rowId=null;}
}
export function selectTarget(state,id){
  if(!stableId(id)||!state.targets.some(x=>x.id===id))return false;
  if(state.targetId!==id){state.targetId=id;state.routeId=null;state.routes=[];state.detail=null;state.rowId=null;}
  return true;
}
export function replaceRoutes(state,routes){
  state.routes=routes.slice();state.detail=null;state.rowId=null;
  state.routeId=routes.some(x=>stableId(x.id)===state.routeId)?state.routeId:stableId(routes[0]?.id);
}
export function selectRoute(state,id){
  if(!stableId(id)||!state.routes.some(x=>x.id===id))return false;
  state.routeId=id;state.detail=null;state.rowId=null;return true;
}
export function selectRow(state,id){
  if(!stableId(id)||!state.detail?.rows?.some(x=>x.id===id))return false;
  state.rowId=id;return true;
}
export function queryRequest(state){return {kind:state.kind,query:state.query,showAll:state.kind==='lapine'&&state.showAll};}
export function routesRequest(state){return {kind:state.kind,targetId:state.targetId,showAll:state.kind==='lapine'&&state.showAll};}
export function detailRequest(state){return {kind:state.kind,targetId:state.targetId,routeId:state.routeId};}
export function clearLog(state){state.log=[];}
