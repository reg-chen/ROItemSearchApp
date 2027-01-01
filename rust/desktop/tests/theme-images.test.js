import test from 'node:test';
import assert from 'node:assert/strict';
import {PNG_PALETTES,PNG_STYLES,resolvePngPalette,reportPaintPalette,normalizePngPalettes} from '../ui/state/theme-images.js';
import {presets} from '../ui/presentation/skin-presets.js';
import {defaultAppearance,saveCustom,restoreAppearance} from '../ui/state/theme-model.js';
import {setActiveAppearance,currentPngPalette} from '../ui/state/appearance-storage.js';
import {hexToHsv,hsvToHex,validHex} from '../ui/presentation/color-picker.js';
test('every independent PNG palette persists and overrides without changing UI or other layouts',()=>{
 const a=defaultAppearance(),draft=structuredClone(presets[0]);draft.name='Images';
 draft.png=Object.fromEntries(PNG_STYLES.map((style,i)=>[style,Object.fromEntries(Object.keys(PNG_PALETTES[style]).map((key,j)=>[key,'#'+(0x112200+i*100+j).toString(16)]))]));
 saveCustom(a,presets,draft);
 const restored=restoreAppearance(JSON.parse(JSON.stringify(a)),presets);
 assert.deepEqual(restored,a);assert.deepEqual(restored.custom[0].light,presets[0].light);
 setActiveAppearance(restored);
 try{
  for(const style of PNG_STYLES){
   const flat=resolvePngPalette(style,draft.png[style]);
   assert.deepEqual(flat,draft.png[style]);
   assert.deepEqual(currentPngPalette(style),reportPaintPalette(style,flat));
  }
  assert.notEqual(currentPngPalette('classic').bg,currentPngPalette('compact').bg);
 }finally{setActiveAppearance(null);}
 assert.equal(normalizePngPalettes({classic:{bg:'url(evil)'}}),null);
 assert.equal(currentPngPalette('classic').bg,PNG_PALETTES.classic.bg);
});
test('hex and HSV picker conversion preserves exact RGB values',()=>{
 for(const hex of ['#000000','#ffffff','#ff0000','#00ff00','#0000ff','#123456','#e0f012','#af83d4','#00a4bb']){
  assert.equal(hsvToHex(hexToHsv(hex)),hex);
 }
 for(const bad of ['#f00','red','url(evil)','#12345678'])assert.equal(validHex(bad),false);
});

test('every UI and PNG color role has a localized scope explanation',async()=>{
 const {COLOR_FIELDS}=await import('../ui/state/theme-colors.js');
 const {locales}=await import('../ui/presentation/strings.js');
 const keys=[...new Set([...COLOR_FIELDS.map(k=>'skinTip.'+(k.startsWith('series')?'series':k)),...PNG_STYLES.flatMap(s=>Object.keys(PNG_PALETTES[s]).map(k=>'pngTip.'+k))])];
 for(const locale of ['zh-TW','en-US'])for(const key of keys){
  const value=locales[locale].strings[key];assert.equal(typeof value,'string',locale+' '+key);assert.ok(value.trim().length>4,locale+' '+key);
 }
});
