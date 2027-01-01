import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const PNG_EXPORT_PREFERENCES_KEY='ro-desktop-png-export-v1';
export const PNG_EXPORT_STYLES=Object.freeze(['classic','compact','wide']);
export const PNG_EXPORT_MODES=Object.freeze(['report','combined','custom']);
export function readPngExportPreferences(storage){
 const saved=readJsonPreference(PNG_EXPORT_PREFERENCES_KEY,storage);
 return {
  style:PNG_EXPORT_STYLES.includes(saved?.style)?saved.style:'classic',
  mode:PNG_EXPORT_MODES.includes(saved?.mode)?saved.mode:'report'
 };
}
export function rememberPngExportChoice(choice,hasCover,storage){
 if(!PNG_EXPORT_STYLES.includes(choice?.style)||!PNG_EXPORT_MODES.includes(choice?.mode)||(!hasCover&&choice.mode!=='report'))return false;
 const previous=readPngExportPreferences(storage);
 return writeJsonPreference(PNG_EXPORT_PREFERENCES_KEY,{
  style:choice.mode==='custom'?previous.style:choice.style,
  mode:hasCover?choice.mode:previous.mode
 },storage);
}
