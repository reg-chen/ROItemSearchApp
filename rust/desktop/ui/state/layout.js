// Pure presentation layout. Tab IDs do not depend on their placement or locale.
export const COLUMN_IDS = Object.freeze(['left','center','right']);
export const DEFAULT_TABS = Object.freeze({
  left:Object.freeze(['character','equipment','buff']),
  center:Object.freeze(['search','function','triggers']),
  right:Object.freeze(['current_effect','set_effect','total_effect','damage','defense'])
});
export const DEFAULT_ACTIVE = Object.freeze({left:'character',center:'search',right:'current_effect'});
export const DEFAULT_COLUMNS = Object.freeze([20.35,35.57,44.08]);
export const MIN_WIDTHS = Object.freeze([290,300,300]);
const knownTabs = new Set(Object.values(DEFAULT_TABS).flat());

export function defaultLayout(){
  return {tabs:structuredClone(DEFAULT_TABS),active:{...DEFAULT_ACTIVE},widths:[...DEFAULT_COLUMNS]};
}

export function restoreLayout(raw){
  const fallback=defaultLayout();
  if(raw?.version!==1) return fallback;
  const tabs=raw.tabs;
  if(!tabs||!COLUMN_IDS.every(column=>Array.isArray(tabs[column]))) return fallback;
  const ids=COLUMN_IDS.flatMap(column=>tabs[column]);
  if(ids.length!==knownTabs.size||new Set(ids).size!==knownTabs.size||!ids.every(id=>knownTabs.has(id)))return fallback;
  const widths=raw.widths;
  const validWidths=Array.isArray(widths)&&widths.length===3&&widths.every(w=>Number.isFinite(w)&&w>0);
  return {
    tabs:Object.fromEntries(COLUMN_IDS.map(column=>[column,[...tabs[column]]])),
    active:Object.fromEntries(COLUMN_IDS.map(column=>[column,tabs[column].includes(raw.active?.[column])?raw.active[column]:tabs[column][0]??null])),
    widths:validWidths?widths.map(w=>100*w/widths.reduce((a,b)=>a+b,0)):fallback.widths
  };
}

export function tabColumn(layout,id){
  return COLUMN_IDS.find(column=>layout.tabs[column].includes(id));
}

export function moveTab(layout,id,target,before=null){
  const source=tabColumn(layout,id);
  if(!source||!COLUMN_IDS.includes(target))return false;
  if(before!==null&&!layout.tabs[target].includes(before))return false;
  if(before===id){layout.active[target]=id;return true;}
  const sourceIndex=layout.tabs[source].indexOf(id);
  layout.tabs[source].splice(sourceIndex,1);
  const targetIndex=before===null?layout.tabs[target].length:layout.tabs[target].indexOf(before);
  layout.tabs[target].splice(targetIndex,0,id);
  if(source!==target&&layout.active[source]===id){
    layout.active[source]=layout.tabs[source][Math.min(sourceIndex,layout.tabs[source].length-1)]??null;
  }
  layout.active[target]=id;
  return true;
}

// Use actual displayed pixel widths, not previously requested fractions: CSS
// min-width constraints may already have adjusted the latter.
export function resizeDivider(widths,index,delta){
  if(![0,1].includes(index)||widths.length!==3||!widths.every(w=>Number.isFinite(w)&&w>0)||!Number.isFinite(delta))return null;
  const pair=widths[index]+widths[index+1];
  if(pair<MIN_WIDTHS[index]+MIN_WIDTHS[index+1])return null;
  const first=Math.max(MIN_WIDTHS[index],Math.min(pair-MIN_WIDTHS[index+1],widths[index]+delta));
  const next=[...widths];next[index]=first;next[index+1]=pair-first;
  const total=next.reduce((a,b)=>a+b,0);
  return next.map(w=>w/total*100);
}
