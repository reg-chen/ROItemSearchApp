import test from 'node:test';
import assert from 'node:assert/strict';
import {skillRuleFormValues,skillRuleFromForm,RULE_FLAGS} from '../ui/state/skill-rule-form.js';
import {skillRuleForm} from '../ui/views/skill-rule-form.js';
import {openSkillEditor} from '../ui/views/skill-editor.js';
import {translate} from '../ui/presentation/strings.js';

const fixture=()=>({
 schema_version:1,kind:'magic',max_level:5,element:0,formula:'(3000+Sklv*600)*BaseLv/100',hits:'-10',
 ranged:false,delayed_ranged:false,skill_cannon:false,ignore_projectile_element:false,magic_projectile_element:true,half_bypass_def:false,half_bypass_res:true,
 decay_hits:4,special_ranged_weapons:[23,1,999],critical_formula:'0.5',special_formula:'1',special_races:[0,9,9999],special_buffs:[2053,5076],special_critical:0,special_atk_formula:'',
 combo:{formula:'10*Sklv',hits:'-2',element:null,special_formula:null},round_bonus:{mode:'multiply',initial:1,step:-0.1}
});
test('unchanged SkillRuleSpec roundtrips all fields exactly, including zero, null and ordered IDs',()=>{
 const input=fixture();
 const raw=skillRuleFormValues(input);
 const result=skillRuleFromForm(input,raw);
 assert.deepEqual(result,input);assert.notEqual(result,input);
 for(const combo of [null,input.combo])for(const round_bonus of [{mode:'none'},{mode:'add',initial:0,step:2},input.round_bonus]){
  const spec={...input,combo,round_bonus};assert.deepEqual(skillRuleFromForm(spec,skillRuleFormValues(spec)),spec);
 }
});
test('field edits serialize to the Core schema without interpreting expression strings',()=>{
 const input=fixture(),raw=skillRuleFormValues(input);
 Object.assign(raw,{kind:'physical',max_level:'7',element:'8',formula:'Sklv*(100+BaseLv)',hits:'Sklv*-2',decay_hits:'3',critical_formula:'',special_critical:'-1',special_atk_formula:'MHP/100',special_races:[0,2],special_ranged_weapons:[11,23],special_buffs:[444],combo_element:'0',combo_special:'total_INT*5',round_mode:'add',round_initial:'100',round_step:'-0.5'});
 for(const key of RULE_FLAGS)raw[key]=!raw[key];
 const result=skillRuleFromForm(input,raw);
 assert.equal(result.kind,'physical');assert.equal(result.max_level,7);assert.equal(result.element,8);assert.equal(result.formula,raw.formula);assert.equal(result.hits,raw.hits);assert.equal(result.critical_formula,null);assert.equal(result.special_critical,-1);assert.equal(result.combo.element,0);assert.equal(result.combo.special_formula,raw.combo_special);assert.deepEqual(result.round_bonus,{mode:'add',initial:100,step:-0.5});assert.deepEqual(result.special_buffs,[444]);assert.deepEqual(result.special_races,[0,2]);assert.deepEqual(result.special_ranged_weapons,[11,23]);for(const key of RULE_FLAGS)assert.notEqual(result[key],input[key]);
 raw.combo_enabled=false;raw.round_mode='none';assert.deepEqual(skillRuleFromForm(input,raw).round_bonus,{mode:'none'});assert.equal(skillRuleFromForm(input,raw).combo,null);
 const blank={...input,combo:null,round_bonus:{mode:'none'}};const b=skillRuleFormValues(blank);b.combo_enabled=true;b.combo_formula='1';b.combo_element='';b.combo_special='';assert.deepEqual(skillRuleFromForm(blank,b).combo,{formula:'1',hits:'1',element:null,special_formula:null});
});
test('rejects lossy numeric fields before the request but leaves formula validation to Core',()=>{
 const input=fixture();
 for(const [field,value] of [['max_level',''],['max_level','65536'],['element','10'],['decay_hits','-1'],['special_critical','Infinity'],['special_buffs',[4294967296]],['combo_element','11'],['round_step','NaN']]){
  const raw=skillRuleFormValues(input);raw[field]=value;assert.throws(()=>skillRuleFromForm(input,raw),new RegExp(field));
 }
 const raw=skillRuleFormValues(input);raw.formula='not an expression';assert.equal(skillRuleFromForm(input,raw).formula,'not an expression');
});

