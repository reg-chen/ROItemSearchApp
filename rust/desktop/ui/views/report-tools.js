import {toolSurface} from './tool-surface.js';
import {migrationReasonLabel} from './native-project.js';

// Read-only native projections, rendered as text. No path selection or
// session lookup is exposed to either report renderer.
export function openAboutReport(info,{element:el,t,button,hostContainer=null,onClose=null}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('workspace.about')});
 const body=el('div',{class:'analysis-body about-body'},[
  el('h3',{text:t('title')+' '+info.version}),
  el('p',{text:t('workspace.aboutNotice')}),
  el('details',{},[el('summary',{text:t('workspace.projectLicense')}),el('pre',{class:'about-license','data-selectable-output':'',text:info.projectLicense})]),
  el('details',{},[el('summary',{text:t('workspace.thirdPartyLicenses')}),el('pre',{class:'about-license','data-selectable-output':'',text:info.thirdPartyLicenses??(info.thirdPartyError?t('workspace.thirdPartyMissing')+' · '+info.thirdPartyError:t('workspace.thirdPartyMissing'))})])
 ]);
 surface.node.append(...(hostContainer?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('workspace.about')}),button(t('tool.close'),()=>surface.close())])]),body);
 if(!hostContainer)surface.node.addEventListener('close',()=>surface.node.remove(),{once:true});
 surface.mount();surface.show();return surface;
}
function table(el,t,headers,rows){
 return el('div',{class:'analysis-table-wrap'},[el('table',{class:'analysis-table'},[
  el('thead',{},[el('tr',{},headers.map(key=>el('th',{text:t(key)})))]),
  el('tbody',{},rows.map(row=>el('tr',{},row.map(value=>el('td',{text:String(value??'')})))))
 ])]);
}
export function openDiagnosticReport(result,{element:el,t,button,hostContainer=null,onClose=null}){
 if(!result?.readOnly)throw Error(t('native.diagnosticUnavailable'));
 const surface=toolSurface(el,{hostContainer,onClose,label:t('native.diagnose')});
 const rows=result.blockers??[],corrections=result.migrationCorrections??result.corrections??[];
 const body=el('div',{class:'analysis-body'},[
  el('p',{class:'notice',text:t('native.diagnosticReadOnly',{count:rows.length})}),
  table(el,t,['native.field','native.category','native.candidates','native.reason'],rows.map(row=>[row.field,migrationReasonLabel(t,row.category),(row.candidates??[]).join(', '),row.detail])),
  ...(corrections.length?[el('h3',{text:t('native.corrections')}),table(el,t,['native.field','native.from','native.to','native.reason'],corrections.map(row=>[row.field,row.from,row.to,migrationReasonLabel(t,row.reason)]))]:[])
 ]);
 surface.node.append(...(hostContainer?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('native.diagnose')}),button(t('tool.close'),()=>surface.close())])]),body);
 if(!hostContainer)surface.node.addEventListener('close',()=>{surface.node.remove();onClose?.();},{once:true});
 surface.mount();surface.show();return surface;
}
