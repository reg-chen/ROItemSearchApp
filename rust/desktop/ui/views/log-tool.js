import {toolSurface} from './tool-surface.js';
import {preservationDetails} from './native-project.js';

// Read-only log projection. Keep most recent project snapshots bounded and
// diagnostic history as short strings, never draft values or executable commands.
export function openLogTool({element:el,t,button,hostContainer,onClose}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('log.title')});
 const projects=new Map(),history=[],keys=new Map();
 const body=el('div',{class:'analysis-body'});
 let selected=null;
 surface.node.append(...(hostContainer?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('log.title')}),button(t('tool.close'),()=>surface.close())])]),body);
 function render(){
  const picker=el('select',{'aria-label':t('projectsLabel'),onchange:e=>{selected=Number(e.target.value);render();}},[...projects.values()].map(x=>el('option',{value:x.projectId,text:x.projectName})));
  picker.value=String(selected??'');
  const snapshot=projects.get(selected),nodes=[];
  if(snapshot){
   nodes.push(el('div',{class:'analysis-controls'},[picker,el('span',{text:snapshot.calculationComplete===true?t('log.complete'):snapshot.calculationComplete===false?t('log.incomplete'):t('log.waiting')})]));
   if(snapshot.status)nodes.push(el('p',{'data-selectable-output':'',text:snapshot.status}));
   nodes.push(el('h3',{text:t('native.preservation')}),preservationDetails(snapshot.metadata??{},snapshot.snapshotCurrent,{element:el,t}));
   nodes.push(el('h3',{text:t('tool.diagnostic')}));
   if(snapshot.warnings.length)nodes.push(el('ul',{class:'migration-list'},snapshot.warnings.map(text=>el('li',{text}))));
   else nodes.push(el('p',{class:'muted',text:t('log.noWarnings')}));
   if(snapshot.issues?.length)nodes.push(el('details',{class:'notice'},[el('summary',{text:t('log.details')}),el('pre',{'data-selectable-output':'',text:JSON.stringify(snapshot.issues,null,2)})]));
  }else nodes.push(el('p',{text:t('log.waiting')}));
  nodes.push(el('h3',{text:t('log.history')}),el('ul',{class:'migration-list'},history.map(row=>el('li',{text:row.time+' · '+row.project+' · '+row.message}))));
  body.replaceChildren(...nodes);
 }
 function update(snapshot){
  if(!snapshot)return;
  const key=JSON.stringify(snapshot);
  if(keys.get(snapshot.projectId)===key)return;
  keys.set(snapshot.projectId,key);
  if(projects.has(snapshot.projectId))projects.delete(snapshot.projectId);
  projects.set(snapshot.projectId,snapshot);
  while(projects.size>16){const id=projects.keys().next().value;projects.delete(id);keys.delete(id);}
  selected=snapshot.projectId;
  history.splice(0,history.length,...(snapshot.history??[]).slice(0,64));
  render();
 }
 surface.mount();surface.show();render();
 return {update};
}
