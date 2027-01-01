import {coverDataUrl} from './presentation/project-cover.js';
import {installTitleTooltips} from './views/effect-tooltip.js';
import {renderProjectImage} from './presentation/project-image.js';
import {openUpdater} from './views/updater.js';
import {openRefinementTool} from './views/refinement-tool.js';
import {openEnchantBudget} from './views/enchant-budget.js';
import {createQueryAdapter} from './adapters/query-tools.js';
import {openPetTool} from './views/pet-tool.js';
import {openPreferences} from './views/preferences.js';
import {openAboutReport,openDiagnosticReport} from './views/report-tools.js';
import {installScopedSelection} from './presentation/scoped-selection.js';
import {createNativeHost} from './adapters/native-host.js';
import {openAnalysisTool} from './views/analysis-tools.js';
import {openReplayTool} from './views/replay-tool.js';
import {openSkillEditor} from './views/skill-editor.js';
import {openCalculationTrace} from './views/calculation.js';
import {openLogTool} from './views/log-tool.js';
import {openBatchMigration} from './views/batch-migration.js';
import {analysisSession} from './state/analysis-drafts.js';
import {translate} from './presentation/strings.js';
import {readLocale} from './presentation/locale-preference.js';
import {element,button} from './presentation/dom.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import './views/appearance.js';
installTitleTooltips(document,'tools');
installScopedSelection();

const root=document.getElementById('native-tool-root');
const tauri=globalThis.__TAURI__;
const locale=readLocale();
const t=(key,params)=>translate(locale,key,params);
if(typeof tauri?.core?.invoke==='function'){
 const host=createNativeHost(tauri.core.invoke);
 const common={element,t,button,hostContainer:root,onClose:()=>host.toolWindow.close().catch(()=>{})};
 try{
  const context=await host.toolWindow.context();
  switch(context.kind){
   case 'compare':case 'rotation':{
    const workspace=context.workspace;
    const active=workspace.projects.find(p=>p.id===workspace.active);
    const project=active?{...active}:null;
    if(!project)throw Error('No source project');
    let pending=null,controller=null;
    await tauri.event.listen('ro-tool-context',async()=>{
      try{
        const fresh=(await host.toolWindow.context()).workspace;
        workspace.active=fresh.active;workspace.projects=fresh.projects;
        const current=workspace.projects.find(p=>p.id===workspace.active);
        if(current)Object.assign(project,current);
        pending?.resolve();
        if(context.kind==='rotation')void controller?.refresh();
      }catch(e){pending?.reject(e);}
    });
    const refresh=()=>new Promise((resolve,reject)=>{
      if(pending){reject(Error('Source refresh already pending'));return;}
      const timer=setTimeout(()=>{pending=null;reject(Error('Editor source refresh timed out'));},7000);
      const finish=(callback,value)=>{clearTimeout(timer);pending=null;callback(value);};
      pending={resolve:()=>finish(resolve),reject:e=>finish(reject,e)};
      host.toolWindow.requestRefresh().catch(e=>pending?.reject(e));
    });
    const adapter={...host.analysis,refresh,snapshot:id=>host.duplicateProject(id),release:id=>host.closeProject(id),open:()=>host.openProject(),search:r=>host.search(r)};
    controller=openAnalysisTool('tool.'+context.kind,workspace,project,analysisSession(new Map(),project),{...common,adapter});
    break;
   }
   case 'updater':openUpdater({...common,adapter:host.updater,event:tauri.event});break;
   case 'refinement':await openRefinementTool({...common,adapter:{...host.refinement,openItem:host.itemReference.open}});break;
   case 'enchant_budget':{
    let revision=0;
    const adapter=createQueryAdapter({...host.query,openItem:host.itemReference.open});
    async function refreshBudget(){
      const ticket=++revision;
      try{
        const next=(await host.toolWindow.context()).enchantBudget;
        if(ticket!==revision||!next)return;
        root.querySelector('.budget-tool')?.dispatchEvent(new Event('close'));
        await openEnchantBudget({...common,adapter,...next});
      }catch(error){if(ticket===revision)root.replaceChildren(element('p',{class:'notice',text:String(error.message??error)}));}
    }
    await tauri.event.listen('ro-tool-context',refreshBudget);
    await refreshBudget();
    break;
   }
   case 'pet':{
    let controller=null,pending=context.petId;
    await tauri.event.listen('ro-tool-context',async()=>{try{pending=(await host.toolWindow.context()).petId;if(pending)controller?.select(pending);}catch{}});
    controller=await openPetTool({...common,adapter:{catalog:host.petCatalog,openItem:host.itemReference.open},initialId:pending});
    if(pending)controller.select(pending);
    break;
   }
   case 'replay':openReplayTool({...common,adapter:host.replay});break;
   case 'skills':openSkillEditor({...common,adapter:host.skills});break;
   case 'trace':{
    const update=async()=>{const trace=(await host.toolWindow.context()).trace;if(trace)openCalculationTrace(trace,{...common,english:locale==='en-US'});};
    await tauri.event.listen('ro-tool-trace',()=>update().catch(()=>{}));
    root.replaceChildren(element('p',{text:t('log.waiting')}));
    await update();
    break;
   }
   case 'log':{
    const log=openLogTool(common);
    await tauri.event.listen('ro-tool-log',async()=>{try{log.update((await host.toolWindow.context()).log);}catch{}});
    log.update((await host.toolWindow.context()).log);
    break;
   }
   case 'preferences':openPreferences({...common,el:element,adapter:host.database});break;
   case 'about':{
    if(!context.about)throw Error(t('workspace.aboutUnavailable'));
    openAboutReport(context.about,common);break;
   }
   case 'diagnostic':{
    const update=async()=>{const report=(await host.toolWindow.context()).diagnostic;if(report)openDiagnosticReport(report,common);else throw Error(t('native.diagnosticUnavailable'));};
    await tauri.event.listen('ro-tool-context',()=>update().catch(error=>root.replaceChildren(element('p',{text:error.message??String(error)}))));
    // Re-read after subscribing so replacing a report while this window is
    // loading cannot strand the old report in the renderer.
    await update();break;
   }
   case 'project_image':{
    let generation=0;
    const update=async()=>{
      const serial=++generation;
      try{
        const report=(await host.toolWindow.context()).projectImage;
        if(!report)throw Error(t('native.diagnosticUnavailable'));
        const url=report.customCover?coverDataUrl(report.customCover.base64,report.customCover.mime):coverDataUrl(await renderProjectImage(report,locale));if(!url)throw Error(t("workspace.coverInvalid"));
        if(serial!==generation)return;
        const preview=element('img',{class:'project-image-preview',src:url,alt:String(report.title??'')});
        root.replaceChildren(preview);
      }catch(error){if(serial===generation)root.replaceChildren(element('p',{text:error.message??String(error)}));}
    };
    await tauri.event.listen('ro-tool-context',()=>void update());
    await update();break;
   }
   case 'batch':openBatchMigration({...common,adapter:host.batch,player:context.player});break;
   default:throw Error('Unknown tool');
  }
 }catch(error){root.replaceChildren(element('p',{text:error.message??String(error)}));}
 await afterFirstPaint();await host.toolWindow.ready(windowBackground(),locale).catch(()=>{});
}else root.textContent=t('tool.corePending');
