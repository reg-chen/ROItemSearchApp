// Presentation DTO conversion only. No expression evaluation or game rules.
export const RULE_FLAGS=['ranged','delayed_ranged','skill_cannon','ignore_projectile_element','magic_projectile_element','half_bypass_def','half_bypass_res'];
export const RULE_OPTIONAL_FORMULAS=['critical_formula','special_formula','special_atk_formula'];
export const RULE_IDS=['special_ranged_weapons','special_races','special_buffs'];
export const RULE_ELEMENTS=['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'];
export const RULE_RACES=['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'];
export const RULE_WEAPONS=[0,1,2,3,4,5,6,7,8,10,11,12,13,14,15,16,17,18,19,20,21,22,23];
const str=v=>v==null?'':String(v);
export function skillRuleFormValues(spec){
 const values={kind:spec.kind,max_level:str(spec.max_level),element:str(spec.element),formula:spec.formula,hits:spec.hits,decay_hits:str(spec.decay_hits),special_critical:str(spec.special_critical),combo_enabled:!!spec.combo,combo_formula:spec.combo?.formula??'',combo_hits:spec.combo?.hits??'1',combo_element:str(spec.combo?.element),combo_special:str(spec.combo?.special_formula),round_mode:spec.round_bonus.mode,round_initial:str(spec.round_bonus.initial??(spec.round_bonus.mode==='multiply'?1:0)),round_step:str(spec.round_bonus.step??0)};
 for(const key of RULE_FLAGS)values[key]=spec[key];
 for(const key of RULE_OPTIONAL_FORMULAS)values[key]=str(spec[key]);
 for(const key of RULE_IDS)values[key]=[...spec[key]];
 return values;
}
function number(raw,key,{min=-Infinity,max=Infinity,integer=false,optional=false}={}){
 if(optional&&String(raw).trim()==='')return null;
 const value=Number(raw);
 if(String(raw).trim()===''||!Number.isFinite(value)||value<min||value>max||integer&&!Number.isInteger(value))throw Error(key);
 return value;
}
export function skillRuleFromForm(original,values){
 const next=structuredClone(original),initial=skillRuleFormValues(original);
 // Retain exact unchanged values, including the distinction between null and
 // an explicitly empty optional formula (a valid persisted rule).
 const changed=(key)=>JSON.stringify(values[key])!==JSON.stringify(initial[key]);
 const apply=(key,parse)=>{if(changed(key))next[key]=parse(values[key]);};
 const uint=(key,max=4294967295,min=0)=>number(values[key],key,{integer:true,min,max});
 const optionalText=v=>v===''?null:v;
 apply('kind',v=>v);
 apply('max_level',()=>uint('max_level',65535,1));
 apply('element',()=>uint('element',9));
 apply('decay_hits',()=>uint('decay_hits'));
 apply('formula',v=>v);apply('hits',v=>v);
 for(const key of RULE_FLAGS)apply(key,v=>Boolean(v));
 for(const key of RULE_OPTIONAL_FORMULAS)apply(key,optionalText);
 apply('special_critical',v=>number(v,'special_critical',{optional:true}));
 for(const key of RULE_IDS)apply(key,v=>v.map(n=>number(n,key,{integer:true,min:0,max:4294967295})));
 if(!values.combo_enabled)next.combo=null;
 else if(!original.combo||['combo_formula','combo_hits','combo_element','combo_special'].some(changed)){
  next.combo={...(original.combo??{}),formula:values.combo_formula,hits:values.combo_hits,element:number(values.combo_element,'combo_element',{integer:true,min:0,max:9,optional:true}),special_formula:original.combo&&!changed('combo_special')?original.combo.special_formula:optionalText(values.combo_special)};
 }
 if(values.round_mode==='none')next.round_bonus={mode:'none'};
 else if(['round_mode','round_initial','round_step'].some(changed))next.round_bonus={mode:values.round_mode,initial:number(values.round_initial,'round_initial'),step:number(values.round_step,'round_step')};
 return next;
}
