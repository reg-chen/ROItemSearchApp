import {readdir,readFile,writeFile} from 'node:fs/promises';
import {resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {normalizeSkin} from '../ui/state/theme-model.js';

const root=resolve(dirname(fileURLToPath(import.meta.url)),'../../..');
const source=resolve(root,'skins');
const files=(await readdir(source)).filter(name=>name.endsWith('.json')).sort();
const skins=[];
for(const file of files){
  const raw=JSON.parse(await readFile(resolve(source,file),'utf8'));
  const skin=normalizeSkin(raw);
  if(!skin||skin.id+'.json'!==file||skins.some(x=>x.id===skin.id))throw new Error('Invalid preset: '+file);
  skins.push(skin);
}
await writeFile(resolve(root,'rust/desktop/ui/presentation/skin-presets.js'),'// Generated from repository skins/*.json by npm run prepare-skins. Do not edit.\nexport const presets = '+JSON.stringify(skins,null,2)+';\n','utf8');
