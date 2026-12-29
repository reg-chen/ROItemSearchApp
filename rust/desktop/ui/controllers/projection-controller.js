import {applyBuffSelection,buffSelectionState} from '../state/buff-selection.js';
// Live native projection, character/buff/trigger views and effect rendering.
import {formatSetRequirements} from '../presentation/set-list.js';
import {captureEquipmentScroll,restoreEquipmentScroll} from '../presentation/panel-scroll.js';
import {attachEffectTooltip,attackTooltipLines,buffTooltipLines} from '../views/effect-tooltip.js';
import {paintCalculation} from '../views/calculation.js';
import {castStatusView,paintCastStatus} from '../views/cast-status.js';
import {movementStatusView,paintMovementStatus} from '../views/movement-status.js';
import {movementLinkedSelection,isMovementLinkedRow,applyLinkedBuffSelection,movementBuffRows,movementBuffSelected,applyMovementBuff} from '../state/movement-selection.js';
import {applyCatalogSelection,searchSession} from '../state/catalog-search.js';
import {catalog} from '../presentation/catalog.js';
import {STAT_CODES,current} from '../state/workspace.js';
import {filterTotalEffectLines} from '../views/total-effect-filter.js';
import {BUFF_CATEGORY_ICONS,addWorkspaceIcon,workspaceIcon} from '../presentation/workspace-icons.js';
import {pendingProjection,visualProjection} from '../state/projection-view.js';
import {firstDefaultSkill} from '../state/skill-choices.js';
import {selectDamageSkill,skillMetadata} from '../state/damage-inputs.js';
import {CAST_MODE_KEY} from './workspace-state.js';

