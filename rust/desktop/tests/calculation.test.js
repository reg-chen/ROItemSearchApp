import test from 'node:test';
import assert from 'node:assert/strict';
import {damageText,defenseText,paintCalculationText} from '../ui/views/calculation.js';
const t=k=>k;
test('canonical damage displays exact i64 strings, no JS recomputation and explicit errors',()=>{
 const view={damage:{level:3,totalMin:'9007199254740993',totalMax:'9007199254740994',segments:[{
  label:'main',input:{attack_element:0},hitMin:'100',hitMax:'200',hits:3,skillResult:'3100',totalMin:'300',totalMax:'600',steps:[]
 }]}};
 const result=damageText(view,t,true);
 assert.match(result,/9,007,199,254,740,993/);
 assert.match(result,/9,007,199,254,740,994/);
 assert.equal(damageText({damageError:'formula unavailable'},t),'formula unavailable');
 assert.equal(damageText({damageError:'no_skill_selected'},t),'calc.noSkill');
 assert.equal(defenseText({defenseError:'unresolved'},t),'unresolved');
});

test('legacy magic report uses canonical hit totals and ordered percentages, not raw pipeline steps',()=>{
 const steps=[
  ['matk_percent',0],['size',15],['target_element',20],['element_tolerance',1.5],['magic_element',100],
  ['race',0],['class',10],['specific_monster',0],['smatk',50],['element_multiplier',175],
  ['mdef_flat',100],['skill_equipment',25],['skill_passive',0]
 ].map(([stage,bonus])=>({stage,max:{bonus,after:123456789}}));
 const result=damageText({damage:{skillName:'念力連擊攻擊',level:10,totalMin:'650161780',totalMax:'650161780',segments:[
  {label:'main',input:{kind:'magic',attack_element:8},hitMin:'65016178',hitMax:'65016178',hits:10,skillResult:'3000',formula:'300*Lv',steps}
 ],attack:{matkf:'1417',back_matk:1869,weapon_matk:'210',magic_max:'3500',ignore_magic_class_def:0,ignore_magic_race_def:0,target:{mdef:200,mres:200},defense:{mdef_reduction:0,mdef_multiplier:0.5,mres_reduction:20,mres_multiplier:0.9}}}},t);
 assert.match(result,/單次傷害: +65,016,178\n/);
 assert.match(result,/總傷害: +650,161,780\n/);
 for(const expected of ['使用技能: 念力連擊攻擊','單次傷害: 65,016,178','打擊次數: 10 次','總傷害: 650,161,780','前MATK: 1,417','後MATK: 1,869','武器MATK: 210','MATK%: 0%','屬性耐受性: 50%','無視魔法階級防禦: 0%','無視魔法種族防禦: 0%','魔法破防後傷害: 50.00%','技能增傷(裝備段): 25%','技能公式: 300*Lv'])assert.ok(result.replace(/: +/g,': ').includes(expected),expected);
 assert.ok(result.indexOf('魔法體型')<result.indexOf('魔法種族'));
 assert.ok(!result.includes('65,016,178 ~ 65,016,178'));
 assert.ok(!result.includes('650,161,780 ~ 650,161,780'));
 assert.ok(result.includes('【target.ghost】=================以下總傷害數值==========================='));
 assert.ok(!result.includes('123,456,789'));
});
test('defense groups canonical remaining damage and absent values stay unknown rather than zero',()=>{
 const result=defenseText({defense:{front_def:60,after_def:150,total_res:10,back_physical_multiplier:.8,full_melee_multiplier:.5,full_range_multiplier:.75,full_magic_multiplier:0}},t);
 for(const expected of ['DEF: 60 + 150','後段物理減傷','全段物理減傷','全段魔法減傷','後段物理減免後傷害: 80%','全段(近)減免後傷害: 50%','魔法減免後傷害: 0%','MDEF: — + —'])assert.ok(result.includes(expected),expected);
});

test('critical damage report preserves an actual floating range, not an invented maximum',()=>{
 const segment={input:{kind:'magic',attack_element:0,critical_hit:100},hitMin:'100',hitMax:'150',hits:2,totalMin:'200',totalMax:'300',steps:[]};
 const report=damageText({damage:{skillName:'critical',segments:[segment],totalMin:'200',totalMax:'300'}},t);
 assert.match(report,/單次傷害: +100 ~ 150\n/);
 assert.match(report,/總傷害: +200 ~ 300\n/);

});

