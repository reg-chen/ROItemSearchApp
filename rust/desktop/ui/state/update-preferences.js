// Presentation/intent preferences. Neither setting authorizes a release
// source, a download or an unverified binary.
import {readJsonPreference,writeJsonPreference} from './ui-preferences.js';
export const UPDATE_PREFERENCES_KEY='ro-desktop-update-preferences-v1';
const keys=['autoClose','autoCheckProgram'];
export function readUpdatePreferences(storage){
 const saved=readJsonPreference(UPDATE_PREFERENCES_KEY,storage);
 return Object.fromEntries(keys.map(k=>[k,saved?.[k]===true]));
}
export function writeUpdatePreference(key,enabled,storage){
 if(!keys.includes(key))return false;
 return writeJsonPreference(UPDATE_PREFERENCES_KEY,{...readUpdatePreferences(storage),[key]:enabled===true},storage);
}
