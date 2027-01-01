import test from 'node:test';
import assert from 'node:assert/strict';
import {paintReport,reportSections,combineReportCover} from '../ui/presentation/project-image.js';
import {paintReportLayout} from '../ui/presentation/project-image-layout.js';

function report(){
  const damage={skillId:'123',skillName:'測試技能',level:5,totalMin:'90071992547409931',totalMax:'90071992547409937',segments:[{hitMin:'90071992547409931',hitMax:'90071992547409937',totalMin:'90071992547409931',totalMax:'90071992547409937',hits:1,skillResult:'500',input:{kind:'magic',attack_element:8},steps:[]}],attack:{target:{race:9,class:1,size:2,element:8,element_level:4,def:10,mdef:0,res:0,mres:0,luk:5,defc:0}}};
  return {title:'裝備配置',jobName:'終極初學者',targetName:'測試敵人',names:{'42':'裝備甲','43':'卡片甲'},draft:{region:'TWRO',baseLevel:275,jobLevel:60,targetId:'55',equipment:{10:{itemId:'42',refine:12,grade:4,cards:['43'],enchants:[],note:'bonus bStr,2;'}},slotEnchants:[],selectedBuffs:[],dynamicSkills:[],attackSelections:[]},view:{complete:true,calculation:{damage},castInfo:{},rows:[],skills:[],buffOrder:{priority:[],regular:[]},effects:{total:[]}}};
}

test('report preserves huge exact Core damage and native item names; incomplete result is a configuration summary',()=>{
 const source=report(),sections=reportSections(source);
 assert.equal(sections.left[0].hero,'90,071,992,547,409,931 – 90,071,992,547,409,937');
 assert.match(JSON.stringify(sections),/裝備甲/);
 assert.match(JSON.stringify(sections),/測試敵人/);
 assert.match(JSON.stringify(sections),/bonus bStr,2/);
 assert.equal(reportSections(source,'en-US').left[0].title,'Skill damage');
 source.view.complete=false;
 const summary=reportSections(source);
 assert.match(JSON.stringify(summary),/未完成計算/);
 assert.doesNotMatch(JSON.stringify(summary),/90071992547409937/);
 assert.match(JSON.stringify(summary),/裝備甲/);
});
test('canvas painter draws expected damage at bounded dimensions without network or formulas',()=>{
 const painted=[];
 const ctx={measureText:text=>({width:[...String(text)].length*12}),fillRect(){},fillText:text=>painted.push(text)};
 const canvas={getContext:()=>ctx};
 paintReport(canvas,report(),'zh-TW');
 assert.equal(canvas.width,1320);
 assert.ok(canvas.height>=200&&canvas.height<=12000);
 assert.ok(painted.some(row=>row.includes('90,071,992,547,409,937')));
 assert.ok(painted.some(row=>row.includes('裝備甲')));
});

test('classic and compact layouts preserve exact data; compact renders at 2x',()=>{
 const out=[],ctx={measureText:text=>({width:[...String(text)].length*9}),fillRect(){},fillText:text=>out.push(text),scale(x,y){assert.equal(x,2);assert.equal(y,2);}};
 const canvas={getContext:()=>ctx};const src=report();
 src.view.effects.total=[{id:'damage:magical/race:9/outgoing/percent',display:'+18%',displayEn:'+18%',label:'魔法種族',labelEn:'Magic race'}];
 paintReport(canvas,src,'zh-TW','classic');
 assert.equal(canvas.width,1320);
 assert.ok(out.includes('種族')&&out.includes('+18%')&&out.includes('基本素質'));
 src.draft.selectedBuffs=['food-test','skill-test'];
 src.view.buffOrder.regular=[{id:'food-test',label:'料理',labelEn:'Food test',category:'food'},{id:'skill-test',label:'技能',labelEn:'Skill test',category:'skill'}];
 src.view.warnings=['internal_diagnostic'];
 out.length=0;
 paintReport(canvas,src,'en-US','classic');
 assert.ok(!out.some(s=>s.includes('internal_diagnostic')));
 out.length=0;
 paintReport(canvas,src,'en-US','compact');
 assert.ok(out.includes('BUFF')&&out.includes('Consumables')&&out.includes('Food test')&&out.includes('Skill test'));
 assert.ok(!out.some(s=>s.includes('internal_diagnostic')));
 assert.equal(canvas.width,2160);assert.ok(canvas.height<=12000);
 assert.ok(out.some(x=>x.includes('90,071,992,547,409,937')));
});

