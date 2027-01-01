import {writePreference} from '../state/ui-preferences.js';
import {clearEffectPreview} from '../state/project-scope.js';
import {characterPoolsView} from '../views/character-pools.js';
import {coverDataUrl,loadProjectCover,removeProjectCover,ensureProjectCover} from '../presentation/project-cover.js';
import {targetConditionBuffRows,selectedTargetConditions,setTargetCondition} from '../state/target-conditions.js';
import {applyBuffSelection,buffSelectionState,buffLevelControlState,clearAllBuffSelections} from '../state/buff-selection.js';
import {reconcileKeyedRows} from '../presentation/keyed-rows.js';
// Live native projection, character/buff/trigger views and effect rendering.
import {formatSetRequirements,activeSetGroups,activeSetTitle,findItemEffect} from '../presentation/set-list.js';
import {captureEquipmentScroll,restoreEquipmentScroll} from '../presentation/panel-scroll.js';
import {attachEffectTooltip,attackTooltipLines,buffTooltipLines,statBonusTooltipLines} from '../views/effect-tooltip.js';
import {paintCalculation} from '../views/calculation.js';
import {castStatusView,paintCastStatus} from '../views/cast-status.js';
import {movementStatusView,paintMovementStatus} from '../views/movement-status.js';
import {movementLinkedSelection,isMovementLinkedRow,applyLinkedBuffSelection,movementCancelsBuff,movementBuffRows,movementBuffSelected,applyMovementBuff} from '../state/movement-selection.js';
import {applyCatalogSelection,searchSession} from '../state/catalog-search.js';
import {catalog} from '../presentation/catalog.js';
import {STAT_CODES,current} from '../state/workspace.js';
import {filterTotalEffectLines} from '../views/total-effect-filter.js';
import {BUFF_CATEGORY_ICONS,addWorkspaceIcon,workspaceIcon} from '../presentation/workspace-icons.js';
import {pendingProjection,visualProjection,statNextCostText,statBonusHeaderKey} from '../state/projection-view.js';
import {firstDefaultSkill} from '../state/skill-choices.js';
import {selectDamageSkill,skillMetadata} from '../state/damage-inputs.js';
import {CAST_MODE_KEY} from './workspace-state.js';

