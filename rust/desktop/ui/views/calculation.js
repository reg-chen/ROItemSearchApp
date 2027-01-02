import {differenceParts} from '../presentation/signed-difference.js';
import {paintCharacterPools} from './character-pools.js';
import {toolSurface} from './tool-surface.js';
import {worksheetPresentation} from '../state/damage-comparison.js';
import {numericText as decimal} from '../presentation/number-format.js';
// UI formatting only. All amounts and stages come from canonical Core IPC.
const range=(a,b)=>String(a)===String(b)?decimal(b):decimal(a)+' ~ '+decimal(b);
const ELEMENTS=['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'];
const damageStages={
 matk_percent:['MATK%','MATK%'], race:['種族','Race'], size:['體型','Size'], edp:['致命塗毒','EDP'],
 target_element:['對屬性','Target element'], class:['階級','Class'], specific_monster:['指定魔物','Specific monster'],
 atk_percent:['ATK%','ATK%'], element_tolerance:['屬性耐性','Element tolerance'], magic_element:['魔法屬性','Magic element'],
 smatk:['S.MATK','S.MATK'], skill_multiplier:['技能倍率','Skill multiplier'], element_multiplier:['屬性倍率','Element multiplier'],
 mres:['MRES','MRES'],mdef:['MDEF','MDEF'],mdef_flat:['前 MDEF','Soft MDEF'],skill_equipment:['技能裝備增傷','Equipment skill bonus'],
 skill_passive:['技能被動增傷','Passive skill bonus'],magic_special:['魔法特殊增傷','Magic special'],attribute_seal:['屬性紋章','Attribute seal'],
 lex_aeterna:['天使之怒','Lex Aeterna'],front_atk:['前 ATK','Front ATK'],kamui_atk:['神威','Kamui ATK'],patk:['P.ATK','P.ATK'],
 cannonball:['砲彈','Cannonball'],mastery_atk:['精熟 ATK','Mastery ATK'],tk_power:['跆拳增傷','Taekwon power'],sg_hate:['憎恨','Hate'],
 hit_damage:['必中傷害','Hit damage'],critical_damage:['暴擊傷害','Critical damage'],near_far:['近遠距離','Melee/Ranged'],
 res:['RES','RES'],def:['DEF','DEF'],def_flat:['前 DEF','Soft DEF'],aura_blade:['靈氣劍','Aura Blade'],
 delayed_ranged:['延後遠距離','Delayed ranged'],critical_rate:['暴擊率','Critical rate'],physical_special:['物理特殊增傷','Physical special'],
 skill_special_atk:['技能特殊 ATK','Skill special ATK'],target_multiplier:['目標倍率','Target multiplier'],betelgeuse:['參宿四減傷','Betelgeuse'],
 split_hits:['傷害均分','Split hits']
};
// The report presents the established worksheet, not the unrounded pipeline.
// The separate calculation-history view below retains every actual trace lane.
const fmtPercent=(v,digits=null)=>Number.isFinite(v)?(digits==null?decimal(v):v.toFixed(digits))+'%':'—';
const section=(label)=>'========================='+label+'===========================';
const padLabel=(label,width=22)=>label+' '.repeat(Math.max(1,width-[...label].reduce((n,c)=>n+(c.codePointAt(0)>255?2:1),0)));
const labels=(english,z,e)=>english?e:z;
// A single presentation model feeds both renderers. Preserve exact legacy
// text (including comparison line breaks), and keep semantic labels for UI.
const message=text=>({kind:'message',text});
const heading=(label,text=section(label),variant='detail',uiLabel=label)=>({kind:'heading',label,text,variant,uiLabel});
const reportText=rows=>rows.map(row=>row.text).join('\n');
export function damageText(calculation,t,english=false,worksheet=null){return reportText(damageReport(calculation,t,english,worksheet));}
export function damageReport(calculation,t,english=false,worksheet=null){
 const d=calculation?.damage;
 if(!d)return [message(calculation?.damageError==='no_skill_selected'?t('calc.noSkill'):calculation?.damageError??t('calc.waiting'))];
 const L=(z,e)=>labels(english,z,e), lines=[];let metricGroup=null;
 const row=(label,value,keys=null,options={})=>{const prefix=padLabel(label+':',english?32:22);const {text,comparison}=worksheetPresentation(prefix,value,worksheet,keys,{...options,zeroBaseline:L('基準為零','zero baseline')});lines.push({kind:'row',label,value:text.slice(prefix.length).split('\n').map(v=>v.trimStart()).join('\n'),text,emphasis:keys?.includes('totalMin')||keys?.some(k=>k.endsWith('.totalMin'))||!!options.emphasis,wide:!!options.wide,comparison,metricGroup});};
 const number=(label,value,key=null)=>row(label,decimal(value),key?[key]:null);
 // Keep the two authoritative legacy worksheet lines, but show the same
 // components as one RO-style pair in the visual report. Do not add them or
 // discard independent before/after comparison lanes.
 const visualPair=(label,parts,positions)=>{
   const value=parts.map(p=>decimal(p[1])).join(' + ');
   const {comparison}=worksheetPresentation('',value,worksheet,parts.map(p=>p[2]),{format:decimal,pairLabels:[L('前','Front'),L('後','Back')]});
   // A partially available native delta remains separately visible rather
   // than being hidden by a pair whose comparison could not be formed.
   if(!comparison&&positions.some(i=>lines[i].comparison))return;
   const first=Math.min(...positions),last=Math.max(...positions);
   lines[first].uiRow={kind:'row',label,value,comparison,wide:true,metricGroup:lines[first].metricGroup};
   lines[last].uiHidden=true;
 };
 // Adjacent visual metrics are still independent calculation lanes. Keep
 // the original worksheet order for text and exports.
 const visualFollow=(first,last)=>{
   lines[first].uiAfter=[{...lines[last]}];
   lines[last].uiHidden=true;
 };
 const attackPair=(label,parts)=>{
   const start=lines.length;
   for(const [name,value,key] of parts)number(name,value,key);
   visualPair(label,parts,[start,start+1]);
 };
 const pct=(label,value,digits=null,key=null,scale=1,offset=0)=>row(label,fmtPercent(value,digits),key?[key]:null,{format:v=>fmtPercent(v*scale+offset,digits),scale,suffix:'%'});
 const element=s=>'【'+(ELEMENTS[s.input.attack_element]?t('target.'+ELEMENTS[s.input.attack_element]):'#'+s.input.attack_element)+'】';
 const segmentCounts=new Map(),segmentKeys=new Map();
 for(const s of d.segments??[]){const k=s.label,n=segmentCounts.get(k)??0;segmentCounts.set(k,n+1);segmentKeys.set(s,'segment.'+k+'.'+n);}
 const segmentKey=(s,field)=>segmentKeys.get(s)+'.'+field;
 const damageRange=(label,a,b,keys)=>row(label,range(a,b),keys,{format:decimal,relative:true,range:true});
 const hitRows=(s,suffix='')=>{
   damageRange(L('單次傷害','Damage per hit')+suffix,s.hitMin,s.hitMax,[segmentKey(s,'hitMin'),segmentKey(s,'hitMax')]);
   row(L('打擊次數','Hits')+suffix,decimal(s.hits)+L(' 次',' hits'),[segmentKey(s,'hits')],{format:v=>decimal(v)+L(' 次',' hits')});
 };
 row(L('使用技能','Skill used'),d.skillName??(d.skillId?'#'+d.skillId:'—'),null,{wide:true});
 const segments=d.segments??[], first=segments[0], a=d.attack??{}, target=a.target??{}, def=a.defense??{};
 if(!first)return lines;
 if(first.input.kind==='shield'){
   row(L('護盾可抵擋傷害','Shield absorbs'),decimal(first.skillResult),[segmentKey(first,'skillResult')],{emphasis:true});
 }else if(segments.length===2&&segments[1].label==='split_combo'){
   for(const [i,s] of segments.entries()){
     const label=i?L('COMBO 技能（均分）','Split COMBO'):L('主技能總傷害','Main skill total');lines.push(heading(element(s)+' '+label,element(s)+' '+section(label),'summary'));
     const suffix=i?'(COMBO)':'';hitRows(s,suffix);
     damageRange(L('總傷害','Total damage')+suffix,s.totalMin,s.totalMax,[segmentKey(s,'totalMin'),segmentKey(s,'totalMax')]);
   }
   damageRange(L('總傷害','Total damage'),d.totalMin,d.totalMax,['totalMin','totalMax']);
 }else{
   const label=L('以下總傷害數值','Total damage')+(segments.length>1?L('（共 '+segments.length+' 次）',' ('+segments.length+' segments)'):'');lines.push(heading(element(first)+' '+label,element(first)+'================='+label+'===========================','summary',element(first)+' '+L('傷害摘要','Damage summary')));
   if(segments.length===1)hitRows(first);
   else segments.forEach((s,i)=>damageRange(L('第 '+(i+1)+'/'+segments.length+' 次傷害','Segment '+(i+1)+'/'+segments.length)+' '+element(s),s.totalMin,s.totalMax,[segmentKey(s,'totalMin'),segmentKey(s,'totalMax')]));
   damageRange(L('總傷害','Total damage'),d.totalMin,d.totalMax,['totalMin','totalMax']);
 }
 if(first.input.kind!=='shield'){
   if(d.decayHits>1){
     row(L('遞增/減段數','Decay segments'),decimal(d.decayHits)+L(' 段',' segments'),['decayHits'],{format:v=>decimal(v)+L(' 段',' segments')});
     row(L('平均每段傷害','Average damage per segment'),decimal(d.averageDamagePerDecay),['averageDamagePerDecay'],{relative:true});
   }
   lines.push(heading(L('以下各增傷數值','Damage bonuses'),section(L('以下各增傷數值','Damage bonuses')),'detail',L('基礎攻擊數值','Base attack values')));
   const step=new Map(),stepKeys=new Map(),counts=new Map();
   for(const s of first.steps??[]){const key=s.stage+'.'+s.operation,n=counts.get(key)??0;counts.set(key,n+1);step.set(s.stage,s.max?.bonus);stepKeys.set(s.stage,segmentKey(first,'step.'+first.input.kind+'.'+key+'.'+n));}
   const bonus=(z,e,key,digits=null)=>pct(L(z,e),step.get(key),digits,stepKeys.get(key));
   const raw=(z,e,key)=>number(L(z,e),step.get(key),stepKeys.get(key));
   const magic=first.input.kind==='magic',physical=first.input.kind==='physical';
   if(magic){
     attackPair('MATK',[[L('前MATK','Front MATK'),a.matkf,'attack.matkf'],[L('後MATK','Back MATK'),a.back_matk,'attack.back_matk']]);
     number(L('武器MATK','Weapon MATK'),a.weapon_matk,'attack.weapon_matk');
     number(L('裝備MATK+魔力','Equipment MATK + magic power'),a.magic_max,'attack.magic_max');
     metricGroup=L('攻擊乘區','Attack multipliers');
     const matkIndex=lines.length;bonus('MATK%','MATK%','matk_percent');
     bonus('魔法體型','Magic size','size');
     bonus('魔法屬性敵人','Magic target element','target_element');
     const tolerance=step.get('element_tolerance');
     pct(L('屬性耐受性','Element tolerance'),Number.isFinite(tolerance)?(tolerance-1)*100:undefined,null,stepKeys.get('element_tolerance'),100,-100);
     bonus('屬性魔法','Magic attack element','magic_element');
     bonus('魔法種族','Magic race','race');bonus('魔法階級','Magic class','class');
     bonus('魔物增傷','Specific monster bonus','specific_monster');raw('S.MATK','S.MATK','smatk');
     visualFollow(matkIndex,lines.length-1);
   }else if(physical){
     const family=a.dex_weapon?'DEX':'STR';
     attackPair(L('ATK ('+family+'系)','ATK ('+family+')'),[
       [L('前ATK ('+family+'系)','Front ATK ('+family+')'),a.physical_front_base,'attack.physical_front_base'],
       [L('後ATK ('+family+'系)','Back ATK ('+family+')'),a.physical_back_display,'attack.physical_back_display']
     ]);
     number(L('武器ATK','Weapon ATK'),a.weapon_atk,'attack.weapon_atk');raw('修煉ATK','Mastery ATK','mastery_atk');
     metricGroup=L('攻擊乘區','Attack multipliers');
     const atkIndex=lines.length;pct(L('物理ATK%','Physical ATK%'),a.atk_percent,null,'attack.atk_percent');
     bonus('物理體型','Physical size','size');bonus('物理種族','Physical race','race');bonus('物理階級','Physical class','class');
     bonus('魔物增傷','Specific monster bonus','specific_monster');raw('P.ATK','P.ATK','patk');
     visualFollow(atkIndex,lines.length-1);
     bonus('物理屬性敵人','Physical target element','target_element');bonus('物理命中','Hit damage','hit_damage');bonus('爆傷','Critical damage','critical_damage');
     number('CRI',a.effective_cri,'attack.effective_cri');
     bonus(first.input.ranged?'遠傷':'近傷',first.input.ranged?'Ranged damage':'Melee damage',first.input.delayed_ranged?'delayed_ranged':'near_far');
     number('CRATE',a.total_crate,'attack.total_crate');
   }else if(first.input.kind==='db'){
     metricGroup=L('攻擊乘區','Attack multipliers');
     bonus('遠傷','Ranged damage','near_far');
   }
   row(L('技能倍率','Skill multiplier'),decimal(first.skillResult)+(first.input.kind==='db'?'':'%'),[segmentKey(first,'skillResult')],{format:v=>decimal(v)+(first.input.kind==='db'?'':'%'),suffix:first.input.kind==='db'?'':'%',relative:true});
   bonus('屬性倍率','Element multiplier','element_multiplier');
   if(physical)pct(L('武器體型修正','Weapon size modifier'),Number.isFinite(a.weapon_penalty)?a.weapon_penalty*100:undefined,2,'attack.weapon_penalty',100);
   if(magic||physical){
     metricGroup=L('目標防禦與抗性','Target defense and resistance');
     const rearIndex=lines.length,rear=[magic?L('後MDEF','Hard MDEF'):L('後DEF','Hard DEF'),magic?target.mdef:target.def,magic?'attack.target.mdef':'attack.target.def'];
     number(...rear);
     pct(magic?L('無視魔法階級防禦','Ignore magic class defense'):L('無視階級防禦','Ignore class defense'),magic?a.ignore_magic_class_def:a.ignore_physical_class_def,null,magic?'attack.ignore_magic_class_def':'attack.ignore_physical_class_def');
     pct(magic?L('無視魔法種族防禦','Ignore magic race defense'):L('無視種族防禦','Ignore race defense'),magic?a.ignore_magic_race_def:a.ignore_physical_race_def,null,magic?'attack.ignore_magic_race_def':'attack.ignore_physical_race_def');
     const hard=magic?def.mdef_multiplier:def.def_multiplier;
     pct(magic?L('魔法破防後傷害','Magic damage after defense'):L('物理破防後傷害','Physical damage after defense'),Number.isFinite(hard)?hard*100:undefined,2,magic?'attack.defense.mdef_multiplier':'attack.defense.def_multiplier',100);
     const frontIndex=lines.length,front=[magic?L('前MDEF','Soft MDEF'):L('前DEF','Soft DEF'),step.get(magic?'mdef_flat':'def_flat'),stepKeys.get(magic?'mdef_flat':'def_flat')];
     number(...front);
     visualPair(magic?L('目標 MDEF','Target MDEF'):L('目標 DEF','Target DEF'),[front,rear],[frontIndex,rearIndex]);
     number(magic?'MRES':'RES',magic?target.mres:target.res,magic?'attack.target.mres':'attack.target.res');
     pct(magic?L('無視魔法抗性','Ignore magic resistance'):L('無視物理抗性','Ignore physical resistance'),magic?def.mres_reduction:def.res_reduction,null,magic?'attack.defense.mres_reduction':'attack.defense.res_reduction');
     const resist=magic?def.mres_multiplier:def.res_multiplier;
     pct(magic?L('魔法破抗性後傷害','Magic damage after resistance'):L('物理破抗性後傷害','Physical damage after resistance'),Number.isFinite(resist)?resist*100:undefined,2,magic?'attack.defense.mres_multiplier':'attack.defense.res_multiplier',100);
   }
   metricGroup=L('技能增傷','Skill damage bonuses');
   bonus('技能增傷(裝備段)','Skill bonus (equipment)','skill_equipment');
   bonus('技能增傷(技能段)','Skill bonus (skill)','skill_passive');
 }
 metricGroup=null;
 lines.push(heading(L('技能資訊','Skill information'),'=================================================================='));
 number(L('技能等級','Skill level'),d.level,'level');
 if(d.spCost)number(L('技能 SP 消耗','Skill SP cost'),d.spCost.final_cost);
 else if(Object.hasOwn(d,'spCost'))row(L('技能 SP 消耗','Skill SP cost'),'—');
 if(segments.some(s=>s.input.kind==='physical')){
   const hit=d.physicalHit,cri=calculation.criticalProbability;
   if(calculation.accuracy)number('HIT',calculation.accuracy.hit);
   row(L('目標 FLEE','Target FLEE'),hit?.flee==null?'—':decimal(hit.flee));
   row(L('技能命中率','Skill hit chance'),hit?.final_percent==null?'—':decimal(hit.final_percent)+'%');
   row(L('目標必爆 CRI','Target guaranteed CRI'),cri?.required_cri==null?'—':decimal(cri.required_cri));
   if(cri&&cri.weapon_multiplier!==1)number(L('武器倍率前必爆 CRI','Guaranteed CRI before weapon multiplier'),cri.required_before_weapon_multiplier);
   for(const [i,s] of segments.entries()){
     if(!s.criticalProbability)continue;
     const p=s.criticalProbability.probability,suffix=segments.length>1?' ('+(i+1)+')':'';
     row(L('技能暴擊率','Skill critical chance')+suffix,decimal(p.current_percent)+'%');
     number(L('技能必爆 CRI','Skill guaranteed CRI')+suffix,p.required_cri);
   }
 }

 if(first.formula)row(L('技能公式','Skill formula'),first.formula,null,{wide:true});
 if(calculation.targetSource)row(t('calc.targetSource'),calculation.targetSource);
 return lines;
}
export function defenseText(calculation,t,english=false,worksheet=null){return reportText(defenseReport(calculation,t,english,worksheet));}
export function defenseReport(calculation,t,english=false,worksheet=null){
 const d=calculation?.defense;
 if(!d)return [message(calculation?.defenseError??t('calc.waiting'))];
 const L=(z,e)=>labels(english,z,e),lines=[];
 const row=(z,e,value,emphasis=false,keys=null,options={})=>{
   const label=L(z,e),prefix=label+': ';
   const {text,comparison}=worksheetPresentation(prefix,value,worksheet,keys,{...options,zeroBaseline:L('基準為零','zero baseline')});
   lines.push({kind:'row',label:label.trim(),value:text.slice(prefix.length).split('\n').map(v=>v.trimStart()).join('\n'),emphasis,text,comparison});
 };
 const pct=(z,e,key,multiplier=false,digits=null)=>{
   const v=d[key],scale=multiplier?100:1;
   // Legacy text retains its integer display when not comparing; compare
   // on the Core's actual values and distinguish percentage-point changes.
   const precision=worksheet&&digits===0?2:digits;
   row(z,e,fmtPercent(Number.isFinite(v)?v*scale:undefined,precision),digits===0&&multiplier,[key],{format:value=>fmtPercent(value*scale,precision),scale,suffix:' '+t('compare.percentagePoints')});
 };
 // Energy Coat is applied only to the total physical and magical lanes.
 // Convert the Core's reduction to its remaining-damage percentage for
 // consistency with the other multiplier rows; never apply it again.
 const coat=()=>{
   const reduction=calculation.energyCoat?.reduction_percent;
   const key='energy_coat_reduction_percent';
   if(!Number.isFinite(reduction)&&!worksheet?.[key])return;
   const multiplier=v=>fmtPercent(100-v,2);
   row('能量外套計算倍率','Energy Coat multiplier',multiplier(reduction??0),false,[key],{format:multiplier,scale:-1,suffix:' '+t('compare.percentagePoints')});
 };
 const pairLabels=[L('前','Soft'),L('後','Hard')];
 lines.push(heading(L('角色防禦','Character defense')));
 row('DEF','DEF',decimal(d.front_def)+' + '+decimal(d.after_def),false,['front_def','after_def'],{format:decimal,pairLabels});
 row('MDEF','MDEF',decimal(d.front_mdef)+' + '+decimal(d.body_mdef),false,['front_mdef','body_mdef'],{format:decimal,pairLabels});
 row('RES','RES',decimal(d.total_res),false,['total_res'],{format:decimal});row('MRES','MRES',decimal(d.total_mres),false,['total_mres'],{format:decimal});
 lines.push(heading(L('後段物理減傷','Back physical reduction')));
 pct('受到體型物理傷害','Incoming physical size','body_size_phys');pct('受到屬性對象物理傷害','Incoming physical target element','body_element_phys');
 pct('受到階級物理傷害','Incoming physical class','body_class_phys');pct('屬性物理攻擊傷害抗性','Physical element resistance','body_attr_resist');
 lines.push(heading(L('總計：','Total:'),L('總計：','Total:'),'subtotal'));pct('　後段物理減免後傷害','  Back physical damage remaining','back_physical_multiplier',true,0);
 lines.push(heading(L('全段物理減傷','Full physical reduction')));
 pct('受到種族物理傷害','Incoming physical race','body_race_phys');pct('受到近距離物理傷害','Incoming melee','body_melee_phys');
 pct('受到遠距離物理傷害','Incoming ranged','body_range_phys');pct('RES計算倍率','RES multiplier','res_multiplier',true,2);pct('DEF計算倍率','DEF multiplier','def_multiplier',true,2);coat();
 lines.push(heading(L('總計：','Total:'),L('總計：','Total:'),'subtotal'));pct('　全段(近)減免後傷害','  Melee damage remaining','full_melee_multiplier',true,0);pct('　全段(遠)減免後傷害','  Ranged damage remaining','full_range_multiplier',true,0);
 lines.push(heading(L('全段魔法減傷','Full magic reduction')));
 pct('受到種族魔法傷害','Incoming magic race','body_race_phys');pct('受到體型魔法傷害','Incoming magic size','body_size_magic');pct('受到屬性對象魔法傷害','Incoming magic target element','body_element_magic');
 pct('受到階級魔法傷害','Incoming magic class','body_class_magic');pct('屬性魔法攻擊傷害抗性','Magic element resistance','body_attr_resist');
 pct('MRES計算倍率','MRES multiplier','mres_multiplier',true,2);pct('MDEF計算倍率','MDEF multiplier','mdef_multiplier',true,2);coat();
 lines.push(heading(L('總計：','Total:'),L('總計：','Total:'),'subtotal'));pct('　魔法減免後傷害','  Magic damage remaining','full_magic_multiplier',true,0);
 lines.push(message(L('（減免後傷害百分比越低，承受傷害越少。）','(Lower remaining damage percentages mean less damage taken.)')));
 if(calculation.targetSource)row(t('calc.targetSource'),t('calc.targetSource'),calculation.targetSource);
 return lines;
}
// Match the legacy worksheet's alternating foreground colors. Real text
// nodes preserve exact line breaks and plain-text Ctrl+A / copy behavior.
export function paintCalculationText(node,text,doc=node.ownerDocument,comparisonLines=null){
 if(node.textContent===text&&node.firstElementChild?.classList.contains('calculation-report-line'))return;
 const scroll=node.scrollTop,left=node.scrollLeft;
 const content=doc.createDocumentFragment();
 for(const [i,line] of text.split('\n').entries()){
  if(i>0)content.append(doc.createTextNode('\n'));
  const span=doc.createElement('span');
  span.className='calculation-report-line'+(i%2?' dimmed':'');
  const start=comparisonLines?.get(i);
  if(start!=null){
   span.append(doc.createTextNode(line.slice(0,start)),...differenceParts((tag,attrs)=>{const n=doc.createElement(tag);n.className=attrs.class??'';n.textContent=attrs.text;return n;},line.slice(start)));
  }else span.textContent=line;
  content.append(span);
 }
 node.replaceChildren(content);
 node.scrollTop=scroll;node.scrollLeft=left;
}
export function paintCalculationReport(node,rows,mode,doc=node.ownerDocument){
 if(mode!=='ui'){
  node.classList.remove('calculation-visual');
  const comparisonLines=new Map();let lineIndex=0;
  for(const row of rows){
   const lines=row.text.split('\n');
   if(row.comparison){
    const offset=row.text.lastIndexOf('(');
    if(offset>=0){
     const before=row.text.slice(0,offset).split('\n');
     const first=before.length-1;
     comparisonLines.set(lineIndex+first,before.at(-1).length);
     for(let i=first+1;i<lines.length;i++)comparisonLines.set(lineIndex+i,0);
    }
   }
   lineIndex+=lines.length;
  }
  paintCalculationText(node,reportText(rows),doc,comparisonLines);
  return;
 }
 const key=JSON.stringify(rows);
 if(node.classList.contains('calculation-visual')&&node.dataset.reportKey===key)return;
 const scroll=node.scrollTop;
 const frag=doc.createDocumentFragment();
 let group=null;
 const flush=()=>{if(!group)return;if(!group.rows.length){group=null;return;}
   const card=doc.createElement('section');card.className='calculation-visual-card'+(group.variant==='summary'?' is-summary':'');
   if(group.label){const head=doc.createElement('h3');head.className='calculation-visual-heading';head.textContent=group.label;card.append(head);}
   const list=doc.createElement('div');list.className='calculation-visual-grid';
   // The legacy worksheet stays in its original order; the UI promotes
   // the actual total(s) above detail metrics in a damage summary only.
   const metrics=group.variant==='summary'?[...group.rows.filter(r=>r.emphasis),...group.rows.filter(r=>!r.emphasis)]:group.rows;
   for(const row of metrics){
     const entry=doc.createElement('div');
     entry.className='calculation-visual-row'+(row.emphasis?' is-emphasis':'')+(row.wide?' is-wide':'')+(row.comparison?' is-comparison':'');
     const label=doc.createElement('span'),value=doc.createElement('span');
     label.className='calculation-visual-label';label.textContent=row.label;
     value.className='calculation-visual-value';
     if(row.comparison){
       const before=doc.createElement('span'),arrow=doc.createElement('span'),after=doc.createElement('strong'),detail=doc.createElement('small');
       before.className='calculation-visual-before';before.textContent=row.comparison.before;
       arrow.className='calculation-visual-arrow';arrow.textContent=' → ';
       after.className='calculation-visual-after';after.textContent=row.comparison.after;
       detail.className='calculation-visual-delta';detail.append(...differenceParts((tag,attrs)=>{const n=doc.createElement(tag);n.className=attrs.class??'';n.textContent=attrs.text;return n;},row.comparison.detail));
       value.append(before,arrow,after,detail);
     }else value.textContent=row.value;
     entry.append(label,value);list.append(entry);
   }
   card.append(list);frag.append(card);group=null;
 };
 for(const row of rows.flatMap(source=>source.uiHidden?[]:[source.uiRow??source,...(source.uiAfter??[])])){
  if(row.kind==='heading'){
   // Subtotals are already labeled and emphasized; do not make a second
   // separate card for the original textual "Total:" divider.
   if(row.variant==='subtotal')continue;
   flush();group={label:row.uiLabel??row.label,variant:row.variant,rows:[]};
  }else if(row.kind==='row'){
   if(row.metricGroup&&group?.label!==row.metricGroup){flush();group={label:row.metricGroup,variant:'detail',rows:[]};}
   if(!group)group={label:null,variant:'detail',rows:[]};
   group.rows.push(row);
  }else{
   flush();const entry=doc.createElement('p');entry.className='calculation-visual-message';
   entry.textContent=row.text;frag.append(entry);
  }
 }
 flush();
 node.classList.add('calculation-visual');node.dataset.reportKey=key;
 node.replaceChildren(frag);node.scrollTop=scroll;
}
// Survival projection uses only the evaluated Core snapshot. Percent display
// conversion of DEF/MDEF multipliers is presentation, not another calculation.
export function survivalRows(calculation,english=false){
 const s=calculation?.survival,d=calculation?.defense,L=(z,e)=>labels(english,z,e);
 if(!s)return [];
 const n=decimal,pct=v=>fmtPercent(v,2),signedPct=v=>Number.isFinite(v)?(v>0?'+':'')+fmtPercent(v):'—';
 return [
  [L('近距離承傷','Melee damage received'),d?pct(d.full_melee_multiplier*100):'—'],
  [L('遠距離承傷','Ranged damage received'),d?pct(d.full_range_multiplier*100):'—'],
  [L('魔法承傷','Magic damage received'),d?pct(d.full_magic_multiplier*100):'—'],
  [L('HP 加成','HP bonus'),signedPct(s.hpPercent)+' / '+n(s.hpFlat)],
  [L('SP 加成','SP bonus'),signedPct(s.spPercent)+' / '+n(s.spFlat)],
  [L('DEF','DEF'),d?n(d.front_def)+' + '+n(d.after_def):'—'],
  [L('DEF 減傷','DEF reduction'),d?pct((1-d.def_multiplier)*100):'—'],
  [L('MDEF','MDEF'),d?n(d.front_mdef)+' + '+n(d.body_mdef):'—'],
  [L('MDEF 減傷','MDEF reduction'),d?pct((1-d.mdef_multiplier)*100):'—'],
  ...(calculation.energyCoat?[[L('能量外套減傷','Energy Coat reduction'),pct(calculation.energyCoat.reduction_percent)]]:[]),
  ['FLEE',n(s.flee)],[L('完全迴避','Perfect dodge'),n(s.perfectDodge)],
  [L('HP 自然回復加成','Natural HP recovery bonus'),signedPct(s.hpRecoveryPercent)],
  [L('SP 自然回復加成','Natural SP recovery bonus'),signedPct(s.spRecoveryPercent)],
  [L('HP 恢復 / 6秒','HP recovery / 6s'),n(s.hpTick)],
  [L('SP 恢復 / 8秒','SP recovery / 8s'),n(s.spTick)],
  [L('HP 平均 / 秒','Average HP / s'),n(s.hpPerSecond)],
  [L('SP 平均 / 秒','Average SP / s'),n(s.spPerSecond)],
  [L('HP 藥水恢復率','HP potion recovery'),pct(s.hpPotionPercent)],
  [L('SP 藥水恢復率','SP potion recovery'),pct(s.spPotionPercent)],
  ...(calculation.energyCoat?[[L('能量外套每次受擊 SP 消耗','Energy Coat SP cost per hit'),pct(calculation.energyCoat.sp_cost_tenths_percent/10)]]:[]),
  [L('SP 消耗量變動','SP consumption change'),signedPct(s.spConsumptionPercent)]
 ];
}
function paintSurvival(node,calculation,english,doc){
 const rows=survivalRows(calculation,english),L=(z,e)=>labels(english,z,e);
 const report=[],defenseEnd=calculation?.energyCoat?12:11;
 for(const [label,items,primary] of [
  [L('生存摘要','Survival summary'),rows.slice(0,3),true],
  [L('角色防禦','Character defense'),rows.slice(3,defenseEnd),false],
  [L('恢復與消耗','Recovery and consumption'),rows.slice(defenseEnd),false]
 ]){
  report.push(heading(label,label,primary?'summary':'detail'));
  report.push(...items.map(([label,value])=>({kind:'row',label,value,text:label+': '+value,emphasis:primary})));
 }
 paintCalculationReport(node,rows.length?report:[message('—')],'ui',doc);
 const recovery=[...node.querySelectorAll('.calculation-visual-heading')].find(h=>h.textContent===L('恢復與消耗','Recovery and consumption'));
 if(recovery&&!recovery.dataset.survivalTooltip){recovery.dataset.survivalTooltip='1';recovery.title=L('一般站立、未負重；不含恢復阻斷及特定藥品。','Standing, unencumbered; excludes blocked recovery and specific items.');}
}

