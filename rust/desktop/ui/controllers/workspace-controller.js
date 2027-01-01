import {writeJsonPreference} from '../state/ui-preferences.js';
import {clearProjectSelection} from '../state/project-scope.js';
import {selectedTargetConditions} from '../state/target-conditions.js';
import {projectCoverForPreview} from '../presentation/project-cover.js';
import {openContextMenu} from '../presentation/context-menu.js';
// Top-level workspace layout, menus, rendering, input dispatch and lifecycle.
import {captureEquipmentScroll,restoreEquipmentScroll} from '../presentation/panel-scroll.js';
import {openPreferences} from '../views/preferences.js';
import {openUpdater} from '../views/updater.js';
import {snapshotMatches,projectTabName} from '../state/native-project.js';
import {locales} from '../presentation/strings.js';
import {writeLocale} from '../presentation/locale-preference.js';
import {applyEdit,current,redo,undo} from '../state/workspace.js';
import {COLUMN_IDS,defaultLayout,moveTab,resizeDivider,tabColumn} from '../state/layout.js';
import {appearanceControls} from '../views/appearance.js';
import {bindToolbarMenus} from '../state/toolbar-menus.js';
import {TAB_ICONS,addWorkspaceIcon} from '../presentation/workspace-icons.js';
import {visualProjection} from '../state/projection-view.js';
import {LAYOUT_KEY} from './workspace-state.js';
import {affectedDraftTabs,affectedColumns} from '../state/workspace-refresh.js';

