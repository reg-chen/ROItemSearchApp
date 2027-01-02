// Contextual examples use the live theme tokens and the same export painters.
// The data is deliberately synthetic and never reads the active project.
import {paintReport} from './project-image.js';
import {paintSkillAllocationImage} from './skill-allocation-image.js';
import {reportPaintPalette} from '../state/theme-images.js';

export function interfaceThemePreview(group,element,t,button){
 const label=key=>element('span',{text:t(key)});
 const block=(cls,children)=>element('div',{class:cls},children);
 const control=(text,cls='')=>element('button',{type:'button',class:cls,text:t(text)});
 const tooltip=()=>block('skin-demo-tooltip',[element('strong',{text:t('color.tooltip')}),element('span',{class:'effect-tip-muted',text:t('color.tooltipMuted')})]);
 let content;
 switch(group){
  case 'base':
   content=[block('card selected',[
    element('strong',{text:t('character')}),
    block('row',[element('input',{value:'STR 120',readOnly:true}),button(t('choose'),()=>{})]),
    element('span',{class:'badge',text:t('selectedColor')}),
    element('p',{class:'muted',text:t('color.muted')})
   ]),tooltip()];
   break;
  case 'interaction':
   content=[block('skin-demo-controls',[control('choose'),control('color.hoverBackground','skin-demo-hover'),control('color.primaryText','button-primary'),element('input',{class:'skin-demo-focus',value:'STR 120',readOnly:true})]),
    block('skin-demo-selection',[label('color.accentSoft'),element('span',{class:'skin-demo-warning',text:t('color.warning')}),element('span',{class:'skin-demo-negative',text:t('color.negative')}),element('span',{class:'signed-difference positive',text:t('color.positive')})]),
    tooltip(),block('skin-demo-backdrop',[block('card',[label('color.backdrop')])])];
   break;
  case 'pools':
   content=[block('character-pools',[['HP',73,'73,000 / 100,000'],['SP',42,'4,200 / 10,000']].map(([key,percent,text])=>{
    const fill=element('span',{class:'character-pool-fill'});fill.style.width=percent+'%';
    return block('character-pool',[element('span',{class:'character-pool-label',text:key}),element('div',{class:'character-pool-track','data-pool':key},[fill,element('span',{class:'character-pool-value',text})])]);
   }))];
   break;
  case 'timing':
   content=[block('cast-tracks',[
    ['cast','castTime','0.5s',75],['gcd','globalDelay','0.3s',48],['cooldown','cooldown','0.8s',92],['aspd','attackInterval','0.14s',28],['motion','timelineMotion','0.2s',38]
   ].map(([id,key,value,width])=>{
    const fill=element('span',{class:'cast-track-fill'});fill.style.width=width+'%';
    return block('cast-track cast-track-'+id,[fill,block('cast-track-text',[element('span',{class:'cast-track-label',text:t('color.'+key)}),element('strong',{text:value})])]);
   }))];
   break;
  case 'chart':
   content=[element('div',{class:'skin-demo-chart','role':'img','aria-label':t('skinGroup.chart')},Array.from({length:8},(_,i)=>{
    const bar=element('span',{class:'skin-demo-chart-bar'});bar.style.height=[58,80,47,94,67,42,75,54][i]+'%';bar.style.background='var(--series-'+(i+1)+')';
    return block('skin-demo-chart-column',[bar,element('span',{text:String(i+1)})]);
   }))];
   break;
  default:throw Error('Unknown theme preview group');
 }
 return element('div',{class:'skin-demo','data-preview-group':group},content);
}

function sampleReport(t){
 const damage={skillId:'123',skillName:t('skill'),level:5,totalMin:'123456789',totalMax:'123456789',segments:[{hitMin:'41152263',hitMax:'41152263',totalMin:'123456789',totalMax:'123456789',hits:3,skillResult:'500',input:{kind:'magic',attack_element:8},steps:[]}],attack:{target:{race:9,class:1,size:2,element:8,element_level:4,def:10,mdef:0,res:0,mres:0,luk:5,defc:0}}};
 return {title:t('skinPreview'),jobName:t('job.4255'),targetName:t('target.boss'),names:{'42':t('equipment'),'43':t('catalog.card')},draft:{region:'TWRO',baseLevel:275,jobLevel:60,targetId:'55',equipment:{10:{itemId:'42',refine:12,grade:4,cards:['43'],enchants:[],note:''}},slotEnchants:[],selectedBuffs:[],dynamicSkills:[],attackSelections:[]},view:{complete:true,calculation:{damage,pools:{hpCurrent:'73000',hpMax:'100000',spCurrent:'4200',spMax:'10000'}},castInfo:{},rows:[{stat:'STR',base:'120',job:'10',equipment:'5',other:'0',total:'135'}],skills:[],buffOrder:{priority:[],regular:[]},effects:{total:[]}}};
}
function sampleSkills(t){
 const nodes=Array.from({length:5},(_,i)=>({code:'PREVIEW_'+i,id:String(i+1),name:t('skill')+' '+(i+1),maximum:5}));
 return {scope:{jobId:4255,levels:[{id:'1',level:5},{id:'2',level:3},{id:'4',level:1}]},tree:{groups:[['Mage'],['Wizard']],nodes,common_nodes:[],layout:nodes.map((n,i)=>({code:n.code,group:i<3?0:1,index:i<3?i:i-3}))},result:{report:{points:[{maximum:49,skill_cost:8,used:8},{maximum:50,skill_cost:51,used:51}]}}};
}
export function pngThemePreview(canvas,style,palette,t,locale='zh-TW'){
 const theme=reportPaintPalette(style,palette);
 if(style==='skills')paintSkillAllocationImage(canvas,sampleSkills(t),locale,new Map(),theme);
 else{
  let portrait=null;
  // The wide export has its own portrait frame color; show it with a
  // neutral, locally drawn placeholder instead of a real character image.
  if(style==='wide'){
   portrait=canvas.ownerDocument.createElement('canvas');portrait.width=64;portrait.height=96;
   const ctx=portrait.getContext('2d');ctx.fillStyle=theme.muted;
   ctx.fillRect(24,12,16,22);ctx.fillRect(16,38,32,38);ctx.fillRect(20,76,10,14);ctx.fillRect(34,76,10,14);
  }
  paintReport(canvas,sampleReport(t),locale,style,portrait,theme);
 }
 return canvas;
}