export function paintCalculation(entry,{t,english=false,document:doc=globalThis.document,compareDamage=null,compareDefense=null,modes={},damageComparisonPending=false}){
 const data=entry?.data,c=data?.calculation;
 const trace=doc.getElementById('calculation-trace-button');if(trace)trace.disabled=!c?.damage||!!entry?.pending;
 for(const [id,formatter] of [['damage',damageReport],['defense',defenseReport]]){
  const node=doc.getElementById('calculation-'+id);
  if(!node)continue;
  node.setAttribute('aria-busy',String(!!entry?.pending||id==='damage'&&damageComparisonPending));
  const noSkill=id==='damage'&&data?.issues?.some(i=>i.code==='no_skill_selected');
  const raw=entry?.error?[message(t('log.incomplete'))]:noSkill&&!c?.damage?[message(t('calc.noSkill'))]:formatter(c,t,english);
  const compare=id==='damage'?compareDamage:compareDefense;
  const report=compare?compare(raw,entry):raw;
  const rows=data&&!data.complete?[...report,message(t('log.incomplete'))]:report;
  paintCalculationReport(node,rows,modes[id],doc);
 }
 const survival=doc.getElementById('survival-summary');if(survival)paintSurvival(survival,entry?.error?null:c,english,doc);
 const first=c?.damage?.segments?.[0];
 for(const [id,value] of [['calculation-hits',first?.hits],['calculation-percent',first?.skillResult]]){
  const node=doc.getElementById(id);if(node)node.value=value==null?'—':String(value);
 }
 const pools=doc.getElementById('calculation-pools');
 if(pools)paintCharacterPools(pools,c?.pools);
}

