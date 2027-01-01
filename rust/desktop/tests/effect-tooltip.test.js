import test from 'node:test';
import assert from 'node:assert/strict';
import {attackTooltipLines,buffTooltipLines,attachEffectTooltip,installTitleTooltips,attachPreparedTooltip,distinctTooltipLines,statBonusTooltipLines,skillTooltipDescription,redundantPlainTitle,attachDelegatedTooltip} from '../ui/views/effect-tooltip.js';
import {translate} from '../ui/presentation/strings.js';
const t=(key,params)=>translate('zh-TW',key,params);
test('rescue angel and other eligible source details retain exact effects, duration and requirements',()=>{
 const lines=buffTooltipLines({sourceDetails:[
  {itemId:312405,itemName:'超級初學者石(頭下)',seconds:300,description:'全屬性魔法傷害 +15%',chancePct:null},
  {itemId:460133,itemName:'上古白金盾-LT',seconds:30,description:'魔法免疫',minimumGrade:4}
 ]},{t}).map(x=>x.text);
 assert.deepEqual(lines,['超級初學者石(頭下) #312405','全屬性魔法傷害 +15%','持續 300 秒','上古白金盾-LT #460133','魔法免疫','持續 30 秒','階級 ≥ A']);
});
test('literal ordinary buffs use bilingual modeled effects; conditional sources are not inferred',()=>{
 const effect={label:'力量 STR',labelEn:'STR',display:'+10',displayEn:'+10'};
 assert.deepEqual(buffTooltipLines({effectDetails:[effect]},{t}).map(x=>x.text),['此增益的模型效果','力量 STR · +10']);
 const lines=buffTooltipLines({
  sourceLines:['if (total_STR >= 100) then','AddExtParam(1,41,20)'],
  ruleDescription:[{text:'若 角色總 STR ≥ 100',textEn:'If total STR ≥ 100',condition:true},{text:'ATK · + 20',textEn:'ATK · + 20',condition:false}]
 },{t});
 assert.equal(lines[0].kind,'heading');
 assert.match(lines[0].text,/依條件/);
 assert.equal(lines[1].text,'若 角色總 STR ≥ 100');
 assert.equal(lines[2].text,'ATK · + 20');
 assert.ok(!lines.some(line=>line.kind==='code'||line.text.includes('AddExtParam')));
 const unknown=buffTooltipLines({sourceLines:['Unsupported()'],officialDescription:['^777777官方原文^000000']},{t});
 assert.deepEqual(unknown.map(line=>line.text),['此來源效果尚無可確認的說明','官方技能說明','官方原文']);
 const selected=buffTooltipLines({evaluatedEffects:true,effectDetails:[effect],ruleDescription:[{text:'依條件'}],passiveEffectDetails:[{...effect,label:'DEX'}]},{t});
 assert.deepEqual(selected.map(line=>line.text),['此增益目前角色的模型效果','力量 STR · +10','目前相關技能的被動效果','DEX · +10']);
 const branch=buffTooltipLines({ruleDescription:[
  {text:'若條件 A',condition:true},{text:'ATK · + 20'},
  {text:'否則',condition:true},{text:'ATK · + 20'},
  {text:'條件結束',condition:true}
 ]},{t});
 assert.equal(branch.filter(row=>row.text==='ATK · + 20').length,2);
 assert.ok(!buffTooltipLines({stale:true,sourceDetails:[]},{t}).some(x=>x.text.includes('秒')));
});
test('attack descriptions preserve exact source, omit unknown duration and chance',()=>{
 const lines=attackTooltipLines({attackLabel:'物理攻擊時',description:'有機率 ATK+50',seconds:10,chancePct:null},{t}).map(x=>x.text);
 assert.deepEqual(lines,['物理攻擊時','有機率 ATK+50','持續 10 秒']);
 assert.equal(attackTooltipLines({description:'已知效果',seconds:null,chancePct:0},{t}).length,1);
});

