import {toolSurface} from './tool-surface.js';
import {worksheetLine} from '../state/damage-comparison.js';
// UI formatting only. All amounts and stages come from canonical Core IPC.
const decimal=value=>typeof value==='string'&&/^-?\d+$/.test(value)?BigInt(value).toLocaleString():Number.isFinite(value)?value.toLocaleString(undefined,{maximumFractionDigits:4}):'—';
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
const heading=(label,text=section(label))=>({kind:'heading',label,text});
const reportText=rows=>rows.map(row=>row.text).join('\n');
export function damageText(calculation,t,english=false,worksheet=null){return reportText(damageReport(calculation,t,english,worksheet));}
export function damageReport(calculation,t,english=false,worksheet=null){
 const d=calculation?.damage;
 if(!d)return [message(calculation?.damageError==='no_skill_selected'?t('calc.noSkill'):calculation?.damageError??t('calc.waiting'))];
 const L=(z,e)=>labels(english,z,e), lines=[];
 const row=(label,value,keys=null,options={})=>{const prefix=padLabel(label+':',english?32:22);const text=worksheetLine(prefix,value,worksheet,keys,{...options,zeroBaseline:L('基準為零','zero baseline')});lines.push({kind:'row',label,value:text.slice(prefix.length).split('\n').map(v=>v.trimStart()).join('\n'),text,emphasis:keys?.includes('totalMin')||keys?.some(k=>k.endsWith('.totalMin'))||false});};
 const number=(label,value,key=null)=>row(label,decimal(value),key?[key]:null);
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
 row(L('使用技能','Skill used'),d.skillName??(d.skillId?'#'+d.skillId:'—'));
 const segments=d.segments??[], first=segments[0], a=d.attack??{}, target=a.target??{}, def=a.defense??{};
 if(!first)return lines;
 if(first.input.kind==='shield'){
   number(L('護盾可抵擋傷害','Shield absorbs'),first.skillResult,segmentKey(first,'skillResult'));
 }else if(segments.length===2&&segments[1].label==='split_combo'){
   for(const [i,s] of segments.entries()){
     const label=i?L('COMBO 技能（均分）','Split COMBO'):L('主技能總傷害','Main skill total');lines.push(heading(element(s)+' '+label,element(s)+' '+section(label)));
     const suffix=i?'(COMBO)':'';hitRows(s,suffix);
     damageRange(L('總傷害','Total damage')+suffix,s.totalMin,s.totalMax,[segmentKey(s,'totalMin'),segmentKey(s,'totalMax')]);
   }
   damageRange(L('總傷害','Total damage'),d.totalMin,d.totalMax,['totalMin','totalMax']);
 }else{
   const label=L('以下總傷害數值','Total damage')+(segments.length>1?L('（共 '+segments.length+' 次）',' ('+segments.length+' segments)'):'');lines.push(heading(element(first)+' '+label,element(first)+'================='+label+'==========================='));
   if(segments.length===1)hitRows(first);
   else segments.forEach((s,i)=>damageRange(L('第 '+(i+1)+'/'+segments.length+' 次傷害','Segment '+(i+1)+'/'+segments.length)+' '+element(s),s.totalMin,s.totalMax,[segmentKey(s,'totalMin'),segmentKey(s,'totalMax')]));
   damageRange(L('總傷害','Total damage'),d.totalMin,d.totalMax,['totalMin','totalMax']);
 }
 if(first.input.kind!=='shield'){
   if(d.decayHits>1){
     row(L('遞增/減段數','Decay segments'),decimal(d.decayHits)+L(' 段',' segments'),['decayHits'],{format:v=>decimal(v)+L(' 段',' segments')});
     row(L('平均每段傷害','Average damage per segment'),decimal(d.averageDamagePerDecay),['averageDamagePerDecay'],{relative:true});
   }
   lines.push(heading(L('以下各增傷數值','Damage bonuses')));
   const step=new Map(),stepKeys=new Map(),counts=new Map();
   for(const s of first.steps??[]){const key=s.stage+'.'+s.operation,n=counts.get(key)??0;counts.set(key,n+1);step.set(s.stage,s.max?.bonus);stepKeys.set(s.stage,segmentKey(first,'step.'+first.input.kind+'.'+key+'.'+n));}
   const bonus=(z,e,key,digits=null)=>pct(L(z,e),step.get(key),digits,stepKeys.get(key));
   const raw=(z,e,key)=>number(L(z,e),step.get(key),stepKeys.get(key));
   const magic=first.input.kind==='magic',physical=first.input.kind==='physical';
   if(magic){
     number(L('前MATK','Front MATK'),a.matkf,'attack.matkf');
     number(L('後MATK','Back MATK'),a.back_matk,'attack.back_matk');
     number(L('武器MATK','Weapon MATK'),a.weapon_matk,'attack.weapon_matk');
     number(L('裝備MATK+魔力','Equipment MATK + magic power'),a.magic_max,'attack.magic_max');
     bonus('MATK%','MATK%','matk_percent');
     bonus('魔法體型','Magic size','size');
     bonus('魔法屬性敵人','Magic target element','target_element');
     const tolerance=step.get('element_tolerance');
     pct(L('屬性耐受性','Element tolerance'),Number.isFinite(tolerance)?(tolerance-1)*100:undefined,null,stepKeys.get('element_tolerance'),100,-100);
     bonus('屬性魔法','Magic attack element','magic_element');
     bonus('魔法種族','Magic race','race');bonus('魔法階級','Magic class','class');
     bonus('魔物增傷','Specific monster bonus','specific_monster');raw('S.MATK','S.MATK','smatk');
   }else if(physical){
     number(L('前ATK ('+(a.dex_weapon?'DEX':'STR')+'系)','Front ATK ('+(a.dex_weapon?'DEX':'STR')+')'),a.physical_front_base,'attack.physical_front_base');
     number(L('後ATK ('+(a.dex_weapon?'DEX':'STR')+'系)','Back ATK ('+(a.dex_weapon?'DEX':'STR')+')'),a.physical_back_display,'attack.physical_back_display');
     number(L('武器ATK','Weapon ATK'),a.weapon_atk,'attack.weapon_atk');raw('修煉ATK','Mastery ATK','mastery_atk');
     pct(L('物理ATK%','Physical ATK%'),a.atk_percent,null,'attack.atk_percent');
     bonus('物理體型','Physical size','size');bonus('物理種族','Physical race','race');bonus('物理階級','Physical class','class');
     bonus('魔物增傷','Specific monster bonus','specific_monster');raw('P.ATK','P.ATK','patk');
     bonus('物理屬性敵人','Physical target element','target_element');bonus('物理命中','Hit damage','hit_damage');bonus('爆傷','Critical damage','critical_damage');
     number('CRI',a.effective_cri,'attack.effective_cri');
     bonus(first.input.ranged?'遠傷':'近傷',first.input.ranged?'Ranged damage':'Melee damage',first.input.delayed_ranged?'delayed_ranged':'near_far');
     number('CRATE',a.total_crate,'attack.total_crate');
   }else if(first.input.kind==='db'){
     bonus('遠傷','Ranged damage','near_far');
   }
   row(L('技能倍率','Skill multiplier'),decimal(first.skillResult)+(first.input.kind==='db'?'':'%'),[segmentKey(first,'skillResult')],{format:v=>decimal(v)+(first.input.kind==='db'?'':'%'),suffix:first.input.kind==='db'?'':'%',relative:true});
   bonus('屬性倍率','Element multiplier','element_multiplier');
   if(physical)pct(L('武器體型修正','Weapon size modifier'),Number.isFinite(a.weapon_penalty)?a.weapon_penalty*100:undefined,2,'attack.weapon_penalty',100);
   if(magic||physical){
     number(magic?L('後MDEF','Hard MDEF'):L('後DEF','Hard DEF'),magic?target.mdef:target.def,magic?'attack.target.mdef':'attack.target.def');
     pct(magic?L('無視魔法階級防禦','Ignore magic class defense'):L('無視階級防禦','Ignore class defense'),magic?a.ignore_magic_class_def:a.ignore_physical_class_def,null,magic?'attack.ignore_magic_class_def':'attack.ignore_physical_class_def');
     pct(magic?L('無視魔法種族防禦','Ignore magic race defense'):L('無視種族防禦','Ignore race defense'),magic?a.ignore_magic_race_def:a.ignore_physical_race_def,null,magic?'attack.ignore_magic_race_def':'attack.ignore_physical_race_def');
     const hard=magic?def.mdef_multiplier:def.def_multiplier;
     pct(magic?L('魔法破防後傷害','Magic damage after defense'):L('物理破防後傷害','Physical damage after defense'),Number.isFinite(hard)?hard*100:undefined,2,magic?'attack.defense.mdef_multiplier':'attack.defense.def_multiplier',100);
     number(magic?L('前MDEF','Soft MDEF'):L('前DEF','Soft DEF'),step.get(magic?'mdef_flat':'def_flat'),stepKeys.get(magic?'mdef_flat':'def_flat'));
     number(magic?'MRES':'RES',magic?target.mres:target.res,magic?'attack.target.mres':'attack.target.res');
     pct(magic?L('無視魔法抗性','Ignore magic resistance'):L('無視物理抗性','Ignore physical resistance'),magic?def.mres_reduction:def.res_reduction,null,magic?'attack.defense.mres_reduction':'attack.defense.res_reduction');
     const resist=magic?def.mres_multiplier:def.res_multiplier;
     pct(magic?L('魔法破抗性後傷害','Magic damage after resistance'):L('物理破抗性後傷害','Physical damage after resistance'),Number.isFinite(resist)?resist*100:undefined,2,magic?'attack.defense.mres_multiplier':'attack.defense.res_multiplier',100);
   }
   bonus('技能增傷(裝備段)','Skill bonus (equipment)','skill_equipment');
   bonus('技能增傷(技能段)','Skill bonus (skill)','skill_passive');
 }
 lines.push(heading(L('技能資訊','Skill information'),'=================================================================='));
 number(L('技能等級','Skill level'),d.level,'level');
 if(first.formula)row(L('技能公式','Skill formula'),first.formula);
 if(calculation.targetSource)row(t('calc.targetSource'),calculation.targetSource);
 return lines;
}
export function defenseText(calculation,t,english=false){return reportText(defenseReport(calculation,t,english));}
export function defenseReport(calculation,t,english=false){
 const d=calculation?.defense;
 if(!d)return [message(calculation?.defenseError??t('calc.waiting'))];
 const L=(z,e)=>labels(english,z,e),lines=[];
 const row=(z,e,value,emphasis=false)=>{const label=L(z,e);lines.push({kind:'row',label:label.trim(),value,emphasis,text:label+': '+value});};
 const pct=(z,e,key,multiplier=false,digits=null)=>{
   const v=d[key];row(z,e,fmtPercent(Number.isFinite(v)?(multiplier?v*100:v):undefined,digits),digits===0&&multiplier);
 };
 lines.push(heading(L('角色防禦','Character defense')));
 row('DEF','DEF',decimal(d.front_def)+' + '+decimal(d.after_def));
 row('MDEF','MDEF',decimal(d.front_mdef)+' + '+decimal(d.body_mdef));
 row('RES','RES',decimal(d.total_res));row('MRES','MRES',decimal(d.total_mres));
 lines.push(heading(L('後段物理減傷','Back physical reduction')));
 pct('受到體型物理傷害','Incoming physical size','body_size_phys');pct('受到屬性對象物理傷害','Incoming physical target element','body_element_phys');
 pct('受到階級物理傷害','Incoming physical class','body_class_phys');pct('屬性物理攻擊傷害抗性','Physical element resistance','body_attr_resist');
 lines.push(heading(L('總計：','Total:'),L('總計：','Total:')));pct('　後段物理減免後傷害','  Back physical damage remaining','back_physical_multiplier',true,0);
 lines.push(heading(L('全段物理減傷','Full physical reduction')));
 pct('受到種族物理傷害','Incoming physical race','body_race_phys');pct('受到近距離物理傷害','Incoming melee','body_melee_phys');
 pct('受到遠距離物理傷害','Incoming ranged','body_range_phys');pct('RES計算倍率','RES multiplier','res_multiplier',true,2);pct('DEF計算倍率','DEF multiplier','def_multiplier',true,2);
 lines.push(heading(L('總計：','Total:'),L('總計：','Total:')));pct('　全段(近)減免後傷害','  Melee damage remaining','full_melee_multiplier',true,0);pct('　全段(遠)減免後傷害','  Ranged damage remaining','full_range_multiplier',true,0);
 lines.push(heading(L('全段魔法減傷','Full magic reduction')));
 pct('受到種族魔法傷害','Incoming magic race','body_race_phys');pct('受到體型魔法傷害','Incoming magic size','body_size_magic');pct('受到屬性對象魔法傷害','Incoming magic target element','body_element_magic');
 pct('受到階級魔法傷害','Incoming magic class','body_class_magic');pct('屬性魔法攻擊傷害抗性','Magic element resistance','body_attr_resist');
 pct('MRES計算倍率','MRES multiplier','mres_multiplier',true,2);pct('MDEF計算倍率','MDEF multiplier','mdef_multiplier',true,2);
 lines.push(heading(L('總計：','Total:'),L('總計：','Total:')));pct('　魔法減免後傷害','  Magic damage remaining','full_magic_multiplier',true,0);
 lines.push(message(L('（減免後傷害百分比越低，承受傷害越少。）','(Lower remaining damage percentages mean less damage taken.)')));
 if(calculation.targetSource)row(t('calc.targetSource'),t('calc.targetSource'),calculation.targetSource);
 return lines;
}
// Match the legacy worksheet's alternating foreground colors. Real text
// nodes preserve exact line breaks and plain-text Ctrl+A / copy behavior.
export function paintCalculationText(node,text,doc=node.ownerDocument){
 if(node.textContent===text&&node.firstElementChild?.classList.contains('calculation-report-line'))return;
 const scroll=node.scrollTop,left=node.scrollLeft;
 const content=doc.createDocumentFragment();
 for(const [i,line] of text.split('\n').entries()){
  if(i>0)content.append(doc.createTextNode('\n'));
  const span=doc.createElement('span');
  span.className='calculation-report-line'+(i%2?' dimmed':'');
  span.textContent=line;
  content.append(span);
 }
 node.replaceChildren(content);
 node.scrollTop=scroll;node.scrollLeft=left;
}
export function paintCalculationReport(node,rows,mode,doc=node.ownerDocument){
 if(mode!=='ui'){
  node.classList.remove('calculation-visual');
  paintCalculationText(node,reportText(rows),doc);
  return;
 }
 const key=JSON.stringify(rows);
 if(node.classList.contains('calculation-visual')&&node.dataset.reportKey===key)return;
 const scroll=node.scrollTop;
 const frag=doc.createDocumentFragment();
 for(const row of rows){
  const entry=doc.createElement('div');
  if(row.kind==='heading'){
   entry.className='calculation-visual-heading';entry.textContent=row.label;
  }else if(row.kind==='row'){
   entry.className='calculation-visual-row'+(row.emphasis?' is-emphasis':'');
   const label=doc.createElement('span'),value=doc.createElement('span');
   label.className='calculation-visual-label';label.textContent=row.label;
   value.className='calculation-visual-value';value.textContent=row.value;
   entry.append(label,value);
  }else{entry.className='calculation-visual-message';entry.textContent=row.text;}
  frag.append(entry);
 }
 node.classList.add('calculation-visual');node.dataset.reportKey=key;
 node.replaceChildren(frag);node.scrollTop=scroll;
}
export function paintCalculation(entry,{t,english=false,document:doc=globalThis.document,compareDamage=null,modes={}}){
 const data=entry?.data,c=data?.calculation;
 const trace=doc.getElementById('calculation-trace-button');if(trace)trace.disabled=!c?.damage||!!entry?.pending;
 for(const [id,formatter] of [['damage',damageReport],['defense',defenseReport]]){
  const node=doc.getElementById('calculation-'+id);
  if(!node)continue;
  node.setAttribute('aria-busy',String(!!entry?.pending));
  const noSkill=id==='damage'&&data?.issues?.some(i=>i.code==='no_skill_selected');
  const raw=entry?.error?[message(t('log.incomplete'))]:noSkill&&!c?.damage?[message(t('calc.noSkill'))]:formatter(c,t,english);
  const report=id==='damage'&&compareDamage?compareDamage(raw,entry):raw;
  const rows=data&&!data.complete?[...report,message(t('log.incomplete'))]:report;
  paintCalculationReport(node,rows,modes[id],doc);
 }
 const first=c?.damage?.segments?.[0];
 for(const [id,value] of [['calculation-hits',first?.hits],['calculation-percent',first?.skillResult]]){
  const node=doc.getElementById(id);if(node)node.value=value==null?'—':String(value);
 }
 const pools=doc.getElementById('calculation-pools');
 if(pools)pools.textContent=c?.pools?'HP '+decimal(c.pools.hpCurrent)+' / '+decimal(c.pools.hpMax)+'　SP '+decimal(c.pools.spCurrent)+' / '+decimal(c.pools.spMax):'HP —　SP —';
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
