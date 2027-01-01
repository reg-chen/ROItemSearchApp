import baseZhTW from './locales/zh-TW.js';
import baseEnUS from './locales/en-US.js';
import {replayZhTW,replayEnUS} from './locales/replay.js';
import {workspaceZhTW,workspaceEnUS} from './locales/workspace.js';
import {functionEditorZhTW,functionEditorEnUS} from './locales/function-editor.js';
import {lapineProbabilityZhTW,lapineProbabilityEnUS} from './locales/lapine-probability-editor.js';
import {calculationZhTW,calculationEnUS} from "./locales/calculation.js";
import {skillTreeZhTW,skillTreeEnUS} from "./locales/skill-tree.js";
import {monsterWindowZhTW,monsterWindowEnUS} from "./locales/monster-window.js";
import {effectTooltipZhTW,effectTooltipEnUS} from "./locales/effect-tooltip.js";
import {comparisonZhTW,comparisonEnUS} from "./locales/comparison.js";
import {skillRuleFormZhTW,skillRuleFormEnUS} from './locales/skill-rule-form.js';
import {characterStatsZhTW,characterStatsEnUS} from './locales/character-stats.js';
import {itemWindowZhTW,itemWindowEnUS} from './locales/item-window.js';
import {petZhTW,petEnUS} from './locales/pet.js';
const zhTW={...petZhTW,...itemWindowZhTW,...baseZhTW,...characterStatsZhTW,...replayZhTW,...workspaceZhTW,...functionEditorZhTW,...lapineProbabilityZhTW,...calculationZhTW,...skillTreeZhTW,...monsterWindowZhTW,...effectTooltipZhTW,...comparisonZhTW,...skillRuleFormZhTW},enUS={...petEnUS,...itemWindowEnUS,...baseEnUS,...characterStatsEnUS,...replayEnUS,...workspaceEnUS,...functionEditorEnUS,...lapineProbabilityEnUS,...calculationEnUS,...skillTreeEnUS,...monsterWindowEnUS,...effectTooltipEnUS,...comparisonEnUS,...skillRuleFormEnUS};

// Register additional locales here; UI routing, numeric IDs and data contracts
// never use translated strings as keys.
export {zhTW,enUS};
export const DEFAULT_LOCALE='zh-TW';
export const locales=Object.freeze({
  'zh-TW':{name:'繁體中文',strings:zhTW},
  'en-US':{name:'English',strings:enUS}
});
export function normalizeLocale(value){
  return typeof value==='string'&&Object.hasOwn(locales,value)?value:DEFAULT_LOCALE;
}
export function translate(locale,key,params={}){
  const selected=locales[normalizeLocale(locale)].strings;
  const fallback=locales[DEFAULT_LOCALE].strings;
  const value=Object.hasOwn(selected,key)?selected[key]:Object.hasOwn(fallback,key)?fallback[key]:key;
  return value.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g,(match,name)=>Object.hasOwn(params,name)?String(params[name]):match);
}
