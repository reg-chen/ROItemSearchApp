import test from 'node:test';
import assert from 'node:assert/strict';
import {locales,DEFAULT_LOCALE,normalizeLocale,translate} from '../ui/presentation/strings.js';
import {catalog} from '../ui/presentation/catalog.js';
import {defaultLayout} from '../ui/state/layout.js';
const placeholderKeys=text=>[...text.matchAll(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g)].map(m=>m[1]).sort();
test('all registered locales cover the same stable keys and interpolation parameters',()=>{
  const base=locales[DEFAULT_LOCALE].strings;
  for(const {strings} of Object.values(locales)){
    assert.deepEqual(Object.keys(strings).sort(),Object.keys(base).sort());
    for(const key of Object.keys(base)){
      assert.equal(typeof strings[key],'string');assert.ok(strings[key].trim());
      assert.deepEqual(placeholderKeys(strings[key]),placeholderKeys(base[key]));
    }
  }
});
test('titles and labels switch without changing identifiers',()=>{
  assert.equal(translate('zh-TW','projectLabel',{name:2}),'專案 2');
  assert.equal(translate('en-US','projectLabel',{name:2}),'Project 2');
  assert.equal(translate('en-US','draftStatus',{count:4}),'Draft · 4 configured slots');
  assert.equal(normalizeLocale('toString'),DEFAULT_LOCALE);
  assert.equal(normalizeLocale('unknown'),DEFAULT_LOCALE);
  assert.equal(translate('unknown','equipment'),translate(DEFAULT_LOCALE,'equipment'));
  for(const {strings} of Object.values(locales)){
    for(const s of catalog.slots)assert.ok(strings['slot.'+s.id]);
    for(const id of catalog.jobs.filter(Boolean))assert.ok(strings['job.'+id]);
    for(const id of Object.values(defaultLayout().tabs).flat())assert.ok(strings[id]);
  }
});

test('all renderers use one backwards-compatible locale storage preference',async()=>{
 const {LOCALE_KEY,readLocale,writeLocale}=await import('../ui/presentation/locale-preference.js');
 const data=new Map([['ro-desktop-locale-v1','en-US']]);
 const storage={getItem:key=>data.get(key)??null,setItem:(key,value)=>data.set(key,value)};
 assert.equal(LOCALE_KEY,'ro-desktop-locale-v1');
 assert.equal(readLocale(storage),'en-US');
 assert.equal(writeLocale('zh-TW',storage),'zh-TW');
 assert.equal(data.get(LOCALE_KEY),'zh-TW');
 assert.equal(writeLocale('toString',storage),DEFAULT_LOCALE);
 assert.equal(data.get(LOCALE_KEY),DEFAULT_LOCALE);
 data.set(LOCALE_KEY,'bad_locale');
 assert.equal(readLocale(storage),DEFAULT_LOCALE);
 assert.equal(readLocale(null),DEFAULT_LOCALE);
 const blocked={getItem(){throw Error('unavailable');},setItem(){throw Error('unavailable');}};
 assert.equal(readLocale(blocked),DEFAULT_LOCALE);
 assert.equal(writeLocale('en-US',blocked),'en-US');
 // Accessing the browser's localStorage getter itself may be rejected.
 const previous=Object.getOwnPropertyDescriptor(globalThis,'localStorage');
 Object.defineProperty(globalThis,'localStorage',{get(){throw Error('unavailable');},configurable:true});
 try{
  assert.equal(readLocale(),DEFAULT_LOCALE);
  assert.equal(writeLocale('en-US'),'en-US');
 }finally{
  if(previous)Object.defineProperty(globalThis,'localStorage',previous);
  else delete globalThis.localStorage;
 }
});
