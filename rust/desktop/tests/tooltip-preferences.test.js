import test from 'node:test';
import assert from 'node:assert/strict';
import {TOOLTIP_KEY,TOOLTIP_GROUPS,readDisabledTooltips,selectDisabledTooltips,writeDisabledTooltips,watchTooltipEnabled} from '../ui/state/tooltip-preferences.js';
import {translate} from '../ui/presentation/strings.js';

test('tooltip groups default on; master writes all groups once and cross-window state follows',()=>{
 const previous=Object.getOwnPropertyDescriptor(globalThis,'localStorage');
 const values=new Map(),writes=[],storage={getItem:k=>values.get(k)??null,setItem:(k,v)=>{writes.push([k,v]);values.set(k,v);}};
 Object.defineProperty(globalThis,'localStorage',{value:storage,configurable:true});
 try{
  const origin=new EventTarget(),other=new EventTarget(),main=[],skill=[];
  const change=(group,disabled)=>{writeDisabledTooltips(selectDisabledTooltips(readDisabledTooltips(),group,disabled),origin);other.dispatchEvent(Object.assign(new Event('storage'),{key:TOOLTIP_KEY,newValue:values.get(TOOLTIP_KEY)}));};
  watchTooltipEnabled('workspace',origin,v=>main.push(v));
  watchTooltipEnabled('skillTable',other,v=>skill.push(v));
  assert.equal(main.at(-1),true);assert.equal(skill.at(-1),true);
  change('skillTable',true);assert.equal(main.at(-1),true);assert.equal(skill.at(-1),false);
  const before=writes.length;
  change(null,true);assert.equal(writes.length,before+1);assert.deepEqual(JSON.parse(writes.at(-1)[1]),TOOLTIP_GROUPS);
  assert.equal(main.at(-1),false);assert.equal(skill.at(-1),false);
  change(null,false);assert.equal(main.at(-1),true);assert.equal(skill.at(-1),true);
  change('workspace',true);assert.equal(main.at(-1),false);assert.equal(skill.at(-1),true);
  const fresh=[];watchTooltipEnabled('workspace',new EventTarget(),v=>fresh.push(v));assert.equal(fresh.at(-1),false);
  values.clear();other.dispatchEvent(Object.assign(new Event('storage'),{key:null,newValue:null}));assert.equal(skill.at(-1),true);
  assert.deepEqual([...readDisabledTooltips({getItem(){throw Error('blocked');}})],[]);
  assert.deepEqual([...readDisabledTooltips({getItem(){return '["skillTable","invalid","skillTable"]';}})],['skillTable']);
  for(const lang of ['zh-TW','en-US'])for(const key of ['workspace.disableTooltips',...TOOLTIP_GROUPS.map(group=>'workspace.tooltipGroup.'+group)])assert.notEqual(translate(lang,key),key);
 }finally{if(previous)Object.defineProperty(globalThis,'localStorage',previous);else delete globalThis.localStorage;}
});

test('Preferences renders grouped negative checkboxes with select-all/partial/clear and no credential writes',async()=>{
 const {openPreferences}=await import('../ui/views/preferences.js');
 const values=new Map(),calls=[],writes=[],events=new EventTarget();
 const properties=['localStorage','document','window','dispatchEvent','addEventListener','removeEventListener'];
 const old=new Map(properties.map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]));
 const set=(k,v)=>Object.defineProperty(globalThis,k,{value:v,configurable:true});
 const el=(tag,props={},children=[])=>({tag,...props,children:[...children],append(...nodes){this.children.push(...nodes);},addEventListener(){},remove(){}});
 const root={replaceChildren(node){this.node=node;}};
 try{
  set('localStorage',{getItem:k=>values.get(k)??null,setItem:(k,v)=>{writes.push([k,v]);values.set(k,v);}});
  set('document',{createTextNode:text=>({textContent:text})});
  set('window',events);for(const key of ['dispatchEvent','addEventListener','removeEventListener'])set(key,events[key].bind(events));
  const adapter={preferences:async(...args)=>{calls.push(args);return {active:'divine_pride',divine_pride:{},ragnaplace:{}};}};
  const t=k=>translate('zh-TW',k);
  const open=()=>openPreferences({el,t,button:(text,onclick)=>el('button',{text,onclick}),adapter,hostContainer:root});
  open();await new Promise(resolve=>setImmediate(resolve));
  const group=root.node.children[0],master=group.children[0].children[0],checks=group.children[1].children.map(row=>row.children[0]);
  assert.equal(master['aria-label'],t('workspace.disableTooltips'));assert.equal(master.checked,false);assert.equal(master.indeterminate,false);
  assert.equal(checks.length,TOOLTIP_GROUPS.length);assert.ok(checks.every(x=>x.checked===false));
  const toggle=(node,checked)=>node.onchange({target:{checked}});
  toggle(master,true);assert.ok(checks.every(x=>x.checked));assert.equal(master.checked,true);assert.equal(writes.length,1);
  toggle(checks[1],false);assert.equal(master.indeterminate,true);assert.equal(master.checked,false);assert.equal(checks[1].checked,false);
  toggle(master,true);assert.ok(checks.every(x=>x.checked));assert.equal(master.indeterminate,false);
  toggle(master,false);assert.ok(checks.every(x=>!x.checked));assert.equal(master.checked,false);assert.equal(master.indeterminate,false);
  toggle(checks[1],true);assert.equal(master.indeterminate,true);assert.deepEqual([...readDisabledTooltips()],['skillTable']);
  assert.deepEqual(calls,[['status']]);
  open();const reopened=root.node.children[0];assert.equal(reopened.children[0].children[0].indeterminate,true);assert.equal(reopened.children[1].children[1].children[0].checked,true);
  await new Promise(resolve=>setImmediate(resolve));
 }finally{for(const [key,desc] of old){if(desc)Object.defineProperty(globalThis,key,desc);else delete globalThis[key];}}
});
