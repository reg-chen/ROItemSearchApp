import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile,readdir} from 'node:fs/promises';
import {presets} from '../ui/presentation/skin-presets.js';
import {BASE_COLOR_FIELDS,COLOR_FIELDS,THEME_COLOR_GROUPS,resolvePalette,defaultAppearance,restoreAppearance,normalizeSkin,saveCustom,deleteCustom,effectiveMode,cssTokens,contrastRatio} from '../ui/state/theme-model.js';
const root=new URL('../../../skins/',import.meta.url);
test('packaged palettes exactly match the original skin files',async()=>{
  const files=(await readdir(root)).filter(f=>f.endsWith('.json')).sort();
  const source=await Promise.all(files.map(async f=>normalizeSkin(JSON.parse(await readFile(new URL(f,root),'utf8')))));
  assert.equal(source.length,6);
  assert.deepEqual(presets,source);
  for(const skin of presets)for(const mode of ['light','dark'])assert.equal(Object.keys(skin[mode]).length,BASE_COLOR_FIELDS.length);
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
  // Editable bordered fields share feedback; read-only results stay neutral.
  // No value-dependent or per-module border override.
  const fieldHover=shared.match(/:is\(input:not\(([^)]*)\),select,textarea\):hover:not\(:disabled\):not\(\[readonly\]\),([^{]*)\{([^}]*)\}/);
  assert.ok(fieldHover);assert.match(fieldHover[3],/--field-border:var\(--hover-border\)/);
  for(const type of ['hidden','button','submit','reset','image'])assert.ok(fieldHover[1].includes('[type='+type+']'));
  // Derive coverage from the input types actually used in renderer sources.
  const sources=[];
  async function collect(dir){for(const name of await readdir(dir,{withFileTypes:true})){const url=new URL(name.name+(name.isDirectory()?'/':''),dir);if(name.isDirectory())await collect(url);else if(/\.(?:js|html)$/.test(name.name))sources.push(await readFile(url,'utf8'));}}
  await collect(ui);
  const declared=new Set(sources.flatMap(source=>[...source.matchAll(/(?:\b(?:el|element|ui\.element)\(\s*['"]input['"]\s*,\s*\{[^}\n]*?\btype\s*:\s*['"]([^'"]+)['"]|<input\b[^>]*?\btype\s*=\s*['"]([^'"]+)['"])/g)].map(m=>m[1]??m[2])));
  for(const type of declared)assert.ok(!fieldHover[1].includes('[type='+type+']'),'Editable renderer input excluded: '+type);
  for(const type of ['checkbox','radio','range','file','number','search','text','password'])assert.ok(!fieldHover[1].includes('[type='+type+']'));
  assert.doesNotMatch(fieldHover[0],/:placeholder-shown|\[value\b|outline/);
  assert.match(fieldHover[2],/label:hover input:is\(\[type=checkbox\],\[type=radio\]\)/);
  assert.match(fieldHover[2],/\.character-pool-track\.editable:has\(input:not\(:disabled\):hover\)/);
  assert.match(fieldHover[2],/\.picker-square:hover/);
  assert.match(shared,/input\[type=checkbox\],input\[type=radio\]\s*\{[^}]*appearance:none/);
  assert.match(shared,/input\[type=checkbox\]:checked::before\s*\{[^}]*border:solid var\(--primary-text\)/);
  assert.match(shared,/input\[type=checkbox\]:indeterminate::before\s*\{/);
  assert.match(shared,/input\[type=radio\]:checked::before\s*\{/);
  assert.match(shared,/::-webkit-slider-runnable-track\s*\{[^}]*border:1px solid var\(--field-border\)/);
  assert.match(shared,/::-webkit-slider-thumb\s*\{[^}]*border:1px solid var\(--field-border\)/);
  assert.match(shared,/@media \(forced-colors:active\)/);
  assert.match(shared,/:focus-visible\s*\{outline:2px solid var\(--focus\)/);
  const damage=await readFile(new URL('controllers/damage-controller.js',ui),'utf8');
  for(const id of ['calculation-hits','calculation-percent'])assert.match(damage,new RegExp("id:'"+id+"',readOnly:true"));
  assert.match(shared,/\.notice:empty\s*\{display:none\}/);

  for(const name of (await readdir(presentation)).filter(name=>name.endsWith('.css')&&name!=='style.css')){
    const css=await readFile(new URL(name,presentation),'utf8');
    assert.doesNotMatch(css,/button[^{}]*:(?:hover|active)\b[^{}]*\{/,name+' must use shared control states');
    assert.doesNotMatch(css,/input\[type=checkbox\][^{}]*:(?:hover|focus-visible)\b[^{}]*\{/,name+' must use shared checkbox states');
    // Do not let high-specificity page controls reset the common border.
    const rule=/([^{}]+)\{([^{}]*)\}/g;
    for(const [,selector,decl] of css.matchAll(rule)){
      if(/(?:\binput\b|\btextarea\b|\bselect\b|#damage-skill-level|\.function-source\b)/.test(selector))
        assert.doesNotMatch(decl,/(?:^|;)\s*border(?:-color)?\s*:/,name+' '+selector+' must inherit shared field borders');
    }
  }
});

test('square choice controls cannot inherit text field geometry from page layouts',async()=>{
  const base=new URL('../ui/presentation/',import.meta.url);
  const shared=await readFile(new URL('style.css',base),'utf8');
  const choice=shared.match(/input\[type=checkbox\],input\[type=radio\]\s*\{([^}]*)\}/)?.[1];
  assert.ok(choice);
  assert.match(choice,/--choice-size:16px/);
  for(const axis of ['width','height'])for(const prefix of ['', 'min-', 'max-'])
    assert.ok(choice.includes(prefix+axis+':var(--choice-size)'),prefix+axis);
  assert.match(choice,/flex:none/);
  assert.match(choice,/padding:0/);
  for(const name of (await readdir(base)).filter(name=>name.endsWith('.css'))){
    const css=(await readFile(new URL(name,base),'utf8')).replace(/\/\*[\s\S]*?\*\//g,'');
    for(const [,selector,decl] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)){
      // Shared base rules have deliberately lower specificity than the choice rule.
      if(name==='style.css' && ['button,input,select,textarea','input,select'].includes(selector.trim()))continue;
      if(!/(?:^|;)\s*(?:(?:min-|max-)?(?:width|height)|padding|flex|border-radius)\s*:/.test(decl))continue;
      assert.doesNotMatch(selector,/(?:^|[\s>])input\s*(?:,|$)/,name+' '+selector.trim()+' must exclude checkbox/radio from field geometry');
    }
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

test('every configurable UI token honors explicit colors; base preset and old customs remain compatible',()=>{
 const skin=presets.find(s=>s.id==='fluent');
 const keys=THEME_COLOR_GROUPS.flatMap(group=>group.fields);
 assert.equal(new Set(keys.map(x=>x.token)).size,COLOR_FIELDS.length);
 for(const mode of ['light','dark']){
  const overrides=Object.fromEntries(COLOR_FIELDS.map((key,i)=>[key,'#'+(0x112200+i).toString(16)]));
  const tokens=cssTokens(overrides,mode);
  for(const field of keys)assert.equal(tokens['--'+field.token],overrides[field.key]);
  const defaults=resolvePalette(skin[mode],mode);
  assert.ok(COLOR_FIELDS.every(key=>/^#[0-9a-f]{6}$/.test(defaults[key])),mode);
  assert.equal(defaults.hpFill,defaults.accentSoft);
  assert.equal(defaults.spFill,defaults.accentSoft);
 }
 const draft=structuredClone(skin);draft.name='Extended';
 draft.dark.castTime='#123456';draft.dark.primaryText='#111111';
 const a=defaultAppearance();saveCustom(a,presets,draft);
 const restored=restoreAppearance(JSON.parse(JSON.stringify(a)),presets);
 assert.equal(restored.custom[0].dark.castTime,'#123456');
 assert.equal(restored.custom[0].dark.primaryText,'#111111');
 assert.equal(cssTokens(restored.custom[0].dark,'dark')['--primary-text'],'#111111');
 draft.dark.castTime='url(evil)';assert.equal(normalizeSkin(draft),null);
});
test('generated prepaint defaults are identical to the CSS tokens of Fluent skin',async()=>{
 const css=await readFile(new URL('../ui/presentation/theme-defaults.css',import.meta.url),'utf8');
 const skin=presets.find(s=>s.id==='fluent');
 for(const mode of ['light','dark'])for(const [token,value] of Object.entries(cssTokens(skin[mode],mode)))assert.ok(css.includes(token+':'+value+';'),token);
});
test('all app stylesheet colors use tokens; only generated defaults and intrinsic picker spectrum may contain literals',async()=>{
 const base=new URL('../ui/presentation/',import.meta.url);
 for(const file of (await readdir(base)).filter(f=>f.endsWith('.css')&&f!=='theme-defaults.css')){
  const css=(await readFile(new URL(file,base),'utf8')).replace(/\/\*[\s\S]*?\*\//g,'').replace(/\.picker-square\{[^}]*\}/g,'');
  assert.doesNotMatch(css,/(?:[:(, ]|^)(?:#[0-9a-f]{3,8}\b|rgba?\(|hsla?\()/im,file);
 }
});