test('alternating report rows preserve exact plain text, scroll and unchanged DOM identity',()=>{
 const doc={
  createDocumentFragment:()=>({children:[],append(c){this.children.push(c);}}),
  createTextNode:textContent=>({textContent}),
  createElement:()=>({textContent:'',className:'',classList:{contains:k=>k==='calculation-report-line'}})
 };
 let replacements=0;
 const node={ownerDocument:doc,textContent:'',scrollTop:123,scrollLeft:45,firstElementChild:null,
  replaceChildren(fragment){this.children=fragment.children;this.firstElementChild=this.children[0];this.textContent=this.children.map(c=>c.textContent).join('');this.scrollTop=0;this.scrollLeft=0;replacements++;}
 };
 const text='角色防禦\nDEF: 216 + 1586\nMDEF: 282 + 135\n\n技能: <自訂>';
 paintCalculationText(node,text);
 assert.equal(node.textContent,text);
 assert.deepEqual(node.children.filter(c=>c.className).map(c=>c.className),['calculation-report-line','calculation-report-line dimmed','calculation-report-line','calculation-report-line dimmed','calculation-report-line']);
 assert.equal(node.scrollTop,123);assert.equal(node.scrollLeft,45);
 paintCalculationText(node,text);assert.equal(replacements,1);
});

test('semantic UI and legacy text share exact calculation and comparison values',async()=>{
 const {damageReport,defenseReport}=await import('../ui/views/calculation.js');
 const segment={label:'main',input:{kind:'magic',attack_element:0},hitMin:'9007199254740993',hitMax:'9007199254740994',hits:1,skillResult:'3000',formula:'300*Lv',steps:[]};
 const report={damage:{skillName:'test',segments:[segment],totalMin:segment.hitMin,totalMax:segment.hitMax}};
 const rows=damageReport(report,t);
 assert.equal(rows.map(r=>r.text).join('\n'),damageText(report,t));
 const total=rows.find(r=>r.label==='總傷害');
 assert.equal(total.emphasis,true);
 assert.equal(total.value,'9,007,199,254,740,993 ~ 9,007,199,254,740,994');
 assert.ok(rows.some(r=>r.kind==='heading'&&r.label.includes('以下總傷害數值')));
 const def={defense:{front_def:60,after_def:150,full_magic_multiplier:0}};
 const defense=defenseReport(def,t);
 assert.equal(defense.map(r=>r.text).join('\n'),defenseText(def,t));
 assert.ok(defense.some(r=>r.label==='魔法減免後傷害'&&r.value==='0%'&&r.emphasis));
 assert.ok(defense.some(r=>r.label==='MDEF'&&r.value==='— + —'));
});

test('UI rendering is stable and toggling restores the exact plain text',async()=>{
 const {damageReport,paintCalculationReport,damageText}=await import('../ui/views/calculation.js');
 const doc={
   createDocumentFragment:()=>({children:[],append(...c){this.children.push(...c);}}),
   createTextNode:textContent=>({textContent}),
   createElement:()=>({textContent:'',className:'',children:[],append(...c){this.children.push(...c);},classList:{contains:k=>k==='calculation-report-line'}})
 };
 const classes=new Set(),replaced=[];
 const node={classList:{contains:k=>classes.has(k),add:k=>classes.add(k),remove:k=>classes.delete(k)},dataset:{},ownerDocument:doc,scrollTop:40,scrollLeft:0,firstElementChild:null,textContent:'',
   replaceChildren(f){replaced.push(f);this.firstElementChild=f.children[0];this.textContent=f.children.map(c=>c.textContent).join('');this.scrollTop=0;}};
 const input={damage:{skillName:'<文字>',segments:[],totalMin:0,totalMax:0}};
 const rows=damageReport(input,t);
 paintCalculationReport(node,rows,'ui');
 assert.equal(replaced[0].children[0].children[0].children[0].children[1].textContent,'<文字>');
 assert.equal(node.scrollTop,40);
 paintCalculationReport(node,rows,'ui');assert.equal(replaced.length,1);
 paintCalculationReport(node,rows,'text');assert.equal(node.textContent,damageText(input,t));
 assert.ok(!classes.has('calculation-visual'));
 const segment={label:'main',input:{kind:'magic',attack_element:0},hitMin:'100',hitMax:'150',hits:2,totalMin:'200',totalMax:'300',steps:[]};
 const summary=damageReport({damage:{skillName:'test',segments:[segment],totalMin:'200',totalMax:'300'}},t);
 paintCalculationReport(node,summary,'ui');
 const card=replaced[2].children.find(c=>c.className.includes('is-summary'));
 assert.ok(card);
 assert.match(card.children[0].textContent,/傷害摘要/);
 assert.equal(card.children[1].children[0].children[0].textContent,'總傷害');
 assert.equal(card.children[1].children[0].children[1].textContent,'200 ~ 300');
 assert.ok(card.children[1].children[0].className.includes('is-emphasis'));
 const worksheet={totalMin:{baseline:'100',current:'200',delta:{absolute:'100',relative_status:'available',relative_percent:100}},totalMax:{baseline:'150',current:'300',delta:{absolute:'150',relative_status:'available',relative_percent:100}}};
 const compared=damageReport({damage:{skillName:'test',segments:[segment],totalMin:'200',totalMax:'300'}},t,false,worksheet);
 paintCalculationReport(node,compared,'ui');
 const comparisonCard=replaced[3].children.find(c=>c.className.includes('is-summary'));
 const value=comparisonCard.children[1].children[0].children[1];
 assert.deepEqual(value.children.slice(0,3).map(c=>c.textContent),['100 ~ 150',' → ','200 ~ 300']);
 assert.equal(value.children[3].children.map(c=>c.textContent).join(''),'(+100 / +100.00% ~\n+150 / +100.00%)');
 assert.equal(value.children[3].children.filter(c=>c.className==='signed-difference positive').length,4);
});

