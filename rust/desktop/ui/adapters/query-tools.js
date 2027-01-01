// The desktop host supplies transport functions for Core::tools::Catalog.
// Preview mode intentionally has no transport; no parsing, roll or material logic is duplicated.
export function createQueryAdapter(transport){
  if(!transport||!['targets','routes','detail'].every(name=>typeof transport[name]==='function'))
    throw new TypeError('Query tool transport is incomplete');
  const adapter={
    available:true,
    listTargets:request=>transport.targets({kind:request.kind,query:request.query,showAll:request.showAll}),
    listRoutes:request=>transport.routes({kind:request.kind,targetId:request.targetId,showAll:request.kind==='lapine'&&request.showAll===true}),
    loadDetail:request=>request.targetId&&request.routeId?transport.detail({kind:request.kind,targetId:request.targetId,routeId:request.routeId}):null
  };
  if(typeof transport.openItem==='function')adapter.openItem=transport.openItem;
  if(typeof transport.action==='function')adapter.performAction=request=>transport.action(request);
  if(typeof transport.openBudget==='function')adapter.openBudget=(targetId,routeId,rowId)=>transport.openBudget(targetId,routeId,rowId);
  if(typeof transport.budget==='function')adapter.budget=(request,runId)=>transport.budget(request,runId);
  if(typeof transport.budgetBegin==='function'&&typeof transport.budgetCancel==='function'){adapter.budgetBegin=()=>transport.budgetBegin();adapter.budgetCancel=id=>transport.budgetCancel(id);}
  if(transport.lapine)adapter.lapine=transport.lapine;
  return Object.freeze(adapter);
}
