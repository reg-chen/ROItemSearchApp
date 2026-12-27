import {catalog} from './catalog.js';
import {zhTW} from './strings.js';
import {STAT_CODES,DEFAULT_COLUMNS,newWorkspace,current,applyEdit,undo,redo,addProject,closeProject,emptyEquipment,parseOfficialId} from './workspace.js';

const t=key=>zhTW[key]??key;
const $=id=>document.getElementById(id);
const workspace=newWorkspace();
const tabs={left:['character','equipment','buff'],center:['search','function','triggers'],right:['current_effect','set_effect','total_effect','damage','defense']};
const active={left:'character',center:'search',right:'total_effect'};
let selectedSlot=10;
let theme='system';
let columns=[...DEFAULT_COLUMNS];
const expanded=new Set([10]);

function element(tag,props={},children=[]) {
  const node=document.createElement(tag);
  for(const [key,val] of Object.entries(props)) {
    if(key==='text') node.textContent=val;
    else if(key==='class') node.className=val;
    else if(key.startsWith('on')) node.addEventListener(key.slice(2),val);
    else if(key==='value') node.value=val;
    else if(key==='checked'||key==='disabled'||key==='open') node[key]=val;
    else node.setAttribute(key,val);
  }
  node.append(...children);
  return node;
}
const button=(label,action,disabled=false)=>element('button',{type:'button',text:label,onclick:action,disabled});
const title=key=>element('h2',{text:t(key)});
const heading=key=>element('h3',{text:t(key)});
function commit(edit,rerender=false) {
  if(applyEdit(current(workspace),edit)) {
    if(rerender) renderPanels();
    renderToolbar();renderProjects();renderStatus();
  }
}
function numberField(label,value,onChange,min=0,max=999999999) {
  return element('label',{class:'field'},[
    element('span',{text:label}),
    element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{
      const x=e.target; if(x.validity.valid) onChange(x.value===''?null:Number(x.value));
    }})
  ]);
}
function idField(label,value,onChange) {
  return element('label',{class:'field'},[
    element('span',{text:label}),
    element('input',{type:'text',inputmode:'numeric',value:value??'',oninput:e=>e.target.setCustomValidity(''),onchange:e=>{
      try{onChange(parseOfficialId(e.target.value));}catch{e.target.setCustomValidity('Invalid official ID'); e.target.reportValidity();}
    }})
  ]);
}
function check(label,checked,change,disabled=false){
  return element('label',{class:'check'},[element('input',{type:'checkbox',checked,disabled,onchange:e=>change(e.target.checked)}),document.createTextNode(label)]);
}
function notice(){
  return element('div',{class:'notice'},[element('strong',{text:t('pending')}),document.createTextNode(t('pendingDetail'))]);
}
function renderToolbar(){
  const p=current(workspace);
  $('toolbar').replaceChildren(element('span',{class:'brand',text:t('title')}),
    button(t('new'),()=>{addProject(workspace);renderAll();}),
    button(t('duplicate'),()=>{addProject(workspace,true);renderAll();}),
    button(t('undo'),()=>{if(undo(p))renderAll();},!p.past.length),
    button(t('redo'),()=>{if(redo(p))renderAll();},!p.future.length),
    button(t('open'),()=>{},true),button(t('save'),()=>{},true),
    element('div',{class:'toolbar-end'},[
      element('span',{class:'badge',text:t('preview')}),
      button(t(theme),()=>{theme=theme==='system'?'light':theme==='light'?'dark':'system';document.documentElement.dataset.theme=theme;renderToolbar();}),
      button(t('resetLayout'),()=>{columns=[...DEFAULT_COLUMNS];resize();})
    ]));
}
function renderProjects(){
  $('projects').replaceChildren(...workspace.projects.map(p=>element('div',{class:'project'+(p.id===workspace.active?' active':'')},[
    button(t('project')+' '+p.name,()=>{workspace.active=p.id;renderAll();}),
    element('button',{type:'button',class:'close',text:'×','aria-label':t('tabClose')+' '+p.name,disabled:workspace.projects.length<=1,onclick:()=>{closeProject(workspace,p.id);renderAll();}})
  ])));
}
function character(){
  const d=current(workspace).draft;
  const statGroup=(codes)=>element('div',{class:'stats'},codes.map(code=>element('label',{class:'stat'},[
    element('span',{text:code}),element('input',{type:'number',min:0,max:999,step:1,value:d.stats[code],onchange:e=>{if(e.target.validity.valid&&e.target.value!=='')commit(x=>x.stats[code]=Number(e.target.value));}}),
    element('output',{text:'—',title:t('total')})
  ])));
  const jobs=element('select',{'aria-label':t('job'),onchange:e=>commit(x=>x.jobId=Number(e.target.value))},catalog.jobs.map(id=>element('option',{value:id,text:id?t('job.'+id):t('selectJob')})));
  jobs.value=String(d.jobId);
  return [title('character'),element('label',{class:'field'},[element('span',{text:t('job')}),jobs]),
    element('div',{class:'grid2'},[numberField(t('baseLevel'),d.baseLevel,v=>commit(x=>x.baseLevel=v),1,999),numberField(t('jobLevel'),d.jobLevel,v=>commit(x=>x.jobLevel=v),1,999)]),
    check(t('includeJobBonus'),d.includeJobBonus,v=>commit(x=>x.includeJobBonus=v)),heading('basicStats'),statGroup(STAT_CODES.slice(0,6)),
    heading('traitStats'),statGroup(STAT_CODES.slice(6)),heading('pools'),
    element('div',{class:'grid2'},[numberField('MHP',d.mhp,v=>commit(x=>x.mhp=v)),numberField('MSP',d.msp,v=>commit(x=>x.msp=v))]),
    ...['hpPercent','spPercent'].map(key=>element('label',{class:'row'},[
      element('span',{text:key==='hpPercent'?'HP':'SP'}),
      element('input',{type:'range',min:0,max:100,value:d[key],oninput:e=>e.target.nextElementSibling.value=e.target.value+'%',onchange:e=>commit(x=>x[key]=Number(e.target.value))}),
      element('output',{text:d[key]+'%'})
    ])),element('p',{class:'muted',text:t('inputOnly')})];
}
function equipment(){
  const d=current(workspace).draft;
  const patch=(id,update,rerender=false)=>commit(x=>{x.equipment[id]??=emptyEquipment();update(x.equipment[id]);},rerender);
  const result=[title('equipment')];
  for(const group of new Set(catalog.slots.map(s=>s.group))){
    result.push(heading(group+'_group'));
    for(const {id,group:slotGroup} of catalog.slots.filter(s=>s.group===group)){
      const piece=d.equipment[id]??emptyEquipment();
      const detail=element('details',{class:'card'+(selectedSlot===id?' selected':''),open:expanded.has(id),ontoggle:e=>{
        if(e.target.open)expanded.add(id);else expanded.delete(id);
      }},[element('summary',{},[element('span',{text:t('slot.'+id)}),element('small',{text:piece.itemId?'#'+piece.itemId:t('empty')})])]);
      detail.querySelector('summary').addEventListener('click',()=>{selectedSlot=id;active.center='search';renderPanel('center');});
      const grade=element('select',{'aria-label':t('grade'),onchange:e=>patch(id,x=>x.grade=Number(e.target.value))},['N','D','C','B','A'].map((name,i)=>element('option',{value:i,text:name})));
      grade.value=String(piece.grade);
      detail.append(element('div',{class:'slot-grid'},[
        idField(t('itemId'),piece.itemId,v=>patch(id,x=>x.itemId=v,true)),
        numberField(t('refine'),piece.refine,v=>patch(id,x=>x.refine=v),0,20),
        element('label',{class:'field'},[element('span',{text:t('grade')}),grade])
      ]));
      if(slotGroup==='equipment'||slotGroup==='shadow'||slotGroup==='costume'){
        detail.append(element('div',{class:'attach'},Array.from({length:4},(_,i)=>{
          const kind=piece.enchants[i]!==null?'enchants':'cards';
          const type=element('select',{'aria-label':t('attachment')+' '+(i+1)},[element('option',{value:'cards',text:t('card')}),element('option',{value:'enchants',text:t('enchant')})]);
          type.value=kind;
          const field=idField(t('attachment')+' '+(i+1),piece[kind][i],v=>patch(id,x=>{x.cards[i]=null;x.enchants[i]=null;x[type.value][i]=v;}));
          type.addEventListener('change',()=>{const value=field.querySelector('input').value;try{const parsed=parseOfficialId(value);patch(id,x=>{x.cards[i]=null;x.enchants[i]=null;x[type.value][i]=parsed;});}catch{/* Invalid input remains a draft field. */}});
          return element('div',{class:'attachment'},[type,field]);
        })));
      }
      detail.append(button(t('clear'),()=>commit(x=>delete x.equipment[id],true)));
      result.push(detail);
    }
  }
  return result;
}
function search(){
  const d=current(workspace).draft;
  return [title('search'),element('div',{class:'row'},[element('span',{class:'muted',text:t('selectedSlot')}),element('strong',{text:t('slot.'+selectedSlot)})]),
    element('div',{class:'search'},[element('input',{type:'search',placeholder:t('searchHint'),disabled:true}),button(t('search'),()=>{},true)]),
    check(t('force'),d.force,v=>commit(x=>x.force=v)),
    heading('result'),element('div',{class:'empty',text:t('searchEmpty')}),notice()];
}
function results(key){
  const headings=key==='damage'?['totalDamage','singleDamage','hits','dps']:key==='total_effect'?['ATK','MATK','ASPD','CRI','DEF','MDEF','RES','MRES']:[];
  return [title(key),...(headings.length?[element('div',{class:'metrics'},headings.map(k=>element('div',{class:'metric'},[element('span',{text:t(k)}),element('output',{text:'—'})])))]:[]),
    element('div',{class:'empty',text:t('noResult')}),notice()];
}
function renderPanel(column){
  const key=active[column];
  const oldBody=$(column).querySelector('.panel-body');
  const scroll=oldBody?.dataset.tab===key?oldBody.scrollTop:0;
  const content=key==='character'?character():key==='equipment'?equipment():key==='search'?search():column==='right'?results(key):[title(key),notice()];
  $(column).replaceChildren(element('div',{class:'tabs',role:'tablist'},tabs[column].map(x=>element('button',{type:'button',role:'tab','aria-selected':String(x===key),text:t(x),onclick:()=>{active[column]=x;renderPanel(column);}}))),
    element('div',{class:'panel-body',role:'tabpanel','data-tab':key},content));
  $(column).querySelector('.panel-body').scrollTop=scroll;
}
function renderPanels(){for(const column of Object.keys(tabs))renderPanel(column);}
function renderStatus(){
  const n=Object.values(current(workspace).draft.equipment).filter(x=>x.itemId!==null).length;
  $('status').replaceChildren(element('span',{text:t('draft')+' · '+t('count')+' '+n}),element('span',{text:t('pending')}));
}
function renderAll(){renderToolbar();renderProjects();renderPanels();renderStatus();}
function resize(){
  $('workspace').style.gridTemplateColumns=`minmax(230px,${columns[0]}fr) 8px minmax(260px,${columns[1]}fr) 8px minmax(230px,${columns[2]}fr)`;
}
function moveDivider(index,delta){
  const size=$('workspace').clientWidth-36;
  const minimum=[230,260,230];
  const proposed=columns[index]+delta*100/size;
  const value=Math.max(minimum[index]*100/size,Math.min(columns[index]+columns[index+1]-minimum[index+1]*100/size,proposed));
  columns[index+1]+=columns[index]-value;columns[index]=value;resize();
}
for(const splitter of document.querySelectorAll('.splitter')){
  const index=Number(splitter.dataset.divider);
  let previous=null;
  splitter.addEventListener('pointerdown',e=>{previous=e.clientX;splitter.setPointerCapture(e.pointerId);});
  splitter.addEventListener('pointermove',e=>{if(previous!==null){moveDivider(index,e.clientX-previous);previous=e.clientX;}});
  for(const event of ['pointerup','pointercancel','lostpointercapture'])splitter.addEventListener(event,()=>previous=null);
  splitter.addEventListener('keydown',e=>{if(['ArrowLeft','ArrowRight'].includes(e.key)){e.preventDefault();moveDivider(index,e.key==='ArrowLeft'?-16:16);}});
}
document.addEventListener('keydown',e=>{
  if(!(e.ctrlKey||e.metaKey)||e.altKey||/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName))return;
  if(e.key.toLowerCase()==='z'){e.preventDefault();if((e.shiftKey?redo:undo)(current(workspace)))renderAll();}
});
renderAll();
