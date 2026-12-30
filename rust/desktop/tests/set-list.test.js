import test from 'node:test';
import assert from 'node:assert/strict';
import {formatSetRequirements,activeSetGroups,activeSetTitle,findItemEffect} from '../ui/presentation/set-list.js';
import {translate} from '../ui/presentation/strings.js';
test('source requirements stay in official order and do not imply calculated membership',()=>{
 const set={id:'2000003066',members:[{id:'311426',name:'魔咒攻擊石(披肩)',present:false},{id:'311425',name:'魔力石(雙重)',present:true}]};
 const t=(key,args)=>translate('zh-TW',key,args);
 assert.equal(formatSetRequirements([set],t),'🧩 套裝ID 2000003066\n↳  需求：魔咒攻擊石(披肩)、魔力石(雙重)');
 assert.match(formatSetRequirements([{id:'7',members:[]}],t),/找不到需求資料/);
 assert.equal(formatSetRequirements([set,set],t).split('\n').length,4);
});

test('active set groups keep stable set identity and only matching selected member',()=>{
 const groups=[
  {id:'100',name:'同名套裝',members:[{id:'1'},{id:'2'}],rows:[{id:'atk'}]},
  {id:'101',name:'同名套裝',members:[{id:'3'}],rows:[{id:'matk'}]},
  {id:'102',members:[{id:'1'}],rows:[]},
 ];
 assert.deepEqual(activeSetGroups(groups,'1').map(s=>s.id),['100']);
 assert.deepEqual(activeSetGroups(groups,'3').map(s=>s.id),['101']);
 assert.deepEqual(activeSetGroups(groups,'99'),[]);
 assert.deepEqual(activeSetGroups(groups).map(s=>s.id),['100','101']);
 assert.equal(activeSetTitle(groups[0],(key,{name})=>name),'同名套裝');
});

test('item effects preserve exact occurrence after search/edit focus is cleared',()=>{
 const items=[
  {slot:10,itemId:'4',position:'equipment',socket:null},
  {slot:10,itemId:'4',position:'card',socket:1},
  {slot:10,itemId:'4',position:'enchant',socket:1},
  {slot:10,itemId:'4',position:'card',socket:2},
 ];
 const focus={slot:10,socket:1,id:'4',kind:'enchant'};
 assert.equal(findItemEffect(items,focus),items[2]);
 assert.equal(findItemEffect(items,{...focus,socket:0}),undefined);
 assert.equal(findItemEffect(items,{...focus,slot:null}),undefined);
});

test('actual effect panel renderer shows single occurrence and named active sets after apply',async()=>{
 const {createProjectionController}=await import('../ui/controllers/projection-controller.js');
 const {createWorkspaceState}=await import('../ui/controllers/workspace-state.js');
 const {current}=await import('../ui/state/workspace.js');
 const state=createWorkspaceState(),project=current(state.workspace);
 const elements=new Map(['current_effect','set_effect','total_effect'].map(id=>['source-'+id,{
  children:[],setAttribute(){},replaceChildren(...children){this.children=children;},append(child){this.children.push(child);}
 }]));
 const previous=globalThis.document;
 globalThis.document={getElementById:id=>elements.get(id)};
 try {
  const ui={element:(tag,attrs,children=[])=>({tag,...attrs,children}),t:(key,p={})=>p.name??key};
  const controller=createProjectionController({state,ui,controllers:{}});
  const row=(label,display)=>({label,display,category:'neutral'});
  const own=row('ATK','+5'),other=row('MATK','+12');
  const sets=[
   {id:'100',name:'套裝甲',members:[{id:'1'},{id:'2'}],rows:[row('ATK','+10')]},
   {id:'101',name:'套裝乙',members:[{id:'3'}],rows:[row('MATK','+20')]}
  ];
  state.selection.slot=null;state.selection.socket=null;
  state.selection.effectFocus={projectId:project.id,slot:10,socket:null,id:'1',kind:'equipment'};
  state.projection.character.set(project.id,{key:controller.projectionKey(project),data:{complete:true,effects:{
   items:[{slot:10,itemId:'1',position:'equipment',socket:null,rows:[own]},{slot:10,itemId:'3',position:'card',socket:0,rows:[other]}],
   sets,setTotal:[row('ATK','+10'),row('MATK','+20')],total:[row('ATK','+15'),row('MATK','+32')]
  }}});
  controller.paintEvaluatedEffects();
  const single=elements.get('source-current_effect').children;
  assert.equal(single.length,2);
  assert.equal(single[0].text,'ATK +5');
  assert.equal(single[1]['data-set-id'],'100');
  assert.equal(single[1].children[0].text,'套裝甲');
  assert.equal(single[1].children[1].text,'ATK +10');
  assert.deepEqual(elements.get('source-set_effect').children.map(g=>g['data-set-id']),['100','101']);
  assert.deepEqual(elements.get('source-total_effect').children.map(g=>g.text),['ATK +15','MATK +32']);
 }finally{globalThis.document=previous;}
});
