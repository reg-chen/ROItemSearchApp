import {formatDisplayName} from '../state/display-names.js';
// Render all real occupation tabs in one image, using the same positions and
// exact level/point projection as the interactive editor. No formulas or DOM
// screenshots; optional local skill icons are merely presentation assets.
import {translate} from './strings.js';
import {catalogId} from '../state/catalog-identity.js';
import {stageName,skillPointBalance} from './skill-tree.js';
import {encodeCanvasPng} from './canvas-png.js';
const WIDTH=2240,MAX_HEIGHT=12000,M=24,G=20,COLS=7,CARD_H=98,GAP=7;
const colors={bg:'#101722',panel:'#192331',card:'#222e3f',learned:'#153d39',border:'#3b4b5e',active:'#55bba8',text:'#e5edf5',muted:'#b2c1d1',negative:'#ff998f'};
const font=(size,bold=false)=>`${bold?'600':'400'} ${size}px "Microsoft JhengHei", "Noto Sans CJK TC", sans-serif`;
export function allocationImageSections(view,locale){
 const t=(k,p)=>translate(locale,k,p),tree=view.tree,levels=new Map(view.scope.levels.map(row=>[String(row.id),row.level]));
 const nodes=new Map([...(tree.nodes??[]),...(tree.common_nodes??[])].map(row=>[row.code,row]));
 const common=new Set((tree.common_nodes??[]).map(row=>row.code));
 const placed=new Set(),groups=(tree.groups??[]).map((group,i)=>{
  const point=view.result.report.points?.[i],balance=point?skillPointBalance(point):null;
  return {name:stageName(group,t,i),point:point?t('skills.stageBalance',{used:point.skill_cost,total:point.maximum,balance:balance.raw}):'',negative:balance&&Number(balance.raw)<0,rows:[]};
 });
 const extra={name:t('workspace.otherSkills'),point:'',rows:[]};
 const external={name:t('skills.imageOutside'),point:t('skills.imageDisplayOnly'),rows:[]};
 const card=(row,index)=>({...row,index,level:levels.get(String(row.id))??0,readonly:row.quest||common.has(row.code)});
 for(const position of tree.layout??[]){
  const row=nodes.get(position.code),group=groups[position.group];
  if(!row||!group||!Number.isInteger(position.index)||position.index<0||position.index>=512)continue;
  group.rows.push(card(row,position.index));placed.add(row.code);
 }
 for(const row of nodes.values())if(!placed.has(row.code))extra.rows.push(card(row,extra.rows.length));
 const knownIds=new Set([...nodes.values()].map(row=>String(row.id)));
 for(const row of view.scope.levels)if(!knownIds.has(String(row.id))){
  const id=catalogId(row.id);
  external.rows.push({...row,index:external.rows.length,name:formatDisplayName(id===null?null:view.names?.[id],row.id),readonly:true});
 }
 if(extra.rows.length)groups.push(extra);
 if(external.rows.length)groups.push(external);
 return groups;
}
export function paintSkillAllocationImage(canvas,view,locale='zh-TW',icons=new Map(),theme=colors){
 if(!view?.scope||!view.tree||!view.result?.report)throw Error('Invalid skill allocation view');
 const t=(k,p)=>translate(locale,k,p),sections=allocationImageSections(view,locale);
 const panelW=(WIDTH-2*M-G)/2,cardW=(panelW-24-(COLS-1)*GAP)/COLS;
 const panels=sections.map(section=>({...section,height:62+Math.max(1,Math.ceil((1+Math.max(-1,...section.rows.map(row=>row.index)))/COLS))*(CARD_H+GAP)}));
 const placements=[],ys=[106,106];
 for(const panel of panels){const col=ys[0]<=ys[1]?0:1;placements.push({panel,x:M+col*(panelW+G),y:ys[col]});ys[col]+=panel.height+G;}
 const height=Math.max(200,Math.ceil(Math.max(...ys)+30));if(height>MAX_HEIGHT)throw Error('Skill allocation image is too long');
 canvas.width=WIDTH;canvas.height=height;const ctx=canvas.getContext('2d',{alpha:false});if(!ctx)throw Error('Canvas unavailable');
 function box(x,y,w,h,r,fill,stroke){ctx.fillStyle=fill;if(ctx.roundRect&&ctx.beginPath){ctx.beginPath();ctx.roundRect(x,y,w,h,r);ctx.fill();if(stroke){ctx.strokeStyle=stroke;ctx.lineWidth=1;ctx.stroke();}}else ctx.fillRect(x,y,w,h);}
 function txt(value,x,y,w,size=16,bold=false,color=theme.text,align='left'){
  value=String(value??'');let s=size;ctx.font=font(s,bold);while(s>11&&ctx.measureText(value).width>w)ctx.font=font(--s,bold);
  ctx.textAlign=align;ctx.fillStyle=color;ctx.fillText(value,align==='right'?x+w:align==='center'?x+w/2:x,y+s,w);ctx.textAlign='left';
 }
 function wrap(value,w){ctx.font=font(14,true);const lines=[];let row='';for(const c of String(value)){if(row&&ctx.measureText(row+c).width>w){lines.push(row);row=c;}else row+=c;}if(row)lines.push(row);return lines;}
 ctx.fillStyle=theme.bg;ctx.fillRect(0,0,WIDTH,height);
 txt(t('workspace.skillTable'),M,14,WIDTH/2,30,true);
 const job=t('job.'+view.scope.jobId);txt(job===`job.${view.scope.jobId}`?'#'+view.scope.jobId:job,M,52,WIDTH/2,24,true,theme.muted);
 txt(t('skills.imageImportable'),WIDTH/2,30,WIDTH/2-M,18,false,theme.muted,'right');
 for(const {panel,x,y} of placements){
  box(x,y,panelW,panel.height,12,theme.panel,theme.border);txt(panel.name,x+14,y+12,panelW*.64,22,true);
  txt(panel.point,x+panelW*.55,y+14,panelW*.43,16,true,panel.negative?theme.negative:theme.active,'right');
  for(const row of panel.rows){
   const xx=x+12+(row.index%COLS)*(cardW+GAP),yy=y+52+Math.floor(row.index/COLS)*(CARD_H+GAP),learned=row.level>0;
   box(xx,yy,cardW,CARD_H,7,learned?theme.learned:theme.card,learned?theme.active:theme.border);
   const icon=icons.get(String(row.id));if(icon?.naturalWidth>0&&icon?.naturalHeight>0)ctx.drawImage(icon,xx+(cardW-26)/2,yy+5,26,26);
   const name=row.name??row.code??'#'+row.id,lines=wrap(name,cardW-10);
   if(lines.length>2)txt(name,xx+5,yy+35,cardW-10,14,true,theme.text,'center');
   else lines.forEach((line,i)=>txt(line,xx+5,yy+(icon?.naturalWidth>0?33:17)+i*17,cardW-10,14,true,theme.text,'center'));
   txt('Lv '+row.level+(row.maximum?'/'+row.maximum:''),xx+5,yy+CARD_H-25,cardW-10,17,true,learned?theme.active:theme.muted,'center');
  }
 }
 txt('ROItemSearchApp',M,height-25,WIDTH-2*M,14,false,theme.muted,'right');
 return canvas;
}
export function skillAllocationImageTheme(style){
 const variables={bg:'--bg',panel:'--surface',card:'--subtle',learned:'--accent-soft',border:'--border',active:'--accent',text:'--text',muted:'--muted',negative:'--warning'};
 return Object.fromEntries(Object.entries(variables).map(([key,value])=>[key,style.getPropertyValue(value).trim()||colors[key]]));
}
export function renderSkillAllocationImage(view,locale,icons,theme){return encodeCanvasPng(paintSkillAllocationImage(document.createElement('canvas'),view,locale,icons,theme));}
