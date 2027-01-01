import {formatDisplayName} from '../state/display-names.js';
import {catalogId} from '../state/catalog-identity.js';
import {buffLevelLabel} from '../state/buff-selection.js';
// Presentation-only report painter. All numbers originate from the native
// calculation projection; no DOM scraping, network, or second calculator.
import {translate} from './strings.js';
import {encodeCanvasPng} from './canvas-png.js';
import {currentPngPalette} from '../state/appearance-storage.js';
import {paintReportLayout} from './project-image-layout.js';
import {damageReport,defenseText} from '../views/calculation.js';

const decimal=value=>Number.isFinite(value)?value.toLocaleString(undefined,{maximumFractionDigits:4}):'—';
const integer=value=>String(value??'—').replace(/\B(?=(\d{3})+(?!\d))/g,',');
const range=(min,max)=>String(min)===String(max)?integer(max):integer(min)+' – '+integer(max);
const projectItemName=(names,id)=>{const key=catalogId(id);return formatDisplayName(key===null?null:names?.[key],id);};

export function reportSections(report,locale='zh-TW'){
  const {draft:d,view:v,names,title,jobName}=report;
  const damage=v.calculation?.damage;
  if(!v.complete||!damage)return summarySections(report,locale);
  const pair=(zh,en)=>locale==='en-US'?en:zh;
  const slot=id=>translate(locale,'slot.'+id);
  const named=id=>projectItemName(names,id);
  const skillNames=new Map((v.skills??[]).filter(row=>catalogId(row.id)).map(row=>[catalogId(row.id),row.name]));
  const buffNames=new Map();
  for(const row of [...(v.buffOrder?.priority??[]),...(v.buffOrder?.regular??[])]){const id=catalogId(row.id);if(id&&formatDisplayName(row.label,id,{fallback:''}))buffNames.set(id,row);}
  const row=(label,value)=>({label:String(label),value:String(value??'—')});
  const t=damage.attack.target;
  const tr=key=>translate(locale,key);
  const displayRows=text=>text.split('\n').filter(line=>line.includes(':')&&!line.includes('====')).map(line=>{const i=line.indexOf(':');return row(line.slice(0,i).trim(),line.slice(i+1).trim());});
  const targetName=(kind,id)=>{const key={size:['small','medium','large'],element:['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'],race:['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'],class:['normal','boss']}[kind][id];return key?tr('target.'+key):'#'+id;};
  const shield=damage.segments[0]?.input?.kind==='shield';
  const detail=damageReport(v.calculation,tr,locale==='en-US');
  const bonusStart=detail.findIndex(r=>r.kind==='heading'&&r.variant==='detail');
  const bonusEnd=detail.findIndex((r,i)=>i>bonusStart&&r.kind==='heading');
  const bonuses=bonusStart<0?[]:detail.slice(bonusStart+1,bonusEnd<0?undefined:bonusEnd).filter(r=>r.kind==='row').map(r=>row(r.label,r.value));
  const slotOrder=[10,11,12,2,4,110,3,5,6,7,8,30,31,32,33,34,35,41,42,43,44];
  const timing=v.castInfo.timing,aspd=v.castInfo.aspd;
  const left=[
    {title:shield?pair('護盾吸收','Shield absorption'):pair('技能傷害','Skill damage'),hero:shield?integer(damage.segments[0].skillResult):range(damage.totalMin,damage.totalMax),subtitle:(damage.skillName||damage.skillId)+'  Lv.'+damage.level,heroLabel:shield?pair('吸收量','Absorption'):pair('總傷害','Total damage'),rows:shield?[]:damage.segments.flatMap((s,i)=>[
      row(pair('單次傷害','Damage per hit')+(damage.segments.length>1?' '+(i+1):''),range(s.hitMin,s.hitMax)),
      row(pair('打擊次數','Hits')+(damage.segments.length>1?' '+(i+1):''),s.hits),
      ...(damage.segments.length>1?[row(pair('各段總傷害','Segment total')+' '+(i+1),range(s.totalMin,s.totalMax))]:[]),
    ])},
    {title:pair('詠唱及攻速','Cast and attack speed'),rows:[
      row(pair('固詠','Fixed cast'),timing?decimal(timing.fixedMs)+' ms':null),
      row(pair('變詠','Variable cast'),timing?decimal(timing.variableMs)+' ms':null),
      row(pair('後延遲','After-cast delay'),timing?decimal(timing.globalPostMs)+' ms':null),
      row(pair('冷卻','Cooldown'),timing?decimal(timing.cooldownMs)+' ms':null),
      row('ASPD',decimal(aspd?.rounded)),row(pair('每秒攻擊','Attacks / second'),decimal(aspd?.attacksPerSecond))
    ]},
    {title:pair('角色素質　基礎 / 職業 / 裝備 / 其他 / 總和','Stats   Base / Job / Equipment / Other / Total'),rows:v.rows.map(s=>row(s.stat,[s.base,s.job,s.equipment,s.other,s.total].map(x=>x??'—').join(' / '))).concat([
      row('HP',v.calculation.pools?integer(v.calculation.pools.hpCurrent)+' / '+integer(v.calculation.pools.hpMax):null),
      row('SP',v.calculation.pools?integer(v.calculation.pools.spCurrent)+' / '+integer(v.calculation.pools.spMax):null)
    ])},
    {title:pair('詳細裝備','Equipment, cards and enchants'),layout:'list',rows:Object.entries(d.equipment)
      .filter(([,p])=>p.itemId||p.note).sort(([a],[b])=>(slotOrder.indexOf(+a)+slotOrder.length)%slotOrder.length-(slotOrder.indexOf(+b)+slotOrder.length)%slotOrder.length).map(([id,p])=>{
        const items=[p.itemId?(p.refine?'+'+p.refine+' ':'')+(p.grade?['','D','C','B','A'][p.grade]+' ':'')+named(p.itemId):'—'];
        const attachments=[...p.cards,...p.enchants].filter(Boolean).map(named);
        if(attachments.length)items.push(attachments.join(' / '));
        const evaluated=((v.effects?.notes??[]).find(n=>String(n.slot)===id)?.rows??[]).map(e=>(locale==='en-US'?e.labelEn:e.label)+' '+(locale==='en-US'?e.displayEn:e.display));
        const compactItems=[...items];
        if(p.note)items.push(p.note);
        if(evaluated.length){items.push(evaluated.join(' · '));compactItems.push(evaluated.join(' · '));}
        else if(p.note)compactItems.push(pair('自訂指令（請參閱專案）','Custom instructions (see project)'));
        return {...row(slot(id),items.join('\n')),compactValue:compactItems.join('\n')};
      }).concat((d.slotEnchants??[]).map(a=>row(slot(a.slot)+' '+pair('附魔','Enchant'),named(a.itemId))),
      d.rune?[row(slot(100),named(d.rune.itemId)+' +'+d.rune.refine+' / '+pair('群組','Groups')+' '+d.rune.groups)]:[],
      d.pet?[row(slot(101),named(d.pet.itemId)+' / '+pair('親密度','Intimacy')+' '+d.pet.intimacy)]:[])},
    {title:pair('增益／料理及觸發','Buffs / consumables and triggers'),rows:[
      ...d.selectedBuffs.map(id=>row('Buff',buffLevelLabel(formatDisplayName(buffNames.get(catalogId(id))?.label,id,{fallback:String(id)}),buffNames.get(catalogId(id))))),
      ...d.dynamicSkills.map(id=>row(pair('裝備技能','Granted skill'),formatDisplayName(skillNames.get(catalogId(id)),id,{fallback:String(id)}))),
      ...d.attackSelections.map(s=>row(slot(s.slot),String(s.rule)))
    ]},
  ];
  const right=[
    {title:pair('敵方資訊','Target'),rows:[
      row(pair('目標','Target'),d.targetId?(formatDisplayName(catalogId(d.targetId)?report.targetName:null,d.targetId)):pair('手動設定','Manual')),
      row(pair('種族','Race'),targetName('race',t.race)),row(pair('階級','Class'),targetName('class',t.class)),
      row(pair('體型','Size'),targetName('size',t.size)),row(pair('屬性／等級','Element / level'),targetName('element',t.element)+' / '+t.element_level),
      row(pair('前 DEF','Soft DEF'),t.defc),row(pair('後 DEF','Hard DEF'),t.def),row(pair('後 MDEF','Hard MDEF'),t.mdef),...['res','mres','luk'].map(k=>row(k.toUpperCase(),t[k]))
    ]},
    {title:pair('減傷','Defense'),rows:v.calculation.defense?displayRows(defenseText(v.calculation,tr,locale==='en-US')): [row(pair('不可用','Unavailable'),v.calculation.defenseError)]},
    {title:pair('攻擊數值及各乘區','Attack values and damage stages'),rows:bonuses},
  ];
  return {title,header:'RO ITEM SEARCH APP  |  '+pair('角色傷害報告','Character damage report'),subtitle:d.region+'  ·  '+jobName+'  ·  Base Lv.'+d.baseLevel+' / Job Lv.'+d.jobLevel,left,right};
}

