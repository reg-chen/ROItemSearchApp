import {formatDisplayName} from './state/display-names.js';
import {installScopedSelection} from './presentation/scoped-selection.js';
import {confirmMessage} from './presentation/confirmation.js';
import {renderSkillAllocationImage,skillAllocationImageTheme} from './presentation/skill-allocation-image.js';
import {attachPreparedTooltip,hideTooltip,installTitleTooltips,skillTooltipDescription} from './views/effect-tooltip.js';
import {createNativeHost} from './adapters/native-host.js';
import {translate} from './presentation/strings.js';
import {readLocale} from './presentation/locale-preference.js';
import {catalogId} from './state/catalog-identity.js';
import {element} from './presentation/dom.js';
import {stageName,skillPointBalance,skillIconIds,applySkillIcon,skillTimingRows,readSkillTiming,writeSkillTiming} from './presentation/skill-tree.js';
import {afterFirstPaint,windowBackground} from './presentation/window-ready.js';
import './views/appearance.js';
import {roRichText} from './presentation/ro-rich-text.js';
installTitleTooltips(document,'skillTable');
installScopedSelection();

const root=document.getElementById('native-tool-root'),tauri=globalThis.__TAURI__;
const locale=readLocale();
const t=(key,params)=>translate(locale,key,params);
if(typeof tauri?.core?.invoke==='function'){
 const adapter=createNativeHost(tauri.core.invoke).skillTreeWindow;
 const body=element('div',{class:'analysis-body skill-tree-body'},[element('p',{text:t('catalog.loading')})]);
 root.replaceChildren(element('section',{class:'native-tool-surface','aria-label':t('workspace.skillTable')},[body]));
 const hideTip=()=>hideTooltip(document);
 let view=null,editing=false,cards=new Map(),allocation=null,activeStage=0,iconsReady=Promise.resolve(),showTiming=readSkillTiming();
 function paint(){
  const {scope,tree,result,message}=view,learned=new Map(scope.levels.map(r=>[r.id,r.level]));
  const nodes=new Map(tree.nodes.map(r=>[r.code,r]));
  for(const [code,card] of cards){
   const row=nodes.get(code),level=learned.get(row.id)??0;
   card.classList.toggle('learned',level>0);card.querySelector('output').textContent='Lv '+level+'/'+row.maximum;
   card.disabled=!row.id||row.quest||!!message;
  }
  for(const card of body.querySelectorAll('[data-common-skill-id]')){
   const row=tree.common_nodes.find(r=>r.id===card.dataset.commonSkillId),level=learned.get(row.id)??0;
   card.classList.toggle('learned',level>0);card.querySelector('output').textContent='Lv '+level+'/'+row.maximum;
  }
  for(const [i,p] of (result.report.points??[]).entries()){
   const label=body.querySelector('[data-stage-balance="'+i+'"]');if(!label)continue;
   const balance=skillPointBalance(p);
   label.textContent=t('skills.stageBalance',{used:p.skill_cost,total:p.maximum,balance:balance.raw})+(balance.raw!==balance.funded?' · '+t('skills.fundedBalance',{balance:balance.funded}):'');
   label.classList.toggle('negative',Number(balance.raw)<0);
   const tab=body.querySelector('[data-stage-tab="'+i+'"]');
   if(tab){const count=tab.querySelector('output');count.textContent=balance.raw;count.classList.toggle('negative',Number(balance.raw)<0);}
  }
  const diagnostics=describeViolations(result.report).join(' · ');
  const status=result.status?.kind&&result.status.kind!=='applied'?t('skills.allocation.'+result.status.kind,{...result.status,region:Number(result.status.region)+1}):'';
  allocation.textContent=[message?t(message):'',diagnostics,status].filter(Boolean).join(' · ');
 }
 function skillName(id){
  const key=catalogId(id);
  if(key!==null)for(let i=view.tree.nodes.length-1;i>=0;i--){
   const row=view.tree.nodes[i];
   if(catalogId(row.id)!==key)continue;
   const name=formatDisplayName(row.name??row.code,id,{fallback:''});
   if(name)return name;
  }
  return formatDisplayName(key===null?null:view.names?.[key],id);
 }
 function describeViolations(report){
  return (report.violations??[]).map(v=>t('skills.allocation.'+v.kind,{...v,region:Number(v.region)+1,previous:Number(v.previous)+1}).replace(/#(\d+)/g,(_,id)=>skillName(id)));
 }
 async function allocationFile(kind){
  if(editing||!view||view.message)return;
  editing=true;const token=view.token;
  try{
   if(kind==='export'){
    const snapshot=view,exported=await adapter.exportAllocation(token);let count=exported;
    if(exported?.pngToken){
     const ticket=exported.pngToken;
     try{
      await iconsReady;
      if(view.token!==token||JSON.stringify(view.scope)!==JSON.stringify(snapshot.scope))throw Error(t('q.scopeMismatch'));
      const candidates=[...body.querySelectorAll('[data-local-skill-icon]')].filter(img=>img.hasAttribute('src'));
      await Promise.allSettled(candidates.map(img=>img.decode()));
      if(view.token!==token||JSON.stringify(view.scope)!==JSON.stringify(snapshot.scope))throw Error(t('q.scopeMismatch'));
      const icons=new Map(candidates.filter(img=>img.complete&&img.naturalWidth>0).map(img=>[img.dataset.localSkillIcon,img]));
      const png=await renderSkillAllocationImage(snapshot,locale,icons,skillAllocationImageTheme(getComputedStyle(document.documentElement)));
      count=await adapter.finishExport(token,ticket,png);
     }catch(error){await adapter.finishExport(token,ticket,null).catch(()=>{});throw error;}
    }
    if(count!==null&&view.token===token)allocation.textContent=t('skills.exportDone')+(count?t('skills.exportOutside',{count}):'');
   }else{
    const preview=await adapter.importAllocation(token);
    if(preview===null||view.token!==token)return;
    const points=(preview.result.report.points??[]).map((p,i)=>stageName(view.tree.groups[i],t,i)+': '+t('skills.stageBalance',{used:p.skill_cost,total:p.maximum,balance:skillPointBalance(p).raw}));
    const notes=describeViolations(preview.result.report);
    const message=[t(preview.can_apply?'skills.importConfirm':'skills.importRejected'),...points,...notes,...(preview.result.outside?.length?[t('skills.importOutside',{count:preview.result.outside.length})]:[])].join('\n');
    const accepted=await confirmMessage(t,message,{title:t('skills.importAllocation'),inform:!preview.can_apply,anchor:null});
    if(preview.can_apply&&view.token===token){
     await adapter.applyImport(token,accepted);
     if(accepted)return; // pending native patch is acknowledged by the main editor
    }
   }
  }catch(error){allocation.textContent=error.message;}
  finally{editing=false;}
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
  const common=tree.common_nodes??[],commonByCode=new Map(common.map(row=>[row.code,row]));
  const nodes=new Map(tree.nodes.map(row=>[row.code,row])),grouped=new Map();
  for(const entry of tree.layout??[]){if(!grouped.has(entry.group))grouped.set(entry.group,[]);grouped.get(entry.group).push(entry);}
  if(!grouped.size)grouped.set(0,tree.nodes.map((row,index)=>({code:row.code,index})));
  // Cache every skill's description + prerequisite tree at snapshot build.
  // Mouse movement performs no Core call or repeated rich text parsing.
  const prereqCache=new Map();let marked=new Set();
  function prerequisites(code){
   if(prereqCache.has(code))return prereqCache.get(code);
   const result=new Map(),seen=new Set();
   const mark=current=>{if(seen.has(current))return;seen.add(current);for(const pre of nodes.get(current)?.requires??[]){result.set(pre.code,pre.level);mark(pre.code);}};
   mark(code);prereqCache.set(code,result);return result;
  }
  function hover(code){
   const next=code?prerequisites(code):new Map();
   for(const old of marked)if(!next.has(old)){const card=cards.get(old);if(card)card.querySelector('.skill-prereq').textContent='';}
   for(const [pre,level] of next){const card=cards.get(pre);if(card){const target=card.querySelector('.skill-prereq'),text='+'+level;if(target.textContent!==text)target.textContent=text;}}
   marked=new Set(next.keys());
  }
  const tooltipCards=[];
  function registerTip(card,id,name,content){
   const groups=skillTimingRows(view.timings?.[id]);
   const prepareTiming=groups.length?()=>[
    element('strong',{text:name}),
    element('div',{class:'effect-tip-muted',text:t('skills.officialTiming')}),
    element('table',{class:'skill-timing-table','aria-label':t('skills.officialTiming')},[
     element('thead',{},[element('tr',{},['workspace.skillLevel','cast.fixed','cast.variable','cast.gcd','cast.cooldown'].map(key=>element('th',{scope:'col',text:t(key)})))]),
     element('tbody',{},groups.map(row=>element('tr',{},[element('th',{scope:'row',text:row.first===row.last?String(row.first):row.first+'–'+row.last}),...row.values.map(ms=>element('td',{text:String(ms/1000)}))])))
    ])
   ]:null;
   tooltipCards.push({card,content,prepareTiming,timing:null});
   bindTip(tooltipCards.at(-1));
  }
  function bindTip(entry){
   const {card,content,prepareTiming}=entry;
   if(showTiming&&prepareTiming&&!entry.timing)entry.timing=prepareTiming();
   attachPreparedTooltip(card,content,showTiming?entry.timing:null);
  }
  const toggle=element('input',{type:'checkbox',checked:showTiming,onchange:e=>{
   hideTip();showTiming=e.target.checked;writeSkillTiming(showTiming);
   for(const entry of tooltipCards)bindTip(entry);
  }});
  body.replaceChildren(element('div',{class:'native-inline skill-tree-toolbar'},[element('strong',{text:t('job.'+scope.jobId)}),element('span',{text:t('workspace.skillProfileMode')}),element('button',{type:'button',text:t('skills.importAllocation'),onclick:()=>allocationFile('import')}),element('button',{type:'button',text:t('skills.exportAllocation'),onclick:()=>allocationFile('export')}),element('label',{class:'check'},[toggle,element('span',{text:t('skills.showTiming')})])]));
  const tabs=element('nav',{class:'skill-stage-tabs','aria-label':t('workspace.skillTable')});
  const pages=element('div',{class:'skill-stage-pages'});
  const sections=new Map(),buttons=new Map();
  function selectStage(index){
   hideTip();activeStage=index;
   for(const [key,page] of sections)page.hidden=key!==index;
   for(const [key,tab] of buttons){tab.classList.toggle('active',key===index);tab.setAttribute('aria-current',key===index?'page':'false');}
  }
  function createStage(index,name,extra=false){
   const tab=element('button',{type:'button','data-stage-tab':index,title:name,onclick:()=>selectStage(index)},[element('span',{text:name}),...(!extra?[element('output',{text:''})]:[])]);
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
    const shared=commonByCode.get(entry.code);
    if(shared){
     const card=readonlyCard(shared,shared.name??shared.code,view.descriptions?.[shared.code],true);
     card.style.gridColumn=String(entry.index%7+1);card.style.gridRow=String(Math.floor(entry.index/7)+1);grid.append(card);continue;
    }
    const row=nodes.get(entry.code);if(!row)continue;
    const requirements=(row.requires??[]).map(r=>(nodes.get(r.code)?.name??r.code)+' Lv '+r.level).join(' · ');
    const detail=skillTooltipDescription(row.name??row.code,row.maximum,requirements,view.descriptions?.[row.code]??[t('workspace.sourceMissing')]);
    const content=[element('strong',{text:detail.title}),element('p',{text:t('workspace.skillMax')+': '+row.maximum+(requirements?' · '+requirements:'')}),element('div',{class:'skill-description'},[roRichText(detail.description,document,'tooltip')])];
    prerequisites(row.code);
    const card=element('button',{type:'button',class:'skill-tree-card',disabled:!row.id||row.quest,'data-skill-id':row.id??'', 'aria-label':row.name??row.code,onclick:()=>change(row,1),oncontextmenu:e=>{e.preventDefault();change(row,-1);},onmouseenter:()=>hover(row.code),onmouseleave:()=>hover(null)},[element('img',{class:'skill-tree-icon',hidden:'','data-local-skill-icon':row.id??'',alt:''}),element('span',{text:row.name??row.code}),element('output',{text:''}),element('span',{class:'skill-prereq',text:''}),...(row.quest?[element('small',{text:t('workspace.questSkill')})]:[])]);
    registerTip(card,row.id,detail.title,content);
    card.style.gridColumn=String(entry.index%7+1);card.style.gridRow=String(Math.floor(entry.index/7)+1);grid.append(card);cards.set(row.code,card);
   }
   if(!tree.groups?.[group]?.length){for(const card of [...grid.children]){card.style.gridColumn='';card.style.gridRow='';otherGrid.append(card);}}
   else sections.get(group)?.append(grid);
  }
  // A point group without skill positions still receives a signed balance.
  for(const [i,group] of tree.groups.entries())if(!body.querySelector('[data-stage-balance="'+i+'"]'))body.append(element('div',{class:'skill-stage-head'},[element('h3',{text:stageName(group,t,i)}),element('output',{'data-stage-balance':i})]));
  function readonlyCard(row,name,description,commonSkill=false){
   const card=element('div',{class:'skill-tree-card'+(row.level>0?' learned':''),tabindex:'0',...(commonSkill?{'data-common-skill-id':row.id}:{}),'aria-label':name},[element('img',{class:'skill-tree-icon',hidden:'','data-local-skill-icon':row.id??'',alt:''}),element('span',{text:name}),element('output',{text:'Lv '+(row.level??0)+(row.maximum?'/'+row.maximum:'')})]);
   const detail=skillTooltipDescription(name,null,null,description??[t('workspace.sourceMissing')]);
   const content=[element('strong',{text:detail.title}),element('p',{text:commonSkill?t(row.code==='NV_TRICKDEAD'?'skills.noviceOnly':'skills.commonInherited'):t('workspace.skillLearned')+': '+row.level}),element('div',{class:'skill-description'},[roRichText(detail.description,document,'tooltip')])];
   registerTip(card,row.id,detail.title,content);return card;
  }
  const knownIds=new Set([...nodes.values(),...common].map(x=>x.id).filter(Boolean));
  for(const row of scope.levels.filter(x=>!knownIds.has(x.id)))otherGrid.append(readonlyCard(row,skillName(row.id),view.extraDescriptions?.[row.id]));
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
    if(!/^\d+$/.test(id))continue;
    for(const image of body.querySelectorAll('[data-local-skill-icon="'+id+'"]')){
     applySkillIcon(image,bytes);
    }
   }
  }
 }
 async function update(){
  try{
   const next=await adapter.context(),extra=snapshot=>{const ids=new Set([...snapshot.tree.nodes,...(snapshot.tree.common_nodes??[])].map(x=>String(x.id)));return JSON.stringify(snapshot.scope.levels.filter(x=>!ids.has(String(x.id))));},rebuild=!view||next.token!==view.token||extra(next)!==extra(view);
   view=next;if(rebuild){build();iconsReady=loadIcons(next);}paint();
  }catch(error){if(allocation)allocation.textContent=error.message;else body.textContent=error.message;}
  finally{editing=false;}
 }
 await tauri.event.listen('ro-skill-tree-context',()=>void update());
 await update();await afterFirstPaint();await adapter.ready(windowBackground(),locale).catch(()=>{});
}else root.textContent=t('tool.corePending');
