import {readJsonPreference} from './ui-preferences.js';
import {presets} from '../presentation/skin-presets.js';
import {restoreAppearance} from './theme-model.js';
import {resolvePngPalette,reportPaintPalette} from './theme-images.js';
export const APPEARANCE_KEY='ro-desktop-appearance-v1';
export function readAppearance(storage){
 return restoreAppearance(readJsonPreference(APPEARANCE_KEY,storage),presets);
}
export function selectedSkin(appearance){
 return [...presets,...appearance.custom].find(s=>s.id===appearance.skinId)??presets.find(s=>s.id==='fluent');
}
let active=null;
export function setActiveAppearance(value){active=value;}
export function currentPngPalette(style,skillDefaults=null){
 return reportPaintPalette(style,resolvePngPalette(style,selectedSkin(active??readAppearance()).png?.[style]??{},skillDefaults));
}
