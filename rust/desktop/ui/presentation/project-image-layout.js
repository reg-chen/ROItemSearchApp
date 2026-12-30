import {translate} from './strings.js';
import {paintCompactReport} from './project-image-compact.js';
// Shared image painter; both layouts consume the same immutable report DTO.
// Layout, text wrapping and exact value formatting only; no domain formulas.
const LIMIT=12000;
const CLASSIC={bg:'#050e20',light:'#194370',card:['#10233d','#09172a','#060f1e'],head:['#285388','#18375f','#0d203b'],edge:'#376bab',accent:'#62d0ff',text:'#e2edf9',muted:'#b6d5ef',line:'#2b4564',stripe:'#182b42',active:'#12463c',activeText:'#89e2ad',hero:['#f3fbff','#a5cdec']};
const font=(size,bold=false)=>`${bold?'600':'400'} ${size}px "Microsoft JhengHei", "Noto Sans CJK TC", sans-serif`;
const row=(label,value,active=false)=>({label:String(label),value:String(value??'—'),active});
const words=(ctx,text,width)=>{
 const lines=[];let line='';
 for(const c of String(text??'')){if(c==='\n'||(line&&ctx.measureText(line+c).width>width)){lines.push(line);line=c==='\n'?'':c;}else line+=c;if(lines.length>LIMIT/18)throw Error('Project image content is too long');}
 lines.push(line);return lines;
};
function gradient(ctx,x,y,w,h,colors){
 if(!ctx.createLinearGradient)return colors[0];const g=ctx.createLinearGradient(x,y,x+w,y+h);colors.forEach((c,i)=>g.addColorStop(i/(colors.length-1||1),c));return g;
}
function round(ctx,x,y,w,h,r,fill,stroke){
 ctx.fillStyle=fill;
 if(ctx.roundRect&&ctx.beginPath){ctx.beginPath();ctx.roundRect(x,y,w,h,r);ctx.fill();if(stroke){ctx.strokeStyle=stroke;ctx.lineWidth=1;ctx.stroke();}}
 else ctx.fillRect(x,y,w,h);
}
function renderEngine(canvas,theme,width,scale){
 const ctx=canvas.getContext('2d',{alpha:false});
 const text=(value,x,y,w,size=17,bold=false,color=theme.text,right=false)=>{
  value=String(value??'');let f=size;ctx.font=font(f,bold);
  while(f>11&&ctx.measureText(value).width>w)ctx.font=font(--f,bold);
  ctx.fillStyle=color;ctx.textAlign=right?'right':'left';ctx.fillText(value,right?x+w:x,y+f);ctx.textAlign='left';
 };
 const metrics=(section,w)=>{
  const inner=w-34,fit=section.layout==='matrix'?0.22:section.layout==='list'?0.22:0.41;
  ctx.font=font(section.small?15:17);
  const rows=(section.rows??[]).map(r=>{
   if(r.cells){return {...r,height:25};}
   const label=words(ctx,r.label,inner*fit-8),value=words(ctx,r.value,inner*(1-fit)-8);
   return {...r,label,value,height:section.hero?Math.max(section.compact?60:83,Math.max(label.length,value.length)*30+14):Math.max(label.length,value.length)*(section.small?20:23)+7};
  });
  const heroH=section.hero?(section.compact?95:135):0,head=section.small?36:42;
  return {...section,w,rows,head,heroH,fit,h:head+heroH+rows.reduce((n,r)=>n+r.height,0)+15};
 };
 const card=(s,x,y,forcedHeight=s.h)=>{
  const w=s.w,h=forcedHeight,inner=w-34;
  round(ctx,x,y,w,h,10,gradient(ctx,x,y,w,h,theme.card),theme.edge);
  round(ctx,x+1,y+1,w-2,s.head-1,9,gradient(ctx,x,y,w,s.head,theme.head));
  ctx.fillStyle=theme.accent;ctx.fillRect(x+17,y+8,5,s.head-16);
  text(s.title,x+34,y+7,w-49,s.small?18:22,true);
  let cursor=y+s.head+7;
  if(s.hero){
   text(s.subtitle,x+23,cursor,w-46,22,true,theme.muted);
   if(!s.compact&&s.heroLabel)text(s.heroLabel,x+23,cursor+30,w-46,17,false,theme.muted);
   const heroColor=gradient(ctx,x,y,w,s.heroH,theme.hero);
   text(s.hero,x+23,cursor+(s.compact?29:56),w-46,s.compact?38:57,true,heroColor);
   cursor+=s.heroH;
  }
  const extra=s.hero&&!s.compact?Math.max(0,forcedHeight-s.h)/Math.max(1,s.rows.length):0;
  for(let i=0;i<s.rows.length;i++){
   const r=s.rows[i],active=r.active,color=active?theme.activeText:theme.text;
   if(s.hero&&!s.compact){
    const height=r.height+extra;
    r.label.forEach((l,j)=>text(l,x+23,cursor+j*18,w-46,17,false,theme.muted));
    r.value.forEach((l,j)=>text(l,x+23,cursor+26+j*32,w-46,36,true,theme.hero[0]));
    cursor+=height;
    if(i<s.rows.length-1){ctx.fillStyle=theme.line;ctx.fillRect(x+23,cursor-7,w-46,1);}
    continue;
   }
   if(active||i%2===0){ctx.fillStyle=active?theme.active:theme.stripe;ctx.fillRect(x+12,cursor-1,w-24,r.height-1);}
   if(r.cells){
    const labelWidth=inner*(r.cells.length<=2?.48:.25),cell=(inner-labelWidth)/Math.max(1,r.cells.length);
    text(r.label,x+17,cursor,labelWidth-8,15,i===0,theme.muted);
    r.cells.forEach((v,j)=>text(v,x+17+labelWidth+j*cell,cursor,cell-5,15,i===0,color,true));
   }else{
    const size=s.hero?24:s.small?15:17;
    r.label.forEach((l,j)=>text(l,x+17,cursor+j*(s.small?20:23),inner*s.fit-8,size,false,active?color:theme.muted));
    r.value.forEach((l,j)=>text(l,x+17+inner*s.fit,cursor+j*(s.small?20:23),inner*(1-s.fit)-8,size,false,color,s.alignRight===true));
   }
   cursor+=r.height;
  }
 };
 const paint=(items,height,spec)=>{
  if(height*scale>LIMIT)throw Error('Project image content is too long');
  canvas.width=width*scale;canvas.height=Math.ceil(height*scale);
  if(scale!==1)ctx.scale(scale,scale);
  ctx.fillStyle=theme.bg;ctx.fillRect(0,0,width,height);
  if(ctx.createRadialGradient){for(const [x,y,r] of [[140,0,650],[width,height,850]]){const g=ctx.createRadialGradient(x,y,0,x,y,r);g.addColorStop(0,theme.light+'66');g.addColorStop(1,theme.bg+'00');ctx.fillStyle=g;ctx.fillRect(0,0,width,height);}}
  text(spec.header,25,13,width*.62,24,true,theme.hero[0]);
  text(spec.subtitle,width*.57,18,width*.40,15,false,theme.muted,true);
  ctx.fillStyle=theme.line;ctx.fillRect(22,51,width-44,1);
  text(spec.title,28,64,width-56,28,true,theme.text);
  for(const p of items)card(p.section,p.x,p.y,p.h);
  text(spec.credit,22,height-31,width-44,13,false,theme.muted,true);
 };
 return {metrics,paint};
}

