import {createDisplayNameResolver} from '../state/display-names.js';
import {openContextMenu} from '../presentation/context-menu.js';
import {toolSurface} from './tool-surface.js';
import {emptyReplayAdapter,newReplaySession,setReplayFile,updateReplayMetadata,queryReplay,setReplayRange,seekReplay,selectReplayTab,formatReplayValue,formatReplayTime,replayTabs,replayCharts} from '../state/replay-tool.js';

import {replayChart} from './replay-chart.js';

export function openReplayTool({element:el,t,button,adapter=emptyReplayAdapter,hostContainer=null,onClose=null}){
  const s=newReplaySession();
  const surface=toolSurface(el,{hostContainer,onClose,label:t('replay.title')});
  const dialog=surface.node;
  const controls=el('div'),output=el('section',{'aria-live':'polite','data-selectable-output':''});
  const body=el('div',{class:'analysis-body'},[controls,output]);
  dialog.append(...(hostContainer?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('replay.title')}),button(t('tool.close'),()=>surface.close())])]),body);
  surface.mount();
  let closed=false,serial=0,playing=false,busy=false,replacing=false,refreshing=false,timer=null,refreshTimer=null,lastTick=0,view=null,error=false,optionsOpen=false;
  const can=key=>typeof adapter[key]==='function';
  const label=(key,node)=>el('label',{class:'field'},[el('span',{text:t(key)}),node]);
  const b=(key,action,disabled=false)=>button(t(key),action,disabled);
  const notice=key=>el('p',{class:'notice',text:t(key)});
  const row=children=>el('div',{class:'analysis-controls'},children);
  const select=(key,entries,value,change,disabled=false)=>{
    const node=el('select',{'aria-label':t(key),disabled,onchange:e=>change(e.target.value)},entries.map(([id,name])=>el('option',{value:String(id),text:name})));node.value=String(value??'');return node;
  };
  const numeric=(key,value,min,max,step,change,disabled=false)=>label(key,el('input',{type:'number',value:value??'',min,max,step,disabled,onchange:e=>{if(e.target.validity.valid)change(e.target.value===''?null:Number(e.target.value));}}));
  const checkbox=(key,value,onChange,disabled=false)=>el('label',{class:'check'},[el('input',{type:'checkbox',checked:value,disabled,onchange:e=>onChange(e.target.checked)}),document.createTextNode(t(key))]);
  const table=(keys,rows,onRow,kind=null)=>{
    const context=(event,r,i)=>{
      const selection=document.getSelection(),table=event.currentTarget.closest('table');
      const inTable=selection?.anchorNode&&selection?.focusNode&&table?.contains(selection.anchorNode)&&table.contains(selection.focusNode);
      const copyText=(inTable&&selection.toString())||r.cells.map(formatReplayValue).join('\t');
      const copy=async()=>{try{await navigator.clipboard.writeText(copyText);}catch{const field=el('textarea',{value:copyText});field.value=copyText;document.body.append(field);field.select();document.execCommand('copy');field.remove();}};
      const entries=[];
      if(kind==='packets'&&i===0&&Number.isSafeInteger(r.timeMs)){
        const ms=r.timeMs,start=s.start??s.metadata?.startMs,end=s.end??s.metadata?.endMs;
        if(ms>=start&&ms<=end){
          entries.push({label:t('context.rangeStart'),disabled:ms>=end,action:()=>{stop();if(setReplayRange(s,ms,s.end))resetQuery();}});
          entries.push({label:t('context.rangeEnd'),disabled:ms<=start,action:()=>{stop();if(setReplayRange(s,s.start,ms))resetQuery();}});
          entries.push({label:t('context.seek'),action:()=>{stop();seekReplay(s,ms);void request();}});
          entries.push({separator:true});
        }
      }
      entries.push({label:t('context.copy'),action:copy});
      openContextMenu(event,entries);
    };
    const node=el('table',{class:'analysis-table'},[el('thead',{},[el('tr',{},keys.map(key=>el('th',{scope:'col',text:t(key)})))]),el('tbody',{},rows.map(r=>el('tr',{},r.cells.map((v,i)=>el('td',kind==='packets'||kind==='drops'?{oncontextmenu:e=>context(e,r,i)}:{},[i===0&&onRow?button(formatReplayValue(v),()=>onRow(r.id)):document.createTextNode(formatReplayValue(v))])))))]);
    return el('div',{class:'analysis-table-wrap'},[node]);
  };
  const headers={
    statistics:['replay.name','replay.average','replay.total','replay.dps'],
    history:['replay.time','replay.skill','replay.source','replay.target','replay.damage','replay.level','replay.hits','replay.attackMotion','replay.targetMotion','replay.status','replay.hp'],
    drops:['replay.time','replay.source','replay.item','replay.quantity','replay.x','replay.y','replay.navigation'],
    death:['replay.name','replay.quantity','replay.share'],
    packets:['replay.time','replay.packet','replay.length','replay.raw']
  };
  const stop=()=>{playing=false;if(timer!==null)clearInterval(timer);timer=null;};
  const stopRefresh=()=>{if(refreshTimer!==null)clearInterval(refreshTimer);refreshTimer=null;};
  dialog.addEventListener('close',()=>{closed=true;serial++;stop();stopRefresh();if(s.file&&can('close'))Promise.resolve(adapter.close(s.file)).catch(()=>{});dialog.remove();},{once:true});
  function resetQuery(){s.page=0;s.selectedPacket=null;void request();}
  function setOption(key,value){s.options[key]=value;if(key==='packets'&&!value&&s.tab==='packets')selectReplayTab(s,'statistics');resetQuery();}
  async function request(){
    if(refreshing||replacing)return;
    if(!s.file||!can('query')){view=null;render();return;}
    const token=++serial;busy=true;error=false;view=null;render();
    try{
      const data=await adapter.query(queryReplay(s));
      if(closed||token!==serial)return;
      view=data??null;
    }catch{if(!closed&&token===serial){error=true;view=null;}}
    finally{if(!closed&&token===serial){busy=false;render();}}
  }
  async function openFile(){
    if(!can('open')||refreshing||replacing)return;
    stop();stopRefresh();const token=++serial;busy=true;replacing=true;error=false;render();
    try{
      const meta=await adapter.open();
      if(closed||token!==serial){if(meta?.id&&can('close'))await adapter.close(meta.id);return;}
      if(meta){setReplayFile(s,meta);view=null;}
    }catch{if(!closed&&token===serial)error=true;}
    finally{replacing=false;if(!closed&&token===serial){busy=false;if(!error&&s.file)void request();else render();scheduleRefresh();}}
  }
  function scheduleRefresh(){
    stopRefresh();
    if(!s.file||!can('refresh')||s.refresh<=0)return;
    refreshTimer=setInterval(async()=>{
      if(closed||busy||playing)return;
      const old=s.file,token=++serial;busy=true;refreshing=true;error=false;
      try{
        const meta=await adapter.refresh({file:old,latest:s.latest});
        if(closed||token!==serial){if(meta?.id&&can('close'))await adapter.close(meta.id);return;}
        if(meta)updateReplayMetadata(s,meta);
      }catch{if(!closed&&token===serial)error=true;}
      finally{refreshing=false;if(!closed&&token===serial){busy=false;if(!error)void request();else render();}}
    },s.refresh*1000);
  }
  function togglePlay(){
    if(!s.file||!can('query'))return;
    if(playing){stop();render();return;}
    const start=s.start??s.metadata.startMs,end=s.end??s.metadata.endMs;
    if(s.cursor===null||s.cursor>=end)seekReplay(s,start);
    playing=true;lastTick=performance.now();timer=setInterval(()=>{
      const now=performance.now(),delta=now-lastTick;lastTick=now;
      seekReplay(s,s.cursor+delta*s.rate);
      if(s.cursor>=end)stop();
      if(!busy)void request();
    },100);void request();
  }
  async function packet(id){
    if(!can('packetDetail'))return;
    const token=serial;s.selectedPacket=id;
    try{const detail=await adapter.packetDetail({file:s.file,id});
      if(!closed&&token===serial&&s.selectedPacket===id){view={...view,packetDetail:detail};renderOutput();}
    }catch{if(!closed&&token===serial&&s.selectedPacket===id){error=true;renderOutput();}}
  }
  const names=createDisplayNameResolver();let nameFile=null;
  function renderControls(){
    const enabled=!!s.file&&can('query'),filters=s.metadata??{};
    if(nameFile!==s.file){names.clear('actor');nameFile=s.file;}
    const choices=list=>[['',t('replay.all')],...(list??[]).map(x=>[String(x.id),names.from('actor',x.id,x.name)])];
    const jump=amount=>{stop();seekReplay(s,(s.cursor??s.start??filters.startMs)+amount);void request();};
    const start=s.start??filters.startMs??0,end=s.end??filters.endMs??0;
    const ruler=el('input',{type:'range',min:start,max:end,step:1,value:s.cursor??end,disabled:!enabled,'aria-label':t('replay.timeline'),onchange:e=>{stop();seekReplay(s,Number(e.target.value));void request();}});
    ruler.style.width='100%';
    const tabButtons=replayTabs.filter(tab=>tab!=='packets'||s.options.packets).map(tab=>el('button',{type:'button',text:t('replay.tab.'+tab),'aria-pressed':String(tab===s.tab),onclick:()=>{selectReplayTab(s,tab);void request();}}));
    const opts=el('details',{open:optionsOpen,ontoggle:e=>optionsOpen=e.target.open},[
      el('summary',{text:t('replay.options')}),
      row(['abilities','zeroDamage','status','stateChange','packets'].map(k=>checkbox('replay.option.'+k,s.options[k],v=>setOption(k,v)))),
      row([label('replay.groundDirection',select('replay.groundDirection',['both','after','before'].map(k=>[k,t('replay.direction.'+k)]),s.options.groundDirection,v=>setOption('groundDirection',v))),
        numeric('replay.groundWindow',s.options.groundWindowMs,0,5000,1,v=>{if(v!==null)setOption('groundWindowMs',v);}),
        numeric('replay.sharedWindow',s.options.sharedWindowMs,0,5000,1,v=>{if(v!==null)setOption('sharedWindowMs',v);})]),
      notice('replay.sourceNote'),row([0,1,2,3].map(i=>checkbox('replay.vanish.'+i,s.options.vanish.includes(i),v=>setOption('vanish',v?[...s.options.vanish,i]:s.options.vanish.filter(x=>x!==i)),!s.options.status)))
    ]);
    controls.replaceChildren(
      row([b('replay.load',openFile,!can('open')||busy),
        b('replay.stopRefresh',()=>{s.refresh=0;stopRefresh();renderControls();},!s.refresh),
        numeric('replay.refresh',s.refresh,0,3600,1,v=>{s.refresh=v??0;scheduleRefresh();},!can('refresh')),
        checkbox('replay.latest',s.latest,v=>s.latest=v,!can('refresh')),
        b('replay.monster',()=>auxiliary('monsterInfo'),!enabled||!can('monsterInfo')),
        b('replay.minimap',()=>auxiliary('minimap'),!enabled||!can('minimap')),
        b('replay.hud',()=>auxiliary('hud'),!enabled||!can('hud')),
        b('replay.screenshot',()=>auxiliary('screenshot'),!enabled||!can('screenshot'))]),
      el('p',{text:s.metadata?.name??t('replay.noFile')}),
      row([label('replay.source',select('replay.source',choices(filters.sources),s.source,v=>{s.source=v||null;resetQuery();},!enabled)),
        label('replay.target',select('replay.target',choices(filters.targets),s.target,v=>{s.target=v||null;resetQuery();},!enabled)),
        checkbox('replay.option.zeroDamage',s.options.zeroDamage,v=>setOption('zeroDamage',v))]),
      opts,
      ruler,row([-60,-10,-1].map(n=>button(String(n)+'s',()=>jump(n*1000),!enabled)).concat([b(playing?'replay.pause':'replay.play',togglePlay,!enabled)], [1,10,60].map(n=>button('+'+n+'s',()=>jump(n*1000),!enabled)),[
        numeric('replay.speed',s.rate,0.1,4,0.1,v=>{if(v!==null)s.rate=v;},!enabled),
        b('replay.showAll',()=>{stop();s.cursor=null;resetQuery();},!enabled),
        el('span',{text:formatReplayTime(s.cursor??end)+' / '+formatReplayTime(end)})
      ])),
      row([numeric('replay.rangeStart',s.start,start===end?start:filters.startMs??0,filters.endMs??0,1,v=>{if(setReplayRange(s,v,s.end)){stop();resetQuery();}else renderControls();},!enabled),
        numeric('replay.rangeEnd',s.end,filters.startMs??0,filters.endMs??0,1,v=>{if(setReplayRange(s,s.start,v)){stop();resetQuery();}else renderControls();},!enabled),
        b('replay.resetRange',()=>{setReplayRange(s,null,null);resetQuery();},!enabled)]),
      row(tabButtons));
  }
  // Auxiliary native views (HUD, minimap, monster info, screenshot) are adapter-owned.
  // No synthetic map or health data, shell access, or local filesystem call.
  async function auxiliary(key){
    if(!can(key))return;
    try{await adapter[key](queryReplay(s));}catch{error=true;renderOutput();}
  }
  function renderOutput(){
    const pending=!can('open')||!can('query');
    const nodes=[];
    if(pending)nodes.push(notice('replay.pending'));
    else if(error)nodes.push(el('p',{role:'alert',text:t('replay.error')}));
    else if(busy)nodes.push(el('p',{role:'status',text:t('replay.loading')}));
    else if(!s.file)nodes.push(notice('replay.selectFile'));
    if(s.tab==='statistics'){
      nodes.push(row(replayCharts.map(chart=>el('button',{type:'button',text:t('replay.chart.'+chart),'aria-pressed':String(s.chart===chart),onclick:()=>{s.chart=chart;void request();}}))));
      nodes.push(el('p',{text:view?.summary??t('replay.chartPending')}));
      // The Rust application adapter returns pre-aggregated chart rows (no JS sums).
      const graph=replayChart(view?.chartGeometry);if(graph)nodes.push(graph);
      if(view?.chartRows)nodes.push(table(view.chartHeaders??['replay.time','replay.name','replay.damage'],view.chartRows));
    }
    if(s.metadata?.partial)nodes.push(notice('replay.partial'));
    if(view?.unsupported||view?.packetDetail?.unsupported)nodes.push(notice('replay.unsupported'));
    const rows=Array.isArray(view?.rows)?view.rows:[];
    nodes.push(table(headers[s.tab],rows,s.tab==='packets'&&can('packetDetail')?packet:null,s.tab));
    if(view?.hasPrevious||view?.hasNext)nodes.push(row([b('replay.previous',()=>{s.page=Math.max(0,s.page-1);void request();},!view.hasPrevious),b('replay.next',()=>{s.page++;void request();},!view.hasNext)]));
    if(s.tab==='packets')nodes.push(el('h3',{text:t('replay.packetDetail')}),table(['replay.field','replay.value'],view?.packetDetail?.rows??[]));
    output.replaceChildren(...nodes);
  }
  function render(){renderControls();renderOutput();}
  render();surface.show();
}