export function createProjectionController({state,ui,controllers}){
  const projectionKey=project=>JSON.stringify([project.nativeId??null,project.draft]);
  function selectDefaultDamage(project,rows){
   if(current(state.workspace)!==project)return false;
   const first=firstDefaultSkill(rows,project.draft.attackSkill);
   if(!first)return false;
   controllers.workspace.commit(d=>selectDamageSkill(d,first.id,first.maximum,skillMetadata(state.catalog.customSkillRows,first.id)),true);
   return true;
  }
  function updateCharacterProjection(){
   controllers.tools.scheduleRotationSync();
   const project=current(state.workspace);if(!state.host.status?.catalogReady||!state.host.client?.characterStats)return;
   const key=projectionKey(project),cached=state.projection.character.get(project.id);
   if(cached?.key===key){if(cached.data&&!selectDefaultDamage(project,cached.data.damageSkills)&&state.defenseComparison.continuous)void controllers.damage.synchronizedDefense(project,cached);return;}
   if(cached?.timer)clearTimeout(cached.timer);
   const entry=pendingProjection(cached,key,project,structuredClone(project.draft));state.projection.character.set(project.id,entry);paintCharacterProjection();controllers.workspace.renderStatus();
   entry.timer=setTimeout(async()=>{
     if(state.projection.character.get(project.id)!==entry||projectionKey(project)!==key){if(state.projection.character.get(project.id)===entry)state.projection.character.delete(project.id);return;}
     try{const data=await state.host.client.characterStats(entry.draft,project.nativeId??null);if(state.projection.character.get(project.id)!==entry||projectionKey(project)!==key)return;entry.data=data;if(data.buffOrder)state.projection.buffOrder.set(project.id,data.buffOrder);state.projection.damageChoice.set(project.id,{key:controllers.damage.damageChoicesKey(project),rows:data.damageSkills??[]});}
     catch(error){entry.error=error.message??String(error);}
     if(current(state.workspace)===project){if(entry.data&&selectDefaultDamage(project,entry.data.damageSkills))return;paintCharacterProjection();controllers.workspace.renderStatus();updateEffectPreview();if(state.comparison.continuous)void controllers.damage.synchronizedDamage(project,entry);if(state.defenseComparison.continuous)void controllers.damage.synchronizedDefense(project,entry);}
   },60);
  }
  function paintCharacterProjection(){
   const equipmentPanel=document.getElementById('panel-equipment'),equipmentAnchor=captureEquipmentScroll(equipmentPanel);
   const p=current(state.workspace),entry=state.projection.character.get(p.id);
   const currentEntry=entry?.key===projectionKey(p)?entry:null,displayEntry=visualProjection(entry,projectionKey(p)),data=displayEntry?.data;
   const allocation=document.querySelector('[data-allocation-points]');
   if(allocation){
     const points=data?.allocationPoints;
     allocation.textContent=points?ui.t('workspace.statPointsRemaining',{stat:points.statRemaining,trait:points.traitRemaining}):ui.t('workspace.statPoints');
   }
   const show=v=>v==null?'?':(String(v).startsWith('-')?String(v):'+'+v);
   for(const out of document.querySelectorAll('[data-stat-projection]')){
     const row=data?.rows?.find(x=>x.stat===out.dataset.statProjection);
     const cells=out.querySelectorAll('span');
     const values=row?[show(row.job),show(row.equipment),show(row.other),'= '+(row.total??'?')]:['?','?','?','= ?'];
     out.classList.toggle('merged',state.projection.mergeBonuses);
     if(row&&state.projection.mergeBonuses&&[row.job,row.equipment,row.other].every(v=>v!=null)){
       try{values[0]=show((BigInt(row.job)+BigInt(row.equipment)+BigInt(row.other)).toString());}catch{}
     }
     cells.forEach((cell,index)=>cell.textContent=values[index]);
     if(!row)continue;
     out.title=ui.t('workspace.statJob')+': '+(row.job??'?')+'; '+ui.t('workspace.statGear')+': '+(row.equipment??'?')+'; '+ui.t('workspace.statOther')+': '+(row.other??'?')+'; '+ui.t('workspace.statTotal')+': '+(row.total??'?');
   }
   controllers.equipment.paintEquipmentNotes(p,data,displayEntry);controllers.damage.paintDamageChoices();paintEvaluatedEffects();paintCalculation(displayEntry,{t:ui.t,english:state.settings.locale==='en-US',compareDamage:controllers.damage.comparedDamageReport,compareDefense:controllers.damage.comparedDefenseReport,modes:state.settings.reportModes});
   const castNode=document.getElementById('cast-status-content');if(castNode)paintCastStatus(castNode,displayEntry,state.settings.castMode,{element:ui.element,t:ui.t});
   const movementNode=document.getElementById('movement-status');if(movementNode)paintMovementStatus(movementNode,displayEntry,{element:ui.element,t:ui.t});
   const character=document.getElementById('panel-character');if(character)character.setAttribute('aria-busy',String(!!displayEntry?.pending));
   document.querySelectorAll("[data-buff-order]").forEach(node=>node.dispatchEvent(new Event("buff-order-changed")));
   const note=document.getElementById('character-projection-status');if(note){note.textContent=displayEntry?.error||data?.complete===false?ui.t('log.incomplete'):data?.warnings?.length?ui.t('log.details'):'';note.hidden=!note.textContent;}
   restoreEquipmentScroll(equipmentPanel,equipmentAnchor);controllers.tools.publishLog();
  }
  function character(){
   const d=current(state.workspace).draft;
   const row=(label,input,tail=[])=>ui.element('div',{class:'native-character-row'},[ui.element('label',{text:label}),input,...tail]);
   const numeric=(value,change,min=0,max=999)=>ui.element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}});
   const jobs=ui.element('select',{'aria-label':ui.t('job'),onchange:e=>{const id=Number(e.target.value);controllers.workspace.commit(x=>{if(x.jobId!==id){x.jobId=id;selectDamageSkill(x,null,null,null);}if(id&&x.baseLevel===0){x.baseLevel=275;x.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))if(x.stats[stat]===0)x.stats[stat]=1;}},true);}},catalog.jobs.map(id=>ui.element('option',{value:id,text:id?ui.t('job.'+id):ui.t('selectJob')})));
   jobs.value=String(d.jobId);
   const hpVisible=!!d.combatSettings?.hpsp_input_widget;
   const combatFlag=(k,v)=>controllers.workspace.commit(x=>{x.combatSettings??={};x.combatSettings[k]=v;},true);
   return [ui.title('character'),ui.element('output',{id:'calculation-pools',class:'muted',text:'HP —　SP —'}),
      row('BaseLv',numeric(!d.jobId&&d.baseLevel===0?275:d.baseLevel,v=>controllers.workspace.commit(x=>x.baseLevel=v),0),[ui.element('output',{'data-allocation-points':'',class:'allocation-points','aria-live':'polite',text:ui.t('workspace.statPoints')})]),
      row('JobLv',numeric(!d.jobId&&d.jobLevel===0?60:d.jobLevel,v=>controllers.workspace.commit(x=>x.jobLevel=v),0),[ui.element('output',{text:ui.t('workspace.jobLevelInput')})]),
      row('JOB',jobs,[ui.button(ui.t('workspace.skillTable'),controllers.tools.skillTreeDialog,!d.jobId||!state.host.status?.catalogReady),ui.check('HPSP',hpVisible,v=>combatFlag('hpsp_input_widget',v))]),
      ui.element('div',{class:'stat-component-legend'},[ui.element('span'),ui.element('span',{class:'stat-projection'},['statJobShort','statGearShort','statOtherShort','statTotalShort'].map(key=>ui.element('span',{text:ui.t('workspace.'+key)})))]),
      ...STAT_CODES.map(code=>row(code,numeric(!d.jobId&&d.stats[code]===0&&STAT_CODES.slice(0,6).includes(code)?1:d.stats[code],v=>controllers.workspace.commit(x=>x.stats[code]=v)),[ui.element('output',{class:'stat-projection','data-stat-projection':code},['?','?','?','= ?'].map(value=>ui.element('span',{text:value})))])),
      ui.element('p',{id:'character-projection-status',class:'muted',hidden:true}),
      ...(hpVisible?[ui.check(ui.t('workspace.logoutHp'),!!d.combatSettings?.use_logout_hpsp,v=>combatFlag('use_logout_hpsp',v)),ui.element('div',{class:'native-inline'},[ui.numberField('MHP',d.mhp,v=>controllers.workspace.commit(x=>x.mhp=v)),ui.numberField('MSP',d.msp,v=>controllers.workspace.commit(x=>x.msp=v))]),...['hpPercent','spPercent'].map(key=>ui.element('label',{class:'row'},[ui.element('span',{text:key==='hpPercent'?'HP':'SP'}),ui.element('input',{type:'range',min:0,max:100,value:d[key],oninput:e=>e.target.nextElementSibling.value=e.target.value+'%',onchange:e=>controllers.workspace.commit(x=>x[key]=Number(e.target.value))}),ui.element('output',{text:d[key]+'%'})]))]:[]),
      ui.element('div',{class:'native-stat-checks'},[ui.check(ui.t('workspace.mergeBonus'),state.projection.mergeBonuses,v=>{state.projection.mergeBonuses=v;paintCharacterProjection();}),ui.check(ui.t('includeJobBonus'),d.includeJobBonus,v=>controllers.workspace.commit(x=>x.includeJobBonus=v))])
   ];
  }
  function activeProjection(project=current(state.workspace)){
   const entry=state.projection.character.get(project.id);
   return entry?.key===projectionKey(project)?entry:null;
  }
  let regularBuffCategory="all";
  function buffs(){
   const project=current(state.workspace),body=ui.element('div',{class:'workspace-choice-list','data-buff-order':'1'}),filter=ui.element('input',{type:'search',placeholder:ui.t('workspace.buffSearch'),'aria-label':ui.t('workspace.buffSearch')});
   const priorityBody=ui.element('div',{'data-buff-priority':''}),separator=ui.element('hr',{'data-buff-separator':'1'}),regularBody=ui.element('div',{'data-buff-regular':''});
   const tabs=ui.element('div',{class:'buff-category-tabs',role:'group','aria-label':ui.t('workspace.buffCategoryFilter')},['all','skill','food','npc'].map(category=>{
     const tab=ui.element('button',{type:'button','data-buff-category':category,'aria-pressed':String(regularBuffCategory===category),text:ui.t('workspace.buffCategory.'+category),onclick:()=>{regularBuffCategory=category;fill(true);}});
     if(category!=='all')addWorkspaceIcon(tab,BUFF_CATEGORY_ICONS[category]);
     return tab;
   }));
   body.append(priorityBody,separator,tabs,regularBody);
   function fill(regularOnly=false){
     const query=filter.value.trim().toLocaleLowerCase(),order=activeProjection(project)?.data?.buffOrder??state.projection.buffOrder.get(project.id);
     if(!order){priorityBody.textContent=activeProjection(project)?.error??ui.t('catalog.loading');separator.hidden=true;tabs.hidden=true;regularBody.replaceChildren();return;}
     tabs.hidden=false;
     const priorityRows=order.priority,regularRows=order.regular;
     const allRows=[...priorityRows,...regularRows],byId=new Map(allRows.filter(row=>!row.dynamic).map(row=>[String(row.id),row]));
     const renderSection=ordered=>{
       const shown=[];
       for(const info of ordered){
       const row=info;
       const label=(state.settings.locale==='en-US'&&row.labelEn)||row.label,category=BUFF_CATEGORY_ICONS[row.category]?ui.t('workspace.buffCategory.'+row.category):'';
       const details=buffTooltipLines(info,{t:ui.t,english:state.settings.locale==='en-US',category});
       if(![label,row.label,row.labelEn,row.movement?.itemId,row.movement?.skillId,category,row.category??'',...details.map(line=>line.text)].join(' ').toLocaleLowerCase().includes(query))continue;
       const id=info.id,selected=info.dynamic?(project.draft.dynamicSkills??[]).includes(Number(id)):(project.draft.selectedBuffs??[]).includes(id),legacyMovement=movementLinkedSelection(project.draft,row),checked=selected||legacyMovement;
       if(legacyMovement&&!selected)details.push({kind:'muted',text:ui.t('movement.legacyOnly')});
       const control=ui.check(label,checked,on=>{controllers.workspace.commit(x=>{
         if(isMovementLinkedRow(row)){applyLinkedBuffSelection(x,row,on,byId,allRows);return;}
         if(info.dynamic){x.dynamicSkills=(x.dynamicSkills??[]).filter(v=>v!==Number(id));if(on)x.dynamicSkills.push(Number(id));return;}
         x.selectedBuffs=applyBuffSelection(x.selectedBuffs??[],[id],on,byId);
       });fill();},false);
       control.dataset.buffId=id;control.dataset.buffGroup=String(info.group);
       if(category){
         const icon=workspaceIcon(BUFF_CATEGORY_ICONS[row.category]);
         icon.classList.add('buff-category-icon');control.insertBefore(icon,control.lastChild);
         control.querySelector('input').setAttribute('aria-label',category+'：'+label);
       }
       attachEffectTooltip(control,label,details);
       shown.push(control);
       }
       return shown;
     };
     if(!regularOnly){
       const priority=renderSection(priorityRows);priorityBody.replaceChildren(...priority);separator.hidden=!priority.length;
     }
     for(const tab of tabs.querySelectorAll('[data-buff-category]'))tab.setAttribute('aria-pressed',String(tab.dataset.buffCategory===regularBuffCategory));
     const presets=[];
     if(regularBuffCategory==='all'||regularBuffCategory==='food'){
       for(const preset of order.presets??[]){
         const members=preset.memberIds??[];
         const rows=members.map(id=>byId.get(id)).filter(Boolean);
         if(rows.length!==members.length)continue;
         const label=preset.label;
         if(![label,'food',ui.t('workspace.buffCategory.food'),...rows.map(row=>row.label)].join(' ').toLocaleLowerCase().includes(query))continue;
         const selection=buffSelectionState(project.draft.selectedBuffs??[],members);
         const control=ui.check(label,selection.checked,on=>{
           controllers.workspace.commit(x=>{x.selectedBuffs=applyBuffSelection(x.selectedBuffs??[],members,on,byId);});
           fill();
         },false);
         control.dataset.buffPreset=String(preset.itemId);
         const input=control.querySelector('input');input.indeterminate=selection.partial;
         input.setAttribute('aria-label',ui.t('workspace.buffCategory.food')+'：'+label);
         const icon=workspaceIcon(BUFF_CATEGORY_ICONS.food);icon.classList.add('buff-category-icon');control.insertBefore(icon,control.lastChild);
         const detail=[{kind:'muted',text:ui.t('effectTip.seconds',{value:preset.seconds})},
           {kind:'heading',text:ui.t('workspace.buffPresetMembers')}];
         for(const row of rows){
           detail.push({kind:'heading',text:row.label});
           detail.push(...buffTooltipLines(row,{t:ui.t,english:state.settings.locale==='en-US'}));
         }
         if(preset.unmodeledEffects?.length){
           detail.push({kind:'heading',text:ui.t('workspace.buffPresetUnmodeled')});
           for(const effect of preset.unmodeledEffects)detail.push({kind:'muted',text:effect.label+' · '+ui.t('effectTip.seconds',{value:effect.seconds})});
         }
         attachEffectTooltip(control,label,detail);presets.push(control);
       }
     }
     const movementRows=[];
     for(const row of movementBuffRows(allRows)){
       if(regularBuffCategory!=='all'&&row.category!==regularBuffCategory)continue;
       const label=ui.t(row.label),category=ui.t('workspace.buffCategory.'+row.category);
       if(![label,category,ui.t('movement.label')].join(' ').toLocaleLowerCase().includes(query))continue;
       const control=ui.check(label,movementBuffSelected(project.draft,row,allRows),on=>{
         controllers.workspace.commit(x=>applyMovementBuff(x,row,on,allRows,byId));fill();
       },false);
       control.dataset.movementBuff=row.key+':'+row.value;
       const input=control.querySelector('input');input.setAttribute('aria-label',category+'：'+label);
       const icon=workspaceIcon(BUFF_CATEGORY_ICONS[row.category]);icon.classList.add('buff-category-icon');control.insertBefore(icon,control.lastChild);
       const details=[{kind:'muted',text:ui.t(row.key==='posture'?'movement.postureSelection':'movement.manualState')}];
       attachEffectTooltip(control,label,details);
       movementRows.push(control);
     }
     const regular=renderSection(regularBuffCategory==='all'?regularRows:regularRows.filter(row=>row.category===regularBuffCategory));
     regularBody.replaceChildren(...presets,...movementRows,...regular);
   }
   filter.addEventListener('input',()=>fill());body.addEventListener('buff-order-changed',()=>fill());
   fill();return [filter,ui.element('p',{class:'muted',text:ui.t('workspace.buffPreview')}),body];
  }
  function triggerView(){
   const p=current(state.workspace),d=p.draft,key=JSON.stringify(d.equipment),filter=ui.element('input',{type:'search',placeholder:ui.t('workspace.triggerSearch')}),body=ui.element('div',{class:'workspace-choice-list'});
   let record=state.projection.triggers.get(p.id);
   const equal=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
   function fill(){const needle=filter.value.toLocaleLowerCase();if(!record?.rows){body.textContent=record?.error??ui.t('catalog.loading');return;}body.replaceChildren(...record.rows.filter(row=>(row.display.label+' '+row.display.attackLabel+' '+row.display.description).toLocaleLowerCase().includes(needle)).map(row=>{
     const selected=(p.draft.attackSelections??[]).some(v=>equal(v,row.selection));
     const label=[ui.t('slot.'+row.selection.slot),row.display.label,row.display.attackLabel,row.display.description].filter(Boolean).join(' · ');
     const control=ui.check(label,selected,on=>controllers.workspace.commit(x=>{x.attackSelections=(x.attackSelections??[]).filter(v=>!equal(v,row.selection));if(on)x.attackSelections.push(row.selection);}));
     return attachEffectTooltip(control,row.display.label,attackTooltipLines(row.display,{t:ui.t}));
   }));}
   filter.addEventListener('input',fill);
   if(record?.key!==key&&state.host.status?.catalogReady&&state.host.client?.triggers){record={key};state.projection.triggers.set(p.id,record);const expected=record;state.host.client.triggers(d).then(rows=>{if(state.projection.triggers.get(p.id)!==expected)return;expected.rows=rows;fill();}).catch(error=>{expected.error=error.message;fill();});}
   fill();return [filter,ui.element('p',{class:'muted',text:ui.t('workspace.triggerPreview')}),body];
  }
  function projectSourceIds(project){
   const ids=[];
   for(const piece of Object.values(project.draft.equipment??{}))if(piece.itemId){
    ids.push(piece.itemId,...piece.cards.filter(Boolean),...piece.enchants.filter(Boolean));
   }
   for(const row of project.draft.slotEnchants??[])ids.push(row.itemId);
   return [...new Set(ids.map(String))];
  }
  function sourceReport(ids,callback){
   if(!ids.length){callback({items:[],sets:[]});return;}
   if(!state.host.status?.catalogReady||!state.host.client?.itemSources)return;
   const key=JSON.stringify(ids.slice().sort()),old=state.catalog.sourceCache.get(key);
   if(old?.data){callback(old.data);return;}
   if(!old){
     const record={data:null};state.catalog.sourceCache.set(key,record);
     record.promise=state.host.client.itemSources(ids.slice(0,64)).then(data=>{if(ids.length>64)data={...data,truncated:true};record.data=data;if(state.catalog.sourceCache.size>40)state.catalog.sourceCache.delete(state.catalog.sourceCache.keys().next().value);return data;}).catch(error=>{state.catalog.sourceCache.delete(key);throw error;});
   }
   state.catalog.sourceCache.get(key)?.promise.then(callback).catch(()=>{});
  }
  function updateEffectPreview(){
   if(!document.getElementById('source-current_effect')||state.selection.slot===null||!state.host.status?.catalogReady)return;
   const project=current(state.workspace),session=searchSession(state.sessions.search,project);
   const row=session.page?.rows.find(r=>r.id===state.selection.preview?.id&&r.kind===state.selection.preview?.kind);
   if(!row||!['equipment','card','enchant'].includes(row.kind)){state.projection.effectPreview=null;paintEvaluatedEffects();return;}
   const key=JSON.stringify([project.id,project.draft,state.selection.slot,state.selection.socket,row.id,row.kind]);
   if(state.projection.effectPreview?.key===key)return;
   if(state.projection.effectPreview?.timer)clearTimeout(state.projection.effectPreview.timer);
   const temp={id:project.id,draft:structuredClone(project.draft),past:[],future:[]};
   if(!applyCatalogSelection(temp,state.selection.slot,session,row)){state.projection.effectPreview=null;paintEvaluatedEffects();return;}
   const entry={key,project,slot:state.selection.slot,socket:state.selection.socket,id:row.id,data:null};state.projection.effectPreview=entry;
   entry.timer=setTimeout(async()=>{
     try{const data=await state.host.client.characterStats(temp.draft,project.nativeId??null);if(state.projection.effectPreview===entry&&current(state.workspace)===project&&state.selection.slot===entry.slot&&state.selection.socket===entry.socket&&state.selection.preview?.id===entry.id){entry.data=data;paintEvaluatedEffects();}}
     catch(error){if(state.projection.effectPreview===entry){entry.error=error.message;paintEvaluatedEffects();}}
   },100);
  }
  function paintEvaluatedEffects(){
   const project=current(state.workspace),entry=visualProjection(state.projection.character.get(project.id),projectionKey(project)),data=entry?.data,effects=data?.effects;
   const currentNode=document.getElementById('source-current_effect'),sets=document.getElementById('source-set_effect'),total=document.getElementById('source-total_effect');
   function fill(node,rows){
     if(!node)return;
     node.setAttribute('aria-busy',String(!!entry?.pending));
     const signature=JSON.stringify([state.settings.locale,hidePhysicalEffects,hideMagicEffects,showEffectSources,node===total?state.projection.totalEffectQuery:'',entry?.error??'',data?.complete,effects?.truncated]);
     if(node.effectRows===rows&&node.effectPresentation===signature)return;
     node.effectRows=rows;node.effectPresentation=signature;
     const english=state.settings.locale==='en-US';
     const visibleRows=(rows??[]).filter(row=>!(hidePhysicalEffects&&row.category==='physical')&&!(hideMagicEffects&&row.category==='magical'));
     const rendered=visibleRows.flatMap(row=>{
       const label=english?row.labelEn??row.label:row.label,display=english?row.displayEn??row.display:row.display;
       const sources=showEffectSources&&node!==currentNode?row.sources??[]:[];
       const lines=sources.length?[
         ...sources.map(src=>label+' '+(english?src.displayEn??src.display:src.display)+' ← 〔'+(english?src.labelEn??src.label:src.label)+'〕'),
         ...(sources.length>1?['🧮↳ '+label+' '+display+' ← 〔'+ui.t('workspace.effectSum')+'〕']:[])
       ]:[label+' '+display];
       const visible=node===total?filterTotalEffectLines(lines,state.projection.totalEffectQuery):lines;
       if(!visible.length)return [];
       if(!sources.length)return [ui.element('div',{class:'effect-value',text:visible[0]})];
       return [ui.element('div',{class:'effect-line'},[
         ...visible.map(text=>ui.element('div',{class:'effect-value',text})),
         ...(row.sourcesTruncated?[ui.element('div',{class:'muted',text:ui.t('workspace.sourceTruncated')})]:[])
       ])];
     });
     node.replaceChildren(...rendered);
     if(entry?.error)node.append(ui.element('p',{class:'notice',text:ui.t('log.incomplete')}));
     else if(data&&!effects)node.append(ui.element('p',{class:'notice',text:ui.t('calc.unavailable')}));
     else if(effects?.truncated)node.append(ui.element('p',{class:'notice',text:ui.t('workspace.sourceTruncated')}));
     if(data&&!data.complete)node.append(ui.element('p',{class:'muted',text:ui.t('log.incomplete')}));
   }
   if(currentNode){
     const preview=state.projection.effectPreview?.project===project?state.projection.effectPreview:null,shown=preview?.data?.effects??effects;
     const selectedId=state.selection.preview?.id??(state.selection.socket===null?project.draft.equipment[state.selection.slot]?.itemId:project.draft.equipment[state.selection.slot]?.cards?.[state.selection.socket]??project.draft.equipment[state.selection.slot]?.enchants?.[state.selection.socket]);
     const selectedItem=shown?.items?.find(s=>Number(s.slot)===state.selection.slot&&String(s.itemId)===String(selectedId)&&(s.socket==null?state.selection.socket===null:s.socket===state.selection.socket))??shown?.items?.find(s=>Number(s.slot)===state.selection.slot&&String(s.itemId)===String(selectedId));
     fill(currentNode,selectedItem?.rows??(!shown?.items?shown?.slots?.find(s=>Number(s.slot)===state.selection.slot)?.rows:[])??[]);
     if(preview&&!preview.data)currentNode.textContent=preview.error??ui.t('catalog.loading');
   }
   if(sets)fill(sets,effects?.setTotal??effects?.sets?.flatMap(s=>s.rows)??[]);
   if(total)fill(total,effects?.total??[]);
  }
  function refreshSourceView(){
   const row=state.selection.preview;
   const raw=document.getElementById('raw-item'),setList=document.getElementById('selected-set-list');
   if(row&&['equipment','card','enchant','unknown'].includes(row.kind??'equipment')&&(raw||setList))sourceReport([row.id],data=>{
     if(state.selection.preview?.id!==row.id)return;
     const item=data.items[0];
     if(raw?.isConnected)raw.textContent=item?.rawProgram.join('\n')??'';
     if(setList?.isConnected)setList.textContent=(data.truncated?ui.t('workspace.sourceTruncated')+'\n':'')+formatSetRequirements(data.sets,ui.t);
   });
   updateEffectPreview();paintEvaluatedEffects();
  }
  function castStatus(){
   const node=castStatusView({element:ui.element,t:ui.t,button:ui.button,mode:state.settings.castMode,onMode:mode=>{
     state.settings.castMode=mode;try{localStorage.setItem(CAST_MODE_KEY,mode);}catch{}
     controllers.workspace.renderPanel('left');
   }});
   node.append(movementStatusView({element:ui.element,t:ui.t}));
   node.dataset.mode=state.settings.castMode;node.dataset.locale=state.settings.locale;return node;
  }
  let showRawEffects=false;
  let showEffectSources=true;
  let hidePhysicalEffects=false;
  let hideMagicEffects=false;
  function rawView(){return ui.element('section',{class:'native-effects'},[...(showRawEffects?[ui.element('div',{class:'native-section-label',text:ui.t('workspace.rawEffects')}),ui.element('div',{class:'native-textbox',id:'raw-item',text:ui.t('workspace.notImplemented')}),ui.element('div',{class:'native-textbox',text:ui.t('workspace.notImplemented')})]:[]),ui.element('div',{class:'native-section-label',text:ui.t('workspace.effectParse')})]);}
  function resultFilters(){return ui.element('div',{class:'native-result-filters'},[
   ui.check(ui.t('workspace.hideRaw'),!showRawEffects,v=>{showRawEffects=!v;controllers.workspace.renderPanel('right');}),
   ui.check(ui.t('workspace.sources'),showEffectSources,v=>{showEffectSources=v;paintEvaluatedEffects();}),
   ui.check(ui.t('workspace.hidePhysical'),hidePhysicalEffects,v=>{hidePhysicalEffects=v;paintEvaluatedEffects();}),
   ui.check(ui.t('workspace.hideMagic'),hideMagicEffects,v=>{hideMagicEffects=v;paintEvaluatedEffects();}),
   ui.element('label',{class:'native-inline'},[ui.element('span',{text:ui.t('workspace.reduction')}),controllers.damage.damageReductionSelect()])
  ]);}

  return {
   activeProjection,
   buffs,
   castStatus,
   character,
   paintCharacterProjection,
   paintEvaluatedEffects,
   projectionKey,
   rawView,
   refreshSourceView,
   resultFilters,
   triggerView,
   updateCharacterProjection
  };
}
