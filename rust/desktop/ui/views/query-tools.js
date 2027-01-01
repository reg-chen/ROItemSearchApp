import {exactItemQuery} from '../state/item-search.js';
import {openEnchantBudget} from './enchant-budget.js';
import {formatDisplayName} from '../state/display-names.js';
import {itemReference,itemReferenceId} from './item-reference.js';
import {openLapineProbabilityEditor} from './lapine-probability-editor.js';
import {roRichText} from '../presentation/ro-rich-text.js';
import {newQueryState,replaceTargets,selectTarget,replaceRoutes,selectRoute,selectRow,queryRequest,routesRequest,detailRequest,clearLog,unavailableQueryAdapter} from '../state/query-tools.js';

const specs={
  enchant:{headers:['q.grade','q.enchantment','q.rate'],materials:true,log:true},
  lapine:{headers:['q.group','q.groupRate','q.option','q.withinRate'],materials:false,log:true},
  reform:{headers:['q.condition','q.content'],materials:true},
  rune:{headers:['q.category','q.material','q.id','q.quantity']}
};
export function openQueryTool(kind,{element:el,t,button,adapter=unavailableQueryAdapter,hostContainer=null,context=null,onClose=null,onReady=null}){
  const state=newQueryState(kind),spec=specs[kind];
  const standalone=!!hostContainer;
  const rich=(value,selected=false)=>roRichText(value,document,selected?'selected':standalone?'window':'base');
  const linkedQuery=exactItemQuery(context?.initialTargetId);
  if(context?.initialTargetId){state.targetId=context.initialTargetId;state.query=linkedQuery;}
  if(context?.initialRouteId&&kind==='lapine')state.showAll=true;
  const modal=el(standalone?'section':'dialog',{class:standalone?'query-window':'analysis-dialog query-dialog','aria-label':t('q.'+kind)});
  const body=el('div',{class:'analysis-body query-grid'+(spec.log?' query-with-log':'')});
  const left=el('section',{class:'query-pane query-target-pane'}),middle=el('section',{class:'query-pane query-detail-pane'}),log=el('section',{class:'query-pane query-log-pane'});
  body.append(left,middle,...(spec.log?[log]:[]));
  modal.append(...(standalone?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('q.'+kind)}),button(t('tool.close'),()=>modal.close())])]),body);
  if(standalone)hostContainer.replaceChildren(modal);else{document.body.append(modal);modal.addEventListener('close',()=>{version++;modal.remove();},{once:true});}
  let version=0;
  let preferredSocket=context?.socket??null,preferredRoute=context?.initialRouteId??null;
  let preferredTarget=preferredRoute?context.initialTargetId:null;
  const enabled=adapter.available===true;
  const notice=key=>el('p',{class:'notice',text:t(key)});
  const label=key=>el('h3',{text:t(key)});
  const search=el('input',{type:'search',value:state.query,placeholder:t(kind==='lapine'?'q.searchExtended':'q.search'),'aria-label':t('q.search'),oninput:e=>{state.query=e.target.value;refreshTargets();}});
  const targets=el('select',{size:12,'aria-label':t('q.targets'),onchange:e=>{if(selectTarget(state,e.target.value))refreshRoutes();}});
  const all=el('input',{type:'checkbox',checked:state.showAll,onchange:e=>{state.showAll=e.target.checked;refreshTargets();}});
  left.append(...(context?.scoped?[el('p',{class:'muted',text:t('workspace.currentPart',{part:context.slot!=null?t('slot.'+context.slot):'#'+context.initialTargetId,kind:kind==='lapine'?t('workspace.option'):t('catalog.enchant')+(context.socket!=null?' '+(context.socket+1):'')})})]:[]),search,...(kind==='lapine'?[el('label',{class:'check'},[all,document.createTextNode(t('q.showAll'))])]:[]),label('q.targets'),targets);
  const listStatus=el('p',{class:'notice','aria-live':'polite'});left.append(listStatus);
  function renderTargets(){
    targets.replaceChildren(...state.targets.map(row=>el('option',{value:row.id,text:formatDisplayName(row.label,row.id)})));targets.value=state.targetId??'';
    const statusKey=!enabled?'q.corePending':state.busy?'q.loading':state.error?'q.failed':!state.targets.length?'q.noMatches':state.targetId?null:'q.selectTarget';listStatus.textContent=statusKey?t(statusKey):'';listStatus.hidden=!statusKey;targets.disabled=!enabled||state.busy;
  }
  const text=value=>value==null?'—':String(value);
  const reference=(id,content)=>itemReference({element:el,t,id,content,open:adapter.openItem,onError:error=>{listStatus.textContent=String(error.message??error);listStatus.hidden=false;}});
  function linkedCell(row,value,index,material){
    const id=material?row.item_id??row.itemId:row.itemId;
    const content=rich(value==null&&id!=null&&(material&&index===0||!material&&index===1)?formatDisplayName(null,id):text(value),state.rowId===row.id);
    if(material&&index===0)return reference(row.item_id??row.itemId,content);
    if(kind==='rune'&&index===1&&!material)return reference(row.itemId,content);
    if(kind==='enchant'&&index===1&&!material){
      if(row.fromItem&&row.outputItem)return el('span',{},[reference(row.fromItem.id,rich(formatDisplayName(row.fromItem.label,row.fromItem.id))),document.createTextNode(' → '),reference(row.outputItem.id,rich(formatDisplayName(row.outputItem.label,row.outputItem.id)))]);
      return reference(row.itemId,content);
    }
    return content;
  }
  const table=(headers,rows,selectable=false,material=false)=>{
    const displayed=rows.map(row=>el('tr',{class:state.rowId===row.id?'query-selected':'',...(selectable?{onclick:()=>{if(!state.busy&&selectRow(state,row.id))renderDetail();}}:{})},[...row.cells.map((value,index)=>el('td',{},[linkedCell(row,value,index,material)])),...(kind==='enchant'&&selectable?[el('td',{},[button(t('q.apply'),()=>{if(selectRow(state,row.id))runAction('apply');},!canApply(row))])]:[])]));
    return el('div',{class:'analysis-table-wrap '+(material?'query-material-table':'query-main-table')},[el('table',{class:'analysis-table'},[
      el('thead',{},[el('tr',{},[...headers.map(key=>el('th',{scope:'col',text:t(key)})),...(kind==='enchant'&&selectable?[el('th',{scope:'col',text:t('q.apply')})]:[])])]),el('tbody',{},displayed.length?displayed:[el('tr',{},[el('td',{colspan:String(headers.length+(kind==='enchant'&&selectable?1:0)),text:'—'})])])
    ])]);
  };
  function canApply(row){return !!(enabled&&context?.scoped&&state.targetId===context.initialTargetId&&row?.canApply&&(context.socket==null||row.slotId===context.socket)&&typeof adapter.performAction==='function'&&!state.busy);}
  let budgetOpening=false;
  async function openBudget(row){
    if(budgetOpening)return;budgetOpening=true;
    try{
      if(adapter.openBudget)await adapter.openBudget(state.targetId,state.routeId,row?.id??null);
      else await openEnchantBudget({element:el,t,button,adapter,targetId:state.targetId,targetLabel:state.targets.find(x=>x.id===state.targetId)?.label,routes:state.routes,context,selectedRow:row,selectedRoute:state.routeId});
    }catch(error){listStatus.textContent=String(error.message??error);listStatus.hidden=false;}
    finally{budgetOpening=false;}
  }
  function actions(){
    const row=state.detail?.rows?.find(x=>x.id===state.rowId);
    // This UI does not invent probability results or mutate a project. A future
    // Core tool adapter supplies action capability and verified output.
    const available=enabled&&typeof adapter.performAction==='function'&&!state.busy&&state.detail;
    const action=(id,key,allowed)=>button(t(key),()=>runAction(id),!(available&&allowed));
    if(kind==='enchant')return [button(t('q.budget'),()=>void openBudget(row),!state.detail||state.busy||!(adapter.openBudget||adapter.budget)),action('random','q.random',state.detail?.canRandom&&context?.scoped&&state.targetId===context.initialTargetId&&(context.socket==null||state.routeId?.endsWith(':'+context.socket))),action('apply','q.apply',canApply(row))];
    if(kind==='lapine')return [action('random','q.randomLapine',state.detail?.canRandom),...(state.showAll?[action('editProbability','q.editProbability',state.detail?.canEditProbability&&!!adapter.lapine),action('reload','q.reload',state.detail?.canReload)]:[])];
    return [];
  }
  // Keep the last completed view mounted while IPC is in flight. Old rows
  // must not be actionable against the new target/route; inert does not dim
  // or change layout, unlike rebuilding the panel with empty tables.
  function setDetailBusy(busy){
    middle.inert=busy;
    log.inert=busy;
    middle.setAttribute?.('aria-busy',String(busy));
  }
  function renderDetail(){
    setDetailBusy(state.busy);
    const route=state.routes.find(x=>x.id===state.routeId);
    const groups=new Map(state.routes.filter(x=>x.groupId!=null).map(x=>[x.groupId,x.groupLabel??x.groupId]));
    const choose=id=>{if(!state.busy&&selectRoute(state,id))refreshDetail();};
    const groupSelect=el('select',{'aria-label':t('q.enchantRoute'),onchange:e=>choose(state.routes.find(x=>x.groupId===e.target.value&&x.id.endsWith(':'+ (context?.socket??route?.id.split(':').at(-1))))?.id??state.routes.find(x=>x.groupId===e.target.value)?.id)},[...groups].map(([id,name])=>el('option',{value:id,text:name})));
    groupSelect.value=route?.groupId??'';
    const routes=groups.size?state.routes.filter(x=>x.groupId===route?.groupId):state.routes;
    const tabs=el('div',{class:'analysis-controls','aria-label':t('q.routes')},routes.map(route=>el('button',{type:'button',text:formatDisplayName(route.label,route.id),'aria-pressed':String(route.id===state.routeId),onclick:()=>choose(route.id)})));
    const detail=state.detail;
    const previousScroll=middle.querySelector('.query-main-table')?.scrollTop??0;
    middle.replaceChildren(
      ...(kind==='enchant'?[label('q.enchantRoute')]:kind==='lapine'?[label('q.probability')]:kind==='reform'?[label('q.reformResult')]:[label('q.runeHeading')]),
      ...(kind==='rune'?[]:[...(groups.size>1?[el('div',{class:'analysis-controls'},[groupSelect])]:[]),tabs]),
      ...(detail?.title?[el('h3',{},[reference(detail.titleItemId,rich(detail.title))])]:[]),
      ...(itemReferenceId(state.targetId)&&String(detail?.titleItemId??'')!==state.targetId&&adapter.openItem?[el('div',{class:'analysis-controls'},[reference(state.targetId,el('span',{text:t('item.referenceOpen',{id:state.targetId})}))])]:[]),
      ...(detail?.summary?[el('p',{},[rich(detail.summary)])]:[]),
      ...(spec.log?[el('div',{class:'analysis-controls'},actions())]:[]),
      table(spec.headers,detail?.rows??[],kind==='enchant'||kind==='rune'),
      ...(spec.materials||detail?.materials?.length?[label(kind==='enchant'?'q.enchantMaterials':'q.materials'),table(['q.material','q.quantity'],detail?.rows?.find(x=>x.id===state.rowId)?.materials??detail?.materials??[],false,true)]:[]),
      ...(kind==='enchant'?[label('q.resetMaterials'),table(['q.material','q.quantity'],detail?.resetMaterials??[],false,true)]:[]),
      ...(detail?.description?[el('p',{class:'query-description'},[rich(detail.description)])]:[]),
      ...(!enabled?[notice('q.corePending')]:state.busy?[notice('q.loading')]:state.error?[notice('q.failed')]:!detail?[notice(state.targetId&&!state.routeId?'q.noMatches':'q.selectTarget')]:[])
    );
    if(middle.querySelector('.query-main-table'))middle.querySelector('.query-main-table').scrollTop=previousScroll;
    if(spec.log)log.replaceChildren(label('q.log'),button(t('q.clearLog'),()=>{clearLog(state);renderDetail();},!state.log.length),
      state.log.length?el('pre',{text:state.log.join('\n')}):notice('q.noLog'));
  }
  async function refreshTargets(){
    const ticket=++version;state.error=false;
    if(!enabled){renderTargets();renderDetail();return;}
    state.busy=true;state.detail=null;renderTargets();setDetailBusy(true);
    try{
      let data=await adapter.listTargets(queryRequest(state));if(ticket!==version||modal.isConnected===false)return;
      if(kind==='lapine'&&context?.scoped&&state.targetId===context.initialTargetId&&state.query===linkedQuery&&!state.showAll&&!data.some(row=>row.id===context.initialTargetId)){
        state.showAll=true;all.checked=true;data=await adapter.listTargets(queryRequest(state));if(ticket!==version||modal.isConnected===false)return;
      }
      if(preferredTarget!==null&&!data.some(row=>row.id===preferredTarget)){
        state.targets=data;state.targetId=null;state.routeId=null;state.busy=false;state.error=true;preferredTarget=null;preferredRoute=null;renderTargets();renderDetail();return;
      }
      preferredTarget=null;replaceTargets(state,data);state.busy=false;renderTargets();await refreshRoutes();
    }catch{if(ticket===version){state.busy=false;state.error=true;replaceTargets(state,[]);renderTargets();renderDetail();}}
  }
  async function refreshRoutes(){
    const ticket=++version;state.error=false;
    if(!enabled||!state.targetId){state.busy=false;renderDetail();return;}
    state.busy=true;state.detail=null;setDetailBusy(true);
    try{
      const routes=await adapter.listRoutes(routesRequest(state));if(ticket!==version||modal.isConnected===false)return;
      replaceRoutes(state,routes);
      state.busy=false;if(preferredRoute!==null){const route=preferredRoute;preferredRoute=null;if(!selectRoute(state,route)){state.routeId=null;state.error=true;renderDetail();return;}}else if(preferredSocket!==null){const matching=state.routes.find(route=>route.id.endsWith(':'+preferredSocket));if(matching)selectRoute(state,matching.id);preferredSocket=null;}await refreshDetail();
    }catch{if(ticket===version){state.busy=false;state.error=true;renderDetail();}}
  }
  async function refreshDetail(){
    const ticket=++version;state.error=false;
    if(!enabled||!state.targetId||!state.routeId){state.busy=false;state.detail=null;state.rowId=null;renderDetail();return;}
    state.busy=true;setDetailBusy(true);
    try{
      const detail=await adapter.loadDetail(detailRequest(state));if(ticket!==version||modal.isConnected===false)return;
      state.detail=detail;state.rowId=null;state.busy=false;renderDetail();
    }catch{if(ticket===version){state.detail=null;state.busy=false;state.error=true;renderDetail();}}
  }
  async function runAction(action){
    if(state.busy)return;
    const row=state.detail?.rows?.find(x=>x.id===state.rowId);if(action==='apply'&&!canApply(row))return;
    if(action==='editProbability'&&adapter.lapine){
      if(await openLapineProbabilityEditor({element:el,t,button,adapter:adapter.lapine,targetId:state.targetId,routeId:state.routeId}))await refreshTargets();
      return;
    }
    const ticket=++version;state.busy=true;state.error=false;renderDetail();
    try{
      const result=await adapter.performAction({...detailRequest(state),action,rowId:state.rowId,itemId:row?.itemId==null?null:String(row.itemId),probabilityKey:state.detail?.probabilityKey});if(ticket!==version||modal.isConnected===false)return;
      if(result?.log)state.log.push(...result.log);state.busy=false;if(action==='apply'){renderDetail();}else await refreshDetail();
    }catch(error){if(ticket===version){state.busy=false;state.error=true;state.log.push(String(error?.message??error));renderDetail();}}
  }
  if(!standalone)modal.showModal();refreshTargets().finally(()=>onReady?.());return modal;
}
