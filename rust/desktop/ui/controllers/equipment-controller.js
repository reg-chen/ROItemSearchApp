import {clearEffectPreview} from '../state/project-scope.js';
import {confirmMessage} from '../presentation/confirmation.js';
// Equipment editor, search scope, preset names and function-note editor.
import {updateEquipmentSearchScope} from '../presentation/panel-scroll.js';
import {clearMonster} from '../state/damage-inputs.js';
import {openPresetManager,presetNameInput,saveNamedPreset} from '../views/preset-manager.js';
import {createFunctionEditorSession,functionEditorView} from '../views/function-editor.js';
import {occupiedSlot,offhandOccupied,hideOffhand} from '../state/native-project.js';
import {effectiveEnhancementView} from '../views/native-project.js';
import {clearSearch,matchingContext,resetAppliedSearch,searchKindForSlot,searchSession} from '../state/catalog-search.js';
import {workspaceSearchView} from '../views/workspace-search.js';
import {partNavigation} from '../views/part-navigation.js';
import {catalog} from '../presentation/catalog.js';
import {current,emptyEquipment,replaceEquipmentAttachment,clearEquipmentBody} from '../state/workspace.js';
import {tabColumn} from '../state/layout.js';

export function createEquipmentController({state,ui,controllers}){
  function rememberPresetName(key,name,legacyName){state.catalog.presetNames.set(key,name);if(legacyName===name)state.catalog.legacyPresetOrigins.set(key,legacyName);else state.catalog.legacyPresetOrigins.delete(key);}
  function forgetPresetName(key){state.catalog.presetNames.delete(key);state.catalog.legacyPresetOrigins.delete(key);}
  function itemName(id,placeholder=ui.t('empty')){return id?state.catalog.displayNames.label('item',id):placeholder;}
  function updateNames(){
    if(!state.host.status?.catalogReady)return;
    const d=current(state.workspace).draft,ids=new Set();
    for(const p of Object.values(d.equipment??{})){if(p.itemId)ids.add(String(p.itemId));for(const id of [...(p.cards??[]),...(p.enchants??[])])if(id)ids.add(String(id));}
    for(const row of d.slotEnchants??[])if(row.itemId)ids.add(String(row.itemId));
    for(const p of [d.rune,d.pet])if(p?.itemId)ids.add(String(p.itemId));
    const names=state.catalog.displayNames,epoch=names.epoch;
    if(d.targetId&&!names.has('monster',d.targetId)){const id=String(d.targetId);names.lookup('monster',id).then(()=>{if(epoch!==names.epoch)return;for(const node of document.querySelectorAll('[data-target-name]'))if(node.dataset.targetName===id){node.textContent=names.label('monster',id)+(node.dataset.targetCategories??'');node.title=node.textContent;}}).catch(()=>{});}
    const missing=[...ids].filter(id=>!names.has('item',id));if(!missing.length)return;
    names.lookupMany('item',missing).then(()=>{if(epoch!==names.epoch)return;for(const node of document.querySelectorAll('[data-item-name]')){const id=node.dataset.itemName;if(names.has('item',id)){node.textContent=names.label('item',id);node.title=names.label('item',id,{includeId:true});}}}).catch(()=>{});
  }
  function focusSearch(slot,kind=searchKindForSlot(slot),socket=null,slotOnly=false){
    state.selection.slot=slot;state.selection.socket=socket;state.selection.preview=null;state.selection.effectFocus=null;clearEffectPreview(state);const project=current(state.workspace),session=searchSession(state.sessions.search,project);session.kind=kind;session.sharedHost=kind==='equipment'&&!project.draft.equipment[slot]?.itemId?occupiedSlot(project,slot,state.catalog.enhancements):null;session.socket=socket??0;session.slotOnly=slotOnly;session.query='';session.selectedKind=null;session.selectedId=kind==='equipment'?(project.draft.equipment[slot]?.itemId??session.sharedHost?.hostId):kind==='rune'?project.draft.rune?.itemId:kind==='pet'?project.draft.pet?.itemId:kind==='monster'?project.draft.targetId:socket!==null?(project.draft.equipment[slot]?.cards?.[socket]??project.draft.equipment[slot]?.enchants?.[socket]??project.draft.slotEnchants?.find(r=>r.slot===slot&&r.socket===socket)?.itemId):null;session.preferredId=session.selectedId;clearSearch(session);
    const column=tabColumn(state.settings.layout,'search');state.settings.layout.active[column]='search';controllers.workspace.persistLayout();
    // Keep both the equipment form and already-mounted search controls intact.
    // A new search scope invalidates result revision, not the panel lifecycle.
    updateEquipmentSearchScope(document.getElementById('panel-equipment'),state.selection.slot,state.selection.socket);
    const searchInput=ui.$(column).querySelector('#panel-search input[type=search]');
    const ready=!!state.host.status?.catalogReady,active=slot!==null&&!(slot===3&&offhandOccupied(project,state.catalog.enhancements));
    if(!searchInput?.refreshSearchScope?.({project,session,slot,ready,active}))controllers.workspace.renderPanel(column);
    const functionColumn=tabColumn(state.settings.layout,'function');
    if(functionColumn!==column&&state.settings.layout.active[functionColumn]==='function')controllers.workspace.renderPanel(functionColumn);
    ui.$(column).querySelector('input[type=search]')?.focus({preventScroll:true});
  }
  function bodyClearButton(slot,physicalSlot=slot){
    return ui.element('button',{type:'button',text:ui.t('clear'),title:ui.t('workspace.clearEquipmentTip'),onclick:event=>controllers.workspace.commit(d=>clearEquipmentBody(d,slot,!!event.ctrlKey,physicalSlot),true)});
  }
  function clearSearchField(event){if(state.selection.slot===null)return;const session=searchSession(state.sessions.search,current(state.workspace));controllers.workspace.commit(d=>{if(session.kind==='equipment'){const host=session.sharedHost;if(host&&d.equipment[host.hostSlot]?.itemId===host.hostId)clearEquipmentBody(d,state.selection.slot,!!event?.ctrlKey,host.hostSlot);else if(!host)clearEquipmentBody(d,state.selection.slot,!!event?.ctrlKey);}else if(['card','enchant','attachment'].includes(session.kind)){const socket=state.selection.socket??0;if(d.equipment[state.selection.slot])replaceEquipmentAttachment(d,state.selection.slot,socket,'cards',null);d.slotEnchants=(d.slotEnchants??[]).filter(r=>r.slot!==state.selection.slot||r.socket!==socket);}else if(session.kind==='rune')d.rune=null;else if(session.kind==='pet')d.pet=null;else if(session.kind==='monster')clearMonster(d);},true);}
  function refreshEquipmentFields(){
   const draft=current(state.workspace).draft;
   for(const key of ['refine','grade']){
     for(const node of document.querySelectorAll('[data-'+key+'-slot]')){
       const slot=Number(node.getAttribute('data-'+key+'-slot')),value=draft.equipment[slot]?.[key];
       if(value!=null&&document.activeElement!==node&&node.value!==String(value))node.value=String(value);
     }
   }
   for(const node of document.querySelectorAll('[data-enhancement-slot]'))node.refreshEnhancement?.();
  }
  function updateEnchantSlots(){
   if(!state.host.status?.catalogReady||!state.host.client?.enchantSlots)return;
   const cache=state.catalog.enchantSlots,project=current(state.workspace),ids=cache.missing(Object.values(project.draft.equipment??{}).map(p=>p.itemId).filter(Boolean));
   if(!ids.length)return;
   const generation=cache.generation;
   cache.readMany(ids,async batch=>{const rows=await state.host.client.enchantSlots(batch);return new Map(batch.map(id=>[id,rows[id]??[]]));},{batchSize:64}).then(rows=>{
     if(rows&&generation===cache.generation)controllers.workspace.renderTabs(['equipment']);
   }).catch(()=>{});
  }
  function equipment(){
    const project=current(state.workspace),d=project.draft;
    const patch=(slot,update,rerender=false)=>controllers.workspace.commit(x=>{x.equipment[slot]??=emptyEquipment();update(x.equipment[slot]);},rerender);
    const savePreset=(slot,piece,name)=>controllers.project.nativeOperation(async()=>{const scope=project.id+':'+slot;const ok=await saveNamedPreset(name,(key,replace,legacyName)=>state.host.client.equipment.save(slot,structuredClone(piece),{jobId:d.jobId,baseLevel:d.baseLevel,placementMode:d.force?'forced':'strict'},key,replace,legacyName),ui.t,message=>confirmMessage(ui.t,message),state.catalog.legacyPresetOrigins.get(scope)??null);if(ok){forgetPresetName(scope);state.host.message=ui.t('native.saved');}},{tabs:['equipment']});
    const slots=catalog.slots.filter(({id})=>id!==3||!hideOffhand(project,state.catalog.enhancements));
    const nav=partNavigation({element:ui.element,t:ui.t,slots});
    const result=[ui.element('div',{class:'native-inline equipment-top'},[ui.element('strong',{text:ui.t('workspace.equipmentCard')}),nav])];
    const nameBox=(label,id,slot,kind=searchKindForSlot(slot),socket=null,slotOnly=false)=>ui.element('button',{type:'button',class:'name-field'+(state.selection.slot===slot&&state.selection.socket===socket?' active':'')+(!id?' empty-field':''),text:itemName(id,label),title:id?state.catalog.displayNames.label('item',id,{includeId:true}):label,'data-search-slot':slot,'data-search-socket':socket??'',...(id?{'data-item-name':String(id)}:{}),onclick:()=>focusSearch(slot,kind,socket,slotOnly)});
    for(const {id,group} of slots){
      const supportsPreset=['equipment','shadow','costume'].includes(group),piece=d.equipment[id]??emptyEquipment(),occupied=occupiedSlot(project,id,state.catalog.enhancements);
      const section=ui.element('section',{class:'equipment-row',id:'equip-'+id,...(occupied?{'data-occupied-host':occupied.hostSlot}:{})},[ui.element('div',{class:'equipment-row-title'},[ui.element('strong',{text:ui.t('slot.'+id)}),...(occupied?[ui.element('small',{text:ui.t('native.occupiedBadge',{slot:ui.t('slot.'+occupied.hostSlot),id:occupied.hostId})})]:[])])]);
      if(id===3&&offhandOccupied(project,state.catalog.enhancements))section.append(ui.element('p',{class:'notice',text:ui.t('workspace.offhandOccupied')}));
      if(occupied&&!piece.itemId){
        // Both visible rows represent one physical item. The secondary row owns
        // its own independent slot enchants, never another equipment occurrence.
        const host=d.equipment[occupied.hostSlot];
        const refine=ui.element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:host.refine,'data-refine-slot':occupied.hostSlot,'aria-label':ui.t('refine'),onchange:e=>{if(e.target.validity.valid)patch(occupied.hostSlot,x=>x.refine=Number(e.target.value));}});
        const grade=ui.element('select',{class:'short-grade','data-grade-slot':occupied.hostSlot,'aria-label':ui.t('grade'),onchange:e=>patch(occupied.hostSlot,x=>x.grade=Number(e.target.value))},['N','D','C','B','A'].map((name,i)=>ui.element('option',{value:i,text:name})));grade.value=String(host.grade);
        section.append(ui.element('div',{class:'native-inline'},[
          nameBox(ui.t('workspace.equipmentName'),host.itemId,id),
          bodyClearButton(id,occupied.hostSlot),refine,grade
        ]));
        for(let i=0;i<4;i++){
          const independent=id>=41&&id<=43,physical=independent?id:occupied.hostSlot;
          const selected=independent?d.slotEnchants?.find(row=>row.slot===id&&row.socket===i)?.itemId:host.cards[i]??host.enchants[i];
          section.append(ui.element('div',{class:'native-inline'},[
            nameBox(ui.t('workspace.cardName',{index:i+1}),selected,physical,independent?'enchant':'attachment',i,independent),
            ...(!independent&&state.catalog.enchantSlots.get(host.itemId)?.includes(i)?[ui.button(ui.t('enchant'),()=>controllers.tools.openSlotEnchant(physical,i),!!host.cards[i])]:[]),
            ui.button(ui.t('clear'),()=>controllers.workspace.commit(x=>{if(!independent)replaceEquipmentAttachment(x,physical,i,'cards',null);else x.slotEnchants=(x.slotEnchants??[]).filter(row=>row.slot!==id||row.socket!==i);},true))
          ]));
        }
        const note=equipmentNoteField(id,piece);
        section.append(ui.element('div',{class:'native-inline'},[note,...(piece.itemId&&state.catalog.lapineTargets.get(piece.itemId)===true?[ui.element('button',{type:'button',text:ui.t('enchant'),'aria-label':ui.t('q.lapine'),title:ui.t('q.lapine'),onclick:()=>controllers.tools.openSlotLapine(id)})]:[]),ui.button(ui.t('clear'),()=>patch(id,x=>x.note='',true))]));
        result.push(section);continue;
      }
      if(supportsPreset){
        const key=project.id+':'+id,preset=presetNameInput({element:ui.element,t:ui.t,value:state.catalog.presetNames.get(key)??'',onChanged:name=>state.catalog.presetNames.set(key,name)});
        section.append(ui.element('div',{class:'native-inline preset-strip'},[preset,ui.button(ui.t('save'),()=>savePreset(id,piece,preset.value),!piece.itemId||!state.host.status?.equipmentReady),ui.button(ui.t('workspace.loadEquipment'),e=>controllers.tools.openPreset(id,e.currentTarget),!state.host.status?.equipmentReady||!state.host.client?.presets)]));
        const refine=ui.element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:piece.refine,'data-refine-slot':id,'aria-label':ui.t('refine'),onchange:e=>{if(e.target.validity.valid)patch(id,x=>x.refine=Number(e.target.value));}});
        const grade=ui.element('select',{class:'short-grade','data-grade-slot':id,'aria-label':ui.t('grade'),onchange:e=>patch(id,x=>x.grade=Number(e.target.value))},['N','D','C','B','A'].map((name,i)=>ui.element('option',{value:i,text:name})));grade.value=String(piece.grade);
        section.append(ui.element('div',{class:'native-inline equipment-main'},[nameBox(ui.t('workspace.equipmentName'),piece.itemId,id),bodyClearButton(id),refine,grade]));
        for(let i=0;i<4;i++){
          const independentId=d.slotEnchants?.find(r=>r.slot===id&&r.socket===i)?.itemId,selected=piece.cards[i]??piece.enchants[i]??independentId;
          section.append(ui.element('div',{class:'native-inline'},[nameBox(ui.t('workspace.cardName',{index:i+1}),selected,id,independentId?'enchant':'attachment',i,!!independentId),...(piece.itemId&&state.catalog.enchantSlots.get(piece.itemId)?.includes(i)?[ui.button(ui.t('enchant'),()=>controllers.tools.openSlotEnchant(id,i),!!piece.cards[i])]:[]),ui.button(ui.t('clear'),()=>controllers.workspace.commit(x=>{replaceEquipmentAttachment(x,id,i,'cards',null);x.slotEnchants=(x.slotEnchants??[]).filter(r=>r.slot!==id||r.socket!==i);},true))]));
        }
        const note=equipmentNoteField(id,piece);
        section.append(ui.element('div',{class:'native-inline'},[note,...(piece.itemId&&state.catalog.lapineTargets.get(piece.itemId)===true?[ui.element('button',{type:'button',text:ui.t('enchant'),'aria-label':ui.t('q.lapine'),title:ui.t('q.lapine'),onclick:()=>controllers.tools.openSlotLapine(id)})]:[]),ui.button(ui.t('clear'),()=>patch(id,x=>x.note='',true))]));
        section.append(...effectiveEnhancementView(project,id,{element:ui.element,t:ui.t,preview:state.host.status?.equipmentReady?(p,slot)=>state.catalog.enhancements.get(p,slot,request=>state.host.client.equipment.preview(request),value=>{
          if(current(state.workspace)===p){
            const rendered=[...document.querySelectorAll('[data-occupied-host="'+slot+'"]')].map(node=>Number(node.id.slice(6))).sort((a,b)=>a-b);
            const next=[...value.occupiedSlots].sort((a,b)=>a-b);
            const offhandChanged=slot===4&&(!!document.getElementById('equip-3')===hideOffhand(project,state.catalog.enhancements));
            if(offhandChanged||JSON.stringify(rendered)!==JSON.stringify(next)){const col=tabColumn(state.settings.layout,'equipment');if(state.settings.layout.active[col]==='equipment')controllers.workspace.renderPanel(col);}
          }
        }):null}));
      }else if(['rune','pet','skill'].includes(group)){
        const value=group==='skill'?(d.skills??[]):d[group];
        const key=project.id+':'+id,preset=presetNameInput({element:ui.element,t:ui.t,value:state.catalog.presetNames.get(key)??'',onChanged:name=>state.catalog.presetNames.set(key,name)});
        const ready=!!state.host.status?.equipmentReady&&!!state.host.client?.categoryPreset;
        section.append(ui.element('div',{class:'native-inline preset-strip category-preset'},[
          preset,ui.button(ui.t('save'),()=>controllers.project.nativeOperation(async()=>{
            const payload={kind:group,value:structuredClone(group==='skill'?project.draft.skills??[]:project.draft[group])};
            if(await saveNamedPreset(preset.value,(name,replace,legacyName)=>state.host.client.categoryPreset.save(payload,name,replace,legacyName),ui.t,message=>confirmMessage(ui.t,message),state.catalog.legacyPresetOrigins.get(key)??null)){forgetPresetName(key);state.host.message=ui.t('native.saved');}
          },{tabs:['equipment']}),!ready||!(group==='skill'?value.length:value?.itemId)),
          ui.button(ui.t('workspace.loadEquipment'),e=>{
            const field=group==='skill'?'skills':group,baseline=JSON.stringify(project.draft[field]??null);
            openPresetManager({element:ui.element,t:ui.t,button:ui.button,slot:id,anchor:e.currentTarget,adapter:state.host.client.presets,
              isCurrent:()=>current(state.workspace)===project&&JSON.stringify(project.draft[field]??null)===baseline,
              hasData:()=>group==='skill'?(project.draft.skills??[]).length>0:!!project.draft[group]?.itemId,
              load:name=>state.host.client.categoryPreset.open(group,name),
              replace:result=>{if(result.preset?.kind!==group)throw Error(ui.t('preset.invalid'));controllers.workspace.commit(x=>{x[field]=structuredClone(result.preset.value);},false);},
              onLoaded:(name,result)=>{rememberPresetName(key,name,result.legacyName);state.host.message=ui.t('native.opened');controllers.workspace.refreshProject(null,{tabs:['equipment','search','function']});}
            });
          },!ready||!state.host.client?.presets)
        ]));
        if(group==='skill'){section.append(ui.button(ui.t('workspace.skillTable'),controllers.tools.skillTreeDialog,!d.jobId||!state.host.status?.catalogReady));}
        else{
          const options=group==='rune'?Array.from({length:(state.catalog.runeRows.find(r=>r.itemId===value?.itemId)?.maxGroups??6)+1},(_,i)=>String(i)):
            Array.from({length:5},(_,i)=>ui.t('workspace.intimacy.'+i));
          const select=ui.element('select',{class:group==='rune'?'short-grade':'pet-intimacy','aria-label':ui.t('workspace.'+(group==='rune'?'groups':'intimacy')),title:ui.t('workspace.'+(group==='rune'?'groups':'intimacy')),disabled:!value,onchange:e=>controllers.workspace.commit(x=>x[group][group==='rune'?'groups':'intimacy']=Number(e.target.value),true)},options.map((name,i)=>ui.element('option',{value:i,text:name})));
          select.value=String(value?.[group==='rune'?'groups':'intimacy']??(group==='pet'?4:0));
          const refine=ui.element('input',{class:'short-number',type:'number',min:0,max:20,step:1,value:value?.refine??0,disabled:!value,'aria-label':ui.t('refine'),title:ui.t('refine'),onchange:e=>{if(e.target.validity.valid)controllers.workspace.commit(x=>x.rune.refine=Number(e.target.value));}});
          section.append(ui.element('div',{class:'native-inline category-field'},[
            nameBox(ui.t('workspace.'+group+'Name'),value?.itemId,id,group),
            ui.button(ui.t('clear'),()=>controllers.workspace.commit(x=>x[group]=null,true)),...(group==='rune'?[refine]:[]),select
          ]));
        }
      }
      if(occupied) section.append(ui.element('p',{class:'notice',text:ui.t('native.occupiedConflict',{slot:ui.t('slot.'+occupied.hostSlot),id:occupied.hostId})}));
      result.push(section);
    }
    return result;
  }
  function refreshSearchScope(){
   const project=current(state.workspace),session=state.sessions.search.get(project.id),slot=state.selection.slot;
   if(!session?.request||matchingContext(project,slot,session,session.request))return;
   clearSearch(session);
   const col=tabColumn(state.settings.layout,'search');
   if(state.settings.layout.active[col]==='search')controllers.workspace.renderPanel(col);
  }
  function finishEquipmentApply(project,request,row){
   state.selection.effectFocus={projectId:project.id,slot:request.slot,socket:request.socket??null,id:row.id??row.itemId,kind:row.kind??request.kind};
   if(request.slot===4&&request.kind==='equipment'&&row.occupiesOffhand===true)forgetPresetName(project.id+':3');
   resetAppliedSearch(searchSession(state.sessions.search,project));state.selection.slot=null;state.selection.socket=null;state.selection.preview=null;clearEffectPreview(state);
  }
  function search(){
   const project=current(state.workspace),session=searchSession(state.sessions.search,project),slot=state.selection.slot;
   if(slot===null)session.sharedHost=null;
   else if(session.kind==='equipment')session.sharedHost=!project.draft.equipment[slot]?.itemId?occupiedSlot(project,slot,state.catalog.enhancements):null;
   if(session.request&&!matchingContext(project,slot,session,session.request))clearSearch(session);
   return workspaceSearchView({element:ui.element,t:ui.t,button:ui.button,project,slot:state.selection.slot,session,ready:!!state.host.status?.catalogReady,active:slot!==null&&!(slot===3&&offhandOccupied(project,state.catalog.enhancements)),
     invoke:request=>state.host.client.choices(request),loadSource:id=>state.host.client.itemSources([id]),loadMonster:id=>state.host.client.monsterSnapshot(id),database:state.host.client?.database,clearField:clearSearchField,
     onSelected:row=>{if(row){state.selection.preview=row;state.catalog.displayNames.remember(session.kind==='monster'?'monster':'item',row.id,row.name);controllers.projection.refreshSourceView();}else{state.selection.preview=null;clearEffectPreview(state);controllers.projection.paintEvaluatedEffects();}},
     onForce:v=>controllers.workspace.commit(d=>d.force=v,true),onChanged:(selected,request)=>{
       if(request&&['equipment','card','enchant','attachment'].includes(request.kind)){
         finishEquipmentApply(project,request,selected);
       }
       state.host.message='';controllers.workspace.refreshProject(project.past.at(-1),{tabs:request&&['equipment','card','enchant','attachment'].includes(request.kind)?['equipment','search','function']:[]});
     },isCurrent:p=>current(state.workspace)===p
   });
  }
  function equipmentNoteField(slot,piece){
   const node=ui.element('button',{type:'button',class:'name-field note-field'+(piece.note?'':' empty-field'),'data-slot-note':slot,'aria-label':ui.t('preset.note'),text:piece.note?ui.t('workspace.noteSet'):ui.t('workspace.option')});
   node.addEventListener('click',()=>focusFunctions(slot));
   return node;
  }
  function paintEquipmentNotes(project,data,entry){
   const effects=data?.effects;
   for(const node of document.querySelectorAll('[data-slot-note]')){
     const slot=Number(node.dataset.slotNote),source=project.draft.equipment[slot]?.note;
     const previous=entry?.draft?.equipment?.[slot],current=project.draft.equipment[slot];
     const matching=!entry?.pending||(previous?.note===current?.note&&previous?.itemId===current?.itemId);
     const note=matching?effects?.notes?.find(row=>Number(row.slot)===slot):null;
     const english=state.settings.locale==='en-US';
     const lines=(note?.rows??[]).map(row=>[english?row.labelEn??row.label:row.label,english?row.displayEn??row.display:row.display].filter(Boolean).join(' '));
     const summary=!source?.trim()?ui.t('workspace.option'):lines.length?lines.join('\n'):!entry?.pending&&data?.complete&&effects?.stage==='evaluated'?ui.t('workspace.noteInactive'):ui.t('workspace.noteSet');
     node.textContent=summary;node.title=summary;
     node.classList.toggle('empty-field',!source?.trim());
   }
  }
  function focusFunctions(slot){
   state.selection.slot=slot;state.selection.socket=null;state.selection.effectFocus=null;const column=tabColumn(state.settings.layout,'function');
   state.settings.layout.active[column]='function';controllers.workspace.persistLayout();controllers.workspace.renderPanel(column);
  }
  function functionsView(){
   const project=current(state.workspace),slot=state.selection.slot??null;
   const source=slot===null?'':project.draft.equipment[slot]?.note??'';
   const key=project.id+':'+slot;let session=state.sessions.functions.get(key);
   if(!session){session=createFunctionEditorSession(source);state.sessions.functions.set(key,session);}
   const isCurrent=()=>current(state.workspace)===project&&state.selection.slot===slot;
   return functionEditorView({element:ui.element,t:ui.t,button:ui.button,adapter:state.host.status?.catalogReady?state.host.client.functions:null,session,slotLabel:slot===null?null:ui.t('slot.'+slot),source,isCurrent,
    onApply:value=>{if(!isCurrent()||slot===null)return false;controllers.workspace.commit(x=>{x.equipment[slot]??=emptyEquipment();x.equipment[slot].note=value;},true);return true;},
    onClear:()=>{if(!isCurrent()||slot===null)return false;controllers.workspace.commit(x=>{x.equipment[slot]??=emptyEquipment();x.equipment[slot].note='';},true);return true;}
   });
  }

  return {
   equipment,
   finishEquipmentApply,
   functionsView,
   itemName,
   paintEquipmentNotes,
   refreshEquipmentFields,
   refreshSearchScope,
   rememberPresetName,
   search,
   updateEnchantSlots,
   updateNames
  };
}
