import {confirmMessage} from '../presentation/confirmation.js';
import {toolSurface} from './tool-surface.js';
// Native owns the selected folder, exact preview plan and every file mutation.
export function openBatchMigration({element,t,button,adapter,player,hostContainer=null,onClose=null}){
  const surface=toolSurface(element,{hostContainer,onClose,className:'skin-editor batch-migration-dialog',label:t('batch.title')});
  const dialog=surface.node;
  const status=element('p',{'aria-live':'polite',class:'muted'});
  const rows=element('div',{class:'batch-migration-list'});
  let report=null,busy=false,closed=false;
  const projects=button(t('batch.projects'),()=>scan('projects'));
  const presets=button(t('batch.presets'),()=>scan('presets'));
  const execute=button(t('batch.execute'),run,true);
  const close=hostContainer?null:button(t('tool.close'),()=>surface.close());
  function controls(){projects.disabled=busy;presets.disabled=busy;execute.disabled=busy||!report?.ready;if(close)close.disabled=busy;}
  function render(){
    rows.replaceChildren(...(report?.rows??[]).map(row=>element('div',{class:'batch-migration-row'},[
      element('strong',{text:row.name}),
      element('span',{class:'batch-status','data-batch-status':row.status,text:t('batch.status.'+row.status)}),
      element('small',{text:row.detail||''})
    ])));
    if(report){
      const counts=Object.fromEntries(['ready','skipped','blocked','converted','failed'].map(key=>[key,report.rows.filter(row=>row.status===key).length]));
      status.textContent=t('batch.summary',{...counts,total:report.rows.length});
    }
    controls();
  }
  async function scan(mode){
    if(busy||closed)return;
    busy=true;controls();status.textContent=t('batch.scanning');
    try{
      const result=await adapter.scan(mode,player);
      if(result){report=result;render();}
      else status.textContent=report?t('batch.cancelled'):t('batch.idle');
    }catch(error){report=null;rows.replaceChildren();status.textContent=error.message??String(error);}
    finally{busy=false;controls();}
  }
  async function run(){
    if(busy||!report?.ready||closed)return;
    busy=true;controls();
    if(!await confirmMessage(t,t('batch.confirm',{count:report.ready}),{title:t('batch.title'),anchor:execute})){busy=false;controls();return;}
    status.textContent=t('batch.converting');
    try{report=await adapter.execute(report.id);render();}
    catch(error){status.textContent=error.message??String(error);report=null;}
    finally{busy=false;controls();}
  }
  dialog.append(...(hostContainer?[]:[element('h2',{text:t('batch.title')})]),element('p',{text:t('batch.explanation')}),element('div',{class:'native-inline'},[projects,presets]),element('p',{class:'muted',text:t('batch.player')}),status,rows,element('div',{class:'skin-actions'},[execute,...(close?[close]:[])]));
  dialog.addEventListener('cancel',e=>{if(busy)e.preventDefault();});
  dialog.addEventListener('close',()=>{closed=true;if(report?.ready)adapter.cancel(report.id).catch(()=>{});dialog.remove();},{once:true});
  surface.mount();surface.show();
  status.textContent=t('batch.idle');controls();
}