export function createProjectionController({state,ui,controllers,startup}){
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
     if(current(state.workspace)===project){if(entry.data&&selectDefaultDamage(project,entry.data.damageSkills))return;if(state.comparison.continuous)void controllers.damage.synchronizedDamage(project,entry);paintCharacterProjection();controllers.workspace.renderStatus();updateEffectPreview();if(state.defenseComparison.continuous)void controllers.damage.synchronizedDefense(project,entry);}
   },60);
  }
  function paintCharacterProjection(){
   const equipmentPanel=document.getElementById('panel-equipment'),equipmentAnchor=captureEquipmentScroll(equipmentPanel);
   const p=current(state.workspace),entry=state.projection.character.get(p.id);
   const currentEntry=entry?.key===projectionKey(p)?entry:null,displayEntry=visualProjection(entry,projectionKey(p)),data=displayEntry?.data;
   const allocation=document.querySelector('[data-allocation-points]');
   if(allocation){
     const points=data?.allocationPoints;
     allocation.textContent=points?ui.t('workspace.statPointsRemaining',{stat:points.statRemaining,statTotal:points.statTotal,trait:points.traitRemaining,traitTotal:points.traitTotal}):ui.t('workspace.statPoints');
   }
   const skillPoints=document.querySelector('[data-skill-points]');
   if(skillPoints){const points=data?.skillPoints;skillPoints.textContent=points?ui.t('workspace.skillPointsRemaining',{remaining:points.remaining,total:points.total}):ui.t('workspace.skillPointsUnknown');skillPoints.classList.toggle('negative',!!points&&points.remaining<0);}
   const statLegend=document.querySelector('[data-stat-component-legend]');
   if(statLegend){
     const merged=state.projection.mergeBonuses;
     statLegend.classList.toggle('merged',merged);
     const label=statLegend.firstElementChild;
     if(label)label.textContent=ui.t(statBonusHeaderKey(merged));
   }
   for(const out of document.querySelectorAll('[data-stat-next-cost]')){
     const code=out.dataset.statNextCost,row=data?.rows?.find(x=>x.stat===code);
     // The previous visual projection may remain while a new calculation is
     // pending. Never display a marginal cost for an earlier base stat.
     out.textContent=statNextCostText(row,p.draft.stats[code]);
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
     if(row&&state.projection.mergeBonuses)out.setAttribute('tabindex','0');else out.removeAttribute('tabindex');
     attachEffectTooltip(out,null,statBonusTooltipLines(row,ui.t,state.projection.mergeBonuses));
   }
   controllers.equipment.paintEquipmentNotes(p,data,displayEntry);controllers.damage.paintDamageChoices();paintEvaluatedEffects();paintCalculation(displayEntry,{t:ui.t,english:state.settings.locale==='en-US',compareDamage:controllers.damage.comparedDamageReport,compareDefense:controllers.damage.comparedDefenseReport,modes:state.settings.reportModes,damageComparisonPending:state.comparison.continuous&&state.comparison.syncRequest?.data===displayEntry?.data&&!!displayEntry?.data&&!state.comparison.shown.has(displayEntry.data)});
   const castNode=document.getElementById('cast-status-content');if(castNode)paintCastStatus(castNode,displayEntry,state.settings.castMode,{element:ui.element,t:ui.t});
   const movementNode=document.getElementById('movement-status');if(movementNode)paintMovementStatus(movementNode,displayEntry,{element:ui.element,t:ui.t});
   const character=document.getElementById('panel-character');if(character)character.setAttribute('aria-busy',String(!!displayEntry?.pending));
   document.querySelectorAll("[data-buff-order]").forEach(node=>node.dispatchEvent(new Event("buff-order-changed")));
   controllers.workspace.refreshTabCounts?.();
   const note=document.getElementById('character-projection-status');if(note){note.textContent=displayEntry?.error||data?.complete===false?ui.t('log.incomplete'):'';note.hidden=!note.textContent;}
   restoreEquipmentScroll(equipmentPanel,equipmentAnchor);controllers.tools.publishLog();
   // Reveal only after the active projection has painted. Default-skill
   // selection replaces the draft first, so an intermediate result cannot
   // release the startup veil. An actual terminal error also reveals the UI.
   if(currentEntry?.data||currentEntry?.error)startup?.finish();
  }
  function characterCover(project){
   const preview=ui.element('img',{class:'character-cover-image',alt:ui.t('workspace.coverPreview')});preview.hidden=true;
   const remove=ui.button(ui.t('workspace.coverRemove'),()=>{removeProjectCover(project);paint();});remove.hidden=true;
   const file=ui.element('input',{type:'file',accept:'image/png,image/jpeg,image/webp,image/bmp,image/gif,.png,.jpg,.jpeg,.webp,.bmp,.gif','aria-label':ui.t('workspace.coverLoad'),onchange:async e=>{
    const chosen=e.target.files?.[0];e.target.value='';if(!chosen)return;
    try{if(await loadProjectCover(project,chosen)){paint();if(!preview.isConnected&&current(state.workspace)===project)controllers.workspace.renderTabs(['character']);}}
    catch(error){state.host.message=ui.t(error.message==='workspace.coverInvalid'?error.message:'workspace.coverInvalid');controllers.workspace.renderStatus();}
   }});file.hidden=true;
   const choose=ui.button(ui.t('workspace.coverLoad'),()=>file.click());
   // Only the explicit user operation changes the project image, not a
   // character-stat update or a pending native source read.
   function paint(){const url=project.coverLocal?.previewUrl??coverDataUrl(project.coverPng);preview.hidden=remove.hidden=!url;if(url)preview.src=url;else preview.removeAttribute('src');}
   paint();
   if(project.coverPng===undefined)void ensureProjectCover(project,state.host.client).then(paint).catch(error=>{state.host.message=ui.t(error.message==='workspace.coverInvalid'?error.message:'workspace.coverInvalid');controllers.workspace.renderStatus();});
   const header=ui.element('div',{class:'native-inline character-cover-heading'},[ui.title('character'),choose,remove,file]);
   return [header,preview];
  }
  function character(){
   const project=current(state.workspace),d=project.draft;
   const row=(label,input,tail=[],hint=null)=>ui.element('div',{class:'native-character-row'},[ui.element('label',{text:label,...(hint?{title:hint,tabindex:'0'}:{})}),input,...tail]);
   const numeric=(value,change,min=0,max=999)=>ui.element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')change(Number(e.target.value));}});
   const jobs=ui.element('select',{'aria-label':ui.t('job'),onchange:e=>{const id=Number(e.target.value);controllers.workspace.commit(x=>{if(x.jobId!==id){x.jobId=id;selectDamageSkill(x,null,null,null);}if(id&&x.baseLevel===0){x.baseLevel=275;x.jobLevel=60;for(const stat of STAT_CODES.slice(0,6))if(x.stats[stat]===0)x.stats[stat]=1;}},true);}},catalog.jobs.map(id=>ui.element('option',{value:id,text:id?ui.t('job.'+id):ui.t('selectJob')})));
   jobs.value=String(d.jobId);
   const hpVisible=!!d.combatSettings?.hpsp_input_widget;
   const combatFlag=(k,v)=>controllers.workspace.commit(x=>{x.combatSettings??={};x.combatSettings[k]=v;},true);
   const statRow=(code,ordinary)=>row(code,numeric(!d.jobId&&d.stats[code]===0&&ordinary?1:d.stats[code],v=>controllers.workspace.commit(x=>x.stats[code]=v)),[
     ordinary?ui.element('output',{class:'stat-next-cost','data-stat-next-cost':code,'aria-label':code+' '+ui.t('workspace.statNextCost'),text:'—'}):ui.element('span',{class:'stat-next-cost','aria-hidden':'true'}),
     ui.element('output',{class:'stat-projection','data-stat-projection':code},['?','?','?','= ?'].map(value=>ui.element('span',{text:value})))
   ],ui.t('statHelp.'+code));
   const statLegend=()=>ui.element('div',{class:'stat-component-legend'},[
     ui.element('span',{class:'stat-group-label',text:ui.t('workspace.ordinaryStats')}),
     ui.element('span',{class:'stat-cost-heading',text:ui.t('workspace.statNextCostShort'),title:ui.t('workspace.statNextCost')}),
     ui.element('span',{class:'stat-projection'+(state.projection.mergeBonuses?' merged':''),'data-stat-component-legend':''},[statBonusHeaderKey(state.projection.mergeBonuses),'workspace.statGearShort','workspace.statOtherShort','workspace.statTotalShort'].map(key=>ui.element('span',{text:ui.t(key)})))
   ]);

   return [...characterCover(project),characterPoolsView({element:ui.element,percentages:{HP:d.hpPercent,SP:d.spPercent},onChange:(key,value)=>controllers.workspace.commit(x=>x[key==='HP'?'hpPercent':'spPercent']=value)}),
      row('BaseLv',numeric(!d.jobId&&d.baseLevel===0?275:d.baseLevel,v=>controllers.workspace.commit(x=>x.baseLevel=v),0),[ui.element('output',{'data-allocation-points':'',class:'allocation-points','aria-live':'polite',text:ui.t('workspace.statPoints')})]),
      row('JobLv',numeric(!d.jobId&&d.jobLevel===0?60:d.jobLevel,v=>controllers.workspace.commit(x=>x.jobLevel=v),0),[ui.element('output',{'data-skill-points':'',class:'allocation-points skill-allocation-points','aria-live':'polite',text:ui.t('workspace.skillPointsUnknown')})]),
      row('JOB',jobs,[ui.button(ui.t('workspace.skillTable'),controllers.tools.skillTreeDialog,!d.jobId||!state.host.status?.catalogReady),ui.check('HPSP',hpVisible,v=>combatFlag('hpsp_input_widget',v))]),
      statLegend(),
      ...STAT_CODES.slice(0,6).map(code=>statRow(code,true)),
      ui.element('div',{class:'stat-trait-heading',text:ui.t('workspace.traitStats')}),
      ...STAT_CODES.slice(6).map(code=>statRow(code,false)),
      ui.element('p',{id:'character-projection-status',class:'muted',hidden:true}),
      ...(hpVisible?[ui.check(ui.t('workspace.logoutHp'),!!d.combatSettings?.use_logout_hpsp,v=>combatFlag('use_logout_hpsp',v)),ui.element('div',{class:'native-inline'},[ui.numberField('MHP',d.mhp,v=>controllers.workspace.commit(x=>x.mhp=v)),ui.numberField('MSP',d.msp,v=>controllers.workspace.commit(x=>x.msp=v))])]:[]),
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
     const tab=ui.element('button',{type:'button','data-buff-category':category,'aria-pressed':String(regularBuffCategory===category),text:ui.t('workspace.buffCategory.'+category),onclick:()=>{regularBuffCategory=category;fill();}});
     if(category!=='all')addWorkspaceIcon(tab,BUFF_CATEGORY_ICONS[category]);
     return tab;
   }));
   body.append(priorityBody,separator,tabs,regularBody);
   let priorityControls=new Map(),regularControls=new Map(),allRows=[],byId=new Map();
   let orderRef=null,orderSignature='',viewSignature=null;
   let movementPolicy=null,targetConditions=[];
   const names=state.catalog.displayNames;
   const monsterName=id=>names.peek('monster',id);
   const categoryName=category=>BUFF_CATEGORY_ICONS[category]?ui.t('workspace.buffCategory.'+category):'';
   const selected=row=>row.dynamic?(project.draft.dynamicSkills??[]).includes(Number(row.id)):(project.draft.selectedBuffs??[]).includes(row.id);
   function selection(entry){
     if(entry.kind==='target-condition')return {checked:selectedTargetConditions(project.draft,targetConditions).includes(entry.condition),partial:false};
     if(entry.kind==='preset')return buffSelectionState(project.draft.selectedBuffs??[],entry.members);
     if(entry.kind==='movement')return {checked:movementBuffSelected(project.draft,entry.row,allRows),partial:false};
     return {checked:!movementCancelsBuff(project.draft,entry.row,movementPolicy)&&(selected(entry.row)||movementLinkedSelection(project.draft,entry.row,movementPolicy)),partial:false};
   }
   function change(entry,on){
     controllers.workspace.commit(draft=>{
       if(entry.kind==='target-condition'){setTargetCondition(draft,entry.condition,on,targetConditions);return;}
       if(entry.kind==='preset'){
         draft.selectedBuffs=applyBuffSelection(draft.selectedBuffs??[],entry.members,on,byId);return;
       }
       const row=entry.row;
       if(entry.kind==='movement'){applyMovementBuff(draft,row,on,allRows,byId,movementPolicy);return;}
       if(on&&movementCancelsBuff(draft,row,movementPolicy))on=false;
       if(isMovementLinkedRow(row,movementPolicy)){applyLinkedBuffSelection(draft,row,on,byId,allRows,movementPolicy);return;}
       if(row.dynamic){
         const id=Number(row.id);draft.dynamicSkills=(draft.dynamicSkills??[]).filter(v=>v!==id);
         if(on)draft.dynamicSkills.push(id);return;
       }
       draft.selectedBuffs=applyBuffSelection(draft.selectedBuffs??[],[row.id],on,byId);
     });
     refreshSelection();
   }
   function create(entry){
     // Capture a stable key, not a particular Core response or draft.
     return ui.element('div',{class:'buff-choice-row'},[ui.check(entry.label,false,on=>{
       const record=priorityControls.get(entry.key)??regularControls.get(entry.key);
       if(record)change(record.entry,on);
     })]);
   }
   function update(record,entry){
     // Only update the row's visible content or tooltip when they changed.
     const node=record.node,input=record.input??=node.querySelector('input');
     const label=record.label??=node.querySelector('.check');
     const labelNode=record.labelNode??=label.lastChild;
     const displayKey=JSON.stringify([entry.label,entry.category,entry.kind,entry.row?.group]);
     if(record.displayKey!==displayKey){
       record.displayKey=displayKey;
       labelNode.nodeValue=entry.label;
       node.querySelector('.buff-category-icon')?.remove();
       const category=categoryName(entry.category);
       if(category){
         const icon=workspaceIcon(BUFF_CATEGORY_ICONS[entry.category]);icon.classList.add('buff-category-icon');label.insertBefore(icon,labelNode);
         input.setAttribute('aria-label',category+'：'+entry.label);
       }else input.removeAttribute('aria-label');
       if(entry.kind==='buff'){node.dataset.buffId=entry.row.id;node.dataset.buffGroup=String(entry.row.group);}
       else if(entry.kind==='preset')node.dataset.buffPreset=String(entry.itemId);
       else if(entry.kind==='target-condition')node.dataset.targetCondition=entry.condition;
       else node.dataset.movementBuff=entry.row.key+':'+entry.row.value;
     }
     record.entry=entry;
     const policy=entry.kind==='buff'?entry.row.levelPolicy:null;
     if(policy&&policy.max_level>1){
       if(!record.levelControl){
         record.levelControl=ui.element('select',{class:'buff-level-select',onchange:e=>{
           const id=record.entry.row.id, value=e.target.value;
           controllers.workspace.commit(draft=>{
             draft.selectedBuffLevels={...(draft.selectedBuffLevels??{})};
             if(value==='')delete draft.selectedBuffLevels[id];
             else draft.selectedBuffLevels[id]=Number(value);
           });
           refreshSelection();
         },onclick:e=>e.stopPropagation()});
         node.append(record.levelControl);
       }
       record.levelControl.setAttribute('aria-label',entry.label+(state.settings.locale==='en-US'?' level':' 等級'));
     }else if(record.levelControl){record.levelControl.remove();record.levelControl=null;record.levelKey=null;}
     updateSelection(record);
   }
   function updateSelection(record){
     const {entry,node,input}=record,value=selection(entry);
     if(input.checked!==value.checked)input.checked=value.checked;
     if(input.indeterminate!==value.partial)input.indeterminate=value.partial;
     if(record.levelControl){
       const level=buffLevelControlState(entry.row,project.draft.selectedBuffLevels?.[entry.row.id],state.settings.locale==='en-US');
       if(record.levelKey!==level.key){record.levelControl.replaceChildren(...level.options.map(option=>ui.element('option',option)));record.levelKey=level.key;}
       if(record.levelControl.value!==level.value)record.levelControl.value=level.value;
     }
     const legacy=entry.kind==='buff'&&movementLinkedSelection(project.draft,entry.row,movementPolicy)&&!selected(entry.row);
     const tipKey=entry.tipKey+(legacy?'|legacy':'');
     if(record.tipKey!==tipKey){
       record.tipKey=tipKey;
       const details=legacy?[...entry.details,{kind:'muted',text:ui.t('movement.legacyOnly')}]:entry.details;
       attachEffectTooltip(node,entry.label,details);
     }
   }
   function refreshSelection(){
     for(const record of priorityControls.values())updateSelection(record);
     for(const record of regularControls.values())updateSelection(record);
   }
   const describe=entry=>({...entry,tipKey:JSON.stringify([entry.label,entry.details])});
   function fill(){
     const query=filter.value.trim().toLocaleLowerCase(),order=activeProjection(project)?.data?.buffOrder??state.projection.buffOrder.get(project.id);
     if(!order){
       const message=activeProjection(project)?.error??ui.t('catalog.loading');
       if(priorityBody.textContent!==message)priorityBody.textContent=message;
       separator.hidden=true;tabs.hidden=true;
       if(regularBody.firstChild)regularBody.replaceChildren();
       priorityControls.clear();regularControls.clear();viewSignature=null;orderRef=null;return;
     }
     if(orderRef!==order){
       const ids=[...order.priority,...order.regular].flatMap(row=>row.monsterScope??[]);
       if(ids.some(id=>!names.has('monster',id))){const epoch=names.epoch;void names.lookupMany('monster',ids).then(()=>{if(epoch===names.epoch&&body.isConnected&&current(state.workspace)===project)fill();}).catch(()=>{});}
       orderRef=order;movementPolicy=order.movementSelection;targetConditions=order.targetConditions??[];const nextSignature=JSON.stringify(order);
       if(nextSignature!==orderSignature||!viewSignature){
         orderSignature=nextSignature;
         allRows=[...order.priority,...order.regular];byId=new Map(allRows.filter(row=>!row.dynamic).map(row=>[String(row.id),row]));
       }
     }
     // Reuse the same row identities when a new Core object has identical
     // content: linked movement exclusivity also relies on that identity.
     const conditions=targetConditionBuffRows(state.catalog.customSkillRows,targetConditions);
     const signature=[orderSignature,query,regularBuffCategory,state.settings.locale,JSON.stringify(conditions),JSON.stringify(allRows.flatMap(row=>(row.monsterScope??[]).map(id=>[id,monsterName(id)])))];
     // Typical Buff edits only affect selection. Pending and resolved Core
     // projections both preserve the DOM, focus, scroll, and active tooltip.
     if(viewSignature?.every((value,index)=>value===signature[index])){refreshSelection();return;}
     viewSignature=signature;tabs.hidden=false;
     const english=state.settings.locale==='en-US';
     const describeRows=rows=>rows.flatMap(row=>{
       const label=(english&&row.labelEn)||row.label,category=categoryName(row.category);
       const details=buffTooltipLines(row,{t:ui.t,english,category,monsterName});
       if(![label,row.label,row.labelEn,row.movement?.itemId,row.movement?.skillId,category,row.category??'',...details.map(line=>line.text)].join(' ').toLocaleLowerCase().includes(query))return [];
       return [describe({key:(row.dynamic?'dynamic:':'buff:')+row.id,kind:'buff',row,label,category:row.category,details})];
     });
     const priority=describeRows(order.priority);
     priorityControls=reconcileKeyedRows(priorityBody,priority,priorityControls,create,update);
     separator.hidden=!priority.length;
     for(const tab of tabs.querySelectorAll('[data-buff-category]')){const pressed=String(tab.dataset.buffCategory===regularBuffCategory);if(tab.getAttribute('aria-pressed')!==pressed)tab.setAttribute('aria-pressed',pressed);}
     const regular=[];
     // Concentrated meal presets are useful shortcuts before the ordinary list.
     if(regularBuffCategory==='all'||regularBuffCategory==='food'){
       for(const preset of order.presets??[]){
         const members=preset.memberIds??[],rows=members.map(id=>byId.get(id)).filter(Boolean);
         if(rows.length!==members.length)continue;
         const label=preset.label;
         if(![label,'food',categoryName('food'),...rows.map(row=>row.label)].join(' ').toLocaleLowerCase().includes(query))continue;
         const details=[{kind:'muted',text:ui.t('effectTip.seconds',{value:preset.seconds})},{kind:'heading',text:ui.t('workspace.buffPresetMembers')}];
         for(const row of rows){details.push({kind:'heading',text:row.label});details.push(...buffTooltipLines(row,{t:ui.t,english,nested:true,presetSeconds:preset.seconds,monsterName}));}
         if(preset.unmodeledEffects?.length){
           details.push({kind:'heading',text:ui.t('workspace.buffPresetUnmodeled')});
           for(const effect of preset.unmodeledEffects)details.push({kind:'muted',text:effect.label+' · '+ui.t('effectTip.seconds',{value:effect.seconds})});
         }
         regular.push(describe({key:'preset:'+preset.itemId,kind:'preset',itemId:preset.itemId,members,label,category:'food',details}));
       }
     }
     regular.push(...describeRows(regularBuffCategory==='all'?order.regular:order.regular.filter(row=>row.category===regularBuffCategory)));
     // Other supplementary controls follow the original Buff catalog.
     for(const row of movementBuffRows(allRows,movementPolicy)){
       if(regularBuffCategory!=='all'&&row.category!==regularBuffCategory)continue;
       const label=ui.t(row.label),category=categoryName(row.category);
       if(![label,category,ui.t('movement.label')].join(' ').toLocaleLowerCase().includes(query))continue;
       const details=[{kind:'muted',text:ui.t(row.detail)}];
       regular.push(describe({key:'movement:'+row.key+':'+row.value,kind:'movement',row,label,category:row.category,details}));
     }
     // Keep uncommon target-state toggles after familiar regular Buffs.
     if(regularBuffCategory==='all'||regularBuffCategory==='skill'){
       for(const row of conditions){
         const label=ui.t('workspace.buffCondition.'+row.key),skills=row.skills.map(skill=>skill.name).join('、');
         if(![label,skills,categoryName('skill')].join(' ').toLocaleLowerCase().includes(query))continue;
         regular.push(describe({key:'target-condition:'+row.key,kind:'target-condition',condition:row.key,label,category:'skill',details:[{kind:'muted',text:skills?ui.t('workspace.buffCondition.skills',{skills}):ui.t('workspace.buffCondition.applies')}]}));
       }
     }
     regularControls=reconcileKeyedRows(regularBody,regular,regularControls,create,update);
   }
   filter.addEventListener('input',fill);body.addEventListener('buff-order-changed',fill);
   fill();return [ui.element('div',{class:'buff-search-sticky native-inline'},[filter,ui.button(ui.t('workspace.clearAllBuffs'),()=>{controllers.workspace.commit(clearAllBuffSelections);refreshSelection();})]),body];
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
   fill();return [filter,body];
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
   const cache=state.catalog.sourceCache,key=JSON.stringify(ids.slice().sort()),old=cache.get(key);
   if(old){callback(old);return;}
   const generation=cache.generation;
   cache.read(key,async()=>{const data=await state.host.client.itemSources(ids.slice(0,64));return ids.length>64?{...data,truncated:true}:data;}).then(data=>{
     if(data!==undefined&&generation===cache.generation)callback(data);
   }).catch(()=>{});
  }
  function updateEffectPreview(){
   if(!document.getElementById('source-current_effect')||!state.host.status?.catalogReady)return;
   if(state.selection.slot===null){clearEffectPreview(state);paintEvaluatedEffects();return;}
   const project=current(state.workspace),session=searchSession(state.sessions.search,project);
   const row=session.page?.rows.find(r=>r.id===state.selection.preview?.id&&r.kind===state.selection.preview?.kind);
   if(!row||!['equipment','card','enchant'].includes(row.kind)){clearEffectPreview(state);paintEvaluatedEffects();return;}
   const key=JSON.stringify([project.id,project.nativeId??null,project.draft,state.selection.slot,state.selection.socket,row.id,row.kind]);
   if(state.projection.effectPreview?.key===key)return;
   clearEffectPreview(state);
   const temp={id:project.id,draft:structuredClone(project.draft),past:[],future:[]};
   if(!applyCatalogSelection(temp,state.selection.slot,session,row)){clearEffectPreview(state);paintEvaluatedEffects();return;}
   const entry={key,project,slot:state.selection.slot,socket:state.selection.socket,id:row.id,data:null};state.projection.effectPreview=entry;
   entry.timer=setTimeout(async()=>{
     if(state.projection.effectPreview!==entry||current(state.workspace)!==project)return;
     try{const data=await state.host.client.characterStats(temp.draft,project.nativeId??null);if(state.projection.effectPreview===entry&&current(state.workspace)===project&&state.selection.slot===entry.slot&&state.selection.socket===entry.socket&&state.selection.preview?.id===entry.id){entry.data=data;paintEvaluatedEffects();}}
     catch(error){if(state.projection.effectPreview===entry){entry.error=error.message;paintEvaluatedEffects();}}
   },100);
  }
  function paintEvaluatedEffects(){
   const project=current(state.workspace),entry=visualProjection(state.projection.character.get(project.id),projectionKey(project)),data=entry?.data,effects=data?.effects;
   const currentNode=document.getElementById('source-current_effect'),sets=document.getElementById('source-set_effect'),total=document.getElementById('source-total_effect');
   function fill(node,rows,groups=null,memberId=null){
     if(!node)return;
     node.setAttribute('aria-busy',String(!!entry?.pending));
     const signature=JSON.stringify([state.settings.locale,hidePhysicalEffects,hideMagicEffects,showEffectSources,node===total?state.projection.totalEffectQuery:'',entry?.error??'',data?.complete,effects?.truncated,memberId]);
     if(node.effectRows===rows&&node.effectGroups===groups&&node.effectPresentation===signature)return;
     node.effectRows=rows;node.effectGroups=groups;node.effectPresentation=signature;
     const english=state.settings.locale==='en-US';
     const renderRows=rows=>(rows??[]).filter(row=>!(hidePhysicalEffects&&row.category==='physical')&&!(hideMagicEffects&&row.category==='magical')).flatMap(row=>{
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
     const rendered=renderRows(rows);
     for(const set of activeSetGroups(groups,memberId)){
       const groupRows=renderRows(set.rows);
       if(!groupRows.length)continue;
       rendered.push(ui.element('section',{class:'effect-group','data-set-id':set.id},[
         ui.element('div',{class:'effect-group-title',title:ui.t('workspace.setId',{id:set.id}),text:activeSetTitle(set,ui.t)}),
         ...groupRows
       ]));
     }
     node.replaceChildren(...rendered);
     if(entry?.error)node.append(ui.element('p',{class:'notice',text:ui.t('log.incomplete')}));
     else if(data&&!effects)node.append(ui.element('p',{class:'notice',text:ui.t('calc.unavailable')}));
     else if(effects?.truncated)node.append(ui.element('p',{class:'notice',text:ui.t('workspace.sourceTruncated')}));
     if(data&&!data.complete)node.append(ui.element('p',{class:'muted',text:ui.t('log.incomplete')}));
   }
   if(currentNode){
     const focus=state.selection.slot===null&&state.selection.effectFocus?.projectId===project.id?state.selection.effectFocus:null;
     const slot=focus?.slot??state.selection.slot,socket=focus?focus.socket:state.selection.socket;
     const preview=!focus&&slot!==null&&state.projection.effectPreview?.project===project?state.projection.effectPreview:null,shown=preview?.data?.effects??effects;
     const selectedId=focus?focus.id:state.selection.preview?.id??(socket===null?project.draft.equipment[slot]?.itemId:project.draft.equipment[slot]?.cards?.[socket]??project.draft.equipment[slot]?.enchants?.[socket]??project.draft.slotEnchants?.find(record=>record.slot===slot&&record.socket===socket)?.itemId);
     const kind=focus?.kind??state.selection.preview?.kind;
     const selectedItem=findItemEffect(shown?.items,{slot,socket,id:selectedId,kind});
     fill(currentNode,selectedItem?.rows??(!shown?.items?shown?.slots?.find(s=>Number(s.slot)===slot)?.rows:[])??[],selectedItem?shown?.sets:null,selectedId??null);
     if(preview&&!preview.data)currentNode.textContent=preview.error??ui.t('catalog.loading');
   }
   if(sets)fill(sets,effects?.sets?null:effects?.setTotal,effects?.sets);
   if(total)fill(total,effects?.total??[]);
  }
  function refreshSourceView(){
   const row=state.selection.preview;
   const raw=document.getElementById('raw-item'),setList=document.getElementById('selected-set-list');
   const sourceSelected=row&&['equipment','card','enchant','unknown'].includes(row.kind??'equipment');
   if(!sourceSelected){if(raw)raw.textContent=ui.t('workspace.notImplemented');if(setList)setList.textContent='';}
   if(sourceSelected&&(raw||setList))sourceReport([row.id],data=>{
     if(state.selection.preview?.id!==row.id)return;
     const item=data.items[0];
     if(raw?.isConnected)raw.textContent=item?.rawProgram.join('\n')??'';
     if(setList?.isConnected)setList.textContent=(data.truncated?ui.t('workspace.sourceTruncated')+'\n':'')+formatSetRequirements(data.sets,ui.t);
   });
   updateEffectPreview();paintEvaluatedEffects();
  }
  function castStatus(){
   const node=castStatusView({element:ui.element,t:ui.t,button:ui.button,mode:state.settings.castMode,onMode:mode=>{
     state.settings.castMode=mode;writePreference(CAST_MODE_KEY,mode);
     const panel=document.querySelector('.native-cast'),content=panel?.querySelector('#cast-status-content');
     if(panel&&content){panel.dataset.mode=mode;const project=current(state.workspace);paintCastStatus(content,visualProjection(state.projection.character.get(project.id),projectionKey(project)),mode,{element:ui.element,t:ui.t});}
   }});
   node.append(movementStatusView({element:ui.element,t:ui.t}));
   node.dataset.mode=state.settings.castMode;node.dataset.locale=state.settings.locale;return node;
  }
  let showRawEffects=false;
  let showEffectSources=true;
  let hidePhysicalEffects=false;
  let hideMagicEffects=false;
  function rawView(){return ui.element('section',{class:'native-effects','data-locale':state.settings.locale},[...(showRawEffects?[ui.element('div',{class:'native-section-label',text:ui.t('workspace.rawEffects')}),ui.element('div',{class:'native-textbox',id:'raw-item',text:ui.t('workspace.notImplemented')}),ui.element('div',{class:'native-textbox',text:ui.t('workspace.notImplemented')})]:[]),ui.element('div',{class:'native-section-label',text:ui.t('workspace.effectParse')})]);}
  function resultFilters(){return ui.element('div',{class:'native-result-filters','data-locale':state.settings.locale},[
   ui.check(ui.t('workspace.hideRaw'),!showRawEffects,v=>{showRawEffects=!v;const previous=document.querySelector('.native-effects');if(previous)previous.replaceWith(rawView());refreshSourceView();}),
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