test('hover opens immediately, reuses one tip, and repositions once per frame without remeasuring',()=>{
 const frames=new Map(),timers=new Map(),observers=[];let nextFrame=0,measurements=0;
 const events=new EventTarget();
 const win={innerWidth:900,innerHeight:600,addEventListener:events.addEventListener.bind(events),
  requestAnimationFrame(fn){frames.set(++nextFrame,fn);return nextFrame;},
  cancelAnimationFrame(id){frames.delete(id);},
  setTimeout(fn){timers.set(++nextFrame,fn);return nextFrame;},clearTimeout(id){timers.delete(id);}};
 const doc={defaultView:win,addEventListener(){},createElement(tag){return node(tag);}};
 function node(tag){
  const events=new Map(),attrs=new Map(),classes=new Set();
  return {tag,nodeType:1,ownerDocument:doc,isConnected:true,hidden:false,style:{},children:[],classList:{toggle(key,on){if(on)classes.add(key);else classes.delete(key);},contains:key=>classes.has(key)},
    addEventListener(type,fn){events.set(type,fn);},fire(type,event={}){events.get(type)?.(event);},
    setAttribute(key,value){attrs.set(key,value);},getAttribute(key){return attrs.get(key);},hasAttribute(key){return attrs.has(key);},removeAttribute(key){attrs.delete(key);},
    append(...children){for(const child of children){if(child.parentElement)child.parentElement.children=child.parentElement.children.filter(c=>c!==child);child.parentElement=this;this.children.push(child);}},replaceChildren(...children){for(const child of this.children)child.parentElement=null;this.children=[];this.append(...children);},
    querySelector(){return null;},querySelectorAll(){return this.children.flatMap(c=>[...(c.hasAttribute("title")?[c]:[]),...c.querySelectorAll()]);},contains(){return false;},
    getBoundingClientRect(){measurements++;return {left:4,right:50,top:4};},
    get offsetWidth(){measurements++;return 160;},get offsetHeight(){measurements++;return 60;}};
 }
 doc.body=node('body');
 const original=globalThis.MutationObserver;
 globalThis.MutationObserver=class {constructor(fn){this.fn=fn;}observe(node,options){observers.push({fn:this.fn,options});}};
 try{
  const control=node('button');
  attachEffectTooltip(control,'Move',[{kind:'detail',text:'Cached'}]);
  const tip=doc.body.children[0];
  control.fire('pointerenter',{clientX:100,clientY:120});
  assert.equal(tip.hidden,false);
  assert.equal(tip.children[1].textContent,'Cached');
  const initial=measurements;
  assert.equal(initial,3);
  control.fire('pointermove',{clientX:105,clientY:125});
  control.fire('pointermove',{clientX:110,clientY:130});
  assert.equal(frames.size,1);
  for(const [id,run] of frames){frames.delete(id);run();}
  assert.equal(measurements,initial);
  assert.equal(tip.style.left,'122px');
  const next=node('button');attachEffectTooltip(next,'Other',[{kind:'detail',text:'Next cached'}]);
  control.fire('pointerleave');
  next.fire('pointerenter',{clientX:150,clientY:140});
  assert.equal(doc.body.children.length,1);
  assert.equal(tip.hidden,false);
  assert.equal(tip.children[1].textContent,'Next cached');
  assert.equal(frames.size,0); // No hidden frame between adjacent items.
  next.fire('pointerleave');
  for(const [id,run] of frames){frames.delete(id);run();}
  assert.equal(tip.hidden,true);
  const plain=node('button');plain.setAttribute('title','Plain title');doc.body.append(plain);
  installTitleTooltips(doc);
  assert.equal(plain.hasAttribute('title'),false);
  plain.fire('pointerenter',{clientX:200,clientY:160});
  assert.equal(doc.body.children.filter(c=>c.tag==='aside').length,1);
  assert.equal(tip.children[0].textContent,'Plain title');
  plain.setAttribute('title','Updated title');
  const observer=observers.find(x=>x.options.attributeFilter?.includes('title'));
  observer.fn([{type:'attributes',target:plain}]);
  assert.equal(plain.hasAttribute('title'),false);
  assert.equal(tip.children[0].textContent,'Updated title');
  const rich=node('button'),content=node('strong');content.textContent='Cached skill';
  attachPreparedTooltip(rich,[content]);
  plain.fire('pointerleave');rich.fire('pointerenter',{clientX:210,clientY:170});
  assert.equal(tip.children[0],content);
  const level=node('output'),timing=node('table');timing.textContent='Official base timing';
  rich.append(level);
  attachPreparedTooltip(rich,[content],[timing]);
  const second=doc.body.children.find(c=>c.id==='effect-companion-tooltip');
  assert.equal(tip.children[0],content);assert.equal(second.children[0],timing);
  assert.equal(second.hidden,false);assert.equal(rich.getAttribute('aria-describedby'),tip.id+' '+second.id);
  rich.fire('pointermove',{target:rich,clientX:211,clientY:171});
  rich.fire('pointermove',{target:level,clientX:212,clientY:172});
  assert.equal(tip.children[0],content);assert.equal(second.children[0],timing);
  assert.equal(second.hidden,false);assert.equal(frames.size,1);
  for(const [id,run] of frames){frames.delete(id);run();}
  assert.ok(parseInt(second.style.left)>=parseInt(tip.style.left)+160);
  rich.fire('pointerleave');next.fire('pointerenter',{clientX:150,clientY:140});
  assert.equal(tip.hidden,false);assert.equal(second.hidden,true);
  assert.equal(rich.getAttribute('aria-describedby'),undefined);
  next.fire('pointerleave');rich.fire('focusin');
  assert.equal(second.hidden,false);assert.equal(tip.children[0],content);
  rich.fire('focusout');
  for(const [id,run] of frames){frames.delete(id);run();}
  assert.equal(tip.hidden,true);assert.equal(second.hidden,true);
  rich.fire('pointerenter',{clientX:210,clientY:170});
  attachPreparedTooltip(rich,[content]);
  assert.equal(tip.children[0],content);assert.equal(second.hidden,true);
  assert.equal(rich.getAttribute('aria-describedby'),tip.id);
  assert.equal(doc.body.children.filter(c=>c.tag==='aside').length,2);
  // A tall paired hint is scrollable, and crossing its gap must not hide
  // it. Nonoverflowing hints keep their original one-frame behavior.
  Object.defineProperties(tip,{scrollHeight:{value:400},clientHeight:{value:60}});
  attachPreparedTooltip(rich,[content],[timing]);
  assert.equal(tip.classList.contains('effect-tooltip-interactive'),true);
  assert.equal(second.classList.contains('effect-tooltip-interactive'),true);
  rich.fire('pointerleave');
  assert.equal(timers.size,1);
  second.fire('pointerenter');assert.equal(timers.size,0);
  assert.equal(tip.hidden,false);assert.equal(second.hidden,false);
  second.fire('pointerleave');
  for(const [id,run] of timers){timers.delete(id);run();}
  assert.equal(tip.hidden,true);assert.equal(second.hidden,true);
  // Both standard and delegated chart tooltips obey live global changes,
  // including a currently active companion, without touching content data.
  const globalChange=value=>events.dispatchEvent(Object.assign(new Event('storage'),{key:'ro-desktop-tooltip-groups-v1',newValue:JSON.stringify(value==='false'?['workspace','skillTable','itemLookup','monster','tools']:[])}));
  rich.fire('pointerenter',{clientX:210,clientY:170});
  assert.equal(second.hidden,false);
  globalChange('false');assert.equal(tip.hidden,true);assert.equal(second.hidden,true);
  plain.fire('pointerenter',{clientX:200,clientY:160});assert.equal(tip.hidden,true);
  rich.fire('focusin');assert.equal(tip.hidden,true);
  const chart=node('svg'),mark=node('rect');
  chart.contains=target=>target===mark;mark.closest=()=>mark;mark.setAttribute('data-chart-tooltip','Damage: 123');
  attachDelegatedTooltip(chart,'[data-chart-tooltip]',target=>target.getAttribute('data-chart-tooltip'));
  chart.fire('pointerover',{target:mark,clientX:30,clientY:40});assert.equal(tip.hidden,true);
  chart.fire('pointerout',{target:mark,relatedTarget:null});
  globalChange('true');chart.fire('pointerover',{target:mark,clientX:30,clientY:40});
  assert.equal(tip.hidden,false);assert.equal(second.hidden,true);assert.equal(tip.children[0].textContent,'Damage: 123');
  globalChange('false');assert.equal(tip.hidden,true);
  globalChange('true');plain.fire('pointerenter',{clientX:200,clientY:160});
  assert.equal(tip.hidden,false);assert.equal(tip.children[0].textContent,'Updated title');

 }finally{globalThis.MutationObserver=original;}
});


