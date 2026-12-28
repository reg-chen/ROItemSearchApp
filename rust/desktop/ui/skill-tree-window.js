import {createNativeHost} from './adapters/native-host.js';
import {normalizeLocale,translate} from './presentation/strings.js';
import {stageName,skillPointBalance,skillIconUrl,skillIconDataUrl,skillIconIds} from './presentation/skill-tree.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import './views/appearance.js';
import {roRichText} from './presentation/ro-rich-text.js';

const root=document.getElementById('native-tool-root'),tauri=globalThis.__TAURI__;
let locale='zh-TW';try{locale=normalizeLocale(localStorage.getItem('ro-desktop-locale-v1'));}catch{}
const t=(key,params)=>translate(locale,key,params);
const element=(tag,props={},children=[])=>{
 const node=document.createElement(tag);
 for(const [key,val] of Object.entries(props)){
  if(key==='text')node.textContent=val;
  else if(key==='class')node.className=val;
  else if(key.startsWith('on'))node.addEventListener(key.slice(2),val);
  else if(key==='disabled')node[key]=val;
  else if(val!==null&&val!==undefined)node.setAttribute(key,val);
 }
 node.append(...children);return node;
};
if(typeof tauri?.core?.invoke==='function'){
 const adapter=createNativeHost(tauri.core.invoke).skillTreeWindow;
 const body=element('div',{class:'analysis-body skill-tree-body'},[element('p',{text:t('catalog.loading')})]);
 const head=element('header',{class:'analysis-head'},[element('strong',{text:t('workspace.skillTable')}),element('button',{type:'button',text:t('tool.close'),onclick:()=>adapter.close().catch(()=>{})})]);
 root.replaceChildren(element('section',{class:'native-tool-surface'},[head,body]));
 const tooltip=element('aside',{class:'skill-hover',role:'tooltip',hidden:''});document.body.append(tooltip);
 let tipTimer=null;
 const hideTip=()=>{clearTimeout(tipTimer);tooltip.hidden=true;};
 function showTip(row,card){
  hideTip();tipTimer=setTimeout(()=>{
   if(!view||!card.isConnected)return;
   const nodes=new Map(view.tree.nodes.map(r=>[r.code,r]));
   const requirements=(row.requires??[]).map(r=>(nodes.get(r.code)?.name??r.code)+' Lv '+r.level).join(' · ');
   tooltip.replaceChildren(element('strong',{text:row.name??row.code}),element('p',{text:t('workspace.skillMax')+': '+row.maximum+(requirements?' · '+requirements:'')}),element('div',{class:'skill-description'},[roRichText(view.descriptions?.[row.code]??[t('workspace.sourceMissing')])]));
   tooltip.hidden=false;
   const rect=card.getBoundingClientRect(),w=tooltip.offsetWidth,h=tooltip.offsetHeight;
   tooltip.style.left=Math.max(8,Math.min(innerWidth-w-8,rect.right+8))+'px';
   tooltip.style.top=Math.max(8,Math.min(innerHeight-h-8,rect.top))+'px';
  },300);
 }
 // Tooltip stays visible while the pointer moves onto its scrollable body.
 tooltip.addEventListener('mouseenter',()=>clearTimeout(tipTimer));
 tooltip.addEventListener('mouseleave',hideTip);
 const scheduleHide=()=>{clearTimeout(tipTimer);tipTimer=setTimeout(hideTip,150);};
 let view=null,editing=false,cards=new Map(),allocation=null,activeStage=0;
 function paint(){
  const {scope,tree,result,message}=view,learned=new Map(scope.levels.map(r=>[r.id,r.level]));
  const nodes=new Map(tree.nodes.map(r=>[r.code,r]));
  for(const [code,card] of cards){
   const row=nodes.get(code),level=learned.get(row.id)??0;
   card.classList.toggle('learned',level>0);card.querySelector('output').textContent='Lv '+level+'/'+row.maximum;
   card.disabled=!row.id||row.quest||!!message;
  }
  for(const [i,p] of (result.report.points??[]).entries()){
   const label=body.querySelector('[data-stage-balance="'+i+'"]');if(!label)continue;
   const balance=skillPointBalance(p);
   label.textContent=t('skills.stageBalance',{used:p.skill_cost,total:p.maximum,balance:balance.raw})+(balance.raw!==balance.funded?' · '+t('skills.fundedBalance',{balance:balance.funded}):'');
   label.classList.toggle('negative',Number(balance.raw)<0);
   const tab=body.querySelector('[data-stage-tab="'+i+'"]');
   if(tab){const count=tab.querySelector('output');count.textContent=balance.raw;count.classList.toggle('negative',Number(balance.raw)<0);}
  }
  const diagnostics=(result.report.violations??[]).map(v=>t('skills.allocation.'+v.kind,{...v,region:Number(v.region)+1,previous:Number(v.previous)+1})).join(' · ');
  const status=result.status?.kind&&result.status.kind!=='applied'?t('skills.allocation.'+result.status.kind,{...result.status,region:Number(result.status.region)+1}):'';
  allocation.textContent=[message?t(message):'',diagnostics,status,result.outside?.length?t('skills.outsideAllocation',{count:result.outside.length}):''].filter(Boolean).join(' · ');
 }
 async function change(row,delta){
  if(editing||!view||view.message||!row.id||row.quest)return;
  const level=(view.scope.levels.find(s=>s.id===row.id)?.level??0)+delta;
  if(level<0||level>row.maximum)return;
  editing=true;
  try{await adapter.edit(view.token,Number(row.id),delta);}
  catch(error){allocation.textContent=error.message;editing=false;}
 }
 function build(){
  hideTip();
  const {tree,scope,names}=view;cards=new Map();
  const nodes=new Map(tree.nodes.map(row=>[row.code,row])),grouped=new Map();
  for(const entry of tree.layout??[]){if(!grouped.has(entry.group))grouped.set(entry.group,[]);grouped.get(entry.group).push(entry);}
  if(!grouped.size)grouped.set(0,tree.nodes.map((row,index)=>({code:row.code,index})));
  function hover(code){
   for(const card of cards.values())card.querySelector('.skill-prereq').textContent='';
   if(!code)return;const seen=new Set();
   const mark=current=>{if(seen.has(current))return;seen.add(current);for(const pre of nodes.get(current)?.requires??[]){const card=cards.get(pre.code);if(card)card.querySelector('.skill-prereq').textContent='+'+pre.level;mark(pre.code);}};mark(code);
  }
  body.replaceChildren(element('div',{class:'native-inline'},[element('strong',{text:t('job.'+scope.jobId)}),element('span',{text:t('workspace.skillProfileMode')})]));
  const tabs=element('nav',{class:'skill-stage-tabs','aria-label':t('workspace.skillTable')});
  const pages=element('div',{class:'skill-stage-pages'});
  const sections=new Map(),buttons=new Map();
  function selectStage(index){
   hideTip();activeStage=index;
   for(const [key,page] of sections)page.hidden=key!==index;
   for(const [key,tab] of buttons){tab.classList.toggle('active',key===index);tab.setAttribute('aria-current',key===index?'page':'false');}
  }
  function createStage(index,name,extra=false){
   const tab=element('button',{type:'button','data-stage-tab':index,title:name,onclick:()=>selectStage(index)},[element('span',{text:extra?name:t('skills.stageTab',{stage:index+1})}),...(!extra?[element('output',{text:''})]:[])]);
   const page=element('section',{class:'skill-stage-page',hidden:''});
   page.append(element('div',{class:'skill-stage-head'},[element('h3',{text:name}),...(!extra?[element('output',{'data-stage-balance':index})]:[])]));
   tabs.append(tab);pages.append(page);sections.set(index,page);buttons.set(index,tab);return page;
  }
  for(const [index,group] of tree.groups.entries())createStage(index,stageName(group,t,index));
  const extraPage=createStage('extra',t('workspace.otherSkills'),true);
  body.append(tabs,pages);
  let otherGrid=element('div',{class:'skill-tree-grid'});
  for(const [group,entries] of grouped){
   const grid=element('div',{class:'skill-tree-grid'});
   for(const entry of entries){
    const row=nodes.get(entry.code);if(!row)continue;
    const card=element('button',{type:'button',class:'skill-tree-card',disabled:!row.id||row.quest,'data-skill-id':row.id??'',title:[row.code,...(row.requires??[]).map(r=>(nodes.get(r.code)?.name??r.code)+' Lv.'+r.level)].join('\n'),onclick:()=>change(row,1),oncontextmenu:e=>{e.preventDefault();change(row,-1);},onmouseenter:e=>{hover(row.code);showTip(row,e.currentTarget);},onmouseleave:()=>{hover(null);scheduleHide();},onfocus:e=>showTip(row,e.currentTarget),onblur:hideTip},[element('img',{class:'skill-tree-icon',src:skillIconUrl(row.id),'data-local-skill-icon':row.id??'',alt:''}),element('span',{text:row.name??row.code}),element('output',{text:''}),element('span',{class:'skill-prereq',text:''}),...(row.quest?[element('small',{text:t('workspace.questSkill')})]:[])]);
    card.style.gridColumn=String(entry.index%7+1);card.style.gridRow=String(Math.floor(entry.index/7)+1);grid.append(card);cards.set(row.code,card);
   }
   if(!tree.groups?.[group]?.length){for(const card of [...grid.children]){card.style.gridColumn='';card.style.gridRow='';otherGrid.append(card);}}
   else sections.get(group)?.append(grid);
  }
  // A point group without skill positions still receives a signed balance.
  for(const [i,group] of tree.groups.entries())if(!body.querySelector('[data-stage-balance="'+i+'"]'))body.append(element('div',{class:'skill-stage-head'},[element('h3',{text:stageName(group,t,i)}),element('output',{'data-stage-balance':i})]));
  const knownIds=new Set([...nodes.values()].map(x=>x.id).filter(Boolean));
  for(const row of scope.levels.filter(x=>!knownIds.has(x.id)))otherGrid.append(element('div',{class:'skill-tree-card learned'},[element('img',{class:'skill-tree-icon',src:skillIconUrl(row.id),'data-local-skill-icon':row.id??'',alt:''}),element('span',{text:names[row.id]??'#'+row.id}),element('output',{text:'Lv '+row.level})]));
  extraPage.append(otherGrid.children.length?otherGrid:element('p',{text:t('skills.noExtra')}));
  selectStage(sections.has(activeStage)?activeStage:(tree.groups.length?0:'extra'));
  allocation=element('p',{class:'notice','aria-live':'polite'});
  body.append(allocation,...(tree.gaps?.length?[element('p',{class:'notice',text:t('skills.treeGaps')})]:[]));
 }
 // One asynchronous bounded lookup pass per opened tree. No IO on
 // allocation, hover, theme updates, or stage tab navigation.
 async function loadIcons(snapshot){
  const token=snapshot.token,ids=skillIconIds(snapshot);
  for(let i=0;i<ids.length;i+=32){
   if(view?.token!==token)return;
   let rows;
   try{rows=await adapter.icons(token,ids.slice(i,i+32));}catch{return;}
   if(view?.token!==token)return;
   for(const [id,bytes] of Object.entries(rows??{})){
    const url=skillIconDataUrl(bytes);if(!url||!/^\d+$/.test(id))continue;
    for(const image of body.querySelectorAll('[data-local-skill-icon="'+id+'"]')){
     image.addEventListener('error',()=>{image.src=skillIconUrl(id);},{once:true});
     image.src=url;
    }
   }
  }
 }
 async function update(){
  try{
   const next=await adapter.context(),rebuild=!view||next.token!==view.token;
   view=next;if(rebuild){build();void loadIcons(next);}paint();
  }catch(error){if(allocation)allocation.textContent=error.message;else body.textContent=error.message;}
  finally{editing=false;}
 }
 await tauri.event.listen('ro-skill-tree-context',()=>void update());
 await update();await afterFirstPaint();await adapter.ready(windowBackground(),locale).catch(()=>{});
}else root.textContent=t('tool.corePending');