// Saving a valid configuration is independent of damage completeness.
function summarySections(report,locale){
  const {draft:d,names,title,jobName}=report;
  const pair=(zh,en)=>locale==='en-US'?en:zh;
  const row=(label,value)=>({label:String(label),value:String(value??'—')});
  const named=id=>projectItemName(names,id);
  const slot=id=>translate(locale,'slot.'+id);
  return {title,header:'RO ITEM SEARCH APP  |  '+pair('角色配置','Character build'),
    subtitle:d.region+'  ·  '+jobName+'  ·  Base Lv.'+d.baseLevel+' / Job Lv.'+d.jobLevel,
    left:[
      {title:pair('角色配置','Character build'),rows:[row(pair('傷害結果','Damage result'),pair('未完成計算，不顯示傷害數值','Calculation incomplete; damage not shown'))]},
      {title:pair('基礎素質','Base stats'),rows:Object.entries(d.stats??{}).map(([k,v])=>row(k,v))},
    ],
    right:[
      {title:pair('裝備（設定值）','Equipment (configured values)'),rows:Object.entries(d.equipment??{}).filter(([,p])=>p.itemId).map(([id,p])=>row(slot(id),named(p.itemId)))},
    ]};
}

export function paintReport(canvas,report,locale,style='classic',portrait=null,theme=currentPngPalette(style)){
  paintReportLayout(canvas,report,reportSections(report,locale),locale,style,portrait,theme);
}
// Classic/compact insert a portrait after the header. The wide renderer
// integrates the portrait directly into its summary. Native preserves the original.
export function combineReportCover(reportCanvas,bitmap,canvas,style,theme=currentPngPalette(style)){
  if(!['classic','compact'].includes(style))throw Error('Unsupported cover composition layout');
  const width=reportCanvas.width,header=style==='compact'?216:108;
  const margin=style==='compact'?40:22,gap=style==='compact'?28:14;
  const availableHeight=Math.min(Math.round(width*.48),12000-reportCanvas.height-gap*2);
  if(availableHeight<1||!bitmap.width||!bitmap.height)throw Error('Project image content is too long');
  const scale=Math.min((width-margin*2)/bitmap.width,availableHeight/bitmap.height,1);
  const w=Math.max(1,Math.round(bitmap.width*scale)),h=Math.max(1,Math.round(bitmap.height*scale));
  const inserted=h+gap*2;
  canvas.width=width;canvas.height=reportCanvas.height+inserted;
  const ctx=canvas.getContext('2d',{alpha:false});
  ctx.fillStyle=theme.bg;ctx.fillRect(0,0,width,canvas.height);
  ctx.drawImage(reportCanvas,0,0,width,header,0,0,width,header);
  ctx.drawImage(bitmap,Math.round((width-w)/2),header+gap,w,h);
  ctx.drawImage(reportCanvas,0,header,width,reportCanvas.height-header,0,header+inserted,width,reportCanvas.height-header);
  return canvas;
}
export async function renderProjectImage(report,locale,style='classic',cover=null){
  let canvas=document.createElement('canvas');
  const theme=currentPngPalette(style);
  if(!cover)paintReport(canvas,report,locale,style,null,theme);
  if(cover){
    const {coverDataUrl}=await import('./project-cover.js');
    if(!coverDataUrl(cover))throw Error('Invalid custom PNG');
    const bitmap=await createImageBitmap(new Blob([Uint8Array.from(atob(cover),c=>c.charCodeAt(0))],{type:'image/png'}));
    try{
      if(style==='wide')paintReport(canvas,report,locale,style,bitmap,theme);
      else{paintReport(canvas,report,locale,style,null,theme);canvas=combineReportCover(canvas,bitmap,document.createElement('canvas'),style,theme);}
    }
    finally{bitmap.close?.();}
  }
  return encodeCanvasPng(canvas);
}