test('combined report keeps the original aspect ratio and preserves every report row',()=>{
 for(const [width,height,style,header] of [[1320,2000,'classic',108],[2160,4000,'compact',216]]){
  const report={width,height},bitmap={width:400,height:800},draws=[];
  const canvas={getContext:()=>({fillRect(){},drawImage:(...args)=>draws.push(args)})};
  assert.equal(combineReportCover(report,bitmap,canvas,style),canvas);
  assert.equal(canvas.width,width);
  assert.ok(canvas.height<=12000);
  const [top,portrait,bottom]=draws;
  assert.deepEqual(top,[report,0,0,width,header,0,0,width,header]);
  assert.equal(portrait[0],bitmap);
  assert.ok(Math.abs(portrait[3]/portrait[4]-.5)<.003);
  assert.equal(bottom[0],report);assert.equal(bottom[2],header);assert.equal(bottom[4],height-header);
  assert.equal(bottom[6]+bottom[8],canvas.height);
 }
});


test('wide layout preserves long equipment lists without duplicating total effect rows',()=>{
 const src=report();
 src.draft.equipment=Object.fromEntries([10,11,12,2,4,110,3,5,6,7,8,30,31,32,33,34,35,41,42,43,44].map((slot,i)=>{
  const id=String(100+i);src.names[id]=`裝備測試${i}`;return [slot,{itemId:id,refine:12,grade:4,cards:['43','43'],enchants:['43','43'],note:'自訂詞條 A / B / C'}];
 }));
 src.view.effects.total=Array.from({length:54},(_,i)=>({id:`effect-${i}`,label:`效果測試${i}`,labelEn:`Effect ${i}`,display:`+${i}%`,displayEn:`+${i}%`}));
 const painted=[],draws=[];const ctx={measureText:t=>({width:[...String(t)].length*9}),fillRect(){},fillText:(t,x,y,w)=>painted.push({t,x,y,w}),drawImage:(...args)=>draws.push(args)};
 const canvas={getContext:()=>ctx};
 paintReport(canvas,src,'zh-TW','wide');assert.equal(canvas.width,1960);
 assert.ok(canvas.height<12000);
 for(let i=0;i<21;i++)assert.ok(painted.some(({t})=>t.includes(`裝備測試${i}`)));
 assert.ok(!painted.some(({t})=>t==='總體效果'||t.startsWith('效果測試')));
 assert.ok(painted.some(({t})=>t==='種族')&&painted.some(({t})=>t==='對屬性'));
 assert.ok(painted.some(({t})=>t.includes('90,071,992,547,409,937')));
 assert.equal(draws.length,0);
 src.view.warnings=['internal_diagnostic'];
 const originalWidth=canvas.width,bitmap={width:400,height:800};
 painted.length=0;
 paintReport(canvas,src,'zh-TW','wide',bitmap);
 assert.equal(canvas.width,originalWidth,'portrait does not add a side column');
 assert.equal(draws.length,1);
 assert.ok(!painted.some(r=>r.t.includes('internal_diagnostic')));
 const [source,x,y,w,h]=draws[0];
 assert.equal(source,bitmap);
 assert.ok(Math.abs(w/h-.5)<.01);
 assert.ok(x>=0&&x+w<canvas.width/2&&y<500&&y+h<800);
 assert.ok(painted.some(({t})=>t==='90,071,992,547,409,931'||t.includes('90,071,992,547,409,931')));
 assert.ok(painted.some(({t})=>t.includes('90,071,992,547,409,937')));
 assert.ok(painted.every(({x,y,w})=>x>=0&&x<=canvas.width&&y>=0&&y<=canvas.height&&w>0));
});