test('attack tooltip does not restate exact source duration/chance/attack/transform',()=>{
 const description='物理攻擊時,有機率(0.3%)5秒內變身為闇●神射手 變身後,技能後延遲-100%。';
 assert.deepEqual(attackTooltipLines({attackLabel:'物理攻擊時',transformLabel:'闇●神射手',description,seconds:5,chancePct:0.3},{t}),[{kind:'detail',text:description}]);
 const other=attackTooltipLines({description:'技能冷卻5秒、物傷+10%',seconds:5,chancePct:10},{t});
 assert.equal(other[1].text,'持續 5 秒 · 機率 10%');
});
test('identical source blocks collapse, but different equipment or conditions and repeated source code do not',()=>{
 const a={itemName:'裝備A',itemId:1,description:'持續 120 秒，魔法傷害 +15%',seconds:120,minimumRefine:9};
 const b={...a,itemName:'裝備B',itemId:2};const c={...a,minimumRefine:12};
 const result=buffTooltipLines({sourceDetails:[a,a,b,c]},{t});
 assert.equal(result.filter(x=>x.kind==='heading').length,3);
 assert.equal(result.filter(x=>x.text==='持續 120 秒').length,0);
 assert.ok(result.some(x=>x.text.includes('+9'))&&result.some(x=>x.text.includes('+12')));
 const code=distinctTooltipLines([{kind:'code',text:'AddExtParam(1,41,10)'},{kind:'code',text:'AddExtParam(1,41,10)'}]);assert.equal(code.length,2);
 assert.equal(buffTooltipLines({movement:{seconds:300,delayReduction:20}},{t,nested:true,presetSeconds:300}).some(x=>x.text==='持續 300 秒'),false);
});
test('split stats do not repeat visible data, while merged stats retain three hidden sources',()=>{
 const row={job:'9',equipment:'20',other:'3',total:'145'};
 assert.deepEqual(statBonusTooltipLines(row,t,false),[]);
 assert.deepEqual(statBonusTooltipLines(row,t,true).map(x=>x.text),['職業加成: 9','裝備加成: 20','其他加成: 3']);
});
test('skill hover merges the exact official title, maximum, and prerequisite, but keeps differing rules',()=>{
 const body=['雙手劍使用熟練度(Two handed sword Mastery)','MAX Lv : 10','^777777習得條件 : 單手劍使用熟練度 1^000000','系列 : 被動','[Lv 1] : 傷害量+4'];
 const detail=skillTooltipDescription('雙手劍使用熟練度',10,'單手劍使用熟練度 Lv 1',body);
 assert.equal(detail.title,body[0]);assert.deepEqual(detail.description,body.slice(3));
 assert.deepEqual(skillTooltipDescription('雙手劍使用熟練度',9,'單手劍使用熟練度 Lv 2',body).description,body.slice(1));
 const alt=skillTooltipDescription('正式技能名',10,'',body);assert.equal(alt.title,'正式技能名');assert.equal(alt.description[0],body[0]);
});
test('visible text-only titles are suppressed but clipped labels, icons or meaningful explanations remain',()=>{
 assert.equal(redundantPlainTitle({textContent:'完整名稱',clientWidth:100,scrollWidth:100},'完整名稱'),true);
 assert.equal(redundantPlainTitle({textContent:'完整名稱',clientWidth:60,scrollWidth:100},'完整名稱'),false);
 assert.equal(redundantPlainTitle({textContent:'',clientWidth:100,scrollWidth:100},'編輯'),false);
 assert.equal(redundantPlainTitle({tagName:'SELECT',textContent:'完整名稱',clientWidth:100,scrollWidth:100},'完整名稱'),false);
 assert.equal(redundantPlainTitle({textContent:'STR'},'力量：提升 ATK'),false);
});