function effectGroups(report,locale){
 const v=report.view,damage=v.calculation?.damage;if(!damage)return[];
 const en=locale==='en-US',pair=(zh,eng)=>en?eng:zh;
 const effectMap=new Map((v.effects?.total??[]).map(e=>[e.id,e]));
 const kinds=new Set(damage.segments.map(s=>s.input?.kind));const magic=kinds.has('magic'),physical=[...kinds].some(k=>k&&k!=='magic'&&k!=='shield');
 const columns=[...(physical?[['physical',pair('物理','Physical')]]:[]),...(magic?[['magical',pair('魔法','Magic')]]:[])];
 if(!columns.length)return[];
 const target=damage.attack.target,attackElement=damage.segments[0]?.input?.attack_element;
 const elements=[['無','Neutral'],['水','Water'],['地','Earth'],['火','Fire'],['風','Wind'],['毒','Poison'],['聖','Holy'],['暗','Dark'],['念','Ghost'],['不死','Undead'],['全屬性','All elements']];
 const races=[['無形','Formless'],['不死','Undead'],['動物','Brute'],['植物','Plant'],['昆蟲','Insect'],['魚貝','Fish'],['惡魔','Demon'],['人形','Demi-human'],['天使','Angel'],['龍族','Dragon'],['全種族','All races']];
 const groups=[
  ['race',pair('種族','Race'),races,target.race,9999],
  ['element',pair('敵方屬性','Target element'),elements,target.element,10],
  ['size',pair('體型','Size'),[['小型','Small'],['中型','Medium'],['大型','Large']],target.size,null],
  ['class',pair('階級','Class'),[['一般','Normal'],['首領','Boss']],target.class,null],
  ['attack',pair('攻擊屬性','Attack element'),elements,attackElement,10]
 ];
 return groups.map(([kind,title,entries,selected,universal])=>{
  const cols=kind==='attack'?columns.filter(([k])=>k==='magical'):columns;
  if(!cols.length)return null;
  const rows=[{label:pair('類別','Type'),cells:cols.map(x=>x[1])}];
  entries.forEach((names,i)=>{
    const id=kind==='race'&&i===10?9999:i,selector=kind==='attack'?'element':kind,active=id===selected||id===universal;
    const cells=cols.map(([k])=>{
      const metric=kind==='attack'?'magic_attack_element':k;
      const e=effectMap.get(`damage:${metric}/${selector}:${id}/outgoing/percent`);
      return e?(en?e.displayEn:e.display):v.effects?.truncated?'—':'0%';
    });
    rows.push({label:pair(...names),cells,active});
  });return{title,rows,layout:'matrix',small:true};
 }).filter(Boolean);
}

