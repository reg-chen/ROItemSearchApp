// Shared per-application state. Controller-private timers and scratch values stay with their owner.
import {createDisplayNameResolver} from '../state/display-names.js';
import {newDamageComparison,readComparison} from '../state/damage-comparison.js';
import {newDefenseComparison} from '../state/defense-comparison.js';
import {enhancementPreviews} from '../state/native-project.js';
import {DEFAULT_LOCALE,normalizeLocale} from '../presentation/strings.js';
import {newWorkspace} from '../state/workspace.js';
import {defaultLayout,restoreLayout} from '../state/layout.js';
export const LOCALE_KEY='ro-desktop-locale-v1';
export const LAYOUT_KEY='ro-desktop-layout-v1';
export const REPORT_MODE_KEY='ro-desktop-report-mode-v1';
export const CAST_MODE_KEY='ro-desktop-cast-mode-v1';
export function createWorkspaceState(){
 const state={
  settings:{
   locale:DEFAULT_LOCALE,
   layout:defaultLayout(),
   castMode:'bar',
   reportModes:{damage:'text',defense:'text'},
  },
  workspace:newWorkspace(),
  comparison:newDamageComparison(readComparison(globalThis.localStorage)),
  defenseComparison:newDefenseComparison(),
  sessions:{
   analysis:new Map(),
   search:new Map(),
   functions:new Map(),
  },
  host:{
   client:null,
   status:null,
   busy:false,
   message:'',
  },
  projection:{
   buffOrder:new Map(),
   character:new Map(),
   damageChoice:new Map(),
   damageFilters:new Map(),
   damageGroups:new Map(),
   mergeBonuses:false,
   triggers:new Map(),
   effectPreview:null,
   totalEffectQuery:'',
  },
  catalog:{
   enhancements:enhancementPreviews(),
   enchantSlots:new Map(),
   lapineTargets:new Map(),
   generatedNotes:new WeakMap(),
   activeEnchant:null,
   activeLapine:null,
   querySequence:0,
   customSkillRows:[],
   displayNames:createDisplayNameResolver(()=>state.host.client),
   presetNames:new Map(),
   legacyPresetOrigins:new Map(),
   namesEpoch:0,
   runeRows:[],
   sourceCache:new Map(),
  },
  selection:{
   slot:null,
   socket:null,
   preview:null,
  },
 };
 try{state.settings.locale=normalizeLocale(localStorage.getItem(LOCALE_KEY));}catch{/* Optional browser preferences. */}
 try{state.settings.layout=restoreLayout(JSON.parse(localStorage.getItem(LAYOUT_KEY)));}catch{/* Preview also works if storage is unavailable. */}
 try{if(localStorage.getItem(CAST_MODE_KEY)==='text')state.settings.castMode='text';}catch{}
 try{const modes=JSON.parse(localStorage.getItem(REPORT_MODE_KEY));for(const k of ['damage','defense'])if(modes?.[k]==='ui')state.settings.reportModes[k]='ui';}catch{}
 return state;
}
