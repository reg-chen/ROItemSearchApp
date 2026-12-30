// Browser-local presentation preference (not a project or calculation field).
// Keep the existing storage key for backwards-compatible preferences.
import {DEFAULT_LOCALE,normalizeLocale} from './strings.js';
export const LOCALE_KEY='ro-desktop-locale-v1';

export function readLocale(storage){
 try{return normalizeLocale((storage===undefined?globalThis.localStorage:storage)?.getItem(LOCALE_KEY));}
 catch{return DEFAULT_LOCALE;}
}

export function writeLocale(value,storage){
 const locale=normalizeLocale(value);
 try{(storage===undefined?globalThis.localStorage:storage)?.setItem(LOCALE_KEY,locale);}
 catch{/* Optional browser preferences. The current window can still use its choice. */}
 return locale;
}