function statCards(report,locale){
 const en=locale==='en-US',pair=(zh,eng)=>en?eng:zh;
 const stats=report.view.rows??[];
 return [['STR','AGI','VIT','INT','DEX','LUK'],['POW','STA','WIS','SPL','CON','CRT']].map((keys,i)=>({
  title:i?pair('特性素質','Trait stats'):pair('基本素質','Basic stats'),layout:'matrix',small:true,
  rows:[{label:pair('素質','Stat'),cells:[pair('基礎','Base'),pair('職業','Job'),pair('裝備','Equip'),pair('其他','Other'),pair('合計','Total')]},...keys.map(key=>{
   const v=stats.find(s=>s.stat===key);
   return{label:key,cells:['base','job','equipment','other','total'].map(k=>String(v?.[k]??'—'))};
  })]
 }));
}

// Wide, detailed four-column report. Split long cards at row boundaries
// rather than squeezing text or cropping. The same report DTO is used.
function paintWideReport(canvas,report,spec,locale){
 const en=locale==='en-US',pair=(zh,eng)=>en?eng:zh;
 const width=2560,m=22,g=16,columns=4,w=(width-m*2-g*(columns-1))/columns,start=112;
 const engine=renderEngine(canvas,CLASSIC,width,1),items=[],ys=Array(columns).fill(start);
 const pos=i=>m+i*(w+g);
 const measured=(s,col,span=1)=>engine.metrics(s,w*span+g*(span-1));
 const add=(section,col,y,span=1,forcedHeight)=>{
  const s=measured(section,col,span),h=forcedHeight??s.h;
  items.push({section:s,x:pos(col),y,h});return y+h+g;
 };
 let sections;
 if(report.view.complete&&report.view.calculation?.damage){
  const [hero,cast,stats,equip,buffs]=spec.left;
  const [target,defense,attack,effects,...diagnostics]=spec.right;
  const focal={...hero,compact:true};
  const topH=Math.max(measured(focal,0,2).h,measured(target,2).h,measured(cast,3).h);
  add(focal,0,start,2,topH);add(target,2,start,1,topH);add(cast,3,start,1,topH);
  ys.fill(start+topH+g);
  const hpSp={...stats,title:pair('HP／SP','HP / SP'),rows:stats.rows.filter(r=>['HP','SP'].includes(r.label))};
  sections=[equip,...statCards(report,locale),hpSp,buffs,attack,defense,effects,...effectGroups(report,locale),...diagnostics];
 }else sections=[...spec.left,...spec.right];
 // A long equipment/effect card is the main reason the old layouts become
 // excessively tall. Keep its rows intact, distribute successive chunks.
 const measuredSections=sections.map(section=>({section,metrics:measured(section,0)}));
 const total=measuredSections.reduce((n,s)=>n+s.metrics.h+g,0);
 const panelLimit=Math.max(350,Math.min(740,Math.ceil(total/columns*.70)));
 const chunks=measuredSections.flatMap(({section,metrics})=>{
  if(metrics.h<=panelLimit||section.hero||section.layout==='matrix'||!section.rows?.length)return [section];
  const parts=[];let rows=[],height=metrics.head+15;
  section.rows.forEach((r,i)=>{
   const rh=metrics.rows[i].height;
   if(rows.length&&height+rh>panelLimit){parts.push(rows);rows=[];height=metrics.head+15;}
   rows.push(r);height+=rh;
  });
  if(rows.length)parts.push(rows);
  return parts.map((rows,i)=>({...section,title:parts.length>1?`${section.title} (${i+1}/${parts.length})`:section.title,rows}));
 });
 for(const section of chunks){const col=ys.indexOf(Math.min(...ys));ys[col]=add(section,col,ys[col]);}
 engine.paint(items,Math.max(...ys)+38,{...spec,credit:pair('此圖片專案檔功能源自 蘭格的 ROCalculator','Project image concept credited to Landgris ROCalculator')});
}

