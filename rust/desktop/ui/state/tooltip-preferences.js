// All tooltip groups share one atomic browser preference. The master checkbox
// is derived from the group selection, never stored as a second truth.
import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const TOOLTIP_KEY='ro-desktop-tooltip-groups-v1';
export const TOOLTIP_GROUPS=Object.freeze(['workspace','skillTable','itemLookup','monster','tools']);
const CHANGE='ro-tooltip-preference-change';
const normalize=value=>new Set(TOOLTIP_GROUPS.filter(group=>Array.isArray(value)&&value.includes(group)));
let sessionOverride=null;
export function readDisabledTooltips(storage){
 return storage===undefined&&sessionOverride!==null?new Set(sessionOverride):normalize(readJsonPreference(TOOLTIP_KEY,storage));
}
export function selectDisabledTooltips(current,group,disabled){
 const next=new Set(current);
 for(const id of group===null?TOOLTIP_GROUPS:TOOLTIP_GROUPS.filter(id=>id===group)){
  if(disabled)next.add(id);else next.delete(id);
 }
 return next;
}
export function writeDisabledTooltips(disabled,win=globalThis){
 const value=TOOLTIP_GROUPS.filter(group=>disabled.has(group));
 const saved=writeJsonPreference(TOOLTIP_KEY,value);
 sessionOverride=saved?null:normalize(value);
 // Same-window writes do not generate the native cross-window storage event.
 win.dispatchEvent?.(new CustomEvent(CHANGE,{detail:value}));
 return saved;
}
export function watchDisabledTooltips(win,update){
 const storage=e=>{
  if(e.key!==null&&e.key!==TOOLTIP_KEY)return;
  sessionOverride=null;
  let value;try{value=JSON.parse(e.newValue);}catch{}
  update(normalize(value));
 };
 const changed=e=>update(normalize(e.detail));
 win.addEventListener('storage',storage);
 win.addEventListener(CHANGE,changed);
 update(readDisabledTooltips());
 return ()=>{win.removeEventListener('storage',storage);win.removeEventListener(CHANGE,changed);};
}
export function watchTooltipEnabled(scope,win,update){
 return watchDisabledTooltips(win,disabled=>update(!disabled.has(scope)));
}