export function createWorkspaceController({state,ui,controllers}){
  const persistLayout=()=>writeJsonPreference(LAYOUT_KEY,{version:1,...state.settings.layout});
  const resultTabs=new Set(['current_effect','set_effect','total_effect','damage','defense']);
  const scrollByTab=new Map();
  let draggedTab=null,renderedProjects=[];
  function commit(edit,rerender=false) {
    const project=current(state.workspace),before=project.draft;
    if(applyEdit(project,edit)) {
      state.host.message='';
      refreshProject(rerender?before:null);
    }
  }
  function historyEdit(edit){
    const project=current(state.workspace),before=project.draft;
    if(edit(project)){state.host.message='';refreshProject(before);}
  }
  function toolsMenu(){
    const menu=ui.element('details',{class:'tools-menu'}),open=callback=>{menu.open=false;callback();};
    menu.inert=state.host.busy;
    const entries=[
      ['log.title',controllers.tools.openLog],
      ['skills.title',controllers.tools.openFormulaEditor],
      ['replay.title',controllers.tools.openReplayWindow],
      ['itemLookup.title',()=>state.host.client?.itemReference?.open().catch(error=>{state.host.message=String(error.message??error);renderStatus();})],
      ...['enchant','lapine','reform','rune'].map(kind=>['q.'+kind,()=>controllers.tools.showQueryWindow(kind)]),
      ['pet.title',()=>{if(state.host.status?.catalogReady)controllers.tools.openStandalone('pet');}],
      ['refine.title',()=>{if(state.host.status?.catalogReady)controllers.tools.openStandalone('refinement');}],
      ['tool.compare',()=>controllers.tools.openTool('tool.compare')],
      ['tool.rotation',()=>controllers.tools.openTool('tool.rotation')],
      ['batch.title',()=>{if(state.host.status?.catalogReady)controllers.tools.openStandalone('batch');}]
    ];
    menu.append(ui.element('summary',{text:ui.t('toolsMenu')}),ui.element('div',{class:'tools-menu-list'},entries.map(([key,callback])=>ui.button(ui.t(key),()=>open(callback)))));
    return menu;
  }
  function menu(label,entries){
    const node=ui.element('details',{class:'tools-menu'});
    node.append(ui.element('summary',{text:label}),ui.element('div',{class:'tools-menu-list'},entries.map(([text,action,disabled])=>ui.button(text,()=>{node.open=false;action();},disabled))));

    return node;
  }
  function renderToolbar(){
    const p=current(state.workspace);
    ui.$('toolbar').replaceChildren(menu(ui.t('workspace.file'),[
      [ui.t('open')+'  Ctrl+O',controllers.project.openNativeProject,!state.host.status||state.host.busy],
      [ui.t('workspace.importRrf'),controllers.project.importNativeReplay,!state.host.status?.catalogReady||!state.host.client?.importRrf||state.host.busy],
      [ui.t('workspace.rrfReviewMenu'),controllers.project.showReplayReview,!p.nativeMetadata?.rrfReviewPending||state.host.busy],
      [ui.t('save')+'  Ctrl+S',()=>controllers.project.saveNativeProject(),!state.host.status||state.host.busy],
      [ui.t('workspace.saveAs')+'  Ctrl+Shift+S',()=>controllers.project.saveNativeProject(true),!state.host.status||state.host.busy],
      [ui.t('workspace.savePng'),()=>controllers.project.saveNativeProject(true,'png'),!state.host.status||state.host.busy],
      [ui.t('workspace.exportRoc'),()=>controllers.project.nativeOperation(async()=>{const project=current(state.workspace),result=await state.host.client.exportRoc(project.nativeId??null,structuredClone(project.draft));if(result!==null){state.host.message=ui.t(result.hasUnexportableFormula?'workspace.rocFormulaWarning':result.issues?.some(i=>i.code==='roc_native_unrepresented')?'workspace.rocPartialWarning':'workspace.rocExported');state.host.issues=result.issues??[];state.host.issueProject=project.id;}}),!state.host.status?.catalogReady||!state.host.client?.exportRoc||state.host.busy],
      [ui.t('native.diagnose'),controllers.project.diagnoseNativeProject,!state.host.status?.legacyCatalogReady||state.host.busy]
    ]),toolsMenu(),menu(ui.t('workspace.settings'),[[ui.t('workspace.preferences'),()=>state.host.client?.toolWindow?controllers.tools.openStandalone('preferences'):openPreferences({el:ui.element,t:ui.t,button:ui.button,adapter:state.host.client.database}),!state.host.client?.database?.preferences],[ui.t('editSkin'),()=>appearanceControls(ui.element,ui.t,ui.button,renderToolbar)[2].click()],[ui.t('language'),openLanguage],[ui.t('native.catalog'),controllers.project.selectCatalog,!state.host.client||state.host.busy],[ui.t('resetLayout'),()=>{state.settings.layout=defaultLayout();persistLayout();resize();renderPanels();}]]),
    menu(ui.t('workspace.update'),[[ui.t('workspace.updateCheck'),()=>openUpdater({element:ui.element,t:ui.t,button:ui.button,adapter:state.host.client.updater}),!state.host.client?.updater||state.host.busy]]),ui.button(ui.t('workspace.about'),controllers.project.openAbout,!state.host.client?.about),
    addWorkspaceIcon(ui.element('button',{id:'calculation-trace-button',type:'button',text:ui.t('workspace.damageHistory'),onclick:controllers.tools.openTraceWindow,disabled:!controllers.projection.activeProjection(p)?.data?.calculation?.damage}),'total'),menu(ui.t('workspace.debug'),[[ui.t('native.diagnose'),controllers.project.diagnoseNativeProject,!state.host.status?.legacyCatalogReady||state.host.busy]]),
    ui.element('div',{class:'toolbar-end'},[
      ...appearanceControls(ui.element,ui.t,ui.button,renderToolbar).slice(0,2),
      ui.button('↶ '+ui.t('undo')+' '+p.past.length,()=>historyEdit(undo),!p.past.length||state.host.busy),
      ui.button('↷ '+ui.t('redo')+' '+p.future.length,()=>historyEdit(redo),!p.future.length||state.host.busy)
    ]));
  }
  function openLanguage(){
    const box=ui.element('dialog',{class:'skin-editor compact-settings-dialog','aria-label':ui.t('language')});
    const title=ui.title('language'),select=languageControl(),close=ui.button(ui.t('tool.close'),()=>box.close());
    select.addEventListener('change',()=>{title.textContent=ui.t('language');box.setAttribute('aria-label',ui.t('language'));select.setAttribute('aria-label',ui.t('language'));close.textContent=ui.t('tool.close');});
    box.append(title,select,ui.element('div',{class:'skin-actions'},[close]));
    box.addEventListener('close',()=>box.remove(),{once:true});document.body.append(box);box.showModal();
  }
  function languageControl(){
    const select=ui.element('select',{'aria-label':ui.t('language'),onchange:e=>{state.settings.locale=writeLocale(e.target.value);state.catalog.displayNames.clear();controllers.project.syncNativeTitle();renderAll();}},Object.entries(locales).map(([id,spec])=>ui.element('option',{value:id,text:spec.name})));
    select.value=state.settings.locale;return select;
  }
  function resetTabLayout(){state.settings.layout=defaultLayout();persistLayout();resize();renderPanels();}
  function selectProject(p){const changed=p.id!==state.workspace.active;state.workspace.active=p.id;state.host.message='';clearProjectSelection(state);if(changed)renderAll();else refreshProject(null,{tabs:['equipment','search','function']});}
  async function previewProject(p){
    if(state.host.busy||!state.host.client?.toolWindow||!state.workspace.projects.includes(p))return;
    selectProject(p);
    const workspace={active:p.id,projects:[{id:p.id,name:p.name,nativeId:p.nativeId??null,draft:structuredClone(p.draft)}]};
    try{const cover=await projectCoverForPreview(p,state.host.client);if(!state.workspace.projects.includes(p)||state.workspace.active!==p.id)return;await state.host.client.toolWindow.open('project_image',workspace,null,false,cover);}catch(error){state.host.message=error.message??String(error);renderStatus();}
  }
  function renderProjects(){
    const root=ui.$('projects'),items=root.querySelector('.project-items');
    const signature=JSON.stringify([state.settings.locale,state.workspace.projects.map(p=>p.id)]);
    const label=p=>ui.t('projectLabel',{name:projectTabName(p)})+(p.nativeDraft&&!snapshotMatches(p)?' *':'');
    const closeLabel=p=>ui.t('closeProjectLabel',{name:projectTabName(p)});
    const blockClose=state.workspace.projects.length<=1||state.host.busy;
    if(items&&root.dataset.projectStructure===signature&&renderedProjects.every((project,i)=>project===state.workspace.projects[i])){
      for(const [i,p] of state.workspace.projects.entries()){
        const row=items.children[i],name=row.children[0],close=row.children[1];
        row.classList.toggle('active',p.id===state.workspace.active);
        const text=label(p);if(name.textContent!==text)name.textContent=text;
        close.setAttribute('aria-label',closeLabel(p));close.disabled=blockClose;
      }
      for(const button of root.querySelectorAll('[data-project-busy]'))button.disabled=state.host.busy;
      return;
    }
    const scroll=items?.scrollLeft??0;
    root.dataset.projectStructure=signature;
    renderedProjects=[...state.workspace.projects];
    root.replaceChildren(ui.element('strong',{text:ui.t('workspace.projects')}),ui.element('div',{class:'project-items'},state.workspace.projects.map(p=>ui.element('div',{class:'project'+(p.id===state.workspace.active?' active':''),oncontextmenu:e=>openContextMenu(e,[{label:ui.t('context.previewProject'),disabled:state.host.busy||!state.host.client?.toolWindow,action:()=>previewProject(p)}])},[
      ui.button(label(p),()=>selectProject(p)),
      ui.element('button',{type:'button',class:'close',text:'×','aria-label':closeLabel(p),disabled:blockClose,onclick:e=>controllers.project.closeCurrentProject(p,e.currentTarget.closest('.project'))})
    ]))),ui.element('button',{type:'button',text:'＋','data-project-busy':'',disabled:state.host.busy,onclick:controllers.project.newNativeProject}),ui.element('button',{type:'button',text:ui.t('workspace.copy'),'data-project-busy':'',disabled:state.host.busy,onclick:controllers.project.duplicateCurrent}),ui.button(ui.t('resetLayout'),resetTabLayout));
    root.querySelector('.project-items').scrollLeft=scroll;
  }
  function moveAndRender(id,column,before=null){
    const selected=tabColumn(state.settings.layout,id);
    if(!moveTab(state.settings.layout,id,column,before))return;
    persistLayout();
    renderPanel(selected);
    if(column!==selected)renderPanel(column);
    ui.$(column).querySelector('[data-tab-id="'+id+'"]')?.focus();
  }
  function targetConditionCount(project){
    const order=controllers.projection.activeProjection?.(project)?.data?.buffOrder??state.projection.buffOrder?.get(project.id);
    return selectedTargetConditions(project.draft,order?.targetConditions).length;
  }
  function tabButton(id,column,key){
    const node=ui.element('button',{type:'button',role:'tab',draggable:'true','data-tab-id':id,
      id:'tab-'+id,'aria-controls':'panel-'+id,'aria-selected':String(id===key),text:ui.t(id)+(id==='buff'?' ('+(((current(state.workspace).draft.selectedBuffs?.length??0)+(current(state.workspace).draft.dynamicSkills?.length??0)+targetConditionCount(current(state.workspace))))+')':id==='triggers'?' ('+(current(state.workspace).draft.attackSelections?.length??0)+')':''),
      'aria-description':ui.t('moveTabHint'),'aria-keyshortcuts':'Control+Shift+ArrowLeft Control+Shift+ArrowRight Control+Shift+ArrowUp Control+Shift+ArrowDown',onclick:()=>{state.settings.layout.active[column]=id;persistLayout();renderPanel(column);ui.$(column).querySelector('[data-tab-id="'+id+'"]')?.focus();}});
    const label=ui.element('span',{'data-tab-label':'1',text:node.textContent});
    node.replaceChildren(label);addWorkspaceIcon(node,TAB_ICONS[id]);
    node.addEventListener('contextmenu',event=>openContextMenu(event,[
      ...COLUMN_IDS.map(destination=>({label:ui.t('context.move.'+destination),disabled:destination===column,action:()=>moveAndRender(id,destination)})),
      {separator:true},{label:ui.t('resetLayout'),action:resetTabLayout}
    ]));
    node.addEventListener('dragstart',e=>{
      draggedTab=id;e.dataTransfer.effectAllowed='move';
      e.dataTransfer.setData('text/plain',id);
      node.classList.add('dragging');
    });
    node.addEventListener('dragend',()=>{draggedTab=null;clearDropHints();node.classList.remove('dragging');});
    // Keyboard users can move a focused tab to the preceding/following column,
    // or reorder in-place (Ctrl+Shift+Up/Down).
    node.addEventListener('keydown',e=>{
      if(!e.ctrlKey||!e.shiftKey||!e.key.startsWith('Arrow'))return;
      e.preventDefault();
      const i=COLUMN_IDS.indexOf(column),ids=state.settings.layout.tabs[column],j=ids.indexOf(id);
      if(e.key==='ArrowLeft'&&i>0)moveAndRender(id,COLUMN_IDS[i-1]);
      else if(e.key==='ArrowRight'&&i<COLUMN_IDS.length-1)moveAndRender(id,COLUMN_IDS[i+1]);
      else if(e.key==='ArrowUp'&&j>0)moveAndRender(id,column,ids[j-1]);
      else if(e.key==='ArrowDown'&&j<ids.length-1)moveAndRender(id,column,ids[j+2]??null);
    });
    return node;
  }
  function clearDropHints(){
    for(const el of document.querySelectorAll('.drop-before,.drop-after,.drop-target'))el.classList.remove('drop-before','drop-after','drop-target');
  }
  function dropPosition(event,column){
    const target=event.target.closest('[data-tab-id]');
    if(!target)return {before:null,target:null,after:false};
    const id=target.dataset.tabId;
    const rect=target.getBoundingClientRect();
    const after=event.clientX>rect.left+rect.width/2;
    const ids=state.settings.layout.tabs[column];
    return {before:after?ids[ids.indexOf(id)+1]??null:id,target,after};
  }
  function renderPanel(column,paint=true){
    const key=state.settings.layout.active[column];
    const oldBody=ui.$(column).querySelector('.panel-body');
    const equipmentAnchor=oldBody?.dataset.tab===key?captureEquipmentScroll(oldBody):null;
    const focused=document.activeElement,focusState=oldBody?.dataset.tab===key&&oldBody.contains(focused)&&focused.matches('input,select,textarea')?{
      id:focused.id,label:focused.getAttribute('aria-label'),type:focused.tagName,slot:focused.closest('[id^="equip-"]')?.id,
      index:[...oldBody.querySelectorAll('input,select,textarea')].indexOf(focused)
    }:null;
    if(oldBody?.dataset.tab)scrollByTab.set(oldBody.dataset.tab,oldBody.scrollTop);
    const content=key==='character'?controllers.projection.character():key==='equipment'?controllers.equipment.equipment():key==='search'?controllers.equipment.search():key==='buff'?controllers.projection.buffs():key==='triggers'?controllers.projection.triggerView():key==='function'?controllers.equipment.functionsView():resultTabs.has(key)?controllers.damage.results(key):key?[ui.title(key),ui.notice()]:[ui.element('div',{class:'empty',text:ui.t('emptyColumn')})];
    const bar=ui.element('div',{class:'tabs',role:'tablist','aria-label':ui.t('workspaceTabs')},state.settings.layout.tabs[column].map(id=>tabButton(id,column,key)));
    if(!key)bar.append(ui.element('span',{class:'empty-tab-hint',text:ui.t('dropTabHere')}));
    const oldCast=column==='left'?ui.$(column).querySelector('.native-cast'):null;
    const reuseCast=oldCast?.dataset.mode===state.settings.castMode&&oldCast?.dataset.locale===state.settings.locale;
    if(oldCast&&!reuseCast)for(const animation of oldCast.getAnimations?.({subtree:true})??[])animation.cancel();
    const body=ui.element('div',{class:'panel-body',role:'tabpanel','data-tab':key??'',id:key?'panel-'+key:'panel-empty-'+column,...(key?{'aria-labelledby':'tab-'+key}:{})},content);
    const oldRaw=column==='right'?ui.$(column).querySelector('.native-effects'):null,oldFilters=column==='right'?ui.$(column).querySelector('.native-result-filters'):null;
    const reuseRight=oldRaw?.dataset.locale===state.settings.locale&&oldFilters?.dataset.locale===state.settings.locale;
    if((reuseCast||reuseRight)&&oldBody){ui.$(column).querySelector('.tabs').replaceWith(bar);oldBody.replaceWith(body);}
    else ui.$(column).replaceChildren(...(column==='right'?[controllers.projection.rawView()]:[]),bar,body,...(column==='left'?[controllers.projection.castStatus()]:column==='right'?[controllers.projection.resultFilters()]:[]));
    body.scrollTop=scrollByTab.get(key)??0;
    if(focusState){
      const fields=[...body.querySelectorAll('input,select,textarea')],target=focusState.id?fields.find(node=>node.id===focusState.id):fields.find(node=>focusState.slot&&node.closest('[id^="equip-"]')?.id===focusState.slot&&node.getAttribute('aria-label')===focusState.label&&node.tagName===focusState.type)??fields[focusState.index];
      if(target&&!target.disabled&&target.tagName===focusState.type&&target.getAttribute('aria-label')===focusState.label)target.focus({preventScroll:true});
    }
    if(paint){controllers.projection.refreshSourceView();controllers.projection.paintCharacterProjection();}
    // Restore after dynamic notes and cast-status layout have been painted.
    // On real tab transitions keep the existing per-tab numeric behavior.
    restoreEquipmentScroll(body,equipmentAnchor);
  }
  function renderColumns(columns){
    for(const column of columns)renderPanel(column,false);
    if(columns.length){controllers.projection.refreshSourceView();controllers.projection.paintCharacterProjection();}
  }
  function renderTabs(tabs){const columns=affectedColumns(state.settings.layout,tabs);renderColumns(columns);return columns.length;}
  function renderPanels(){renderColumns(COLUMN_IDS);}
  function renderStatus(){
    const project=current(state.workspace);
    const n=Object.values(project.draft.equipment).filter(x=>x.itemId!==null).length;
    const live=controllers.projection.activeProjection(project),complete=live?.data?.complete;
    const diagnostic=live?.error||complete===false?ui.t('log.incomplete'):complete!==true&&project.nativeMetadata?.requiresReview?ui.t('log.reviewRequired'):'';
    ui.$('status').replaceChildren(ui.element('span',{text:ui.t('draftStatus',{count:n})}),ui.element('span',{'aria-live':'polite',text:state.host.message||ui.t(visualProjection(state.projection.character.get(project.id),controllers.projection.projectionKey(project))?.pending?'workspace.calculationUpdating':project.nativeMetadata?.playerConfigured===false?'native.blankSnapshot':state.host.status&&!state.host.status.catalogReady?'native.catalogPending':state.host.status?.catalogReady?'workspace.dataReady':'pending')}),...(diagnostic?[ui.button(diagnostic,controllers.tools.openLog,!state.host.client?.toolWindow)]:[]));controllers.tools.publishLog();

  }
  // A project transaction updates only mounted structural dependencies.
  // Numeric projections, buff selection and effect outputs update in place.
  function refreshProject(before=null,{tabs=[]}={}){
    const project=current(state.workspace),dirty=[...affectedDraftTabs(before,project.draft),...tabs];
    if(!renderTabs(dirty))controllers.projection.refreshSourceView();
    controllers.equipment.refreshEquipmentFields();controllers.equipment.refreshSearchScope();
    renderToolbar();renderProjects();renderStatus();controllers.equipment.updateNames();controllers.equipment.updateEnchantSlots();controllers.tools.updateLapineTargets();controllers.projection.updateCharacterProjection();
    refreshTabCounts();
  }
  function refreshTabCounts(){
    const project=current(state.workspace);
    for(const id of ['buff','triggers']){
      const label=document.getElementById('tab-'+id)?.querySelector('[data-tab-label]');
      if(!label)continue;
      const text=ui.t(id)+' ('+(id==='buff'?((project.draft.selectedBuffs?.length??0)+(project.draft.dynamicSkills?.length??0)+targetConditionCount(project)):project.draft.attackSelections?.length??0)+')';
      if(label.textContent!==text)label.textContent=text;
    }
  }
  function renderAll(){
    document.documentElement.lang=state.settings.locale;document.title=ui.t('title');
    ui.$('projects').setAttribute('aria-label',ui.t('projectsLabel'));
    document.querySelector('[data-divider="0"]').setAttribute('aria-label',ui.t('resizeLeft'));
    document.querySelector('[data-divider="1"]').setAttribute('aria-label',ui.t('resizeRight'));
    renderToolbar();renderProjects();renderPanels();renderStatus();controllers.equipment.updateNames();controllers.equipment.updateEnchantSlots();controllers.tools.updateLapineTargets();controllers.projection.updateCharacterProjection();
    if(state.comparison.sync)void controllers.damage.synchronizedDamage(current(state.workspace),controllers.projection.activeProjection());
  }
  function resize(){
    const widths=state.settings.layout.widths;
    ui.$('workspace').style.gridTemplateColumns=`minmax(290px,${widths[0]}fr) 7px minmax(300px,${widths[1]}fr) 7px minmax(300px,${widths[2]}fr)`;
    for(const splitter of document.querySelectorAll('.splitter')){
      const index=Number(splitter.dataset.divider);
      const actual=COLUMN_IDS.map(column=>ui.$(column).getBoundingClientRect().width);
      splitter.setAttribute('aria-valuenow',String(Math.round(actual.slice(0,index+1).reduce((a,b)=>a+b,0)/actual.reduce((a,b)=>a+b,0)*100)));
    }
  }
  function moveDivider(index,delta){
    const widths=COLUMN_IDS.map(column=>ui.$(column).getBoundingClientRect().width);
    const next=resizeDivider(widths,index,delta);
    if(next){state.settings.layout.widths=next;resize();}
  }
  function mount(){
  const toolbar=ui.$('toolbar');
  bindToolbarMenus(ui.$('toolbar'),document);
  for(const column of COLUMN_IDS){
    const pane=ui.$(column);
    pane.addEventListener('dragover',e=>{
      if(!draggedTab)return;
      e.preventDefault();e.dataTransfer.dropEffect='move';
      clearDropHints();const {target,after}=dropPosition(e,column);
      if(target)target.classList.add(after?'drop-after':'drop-before');
      else pane.classList.add('drop-target');
    });
    pane.addEventListener('dragleave',e=>{if(!pane.contains(e.relatedTarget))clearDropHints();});
    pane.addEventListener('drop',e=>{
      if(!draggedTab)return;
      e.preventDefault();
      const id=draggedTab;draggedTab=null;clearDropHints();
      moveAndRender(id,column,dropPosition(e,column).before);
    });
  }
  for(const splitter of document.querySelectorAll('.splitter')){
    const index=Number(splitter.dataset.divider);
    let previous=null;
    splitter.addEventListener('pointerdown',e=>{
      if(e.button!==0)return;
      previous=e.clientX;splitter.setPointerCapture(e.pointerId);
    });
    splitter.addEventListener('pointermove',e=>{if(previous!==null){moveDivider(index,e.clientX-previous);previous=e.clientX;}});
    for(const event of ['pointerup','pointercancel','lostpointercapture'])splitter.addEventListener(event,()=>{if(previous!==null){previous=null;persistLayout();}});
    splitter.addEventListener('keydown',e=>{if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();moveDivider(index,e.key==='ArrowLeft'?-16:16);persistLayout();}});
  }
  toolbar.addEventListener('pointermove',()=>{toolbar.dataset.pointerActive='true';});
  toolbar.addEventListener('pointerleave',()=>{delete toolbar.dataset.pointerActive;});
  window.addEventListener('blur',()=>{delete toolbar.dataset.pointerActive;});
  window.addEventListener('resize',resize);
  document.addEventListener('keydown',e=>{
    if(!(e.ctrlKey||e.metaKey)||e.altKey)return;
    if(e.key.toLowerCase()==='o'){e.preventDefault();if(!state.host.busy)controllers.project.openNativeProject();return;}
    if(e.key.toLowerCase()==='s'){e.preventDefault();if(!state.host.busy)controllers.project.saveNativeProject(e.shiftKey);return;}
    if(state.host.busy)return;
    if(/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName))return;
    if(e.key.toLowerCase()==='z'){e.preventDefault();historyEdit(e.shiftKey?redo:undo);}
  });
  renderAll();
  resize();
  }

  return {
   commit,
   mount,
   persistLayout,
   refreshProject,
   refreshTabCounts,
   renderTabs,
   renderAll,
   renderPanel,
   renderPanels,
   renderStatus,
   renderToolbar
  };
}
