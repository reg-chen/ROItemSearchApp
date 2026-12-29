import test from 'node:test';
import assert from 'node:assert/strict';
import {paintReport,reportSections} from '../ui/presentation/project-image.js';

function report(){
  const damage={skillId:'123',skillName:'測試技能',level:5,totalMin:'90071992547409931',totalMax:'90071992547409937',segments:[{hitMin:'90071992547409931',hitMax:'90071992547409937',totalMin:'90071992547409931',totalMax:'90071992547409937',hits:1,skillResult:'500',input:{kind:'magic',attack_element:8},steps:[]}],attack:{target:{race:9,class:1,size:2,element:8,element_level:4,def:10,mdef:0,res:0,mres:0,luk:5,defc:0}}};
  return {title:'裝備配置',jobName:'終極初學者',targetName:'測試敵人',names:{'42':'裝備甲','43':'卡片甲'},draft:{region:'TWRO',baseLevel:275,jobLevel:60,targetId:'55',equipment:{10:{itemId:'42',refine:12,grade:4,cards:['43'],enchants:[],note:'bonus bStr,2;'}},slotEnchants:[],selectedBuffs:[],dynamicSkills:[],attackSelections:[]},view:{complete:true,calculation:{damage},castInfo:{},rows:[],skills:[],buffOrder:{priority:[],regular:[]},effects:{total:[]}}};
}

test('report preserves huge exact Core damage and native item names; incomplete result is rejected',()=>{
 const source=report(),sections=reportSections(source);
 assert.equal(sections.left[0].hero,'90,071,992,547,409,931 – 90,071,992,547,409,937');
 assert.match(JSON.stringify(sections),/裝備甲/);
 assert.match(JSON.stringify(sections),/測試敵人/);
 assert.match(JSON.stringify(sections),/bonus bStr,2/);
 assert.equal(reportSections(source,'en-US').left[0].title,'Skill damage');
 source.view.complete=false;
 assert.throws(()=>reportSections(source),/incomplete/);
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
