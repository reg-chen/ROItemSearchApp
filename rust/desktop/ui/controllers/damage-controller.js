import {writeJsonPreference} from '../state/ui-preferences.js';
// Damage/defense controls, skill choices and existing comparison workflow.
import {monsterScope,manualTarget,TARGET_CATEGORIES} from '../state/monster-window.js';
import {displayedDamageComparison,maximizeComparison} from '../state/damage-comparison.js';
import {damageReport,defenseReport} from '../views/calculation.js';
import {visibleDefenseComparison} from '../state/defense-comparison.js';
import {REPORT_MODE_KEY} from './workspace-state.js';
import {SPECIAL_DAMAGE_KEYS,betelgeuseVisible,selectDamageSkill,setBetelgeuse,skillMetadata,visibleWeights} from '../state/damage-inputs.js';
import {filterSkillChoices,skillChoices} from '../state/skill-choices.js';
import {current} from '../state/workspace.js';
import {comparisonSource} from '../state/analysis-drafts.js';
import {addWorkspaceIcon} from '../presentation/workspace-icons.js';

export function createDamageController({state,ui,controllers}){
  function comparedDamageReport(raw,entry){
   const baseline=displayedDamageComparison(state.comparison,entry);
   return baseline?.worksheet?damageReport(baseline.current,ui.t,state.settings.locale==='en-US',baseline.worksheet):raw;
  }
  function comparedDefenseReport(raw,entry){
   const pair=visibleDefenseComparison(state.defenseComparison,entry);
   if(!pair?.worksheet)return raw;
   const report=defenseReport(pair.current,ui.t,state.settings.locale==='en-US',pair.worksheet);
   if(!pair.complete&&entry?.data?.complete)report.push({kind:'message',text:ui.t('tool.incomplete')});
   return report;
  }
  async function saveDefenseComparison(project){
   const host=state.host.client,c=state.defenseComparison;
   if(!host?.defenseBaseline||c.busy||current(state.workspace)!==project)return;
   c.busy=true;
   try{
     if(!await controllers.project.promptWorkspace('save_defense_baseline','workspace.confirmDefenseBaseline')||current(state.workspace)!==project)return;
     c.serial++;c.request=null;
     controllers.workspace.renderTabs(['defense']);
     c.baseline=await host.defenseBaseline.save(comparisonSource(project));
     c.shown=new WeakMap();
     c.continuous=true;
     state.host.message=ui.t('workspace.defenseCompareSaved');
   }catch(error){state.host.message=error.message??String(error);}
   finally{
     c.busy=false;
     controllers.workspace.renderTabs(['defense']);
     controllers.workspace.renderStatus();
     const active=current(state.workspace),entry=controllers.projection.activeProjection(active);
     if(c.continuous&&entry?.data)void synchronizedDefense(active,entry);
   }
  }
  async function synchronizedDefense(project,entry,manual=false){
   const c=state.defenseComparison,host=state.host.client?.defenseBaseline;
   if(c.busy||!c.baseline||!host||!entry?.data?.calculation?.defense||entry.pending||!manual&&!c.continuous)return;
   const key=entry.key;
   if(current(state.workspace)!==project||controllers.projection.projectionKey(project)!==key)return;
   if(!manual&&(c.shown.has(entry.data)||c.request?.data===entry.data&&c.request?.serial===c.serial))return;
   const serial=++c.serial,baseline=c.baseline;
   c.request={data:entry.data,serial};
   const valid=()=>c.serial===serial&&c.baseline===baseline&&current(state.workspace)===project&&controllers.projection.projectionKey(project)===key;
   try{
     const pair=await host.compare(comparisonSource(project));
     if(!valid())return;
     c.shown.set(entry.data,pair);
     controllers.projection.paintCharacterProjection();
     if(!pair.complete){state.host.message=ui.t('tool.incomplete');controllers.workspace.renderStatus();}
   }catch(error){if(valid()){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}}
   finally{if(c.request?.serial===serial)c.request=null;}
  }
  function runDefenseComparison(project){
   const entry=controllers.projection.activeProjection(project),c=state.defenseComparison;
   if(!c.baseline){state.host.message=ui.t('workspace.compareMissing');controllers.workspace.renderStatus();return;}
   if(!entry?.data?.calculation?.defense||entry.pending){state.host.message=ui.t('workspace.damagePending');controllers.workspace.renderStatus();return;}
   void synchronizedDefense(project,entry,true);
  }
  function continuousDefenseComparison(project,value){
   const c=state.defenseComparison;
   c.continuous=value;
   if(!value){c.serial++;c.request=null;return;}
   void synchronizedDefense(project,controllers.projection.activeProjection(project));
  }
  async function saveDamageComparison(project){
   const host=state.host.client,c=state.comparison;
   if(!host?.damageBaseline||c.busy||current(state.workspace)!==project)return;
   c.busy=true;
   try{if(!await controllers.project.promptWorkspace('save_baseline','workspace.confirmCompareBaseline')||current(state.workspace)!==project){c.busy=false;return;}}catch(error){c.busy=false;state.host.message=error.message??String(error);controllers.workspace.renderStatus();return;}
   c.continuous=false;c.syncSerial++;
   // Original benchmark always selects both maximum-value buffs before evaluating.
   controllers.workspace.commit(maximizeComparison,true);
   controllers.workspace.renderTabs(['damage']);
   const source=comparisonSource(project);
   try{
     c.baseline=await host.damageBaseline.save(source);
     c.shown=new WeakMap();
     state.host.message=ui.t('workspace.compareSaved');
     c.continuous=true;
     const active=current(state.workspace);state.projection.character.delete(active.id);controllers.projection.updateCharacterProjection();
   }catch(error){state.host.message=error.message??String(error);}
   finally{c.busy=false;controllers.workspace.renderTabs(['damage']);controllers.workspace.renderStatus();}
  }
  async function synchronizedDamage(project,entry,manual=false){
   const c=state.comparison;
   if(c.busy||!c.baseline||!state.host.client?.damageBaseline||!entry?.data?.calculation?.damage||!manual&&!c.continuous)return;
   if(!c.baseline.syncAvailable){if(manual){state.host.message=ui.t('workspace.compareMissing');controllers.workspace.renderStatus();}return;}
   if(!manual&&(c.shown.get(entry.data)?.current||c.syncRequest?.data===entry.data&&c.syncRequest?.serial===c.syncSerial))return;
   const serial=++c.syncSerial,key=entry.key,baseline=c.baseline,sync=c.sync;c.syncRequest={data:entry.data,serial};
   try{
    const pair=await (sync?state.host.client.damageBaseline.sync:state.host.client.damageBaseline.compare)(comparisonSource(project));
    if(c.syncSerial!==serial||c.sync!==sync||c.baseline!==baseline||current(state.workspace)!==project||controllers.projection.projectionKey(project)!==key)return;
    c.shown.set(entry.data,{calculation:pair.baseline,current:pair.current,worksheet:pair.worksheet,complete:pair.complete});
    controllers.projection.paintCharacterProjection();
    if(!pair.complete){state.host.message=ui.t('tool.incomplete');controllers.workspace.renderStatus();}
   }catch(error){if(c.syncSerial===serial&&current(state.workspace)===project&&controllers.projection.projectionKey(project)===key){state.host.message=error.message??String(error);controllers.workspace.renderStatus();}}
   finally{
    if(c.syncRequest?.serial===serial){
      c.syncRequest=null;
      // On failure, release the previous displayed pair and show the new
      // actual calculation instead of leaving a stale comparison onscreen.
      if(!c.shown.has(entry.data)&&current(state.workspace)===project&&controllers.projection.projectionKey(project)===key)controllers.projection.paintCharacterProjection();
    }
   }
  }
  function runDamageComparison(project){
   const entry=controllers.projection.activeProjection(project),c=state.comparison;
   if(!c.baseline){state.host.message=ui.t('workspace.compareMissing');controllers.workspace.renderStatus();return;}
   if(!entry?.data?.calculation?.damage||entry.pending){state.host.message=ui.t('workspace.damagePending');controllers.workspace.renderStatus();return;}
   void synchronizedDamage(project,entry,true);
  }
  function setDamageSync(project,value){
   const c=state.comparison;c.sync=value;c.syncSerial++;
   const entry=controllers.projection.activeProjection(project);if(entry?.data)c.shown.delete(entry.data);
   if(c.continuous&&entry?.data){
     void synchronizedDamage(project,entry);
   }
   controllers.projection.paintCharacterProjection();
  }
  function damageChoicesKey(project){return JSON.stringify([project.draft.jobId,project.draft.skills??[]]);}
  function paintDamageChoices(){
   const reduction=document.querySelector('[data-damage-reduction]');if(reduction){const value=String(current(state.workspace).draft.combatSettings?.damage_multiplier_percent??100);if(reduction.value!==value)reduction.value=value;}
   const select=document.querySelector('[data-damage-skill]');if(!select)return;
   const project=current(state.workspace),entry=controllers.projection.activeProjection(project),cached=state.projection.damageChoice.get(project.id),source=entry?.data?.damageSkills??(cached?.key===damageChoicesKey(project)?cached.rows:[]),groups=skillChoices(source,state.catalog.customSkillRows);
   const d=project.draft,chosen=filterSkillChoices(groups,d.attackSkill,d.attackLevel,state.projection.damageGroups.get(project.id),state.projection.damageFilters.get(project.id)??'');
   const optionSignature=JSON.stringify([state.settings.locale,chosen.blocks,chosen.available]);
   if(select.dataset.optionSignature!==optionSignature){
     select.dataset.optionSignature=optionSignature;
     select.replaceChildren(...(chosen.available?[]:[ui.element('option',{value:'',text:ui.t('skills.choose')})]),...chosen.blocks.map(block=>ui.element('optgroup',{label:ui.t('skills.block.'+block.id)},block.rows.map(row=>ui.element('option',{value:row.key,text:row.name+' #'+row.id+' Lv.'+row.level+(row.source==='custom'?' ('+ui.t('skills.custom')+')':'')+(row.formulaAvailable===false?' — '+ui.t('workspace.formulaUnavailable'):'')})))));
   }
   const selection=chosen.selected?.key??'';if(select.value!==selection)select.value=selection;
   const level=document.getElementById('damage-skill-level');if(level){if(document.activeElement!==level)level.value=chosen.available?String(d.attackLevel??chosen.selected.level):'';level.disabled=!chosen.available;level.max=String(chosen.maximum);}
   const note=document.getElementById('damage-skill-status');if(note)note.textContent=entry?.error??(!entry?.data&&d.jobId?ui.t('catalog.loading'):d.attackSkill&&!chosen.available?ui.t('skills.stale'):'');
  }
  function damageSkillSelector(){
   const select=ui.element('select',{'data-damage-skill':'1','aria-label':ui.t('skills.damageSelect'),onchange:e=>{const [id,level,group]=e.target.value?JSON.parse(e.target.value):[null,null,null];const project=current(state.workspace);if(group)state.projection.damageGroups.set(project.id,group);else state.projection.damageGroups.delete(project.id);controllers.workspace.commit(draft=>selectDamageSkill(draft,id,level,skillMetadata(state.catalog.customSkillRows,id)),true);}});
   return [select];
  }
  const targetCodes=TARGET_CATEGORIES;
  function combatPatch(key,value,rerender=false){
   controllers.workspace.commit(x=>{x.combatSettings??={};x.combatSettings[key]=value;},rerender);
  }
  function damageField(key,control){return ui.element('label',{class:'field'},[ui.element('span',{text:ui.t(key)}),control]);}
  function targetBar(project,key){
   const d=project.draft,combat=d.combatSettings??{},target=manualTarget(combat);
   const label=d.targetId?(state.catalog.displayNames.peek('monster',d.targetId)??combat.monster?.name??'#'+d.targetId):ui.t('monster.manual');
   const category=k=>ui.t('target.'+TARGET_CATEGORIES[k][target[k]]);
   const text=[label,category('size'),category('element')+' '+target.element_lv,category('race'),category('class')].join(' · ');
   const open=mode=>state.host.client?.monsterWindow?.open(monsterScope(project,key==='defense'?'defense':'damage',mode)).catch(error=>{state.host.message=error.message??String(error);controllers.workspace.renderStatus();});
   const edit=ui.button(ui.t('monster.editor'),()=>open('edit'));
   const lookup=ui.button(ui.t('workspace.monsterSearch'),()=>open('lookup'));
   lookup.classList.add('damage-monster-button');if(d.targetId)lookup.dataset.monsterId=String(d.targetId);
   return ui.element('div',{class:'target-editor-bar'},[ui.element('span',{class:'target-editor-summary',text,title:text,...(d.targetId?{'data-target-name':String(d.targetId),'data-target-categories':text.slice(label.length)}:{})}),edit,lookup]);
  }
  function calculationDisplaySelect(kind){
   const select=ui.element('select',{'aria-label':ui.t('calc.displayMode'),onchange:e=>{
     state.settings.reportModes[kind]=e.target.value==='ui'?'ui':'text';
     writeJsonPreference(REPORT_MODE_KEY,state.settings.reportModes);
     controllers.projection.paintCharacterProjection();
   }},['ui','text'].map(mode=>ui.element('option',{value:mode,text:ui.t('calc.display.'+mode)})));
   select.value=state.settings.reportModes[kind];
   select.classList.add('calculation-display-select');return select;
  }
  function calculationOutput(kind){return ui.element('div',{class:'native-textbox results-text',id:'calculation-'+kind,role:'status',text:ui.t('calc.waiting')});}
  function damageReductionSelect(){
   const d=current(state.workspace).draft,c=d.combatSettings??{};
   const select=ui.element('select',{'data-damage-reduction':'','aria-label':ui.t('workspace.reduction'),onchange:e=>combatPatch('damage_multiplier_percent',Number(e.target.value),true)},[100,10,1,0.1].map(v=>ui.element('option',{value:v,text:v+'%'})));
   select.value=String(c.damage_multiplier_percent??100);return select;
  }
  function results(key){
   const d=current(state.workspace).draft,controls=[];
   if(key==='damage'||key==='defense'){
     const project=current(state.workspace),combat=d.combatSettings??{};
     const enemyBar=targetBar(project,key);
     if(key==='defense'){
       const c=state.defenseComparison,available=!!state.host.client?.defenseBaseline;
       const summary=ui.element('aside',{id:'survival-summary',class:'survival-summary native-textbox','data-selectable-output':'true'});
       const details=ui.element('details',{class:'survival-details',open:state.defenseDetailsOpen!==false,ontoggle:e=>{if(e.currentTarget.isConnected)state.defenseDetailsOpen=e.currentTarget.open;}},[
         ui.element('summary',{text:ui.t('workspace.defenseDetails')}),
         ui.element('div',{class:'survival-detail-content'},[
           ui.element('div',{class:'native-inline defense-detail-mode'},[calculationDisplaySelect('defense')]),
           calculationOutput('defense'),
           ui.element('div',{class:'damage-tools damage-separator'},[
             ui.button(ui.t('workspace.saveCompare'),()=>saveDefenseComparison(project),!available||c.busy),
             ui.check(ui.t('workspace.continuousCompare'),c.continuous,v=>continuousDefenseComparison(project,v),!available||!c.baseline||c.busy),
             ui.button(ui.t('workspace.runCompare'),()=>runDefenseComparison(project),!available||!c.baseline||c.busy)
           ])
         ])
       ]);
       return [enemyBar,summary,details];
     }
     const spec=skillMetadata(state.catalog.customSkillRows,d.attackSkill),formulaText=d.formulaOverride??spec?.formula??'';
     const filter=ui.element('input',{type:'search','aria-label':ui.t('workspace.skillFilter'),value:state.projection.damageFilters.get(project.id)??'',oninput:e=>{state.projection.damageFilters.set(project.id,e.target.value);paintDamageChoices();}});
     const attack=ui.element('select',{'aria-label':ui.t('workspace.attackElement'),onchange:e=>controllers.workspace.commit(x=>{x.combatSettings??={};x.combatSettings.attack_element=Number(e.target.value);x.combatSettings.attack_element_auto=false;},true)},targetCodes.element.map((name,id)=>ui.element('option',{value:id,text:ui.t('target.'+name)})));
     attack.value=String(combat.attack_element??(spec?.element<=9?spec.element:0));
     const hits=ui.element('input',{id:'calculation-hits',readOnly:true,'aria-label':ui.t('workspace.damageHits'),value:spec?.hits&&/^[-+]?\d+$/.test(spec.hits.trim())?spec.hits:ui.t('workspace.notImplemented'),title:spec?.hits??''});
     const formula=ui.element('input',{'aria-label':ui.t('workspace.skillFormula'),placeholder:ui.t('workspace.skillFormula'),value:formulaText,onchange:e=>controllers.workspace.commit(x=>x.formulaOverride=e.target.value||null,true)});
     controls.push(ui.element('div',{class:'damage-skill-controls'},[
       ui.element('label',{class:'field damage-filter'},[ui.element('span',{text:ui.t('workspace.skillFilter')}),ui.element('div',{class:'native-inline'},[filter,ui.button(ui.t('clear'),()=>{filter.value='';state.projection.damageFilters.delete(project.id);paintDamageChoices();filter.focus();})])]),
       ui.element('label',{class:'field damage-skill'},[ui.element('span',{text:ui.t('workspace.skillName')}),...damageSkillSelector()]),
       ui.element('label',{class:'field damage-level'},[ui.element('span',{text:ui.t('workspace.skillLevel')}),ui.element('input',{id:'damage-skill-level',type:'number',step:1,min:1,max:65535,value:d.attackLevel??'',onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')controllers.workspace.commit(x=>x.attackLevel=Number(e.target.value));}})]),
       damageField('workspace.attackElement',attack),damageField('workspace.damageHits',hits),
       ...visibleWeights(spec,formulaText).map(k=>ui.numberField(ui.t('workspace.weight.'+k),combat.skill_weights?.[k]??0,v=>{if(v!==null)controllers.workspace.commit(x=>{x.combatSettings??={};x.combatSettings.skill_weights??={};x.combatSettings.skill_weights[k]=v;});},0,1000000))
     ]));
     controls.push(ui.element('div',{class:'damage-formula-controls'},[damageField('workspace.skillFormula',formula),damageField('workspace.skillPercent',ui.element('input',{id:'calculation-percent',readOnly:true,value:'—','aria-label':ui.t('workspace.skillPercent')})),calculationDisplaySelect('damage')]));
     controls.push(ui.element('p',{id:'damage-skill-status',class:'muted damage-skill-status'}),calculationOutput('damage'));
     const comparison=state.comparison;
     controls.push(ui.element('div',{class:'damage-tools damage-separator'},[
       addWorkspaceIcon(ui.button(ui.t('workspace.multiCompare'),()=>controllers.tools.openTool('tool.compare')),'compare'),
       ui.button(ui.t('workspace.saveCompare'),()=>saveDamageComparison(project),!state.host.client?.damageBaseline||comparison.busy),
       ui.check(ui.t('workspace.continuousCompare'),comparison.continuous,v=>{comparison.continuous=v;if(!v){comparison.syncSerial++;comparison.syncRequest=null;controllers.projection.paintCharacterProjection();}},comparison.busy),
       ui.check(ui.t('workspace.syncCompare'),comparison.sync,v=>setDamageSync(project,v),comparison.busy||!comparison.baseline?.syncAvailable),
       ui.button(ui.t('workspace.runCompare'),()=>runDamageComparison(project),comparison.busy||!state.host.client?.analysis),
       ui.button(ui.t('workspace.editSkill'),controllers.tools.openFormulaEditor)
     ]));
     controls.push(ui.element('div',{class:'damage-special damage-separator'},SPECIAL_DAMAGE_KEYS.map(k=>ui.check(ui.t('workspace.special.'+k),combat.special?.[k]===true,v=>controllers.workspace.commit(x=>{x.combatSettings??={};x.combatSettings.special??={};x.combatSettings.special[k]=v;})))));
     if(betelgeuseVisible(combat)){
       const choose=(key,max)=>{const select=ui.element('select',{'aria-label':ui.t('workspace.'+key),disabled:!state.host.client?.betelgeuseReduction,onchange:async e=>{
         const value=Number(e.target.value),serial=controllers.projection.projectionKey(project);
         const stars=key==='betelgeuse_def'?value:Number(combat.betelgeuse_def??0),souls=key==='betelgeuse_soul'?value:Number(combat.betelgeuse_soul??0);
         try{const reduction=await state.host.client.betelgeuseReduction(stars,souls);if(current(state.workspace)===project&&controllers.projection.projectionKey(project)===serial)controllers.workspace.commit(x=>setBetelgeuse(x,key,value,reduction),true);}
         catch(error){state.host.message=error.message;controllers.workspace.renderStatus();controllers.workspace.renderTabs(['damage']);}
       }},Array.from({length:max+1},(_,i)=>ui.element('option',{value:i,text:i})));select.value=String(combat[key]??0);return damageField('workspace.'+key,select);};
       controls.push(ui.element('div',{class:'damage-target-attributes'},[choose('betelgeuse_def',5),choose('betelgeuse_soul',10),damageField('workspace.betelgeuse_reduction',ui.element('output',{text:String(combat.betelgeuse_reduction_percent??0)+'%'}))]));
     }
     controls.push(enemyBar,ui.element('div',{class:'damage-actions'},[addWorkspaceIcon(ui.button(ui.t('workspace.openRotation'),()=>controllers.tools.openTool('tool.rotation')),'damage'),ui.button(ui.t('workspace.calculate'),()=>{state.projection.character.delete(project.id);controllers.projection.updateCharacterProjection();})]));
     return controls;
   }

   if(key==='total_effect'){
     const search=ui.element('input',{id:'total-effect-search',type:'search','aria-label':ui.t('workspace.filterEffect'),placeholder:ui.t('workspace.filterEffect'),value:state.projection.totalEffectQuery,oninput:e=>{state.projection.totalEffectQuery=e.target.value;controllers.projection.paintEvaluatedEffects();}});
     return [ui.element('div',{class:'native-inline'},[search,ui.button(ui.t('clear'),()=>{search.value='';state.projection.totalEffectQuery='';controllers.projection.paintEvaluatedEffects();search.focus();})]),ui.element('div',{class:'native-textbox results-text',id:'source-'+key,text:''})];
   }
   return [ui.element('div',{class:'native-textbox results-text',id:'source-'+key,text:''})];
  }

  return {
   comparedDamageReport,
   comparedDefenseReport,
   synchronizedDefense,
   damageChoicesKey,
   damageReductionSelect,
   paintDamageChoices,
   results,
   synchronizedDamage
  };
}