// Trace inspection of the actual evaluated Core steps (not an independent
// editable calculator or an approximated multiplier chain).
export function openCalculationTrace(data,{element:el,t,button,english=false,hostContainer=null,onClose=null}){
 const damage=data?.calculation?.damage;
 if(!damage)return;
 const surface=toolSurface(el,{hostContainer,onClose,label:t('workspace.damageHistory')});
 const dialog=surface.node;
 const head=hostContainer?null:el('header',{class:'analysis-head'},[el('h2',{text:t('workspace.damageHistory')}),button(t('tool.close'),()=>surface.close())]);
 const body=el('div',{class:'analysis-body'});
 if(!data.complete)body.append(el('p',{class:'notice',text:t('log.incomplete')}));
 for(const [i,segment] of (damage.traceSegments??damage.segments).entries()){
  body.append(el('h3',{text:(i+1)+'. '+segment.label+' · '+segment.formula}));
  const table=el('table',{class:'analysis-table'},[el('thead',{},[el('tr',{},['calc.stage','calc.lane','calc.before','calc.bonus','calc.unrounded','calc.after'].map(k=>el('th',{text:t(k)})))]),
   el('tbody',{},(segment.steps??[]).flatMap(step=>[
    ...[['max',step.max],['min',step.min]].filter(([,lane])=>lane).map(([label,lane])=>el('tr',{},[
      el('td',{text:damageStages[step.stage]?.[english?1:0]??step.stage,title:step.operation}),el('td',{text:t('calc.'+label)}),
      ...['before','bonus','unrounded','after'].map(k=>el('td',{text:decimal(lane[k])}))
    ]))
   ]))]);
  body.append(el('div',{class:'analysis-table-wrap'},[table]));
 }
 body.append(el('p',{class:'muted',text:t('calc.traceBoundary')}));
 dialog.append(...(head?[head]:[]),body);surface.mount();dialog.addEventListener('close',()=>dialog.remove(),{once:true});surface.show();
}
