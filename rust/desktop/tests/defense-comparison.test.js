import test from 'node:test';
import assert from 'node:assert/strict';
import {defenseText,defenseReport,survivalRows} from '../ui/views/calculation.js';
import {createNativeHost} from '../ui/adapters/native-host.js';
import {createDamageController} from '../ui/controllers/damage-controller.js';
import {createWorkspaceState} from '../ui/controllers/workspace-state.js';
import {current} from '../ui/state/workspace.js';
const t=key=>key==='compare.percentagePoints'?'百分點':key;
const profile={defense:{front_def:'9007199254740994',after_def:'0',front_mdef:'5',body_mdef:2,total_res:'4',total_mres:'3',full_magic_multiplier:.75}};
const worksheet={
 front_def:{baseline:'9007199254740993',current:'9007199254740994',delta:{absolute:'1'}},
 after_def:{baseline:'0',current:'0',delta:{absolute:'0'}},
 full_magic_multiplier:{baseline:1,current:.75,delta:{absolute:-.25}}
};
test('defense text and semantic UI rows display the same native deltas and exact integers',()=>{
 const report=defenseReport(profile,t,false,worksheet);
 const text=defenseText(profile,t,false,worksheet);
 assert.equal(text,report.map(row=>row.text).join('\n'));
 assert.match(text,/9,007,199,254,740,993 \+ 0 → 9,007,199,254,740,994 \+ 0  \(前 \+1 \/ 後 0\)/);
 assert.match(text,/魔法減免後傷害: 100\.00% → 75\.00%  \(-25 百分點\)/);
 const magic=report.find(row=>row.label==='魔法減免後傷害');
 assert.equal(magic.emphasis,true);
 assert.deepEqual(magic.comparison,{before:'100.00%',after:'75.00%',detail:'(-25 百分點)'});
 assert.equal(magic.value,'100.00% → 75.00%  (-25 百分點)');
 assert.doesNotMatch(defenseText(profile,t),/→|百分點/);
});
test('live defense and survival render exact wire integers without comparison',()=>{
 const report=defenseReport(profile,t);
 assert.match(defenseText(profile,t),/DEF: 9,007,199,254,740,994 \+ 0/);
 assert.equal(report.find(row=>row.label==='DEF').value,'9,007,199,254,740,994 + 0');
 const survival=survivalRows({...profile,survival:{}});
 assert.equal(survival.find(([label])=>label==='DEF')[1],'9,007,199,254,740,994 + 0');
 assert.equal(survival.find(([label])=>label==='魔法承傷')[1],'75.00%');
});
test('defense IPC is fixed-purpose and leaves the outgoing baseline intact',async()=>{
 const calls=[];
 const host=createNativeHost(async(command,args)=>{calls.push([command,args]);return null;});
 const source={nativeId:'example',draft:{}};
 await host.defenseBaseline.restore();
 await host.defenseBaseline.save(source);
 await host.defenseBaseline.compare(source);
 assert.deepEqual(calls,[['defense_baseline_restore',{}],['defense_baseline_save',{source}],['defense_baseline_compare',{source}]]);
 assert.ok(host.damageBaseline);
});
test('defense controller compares independently and rejects stale async results',async()=>{
 const state=createWorkspaceState(),project=current(state.workspace),entry={key:'key',data:{calculation:profile,complete:true}};
 const outgoing={calculation:{damage:{segments:[{label:'main'}]}}};
 state.comparison.baseline=outgoing;
 state.defenseComparison.baseline={calculation:profile};
 let deferred,painted=0,key='key';
 state.host.client={defenseBaseline:{compare:()=>new Promise(resolve=>deferred=resolve)}};
 const controllers={projection:{projectionKey:()=>key,paintCharacterProjection:()=>painted++},workspace:{renderStatus:()=>{}}};
 const controller=createDamageController({state,ui:{t},controllers});
 const pair={current:profile,worksheet,complete:true};
 const pending=controller.synchronizedDefense(project,entry,true);
 key='changed';deferred(pair);await pending;
 assert.equal(painted,0);
 assert.equal(state.defenseComparison.shown.has(entry.data),false);
 key='key';
 const fresh=controller.synchronizedDefense(project,entry,true);
 deferred(pair);await fresh;
 assert.equal(painted,1);
 assert.equal(state.comparison.baseline,outgoing);
 assert.equal(controller.comparedDefenseReport([],entry).find(row=>row.label==='魔法減免後傷害').value,'100.00% → 75.00%  (-25 百分點)');
});
test('defense save button confirms and captures only the explicit project draft without altering buffs',async()=>{
 const state=createWorkspaceState(),project=current(state.workspace);
 project.draft.selectedBuffs=['example-buff'];
 const before=structuredClone(project.draft),damage={calculation:{damage:{segments:[{label:'main'}]}}};
 state.comparison.baseline=damage;
 const saved={version:1,calculation:profile,complete:true};
 let captured,promptKind;
 state.host.client={defenseBaseline:{save:async source=>{captured=source;return saved;}}};
 const ui={
   t,
   element:(tag,props={},children=[])=>({tag,props,children,classList:{add:()=>{}},dataset:{}}),
   button:(label,onclick)=>({label,onclick,classList:{add:()=>{}},dataset:{}}),
   check:(label,checked,onchange)=>({label,checked,onchange})
 };
 const controllers={project:{promptWorkspace:async kind=>{promptKind=kind;return true;}},workspace:{renderTabs:tabs=>assert.deepEqual(tabs,['defense']),renderStatus:()=>{}},projection:{activeProjection:()=>null}};
 const controller=createDamageController({state,ui,controllers});
 const controls=controller.results('defense');
 const details=controls.find(n=>n.tag==='details');
 assert.equal(details.props.open,true);
 const comparison=details.children[1].children.find(n=>n.props?.class==='damage-tools damage-separator');
 await comparison.children[0].onclick();
 assert.equal(promptKind,'save_defense_baseline');
 assert.deepEqual(captured,{nativeId:project.nativeId??null,draft:before});
 assert.deepEqual(project.draft,before);
 assert.equal(state.comparison.baseline,damage);
 assert.equal(state.defenseComparison.baseline,saved);
 assert.equal(state.defenseComparison.continuous,true);
});