test('scoped NPC buff shows each resolved monster name and exact ID, with unknown fallback',()=>{
 const info={monsterScope:[22383,22384,22385]};
 const monsterName=id=>({22383:'測試怪物甲',22384:'測試怪物乙'})[id];
 assert.deepEqual(buffTooltipLines(info,{t,monsterName}).map(x=>x.text),['適用怪物：測試怪物甲 (22383), 測試怪物乙 (22384), #22385']);
 assert.deepEqual(buffTooltipLines(info,{t,monsterName,nested:true}).map(x=>x.text),['適用怪物：測試怪物甲 (22383), 測試怪物乙 (22384), #22385']);
});

test('NPC monster scope uses source map groups, supports overlapping maps and preserves unmapped IDs',()=>{
 const info={monsterScope:[1,2,3,4],monsterScopeMaps:[
   {mapCode:'map_a',mapName:'地圖甲',monsterIds:[1,2,99]},
   {mapCode:'map_b',mapName:'地圖乙',monsterIds:[2,3]}
 ]};
 const result=buffTooltipLines(info,{t,monsterName:id=>({1:'怪物甲',2:'怪物乙',3:'怪物丙'})[id]});
 assert.deepEqual(result.map(line=>line.text),[
   '地圖甲','適用怪物：怪物甲 (1), 怪物乙 (2)',
   '地圖乙','適用怪物：怪物乙 (2), 怪物丙 (3)',
   '地圖未確認','適用怪物：#4'
 ]);
});
