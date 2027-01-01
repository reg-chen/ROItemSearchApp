// Render pre-projected chart geometry supplied by the Rust application adapter.
// No damage accumulation or grouping, and never insert adapter-supplied markup.
const svgNs='http://www.w3.org/2000/svg';
import {attachDelegatedTooltip} from './effect-tooltip.js';
import {CHART_SERIES} from '../state/theme-colors.js';
const colors=CHART_SERIES.map(token=>'var('+token+')');
const coord=v=>typeof v==='number'&&Number.isFinite(v)&&v>=0&&v<=1;
export function validReplayMark(mark){
  return !!mark&&(mark.type==='rect'
    ?[mark.x,mark.y,mark.width,mark.height].every(coord)&&mark.x+mark.width<=1.000001&&mark.y+mark.height<=1.000001
    :mark.type==='line'&&Array.isArray(mark.points)&&mark.points.length>=2&&mark.points.length<=5000&&mark.points.every(p=>Array.isArray(p)&&p.length===2&&p.every(coord)));
}
export function replayChart(geometry){
  if(!geometry||!Array.isArray(geometry.series))return null;
  const svg=document.createElementNS(svgNs,'svg');
  svg.setAttribute('viewBox','0 0 1000 300');svg.setAttribute('role','img');svg.setAttribute('aria-label',String(geometry.label??''));
  svg.style.width='100%';svg.style.maxHeight='300px';svg.style.border='1px solid var(--border)';
  const append=(tag,attrs,title)=>{
    const node=document.createElementNS(svgNs,tag);
    for(const [key,value] of Object.entries(attrs))node.setAttribute(key,String(value));
    if(title!==undefined){node.setAttribute('data-chart-tooltip',String(title));node.setAttribute('aria-label',String(title));}
    svg.append(node);return node;
  };
  const x=v=>45+v*940,y=v=>10+v*250;
  for(const tick of (geometry.xTicks??[]).slice(0,50))if(coord(tick.position)){
    append('line',{x1:x(tick.position),x2:x(tick.position),y1:260,y2:267,stroke:'currentColor'});
    append('text',{x:x(tick.position),y:280,'text-anchor':'middle','font-size':11,fill:'currentColor'}).textContent=String(tick.label??'');
  }
  for(const tick of (geometry.yTicks??[]).slice(0,50))if(coord(tick.position)){
    append('line',{x1:45,x2:985,y1:y(tick.position),y2:y(tick.position),stroke:'currentColor','stroke-opacity':.13});
    append('text',{x:42,y:y(tick.position),'text-anchor':'end','font-size':11,fill:'currentColor'}).textContent=String(tick.label??'');
  }
  geometry.series.slice(0,64).forEach((series,i)=>{
    const color=colors[i%colors.length];
    if(!Array.isArray(series.marks))return;
    for(const mark of series.marks.slice(0,10000)){
      if(!validReplayMark(mark))continue;
      if(mark.type==='rect')append('rect',{x:x(mark.x),y:y(mark.y),width:mark.width*940,height:mark.height*250,fill:color},mark.label??series.label);
      else append('polyline',{points:mark.points.map(([a,b])=>x(a)+','+y(b)).join(' '),fill:'none',stroke:color,'stroke-width':2},mark.label??series.label);
    }
  });
  attachDelegatedTooltip(svg,'[data-chart-tooltip]',node=>node.getAttribute('data-chart-tooltip'));
  const wrapper=document.createElement('figure');wrapper.style.margin='8px 0';wrapper.append(svg);
  const caption=document.createElement('figcaption');
  geometry.series.slice(0,64).forEach((series,i)=>{const span=document.createElement('span');span.style.marginRight='12px';span.textContent='● '+String(series.label??'');span.style.color=colors[i%colors.length];caption.append(span);});
  wrapper.append(caption);return wrapper;
}
