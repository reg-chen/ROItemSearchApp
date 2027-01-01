import {readPreference,readJsonPreference} from '../state/ui-preferences.js';
// Shared per-application state. Controller-private timers and scratch values stay with their owner.
import {createCatalogScope} from '../state/scoped-cache.js';
import {createProjectScope,disposeTimer} from '../state/project-scope.js';
import {createDisplayNameResolver} from '../state/display-names.js';
import {newDamageComparison} from '../state/damage-comparison.js';
import {newDefenseComparison} from '../state/defense-comparison.js';
import {enhancementPreviews} from '../state/native-project.js';
import {DEFAULT_LOCALE} from '../presentation/strings.js';
import {newWorkspace} from '../state/workspace.js';
import {defaultLayout,restoreLayout} from '../state/layout.js';
export {LOCALE_KEY} from '../presentation/locale-preference.js';
import {readLocale} from '../presentation/locale-preference.js';
export const LAYOUT_KEY='ro-desktop-layout-v1';
export const REPORT_MODE_KEY='ro-desktop-report-mode-v1';
export const CAST_MODE_KEY='ro-desktop-cast-mode-v1';
export function createWorkspaceState(){
 const projectScope=createProjectScope(),catalogScope=createCatalogScope();
 const runeCache=catalogScope.cache(1),skillCache=catalogScope.cache(1);
 const state={
  projectScope,
  settings:{
   locale:DEFAULT_LOCALE,
   layout:defaultLayout(),
   castMode:'bar',
   reportModes:{damage:'text',defense:'text'},
  },
  workspace:newWorkspace(),
  comparison:newDamageComparison(),
  defenseComparison:newDefenseComparison(),
  sessions:{
   analysis:projectScope.map(),
   search:projectScope.map(),
   functions:projectScope.map({slot:true}),
  },
  host:{
   client:null,
   status:null,
   busy:false,
   message:'',
  },
  projection:{
   buffOrder:projectScope.map(),
   character:projectScope.map({dispose:disposeTimer}),
   damageChoice:projectScope.map(),
   damageFilters:projectScope.map(),
   damageGroups:projectScope.map(),
   mergeBonuses:false,
   triggers:projectScope.map(),
   effectPreview:null,
   totalEffectQuery:'',
  },
  catalog:{
   scope:catalogScope,
   enhancements:enhancementPreviews(),
   enchantSlots:catalogScope.cache(),
   lapineTargets:catalogScope.cache(),
   generatedNotes:new WeakMap(),
   activeEnchant:null,
   activeLapine:null,
   querySequence:0,
   skillCache,
   get customSkillRows(){return skillCache.get('rows')??[];},
   displayNames:createDisplayNameResolver(()=>state.host.client,catalogScope),
   presetNames:projectScope.map({slot:true}),
   legacyPresetOrigins:projectScope.map({slot:true}),
   runeCache,
   get runeRows(){return runeCache.get('rows')??[];},
   sourceCache:catalogScope.cache(40),
  },
  selection:{
   slot:null,
   socket:null,
   preview:null,
   effectFocus:null,
  },
 };
 projectScope.register(id=>state.catalog.enhancements.release(id));
 state.settings.locale=readLocale();
 state.settings.layout=restoreLayout(readJsonPreference(LAYOUT_KEY));
 if(readPreference(CAST_MODE_KEY)==='text')state.settings.castMode='text';
 const modes=readJsonPreference(REPORT_MODE_KEY);for(const k of ['damage','defense'])if(modes?.[k]==='ui')state.settings.reportModes[k]='ui';
 return state;
}