// Exercise actual field creation and edits through the same view used by
// the standalone tool. This lightweight fake element checks interactions
// without requiring a WebView on the CI runner.
class Node {
 constructor(tag,props={},children=[]){this.tag=tag;this.props=props;this.listeners={};this.children=children;this.value='';for(const [key,value] of Object.entries(props)){if(key.startsWith('on'))this.addEventListener(key.slice(2),value);else if(key==='checked')this.checked=value;else if(key==='text')this.textContent=value;}}
 addEventListener(kind,fn){(this.listeners[kind]??=[]).push(fn);}
 replaceChildren(...children){this.children=children;}
 append(...children){this.children.push(...children);}
 dispatchEvent(event){this.fire(event.type);}
 remove(){this.removed=true;}
 querySelector(tag){return find(this,node=>node.tag===tag);}
 fire(kind){let result;for(const fn of this.listeners[kind]??[])result=fn({target:this,key:'Enter',preventDefault(){}});return result;}
}
function find(root,predicate){if(predicate(root))return root;for(const child of root.children??[]){const hit=find(child,predicate);if(hit)return hit;}return null;}
test('actual field view uses localized typed controls, supports named trigger selection, and never requires JSON',()=>{
 const spec=fixture(),t=key=>translate('zh-TW',key);let edits=0;
 const form=skillRuleForm({el:(...args)=>new Node(...args),t,spec,rows:[{id:'2053',name:'爆擊增益'},{id:'444',name:'爆破'}],onDirty:()=>edits++});
 const get=k=>find(form.node,node=>node.props?.['aria-label']===t('skillForm.'+k)&&['input','textarea','select'].includes(node.tag));
 assert.equal(get('kind').tag,'select');
 assert.equal(get('formula').tag,'textarea');
 assert.equal(get('formula').value,spec.formula);
 assert.deepEqual(form.read(),spec);
 const formula=get('formula');formula.value='100*Sklv';formula.fire('input');
 const trigger=get('special_buffs');trigger.value='爆破';trigger.fire('input');
 const result=form.read();assert.equal(result.formula,'100*Sklv');assert.deepEqual(result.special_buffs,[2053,5076,444]);assert.ok(edits>=2);
 trigger.value='未匹配名稱';assert.throws(()=>form.read(),/欄位數值無效/);
});

test('standalone editor saves actual form DTO through native adapter and can save a custom copy and close',async()=>{
 const root=new Node('main'),rows=[{id:'2213',name:'毀滅慧星',source:'official',spec:fixture()}],calls=[];
 const t=key=>translate('zh-TW',key),el=(...args)=>new Node(...args),button=(text,action)=>el('button',{text,onclick:action});
 let closed=false,changed=0;
 const adapter={
  rows:async()=>structuredClone(rows),
  labels:async()=>[{id:'2213',name:'毀滅慧星'},{id:'444',name:'狀態技能'}],
  set:async(id,name,spec)=>{calls.push({id,name,spec});const row={id,name,spec,source:id.startsWith('custom:')?'custom':'override'};const i=rows.findIndex(r=>r.id===id);if(i<0)rows.push(row);else rows[i]=row;}
 };
 const modal=openSkillEditor({element:el,t,button,adapter,hostContainer:root,onClose:()=>{closed=true;},onChanged:()=>changed++});
 await new Promise(resolve=>setTimeout(resolve,0));
 const byLabel=k=>find(modal,node=>node.props?.['aria-label']===t('skillForm.'+k)&&['input','textarea','select'].includes(node.tag));
 const clicked=k=>find(modal,node=>node.tag==='button'&&node.textContent===t(k)).fire('click');
 byLabel('formula').value='100*Sklv';byLabel('formula').fire('input');
 await clicked('save');
 assert.equal(calls[0].id,'2213');assert.equal(calls[0].spec.formula,'100*Sklv');assert.equal(calls[0].spec.max_level,5);assert.equal(changed,1);
 await clicked('skills.new');
 const name=byLabel('name');name.value='測試規則';name.fire('input');
 byLabel('hits').value='-5';byLabel('hits').fire('input');
 await clicked('skillForm.saveClose');
 assert.match(calls[1].id,/^custom:[a-f0-9]{32}$/);assert.equal(calls[1].name,'測試規則');assert.equal(calls[1].spec.hits,'-5');assert.equal(calls[1].spec.formula,'100*Sklv');assert.equal(changed,2);assert.equal(closed,true);
});

