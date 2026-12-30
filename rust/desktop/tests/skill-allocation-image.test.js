import test from 'node:test';
import assert from 'node:assert/strict';
import {allocationImageSections,paintSkillAllocationImage,skillAllocationImageTheme} from '../ui/presentation/skill-allocation-image.js';
test('skill PNG shows all true job stages, official positions, exact levels and point balances',()=>{
 const view={scope:{jobId:4255,levels:[{id:'1',level:3},{id:'2',level:1},{id:'99',level:5}]},tree:{groups:[['Swordman'],['Knight'],['Rune_Knight']],nodes:[{code:'A',id:'1',name:'技能甲',maximum:10},{code:'B',id:'2',name:'技能乙',maximum:5},{code:'C',id:'3',name:'技能丙',maximum:5}],common_nodes:[],layout:[{code:'A',group:0,index:6},{code:'B',group:1,index:15},{code:'C',group:2,index:0}]},names:{99:'額外觀測'},result:{report:{points:[{maximum:49,skill_cost:3,used:3},{maximum:50,skill_cost:1,used:1},{maximum:60,skill_cost:0,used:0}]}}};
 const stages=allocationImageSections(view,'zh-TW');assert.equal(stages.length,4);assert.equal(stages[1].rows[0].index,15);assert.equal(stages[2].rows[0].level,0);assert.match(stages[3].point,/僅顯示/);
 const painted=[],iconsDrawn=[],ctx={measureText:v=>({width:String(v).length*12}),fillRect(){},fillText:(v,x,y)=>painted.push({v,x,y}),drawImage:(...args)=>iconsDrawn.push(args)};
 const canvas={getContext:()=>ctx};paintSkillAllocationImage(canvas,view,'zh-TW',new Map([['1',{naturalWidth:24,naturalHeight:24}]]));assert.equal(iconsDrawn.length,1);
 assert.equal(canvas.width,2240);assert.ok(canvas.height>=200&&canvas.height<1500);
 for(const skill of ['技能甲','技能乙','技能丙','額外觀測','Lv 3/10','Lv 1/5','Lv 0/5','Lv 5'])assert.ok(painted.some(x=>x.v===skill),skill);
 assert.ok(painted.some(x=>x.v.includes('3/49')));assert.ok(painted.some(x=>x.v.includes('1/50')));
 assert.notEqual(painted.find(x=>x.v==='技能甲').x,painted.find(x=>x.v==='技能乙').x);
 assert.equal(skillAllocationImageTheme({getPropertyValue:n=>n==='--bg'?'#fff':''}).bg,'#fff');
});
