import {toolSurface} from './tool-surface.js';
// UI formatting only. All amounts and stages come from canonical Core IPC.
const decimal=value=>typeof value==='string'&&/^-?\d+$/.test(value)?BigInt(value).toLocaleString():Number.isFinite(value)?value.toLocaleString(undefined,{maximumFractionDigits:4}):'—';
const range=(a,b)=>a===b?decimal(b):decimal(a)+' ~ '+decimal(b);
const percent=value=>Number.isFinite(value)?(value*100).toFixed(2).replace(/\.?0+$/,'')+'%':'—';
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
const defenseRows=[
 ['front_def','前 DEF','Soft DEF'],['after_def','後 DEF','Hard DEF'],['front_mdef','前 MDEF','Soft MDEF'],
 ['body_mdef','後 MDEF','Hard MDEF'],['body_def','裝備 DEF','Equipment DEF'],['stat_res','素質 RES','Stat RES'],['body_res','裝備 RES','Equipment RES'],['total_res','RES','RES'],['stat_mres','素質 MRES','Stat MRES'],['body_mres','裝備 MRES','Equipment MRES'],['total_mres','MRES','MRES'],
 ['body_size_phys','體型物理減傷','Size physical'],['body_size_magic','體型魔法減傷','Size magical'],
 ['body_element_phys','屬性物理減傷','Element physical'],['body_element_magic','屬性魔法減傷','Element magical'],
 ['body_race_phys','種族物理減傷','Race physical'],['body_class_phys','階級物理減傷','Class physical'],
 ['body_class_magic','階級魔法減傷','Class magical'],['body_attr_resist','屬性耐性','Element resistance'],
 ['body_melee_phys','近距離物理減傷','Melee reduction'],['body_range_phys','遠距離物理減傷','Ranged reduction'],
 ['back_physical_multiplier','後段物理倍率','Back physical multiplier'],['res_multiplier','RES 倍率','RES multiplier'],
 ['def_multiplier','DEF 倍率','DEF multiplier'],['mres_multiplier','MRES 倍率','MRES multiplier'],
 ['mdef_multiplier','MDEF 倍率','MDEF multiplier'],['full_melee_multiplier','近距離承受傷害倍率','Melee incoming multiplier'],
 ['full_range_multiplier','遠距離承受傷害倍率','Ranged incoming multiplier'],['full_magic_multiplier','魔法承受傷害倍率','Magical incoming multiplier']
];
export function damageText(calculation,t,english=false){
 const d=calculation?.damage;
 if(!d)return calculation?.damageError==='no_skill_selected'?t('calc.noSkill'):calculation?.damageError??t('calc.waiting');
 const lines=[];
 for(const [i,s] of d.segments.entries()){
  const kind=s.label==='main'?t('calc.main'):s.label==='split_combo'?t('calc.split'):t('calc.combo');
  lines.push('【'+(ELEMENTS[s.input.attack_element]?t('target.'+ELEMENTS[s.input.attack_element]):'#'+s.input.attack_element)+'】 '+kind+(d.segments.length>1?' '+(i+1):''));
  if(s.input.kind==='shield'){lines.push(t('calc.shield')+' '+decimal(s.skillResult),'');continue;}
  lines.push(t('calc.perHit')+' '+range(s.hitMin,s.hitMax),t('workspace.damageHits')+': '+decimal(s.hits),t('calc.total')+' '+range(s.totalMin,s.totalMax));
  lines.push(t('calc.formulaResult')+' '+decimal(s.skillResult));
  lines.push(t('calc.damageStages'));
  for(const step of s.steps??[]){
   const row=damageStages[step.stage];const name=row?.[english?1:0]??step.stage;
   lines.push(name+': '+range(step.min?.bonus??step.max.bonus,step.max.bonus)+'  ('+range(step.min?.after??step.max.after,step.max.after)+')');
  }
  lines.push('');
 }
 if(d.segments.some(s=>s.input.kind!=='shield'))lines.push(t('calc.total')+' '+range(d.totalMin,d.totalMax));
 lines.push(t('workspace.skillLevel')+': '+decimal(d.level));
 const a=d.attack;
 if(a)lines.push('ATK: '+decimal(a.front_atk)+' / '+range(a.weapon_back_min,a.weapon_back_max),'MATK: '+decimal(a.matkf)+' / '+range(a.magic_min,a.magic_max));
 if(calculation.targetSource)lines.push(t('calc.targetSource')+': '+calculation.targetSource);
 return lines.join('\n');
}
export function defenseText(calculation,t,english=false){
 const d=calculation?.defense;
 if(!d)return calculation?.defenseError??t('calc.waiting');
 const lines=defenseRows.map(([key,z,e])=>{
  const value=d[key];return (english?e:z)+': '+(key.endsWith('_multiplier')?percent(value):decimal(value)+(/^(body_(size|element|race|class|attr|melee|range))/.test(key)?'%':''));
 });
 if(calculation.targetSource)lines.push(t('calc.targetSource')+': '+calculation.targetSource);
 return lines.join('\n');
}
export function paintCalculation(entry,{t,english=false,document:doc=globalThis.document}){
 const data=entry?.data,c=data?.calculation;
 const trace=doc.getElementById('calculation-trace-button');if(trace)trace.disabled=!c?.damage||!!entry?.pending;
 for(const [id,formatter] of [['damage',damageText],['defense',defenseText]]){
  const node=doc.getElementById('calculation-'+id);
  if(!node)continue;
  node.setAttribute('aria-busy',String(!!entry?.pending));
  const text=entry?.error?t('log.incomplete'):formatter(c,t,english)+(data&&!data.complete?'\n'+t('log.incomplete'):'');
  if(node.textContent!==text){const scroll=node.scrollTop;node.textContent=text;node.scrollTop=scroll;}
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
 const head=el('header',{class:'analysis-head'},[el('h2',{text:t('workspace.damageHistory')}),button(t('tool.close'),()=>surface.close())]);
 const body=el('div',{class:'analysis-body'});
 if(!data.complete)body.append(el('p',{class:'notice',text:t('log.incomplete')}));
 for(const [i,segment] of damage.segments.entries()){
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
 dialog.append(head,body);surface.mount();dialog.addEventListener('close',()=>dialog.remove(),{once:true});surface.show();
}