test('incomplete official source is visible and editable without claiming a compiled rule',async()=>{
 const root=new Node('main'),draft={...fixture(),max_level:0,formula:''};
 const rows=[{id:'116',name:'地雷陷阱',source:'incomplete',spec:null,source_draft:draft,source_gap:{missing_max_level:true,missing_main_formula:true}}],calls=[];
 const t=key=>translate('zh-TW',key),el=(...args)=>new Node(...args),button=(text,action)=>el('button',{text,onclick:action});
 const adapter={rows:async()=>structuredClone(rows),set:async(id,name,spec)=>{calls.push({id,name,spec});rows[0]={...rows[0],spec,source:'override'};}};
 const modal=openSkillEditor({element:el,t,button,adapter,hostContainer:root});
 await new Promise(resolve=>setTimeout(resolve,0));
 const input=k=>find(modal,node=>node.props?.['aria-label']===t('skillForm.'+k)&&['input','textarea','select'].includes(node.tag));
 assert.equal(input('max_level').value,'0');assert.equal(input('formula').value,'');
 const selection=find(modal,node=>node.props?.class==='skill-editor-selection');
 assert.match(selection.textContent,/官方來源缺少欄位/);
 input('max_level').value='5';input('max_level').fire('input');
 input('formula').value='100*Sklv';input('formula').fire('input');
 await find(modal,node=>node.tag==='button'&&node.textContent===t('save')).fire('click');
 assert.equal(calls[0].id,'116');assert.equal(calls[0].spec.max_level,5);assert.equal(calls[0].spec.formula,'100*Sklv');
});

test('legacy fill order, projectile context, multi-ID input and signed round notation',()=>{
 const input={...fixture(),combo:null,round_bonus:{mode:'none'},special_buffs:[]},t=key=>translate('zh-TW',key);
 const form=skillRuleForm({el:(...args)=>new Node(...args),t,spec:input,rows:[{id:'2213',name:'毀滅慧星'}],onDirty:()=>{}});
 const get=k=>find(form.node,node=>node.props?.['aria-label']===t('skillForm.'+k)&&['input','textarea','select'].includes(node.tag));
 const fields=form.node.children.map(n=>n.children[0]?.textContent);
 assert.deepEqual(fields.slice(0,10),['kind','ranged','delayed_ranged','skill_cannon','special_ranged_weapons','max_level','formula','element','hits','critical_formula'].map(k=>t('skillForm.'+k)));
 assert.equal(get('combo_formula').value,'');assert.equal(get('combo_hits').value,'');
 assert.equal(get('round_initial').value,'');assert.deepEqual(form.read(),input);
 const edit=(k,value)=>{const control=get(k);control.value=value;control.fire(control.tag==='select'?'change':'input');};
 edit('combo_formula','Sklv*100');edit('combo_hits','-3');edit('special_buffs','2213,2053|5076');
 edit('round_initial','*1');edit('round_step','-0.1');
 let result=form.read();assert.deepEqual(result.combo,{formula:'Sklv*100',hits:'-3',element:null,special_formula:null});
 assert.deepEqual(result.special_buffs,[2213,2053,5076]);assert.deepEqual(result.round_bonus,{mode:'multiply',initial:1,step:-0.1});
 edit('round_initial','+800');edit('round_step','-100');result=form.read();
 assert.deepEqual(result.round_bonus,{mode:'add',initial:800,step:-100});
 edit('combo_formula','');edit('combo_hits','');edit('round_initial','');edit('round_step','');
 result=form.read();assert.equal(result.combo,null);assert.deepEqual(result.round_bonus,{mode:'none'});
 const projectile=find(form.node,n=>n.props?.class==='skill-form-element');
 assert.equal(projectile.children[1].hidden,true);assert.equal(projectile.children[2].hidden,false);
 edit('kind','physical');
 assert.equal(projectile.children[1].hidden,false);assert.equal(projectile.children[2].hidden,true);
});
test('legacy toolbar uses one search/dropdown and shows official code read-only',async()=>{
 const root=new Node('main'),rows=[{id:'2213',name:'毀滅慧星',source:'official',spec:fixture()}];
 const t=key=>translate('zh-TW',key),el=(...args)=>new Node(...args),button=(text,action)=>el('button',{text,onclick:action});
 const modal=openSkillEditor({element:el,t,button,adapter:{rows:async()=>rows,labels:async()=>[{id:'2213',name:'毀滅慧星',code:'WL_COMET'}]},hostContainer:root});
 await new Promise(resolve=>setTimeout(resolve,0));
 const field=k=>find(modal,node=>node.props?.['aria-label']===t('skillForm.'+k)&&node.tag==='input');
 assert.equal(field('id').value,'2213');assert.equal(field('code').value,'WL_COMET');
 assert.equal(field('id').props.readonly,'');assert.equal(field('code').props.readonly,'');
 const list=find(modal,n=>n.tag==='select'&&n.props?.['aria-label']===t('skills.select'));
 assert.equal(list.props.size,undefined);assert.equal(list.value,'2213');
});
