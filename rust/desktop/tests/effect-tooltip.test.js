import test from 'node:test';
import assert from 'node:assert/strict';
import {attackTooltipLines,buffTooltipLines,attachEffectTooltip,installTitleTooltips,attachPreparedTooltip} from '../ui/views/effect-tooltip.js';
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
 const lines=buffTooltipLines({sourceLines:['if (total_STR >= 100) then','AddExtParam(1,41,20)']},{t});
 assert.equal(lines[0].kind,'heading');
 assert.match(lines[0].text,/依條件/);
 assert.equal(lines[1].text,'if (total_STR >= 100) then');
 assert.ok(!buffTooltipLines({stale:true,sourceDetails:[]},{t}).some(x=>x.text.includes('秒')));
});
test('attack descriptions preserve exact source, omit unknown duration and chance',()=>{
 const lines=attackTooltipLines({attackLabel:'物理攻擊時',description:'有機率 ATK+50',seconds:10,chancePct:null},{t}).map(x=>x.text);
 assert.deepEqual(lines,['物理攻擊時','有機率 ATK+50','持續 10 秒']);
 assert.equal(attackTooltipLines({description:'已知效果',seconds:null,chancePct:0},{t}).length,1);
});

test('hover opens immediately, reuses one tip, and repositions once per frame without remeasuring',()=>{
 const frames=new Map(),observers=[];let nextFrame=0,measurements=0;
 const win={innerWidth:900,innerHeight:600,addEventListener(){},
  requestAnimationFrame(fn){frames.set(++nextFrame,fn);return nextFrame;},
  cancelAnimationFrame(id){frames.delete(id);}};
 const doc={defaultView:win,addEventListener(){},createElement(tag){return node(tag);}};
 function node(tag){
  const events=new Map(),attrs=new Map();
  return {tag,nodeType:1,ownerDocument:doc,isConnected:true,hidden:false,style:{},children:[],
    addEventListener(type,fn){events.set(type,fn);},fire(type,event={}){events.get(type)?.(event);},
    setAttribute(key,value){attrs.set(key,value);},getAttribute(key){return attrs.get(key);},hasAttribute(key){return attrs.has(key);},removeAttribute(key){attrs.delete(key);},
    append(...children){this.children.push(...children);},replaceChildren(...children){this.children=children;},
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
  assert.equal(doc.body.children.filter(c=>c.tag==='aside').length,1);
 }finally{globalThis.MutationObserver=original;}
});
