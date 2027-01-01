import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {openRefinementTool} from '../ui/views/refinement-tool.js';
import {budgetPriceTotal} from '../ui/state/budget-prices.js';

test('priced equipment copies are separate from material IDs, including decimal expectation',()=>{
 const materials=[{itemId:'6635',quantity:'2.50'},{itemId:null,quantity:'1000.00'}];
 assert.deepEqual(budgetPriceTotal(materials,new Map([['6635','10']]),{quantity:'10.00',price:'1000000000000000000'}),{amount:'10,000,000,000,000,001,025',missing:0});
 assert.deepEqual(budgetPriceTotal(materials,new Map([['6635','10']]),{quantity:'10.00',price:''}),{amount:'1,025',missing:1});
});

test('independent refinement tool uses only official stage choices and scoped trial receipts',async()=>{
 const data=JSON.parse(await readFile(new URL('../../data/json/refinement_budget.json',import.meta.url),'utf8'));
 const node=(tag,props={},children=[])=>{
  const n={tag,...props,children:[...children],listeners:{},append(...v){this.children.push(...v);},replaceChildren(...v){this.children=v;if(this.tag==='select')this.value=String(v[0]?.value??'');},addEventListener(name,fn){this.listeners[name]=fn;},setAttribute(){},dispatchEvent(){},remove(){}};
  if(tag==='select'&&props.value==null)n.value=String(children[0]?.value??'');
  return n;
 };
 const find=(n,p)=>[...(p(n)?[n]:[]),...(n.children??[]).flatMap(c=>find(c,p))];
 const root=node('root'),calls=[];
 const adapter={options:async()=>({profiles:data.profiles,gradeSteps:data.grade_steps}),budgetBegin:async()=>{calls.push(['begin']);return '1';},budgetCancel:async id=>calls.push(['cancel',id]),budget:async(request,id)=>{calls.push([request,id]);return {materials:[],actions:[],attempts:'1',baseEquipmentCount:'2'};}};
 await openRefinementTool({element:node,t:key=>key,button:(text,onclick,disabled)=>node('button',{text,onclick,disabled}),hostContainer:root,adapter});
 assert.equal(find(root,n=>n.class==='budget-workspace').length,1);
 const get=key=>find(root,n=>n.tag==='select'&&n['aria-label']===key)[0];
 const set=(key,value)=>{const n=get(key);n.value=String(value);n.onchange();};
 assert.equal(get('refine.initial').value,'7');assert.equal(get('refine.initial').disabled,true);
 set('refine.profile','weapon5');assert.equal(get('refine.initial').value,'0');
 set('refine.goalGrade',2);set('refine.gradeAt.0',9);set('refine.gradeAt.1',10);
 find(root,n=>n.tag==='button'&&n.text==='q.budgetMath')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(calls[0][0].gradeAt,[9,10,11,11]);assert.equal(calls[0][0].goalGrade,2);
 set('refine.goal',16);assert.equal(get('refine.initial').value,'14');assert.equal(get('refine.initialGrade').value,'2');
 find(root,n=>n.tag==='button'&&n.text==='q.budgetSimulation')[0].onclick();await new Promise(r=>setImmediate(r));
 assert.deepEqual(calls.slice(1,4).map(x=>typeof x[0]==='object'?[x[0].initialRefine,x[0].initialGrade,x[0].goalRefine,x[1]]:x),[['begin'],[14,2,16,'1'],['cancel','1']]);
});