test('Energy Coat appears exactly once in each full defense lane, including native comparisons',()=>{
 const coat={...profile,energyCoat:{reduction_percent:24,sp_cost_tenths_percent:25},defense:{...profile.defense,back_physical_multiplier:1,full_melee_multiplier:.76,full_range_multiplier:.76,full_magic_multiplier:.76}};
 const groups=rows=>{let title='';return rows.flatMap(r=>{if(r.kind==='heading'&&r.variant!=='subtotal')title=r.label;return r.label==='能量外套計算倍率'?[[title,r.value]]:[];});};
 assert.deepEqual(groups(defenseReport(coat,t)),[['全段物理減傷','76.00%'],['全段魔法減傷','76.00%']]);
 assert.deepEqual(groups(defenseReport(profile,t)),[]);
 assert.match(defenseText(coat,t),/全段\(近\)減免後傷害: 76%/);
 assert.match(defenseText(coat,t,true),/Energy Coat multiplier: 76\.00%/);
 const change={energy_coat_reduction_percent:{baseline:30,current:24,delta:{absolute:-6}}};
 assert.deepEqual(groups(defenseReport(coat,t,false,change)),[['全段物理減傷','70.00% → 76.00%  (+6 百分點)'],['全段魔法減傷','70.00% → 76.00%  (+6 百分點)']]);
 const absent={energy_coat_reduction_percent:{baseline:24,current:0,delta:{absolute:-24}}};
 assert.deepEqual(groups(defenseReport(profile,t,false,absent)),[['全段物理減傷','76.00% → 100.00%  (+24 百分點)'],['全段魔法減傷','76.00% → 100.00%  (+24 百分點)']]);
});
