// Browser-local presentation preference (not a project or calculation field).
// Keep the existing storage key for backwards-compatible preferences.
import {normalizeLocale} from './strings.js';
import {readPreference,writePreference} from '../state/ui-preferences.js';
export const LOCALE_KEY='ro-desktop-locale-v1';

export function readLocale(storage){
 return normalizeLocale(readPreference(LOCALE_KEY,storage));
}
export function writeLocale(value,storage){
 const locale=normalizeLocale(value);
 writePreference(LOCALE_KEY,locale,storage);
 return locale;
}