test('survival summary uses Core fields, distinguishes missing values and formats mitigation',async()=>{
 const {survivalRows}=await import('../ui/views/calculation.js');
 const data={survival:{hpFlat:1000,hpPercent:20,spFlat:15,spPercent:5,flee:367,perfectDodge:12,hpRecoveryPercent:25,spRecoveryPercent:0,spConsumptionPercent:-10,hpTick:30,spTick:null,hpPerSecond:6.25,spPerSecond:null,hpPotionPercent:366,spPotionPercent:220},defense:{front_def:216,after_def:1688,def_multiplier:.2724,front_mdef:282,body_mdef:135,mdef_multiplier:.483,full_melee_multiplier:.1658,full_range_multiplier:.167,full_magic_multiplier:.2904}};
 const rows=Object.fromEntries(survivalRows(data));
 assert.equal(rows['HP 加成'],'+20% / 1,000');
 assert.equal(rows['DEF 減傷'],'72.76%');
 assert.equal(rows['近距離承傷'],'16.58%');
 assert.equal(rows['魔法承傷'],'29.04%');
 assert.equal(rows['SP 消耗量變動'],'-10%');
 assert.deepEqual(survivalRows(data).slice(11).map(([label])=>label),['HP 自然回復加成','SP 自然回復加成','HP 恢復 / 6秒','SP 恢復 / 8秒','HP 平均 / 秒','SP 平均 / 秒','HP 藥水恢復率','SP 藥水恢復率','SP 消耗量變動']);
 assert.equal(rows['SP 恢復 / 8秒'],'—');
 assert.equal(rows['HP 平均 / 秒'],'6.25');
 assert.deepEqual(survivalRows({}),[]);
});


test('natural recovery percentage is an extra modifier and not zero HP/SP recovery',async()=>{
 const {survivalRows}=await import('../ui/views/calculation.js');
 const rows=Object.fromEntries(survivalRows({survival:{hpRecoveryPercent:0,spRecoveryPercent:0,hpTick:120,spTick:40}}));
 assert.equal(rows['HP 自然回復加成'],'0%');assert.equal(rows['SP 自然回復加成'],'0%');
 assert.equal(rows['HP 恢復 / 6秒'],'120');assert.equal(rows['SP 恢復 / 8秒'],'40');
});

test('visual ATK and MATK preserve front/back as RO pairs without altering legacy text or comparison deltas',async()=>{
 const {damageReport}=await import('../ui/views/calculation.js');
 const segment=kind=>({label:'main',input:{kind,attack_element:0},hitMin:'1',hitMax:'1',hits:1,totalMin:'1',totalMax:'1',steps:[]});
 const cases=[
  ['magic',{matkf:'1417',back_matk:1869},'MATK','前MATK','後MATK','attack.matkf','attack.back_matk'],
  ['physical',{physical_front_base:'1417',physical_back_display:1869,dex_weapon:true},'ATK (DEX系)','前ATK (DEX系)','後ATK (DEX系)','attack.physical_front_base','attack.physical_back_display']
 ];
 for(const [kind,attack,label,front,back,frontKey,backKey] of cases){
  const view={damage:{attack,segments:[segment(kind)],totalMin:'1',totalMax:'1'}};
  const rows=damageReport(view,t);
  const first=rows.find(r=>r.label===front),second=rows.find(r=>r.label===back);
  assert.equal(first.uiRow.label,label);assert.equal(first.uiRow.value,'1,417 + 1,869');assert.equal(second.uiHidden,true);
  const text=damageText(view,t);assert.ok(text.includes(front+':'));assert.ok(text.includes(back+':'));assert.ok(!text.includes('1,417 + 1,869'));
  const worksheet={
   [frontKey]:{baseline:'1400',current:'1417',delta:{absolute:'17'}},
   [backKey]:{baseline:1900,current:1869,delta:{absolute:-31}}
  };
  const compared=damageReport(view,t,false,worksheet).find(r=>r.label===front);
  assert.deepEqual(compared.uiRow.comparison,{before:'1,400 + 1,900',after:'1,417 + 1,869',detail:'(前 +17 / 後 -31)'});
  const partial=damageReport(view,t,false,{[frontKey]:worksheet[frontKey]});
  assert.equal(partial.find(r=>r.label===front).uiRow,undefined);
  assert.ok(!partial.find(r=>r.label===back).uiHidden);
 }
});