export function paintReportLayout(canvas,report,spec,locale,style='classic'){
 if(!['classic','compact','wide'].includes(style))throw Error('Unknown project image layout');
 if(style==='wide')return paintWideReport(canvas,report,spec,locale);
 if(style==='compact')return paintCompactReport(canvas,report,spec,locale,effectGroups(report,locale),{font,words,gradient,round});
 const en=locale==='en-US',pair=(zh,eng)=>en?eng:zh;
 const width=1320,scale=1,m=22,g=14,inner=width-m*2;
 const engine=renderEngine(canvas,CLASSIC,width,scale);
 const items=[];
 const add=(section,x,y,w,force)=>{const s=engine.metrics(section,w);const h=force??s.h;items.push({section:s,x,y,h});return y+h+g;};
 const stack=(sections,x,y,w)=>sections.reduce((p,s)=>add(s,x,p,w),y);
 const start=112,half=(inner-g)/2;
 let end;
 if(!report.view.complete||!report.view.calculation?.damage){
  end=Math.max(stack(spec.left,m,start,half),stack(spec.right,m+half+g,start,half));
 }else{
  const [hero,cast,stats,equip,buffs]=spec.left;
  const [target,defense,attack,,...diagnostics]=spec.right;
  const state=report.draft.combatSettings?.special??{};
  const stateNames=Object.entries(state).filter(([,on])=>on===true).map(([k])=>{
   const key='workspace.special.'+k,translated=translate(locale,key);
   return translated===key?k:translated;
  });
  const tr=target.rows;
  const targetCard={...target,rows:[tr[0],
   row(pair('種族／階級／體型','Race / class / size'),tr.slice(1,4).map(r=>r.value).join(' · ')),
   tr[4],row(pair('前／後 DEF','Soft / hard DEF'),tr.slice(5,7).map(r=>r.value).join(' / ')),
   tr[7],row('RES / MRES',tr.slice(8,10).map(r=>r.value).join(' / ')),tr[10],
   row(pair('敵方狀態','Target state'),stateNames.join(' · ')||'—')
  ].filter(Boolean)};
  const stat=statCards(report,locale),groups=effectGroups(report,locale);
   const rightH=engine.metrics(targetCard,half).h+g+engine.metrics(cast,half).h;
   const topH=Math.max(engine.metrics(hero,half).h,rightH);
   add(hero,m,start,half,topH);
   let y=add(targetCard,m+half+g,start,half);
   add(cast,m+half+g,y,half,topH-(y-start));
   y=start+topH+g;
   y=add({...buffs,layout:'list',rows:[row(pair('角色 Buff','Character buffs'),buffs.rows.filter(r=>r.label==='Buff').map(r=>r.value).join(' · ')||'—'),row(pair('觸發能力','Triggers'),buffs.rows.filter(r=>r.label!=='Buff').map(r=>r.label+'：'+r.value).join(' · ')||'—')]},m,y,inner);
   const lw=810,rw=inner-lw-g,sw=(lw-g)/2;
   const sy=Math.max(add(stat[0],m,y,sw),add(stat[1],m+sw+g,y,sw));
   const leftEnd=stack([equip,{...stats,title:pair('角色 HP／SP','Character HP / SP'),rows:stats.rows.filter(r=>['HP','SP'].includes(r.label))}],m,sy,lw);
   const rightEnd=stack([{...attack,title:pair('各項增傷素質','Damage attributes'),small:true,alignRight:true},...groups,{...defense,small:true},...diagnostics],m+lw+g,y,rw);
   end=Math.max(leftEnd,rightEnd);

 }
 engine.paint(items,end+38,{...spec,credit:pair('此圖片專案檔功能源自 蘭格的 ROCalculator','Project image concept credited to Landgris ROCalculator')});
}