test('wide report supports dual damage types, English long text, and incomplete reports with covers',()=>{
 const src=report(), bitmap={width:3200,height:40};
 src.jobName='Very long localized profession name';
 src.view.calculation.damage.segments.push({...src.view.calculation.damage.segments[0],input:{kind:'physical'}});
 src.names['42']='Long localized equipment name '.repeat(12);
 const painted=[],draws=[];
 const ctx={measureText:t=>({width:[...String(t)].length*10}),fillRect(){},fillText:(t,x,y,w)=>painted.push({t,x,y,w}),drawImage:(...args)=>draws.push(args)};
 const canvas={getContext:()=>ctx};
 paintReport(canvas,src,'en-US','wide',bitmap);
 assert.equal(canvas.width,1960);assert.ok(canvas.height<12000);
 assert.ok(painted.some(r=>r.t==='Physical')&&painted.some(r=>r.t==='Magic'));
 assert.ok(painted.every(({x,y,w})=>x>=0&&x<=canvas.width&&y>=0&&y<=canvas.height&&w>0));
 assert.equal(draws.length,1);
 assert.ok(draws[0][3]>0&&draws[0][4]>0);
 src.view.complete=false;painted.length=0;draws.length=0;
 paintReport(canvas,src,'en-US','wide',bitmap);
 assert.equal(draws.length,1);
 assert.match(painted.map(r=>r.t).join(''),/Calculation incomplete/);
 assert.ok(!painted.some(r=>r.t.includes('90,071,992,547,409,937')));
});


test('target multiplier matrices use neutral colors and split no numeric value mid-digit',()=>{
 const src=report(),spec=reportSections(src);
 spec.right[1].rows=[{label:'DEF',value:'217 + 1,688'},{label:'MDEF',value:'282 + 135'}];
 src.view.effects.total=[
  {id:'damage:magical/race:9/outgoing/percent',display:'+18%',displayEn:'+18%'},
  {id:'damage:magical/race:9999/outgoing/percent',display:'+41%',displayEn:'+41%'},
 ];
 // Deliberately wide glyphs reproduce narrow value columns without a real font.
 const painted=[],fills=[],ctx={measureText:t=>({width:[...String(t)].length*12}),fillRect(){fills.push(this.fillStyle);},fillText(t){painted.push({t,color:this.fillStyle});},scale(){}};
 const canvas={getContext:()=>ctx};
 for(const style of ['wide','classic','compact']){
  painted.length=0;fills.length=0;
  paintReportLayout(canvas,src,spec,'zh-TW',style);
  const values=painted.filter(r=>['+18%','+41%'].includes(r.t));
  assert.equal(values.length,2);
  assert.ok(values.every(r=>!['#89e2ad','#93e3b0','#80c99b'].includes(r.color)));
  assert.ok(!fills.some(c=>['#12463c','#193d36'].includes(c)));
  if(style!=='compact')assert.ok(painted.some(r=>r.t==='217 + 1,688'),'DEF stays on one line');
 }
});

test('report names keep item, buff, skill and enemy IDs independent without a lookup cache',()=>{
 const src=report(),id='9007199254740993';
 src.names[id]='Exact item';src.draft.equipment[10].itemId=id;
 src.draft.targetId=id;src.targetName='Monster for exact ID';
 src.draft.dynamicSkills=[id,'123456'];src.view.skills=[{id,name:'Skill for exact ID'}];
 src.draft.selectedBuffs=[id,'custom:missing'];src.view.buffOrder.regular=[{id,label:'Buff for exact ID'}];
 const sections=reportSections(src);
 assert.deepEqual(sections.left[4].rows.map(r=>r.value),['Buff for exact ID','custom:missing','Skill for exact ID','123456']);
 assert.equal(sections.right[0].rows[0].value,'Monster for exact ID');
 assert.match(sections.left[3].rows[0].value,/Exact item/);
});

test('actual report painter and combined cover use the independently selected PNG colors',()=>{
 for(const style of ['classic','compact','wide']){
  const fills=[],ctx={measureText:t=>({width:String(t).length*10}),fillRect(){fills.push(this.fillStyle);},fillText(){},drawImage(){},scale(){}};
  const canvas={getContext:()=>ctx};
  const color='#123456';
  const base=style==='classic'?{card:['#123456'],head:['#123456'],hero:['#123456']}:style==='wide'?{editorial:true,card:['#123456'],hero:['#123456']}: {card:color};
  const theme={...base,bg:color,text:color,muted:color,edge:color,accent:color,line:color,gold:color,chip:color,green:color,blue:color,purple:color,hero1:color,hero2:color,heroEdge:color,stripe:color};
  paintReport(canvas,report(),'zh-TW',style,null,theme);
  assert.equal(fills[0],color);
  if(style!=='wide'){fills.length=0;combineReportCover(canvas,{width:40,height:80},{getContext:()=>ctx},style,theme);assert.equal(fills[0],color);}
 }
});
