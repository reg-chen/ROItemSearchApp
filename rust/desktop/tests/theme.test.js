import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {presets} from '../ui/presentation/skin-presets.js';
import {COLOR_FIELDS,defaultAppearance,restoreAppearance,normalizeSkin,saveCustom,deleteCustom,effectiveMode,cssTokens,contrastRatio} from '../ui/state/theme-model.js';
const root=new URL('../../../skins/',import.meta.url);
test('packaged palettes exactly match the original skin files',async()=>{
  const files=(await readdir(root)).filter(f=>f.endsWith('.json')).sort();
  const source=await Promise.all(files.map(async f=>normalizeSkin(JSON.parse(await readFile(new URL(f,root),'utf8')))));
  assert.equal(source.length,6);
  assert.deepEqual(presets,source);
  for(const skin of presets)for(const mode of ['light','dark'])assert.equal(Object.keys(skin[mode]).length,COLOR_FIELDS.length);
});
test('custom clone, overwrite, save as separate, delete and restore',()=>{
  const state=defaultAppearance();
  const draft=structuredClone(presets[0]);draft.name='My skin';draft.dark.highlight='#112233';
  const custom=saveCustom(state,presets,draft);
  assert.equal(state.skinId,custom.id);
  assert.notEqual(presets[0].dark.highlight,'#112233');
  draft.name='Another skin';
  const second=saveCustom(state,presets,draft);
  assert.notEqual(second.id,custom.id);
  draft.dark.highlight='#abcdef';
  saveCustom(state,presets,draft,second.id);
  assert.equal(state.custom.length,2);
  assert.equal(state.custom[1].dark.highlight,'#abcdef');
  assert.deepEqual(restoreAppearance(JSON.parse(JSON.stringify(state)),presets),state);
  assert.ok(deleteCustom(state,second.id));
  assert.equal(state.skinId,'fluent');
  assert.equal(deleteCustom(state,'fluent'),false);
});
test('invalid colors/IDs and overwriting built-in skins rejected',()=>{
  const state=defaultAppearance(),draft=structuredClone(presets[0]);
  assert.throws(()=>saveCustom(state,presets,draft,'fluent'));
  draft.name='Custom';
  draft.light.window='url(https://example.com)';
  assert.equal(normalizeSkin(draft),null);
  assert.throws(()=>saveCustom(state,presets,draft));
  assert.deepEqual(restoreAppearance({version:1,skinId:'missing',mode:'invalid',custom:[draft]},presets),defaultAppearance());
});
test('mode independently follows system; exact tokens preserve palette colors',()=>{
  assert.equal(effectiveMode('system',true),'dark');
  assert.equal(effectiveMode('system',false),'light');
  assert.equal(effectiveMode('light',true),'light');
  const palette=presets.find(s=>s.id==='fluent').dark;
  const tokens=cssTokens(palette);
  assert.equal(tokens['--bg'],palette.window);
  assert.equal(tokens['--selected'],palette.highlighted);
});

test('all desktop windows share the control state stylesheet',async()=>{
  const ui=new URL('../ui/',import.meta.url);
  const presentation=new URL('presentation/',ui);
  for(const name of (await readdir(ui)).filter(name=>name.endsWith('.html'))){
    const html=await readFile(new URL(name,ui),'utf8');
    assert.match(html,/href="\.\/presentation\/style\.css"/,name);
  }
  const shared=await readFile(new URL('style.css',presentation),'utf8');
  assert.match(shared,/button\.button-primary\s*\{[^}]*--control-bg:var\(--accent\)[^}]*--control-fg:var\(--primary-text,var\(--selected\)\)/);
  assert.match(shared,/button:hover:not\(:disabled\)[^{]*\{[^}]*background:var\(--control-hover-bg\)[^}]*color:var\(--control-hover-fg\)/);
  for(const name of (await readdir(presentation)).filter(name=>name.endsWith('.css')&&name!=='style.css')){
    const css=await readFile(new URL(name,presentation),'utf8');
    assert.doesNotMatch(css,/button[^{}]*:(?:hover|active)\b[^{}]*\{/,name+' must use shared control states');
  }
});

test('shared primary and hover foregrounds remain readable in every built-in theme',()=>{
  for(const skin of presets)for(const mode of ['light','dark']){
    const p=skin[mode],tokens=cssTokens(p);
    assert.equal(tokens['--selected'],p.highlighted);
    assert.ok(contrastRatio(tokens['--accent'],tokens['--primary-text'])>=4.5,skin.id+' '+mode+' primary');
    assert.ok(contrastRatio(tokens['--subtle'],tokens['--hover-text'])>=4.5,skin.id+' '+mode+' hover');
    assert.ok(contrastRatio(p.tooltip,tokens['--tooltip-text'])>=4.5);
    assert.ok(contrastRatio(p.tooltip,tokens['--tooltip-muted'])>=4.5);
  }
  const p={...presets[0].dark,highlight:'#333333',highlighted:'#000000',alternate:'#222222',text:'#000000'};
  const tokens=cssTokens(p);
  assert.equal(tokens['--primary-text'],'#ffffff');
  assert.equal(tokens['--hover-text'],'#ffffff');
});