test('target defense uses front + back in the UI without reordering the legacy worksheet',async()=>{
 const {damageReport}=await import('../ui/views/calculation.js');
 for(const [kind,stat,field,stepName] of [['magic','MDEF','mdef','mdef_flat'],['physical','DEF','def','def_flat']]){
  const segment={label:'main',input:{kind,attack_element:0},hitMin:'1',hitMax:'1',hits:1,totalMin:'1',totalMax:'1',steps:[{stage:stepName,operation:'subtract',max:{bonus:25}}]};
  const view={damage:{attack:{target:{[field]:600}},segments:[segment],totalMin:'1',totalMax:'1'}};
  const rows=damageReport(view,t),rear=rows.find(r=>r.label==='後'+stat),front=rows.find(r=>r.label==='前'+stat);
  assert.equal(rear.uiRow.label,'目標 '+stat);assert.equal(rear.uiRow.value,'25 + 600');assert.equal(front.uiHidden,true);
  assert.ok(rows.indexOf(rear)<rows.indexOf(front));
  const text=damageText(view,t);assert.ok(text.includes('後'+stat+':'));assert.ok(text.includes('前'+stat+':'));assert.ok(!text.includes('25 + 600'));
  const k='segment.main.0.step.'+kind+'.'+stepName+'.subtract.0';
  const comparison=damageReport(view,t,false,{[k]:{baseline:20,current:25,delta:{absolute:5}},['attack.target.'+field]:{baseline:650,current:600,delta:{absolute:-50}}}).find(r=>r.label==='後'+stat).uiRow.comparison;
  assert.deepEqual(comparison,{before:'20 + 650',after:'25 + 600',detail:'(前 +5 / 後 -50)'});
 }
});

test('visual attack percent and trait multiplier occupy adjacent cells without changing the legacy worksheet',async()=>{
 const {damageReport}=await import('../ui/views/calculation.js');
 for(const [kind,percent,trait,stage] of [['magic','MATK%','S.MATK','smatk'],['physical','物理ATK%','P.ATK','patk']]){
  const view={damage:{attack:{atk_percent:100},segments:[{label:'main',input:{kind,attack_element:0},hitMin:'1',hitMax:'1',hits:1,totalMin:'1',totalMax:'1',steps:[{stage,max:{bonus:10}},{stage:'matk_percent',max:{bonus:100}}]}],totalMin:'1',totalMax:'1'}};
  const rows=damageReport(view,t),a=rows.find(r=>r.label===percent),b=rows.find(r=>r.label===trait);
  assert.equal(a.uiAfter[0].label,trait);assert.equal(b.uiHidden,true);
  assert.equal(a.uiAfter[0].value,'10');
  const text=damageText(view,t);assert.ok(text.indexOf(percent+':')<text.indexOf('魔物增傷:'));assert.ok(text.indexOf('魔物增傷:')<text.indexOf(trait+':'));
 }
});

test('skill probabilities and official SP cost are displayed without changing damage or inferring missing values',()=>{
 const segment={label:'main',input:{kind:'physical',attack_element:0},hitMin:'100',hitMax:'100',hits:1,skillResult:'100',formula:'100',steps:[],criticalProbability:{probability:{current_percent:25,required_cri:120}}};
 const data={damage:{skillName:'test',segments:[segment],totalMin:'100',totalMax:'100',physicalHit:{flee:210,final_percent:85},spCost:{final_cost:25}},accuracy:{hit:300},criticalProbability:{required_cri:120,weapon_multiplier:1}};
 const out=damageText(data,t);
 assert.match(out,/技能命中率:\s+85%/);
 assert.match(out,/技能暴擊率:\s+25%/);
 assert.match(out,/技能 SP 消耗:\s+25/);
 assert.match(out,/總傷害:\s+100/);
 const absent=damageText({...data,criticalProbability:null,damage:{...data.damage,physicalHit:null,spCost:null,segments:[{...segment,criticalProbability:null}]}},t);
 assert.match(absent,/技能命中率:\s+—/);
 assert.match(absent,/總傷害:\s+100/);
});

test('energy coat profile is rendered from supplied Core percentages',async()=>{
 const {survivalRows}=await import('../ui/views/calculation.js');
 const rows=Object.fromEntries(survivalRows({survival:{},energyCoat:{reduction_percent:24,sp_cost_tenths_percent:25}}));
 assert.equal(rows['能量外套減傷'],'24.00%');
 assert.equal(rows['能量外套每次受擊 SP 消耗'],'2.50%');
});
