// Presentation-only report painter. All numbers originate from the native
// calculation projection; no DOM scraping, network, or second calculator.
import {translate} from './strings.js';
import {damageText,defenseText} from '../views/calculation.js';

const WIDTH=1320, MAX_HEIGHT=12000, MARGIN=28, GAP=16;
const decimal=value=>Number.isFinite(value)?value.toLocaleString(undefined,{maximumFractionDigits:4}):'—';
const integer=value=>String(value??'—').replace(/\B(?=(\d{3})+(?!\d))/g,',');
const range=(min,max)=>String(min)===String(max)?integer(max):integer(min)+' – '+integer(max);

export function reportSections(report,locale='zh-TW'){
  const {draft:d,view:v,names,title,jobName}=report;
  const damage=v.calculation?.damage;
  if(!v.complete||!damage)throw new Error('Damage calculation incomplete');
  const pair=(zh,en)=>locale==='en-US'?en:zh;
  const slot=id=>translate(locale,'slot.'+id);
  const named=id=>names[id]||'#'+id;
  const row=(label,value)=>({label:String(label),value:String(value??'—')});
  const t=damage.attack.target;
  const tr=key=>translate(locale,key);
  const displayRows=text=>text.split('\n').filter(line=>line.includes(':')&&!line.includes('====')).map(line=>{const i=line.indexOf(':');return row(line.slice(0,i).trim(),line.slice(i+1).trim());});
  const targetName=(kind,id)=>{const key={size:['small','medium','large'],element:['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'],race:['formless','undead','brute','plant','insect','fish','demon','demihuman','angel','dragon'],class:['normal','boss']}[kind][id];return key?tr('target.'+key):'#'+id;};
  const shield=damage.segments[0]?.input?.kind==='shield';
  const timing=v.castInfo.timing,aspd=v.castInfo.aspd;
  const left=[
    {title:shield?pair('護盾吸收','Shield absorption'):pair('技能傷害','Skill damage'),hero:shield?integer(damage.segments[0].skillResult):range(damage.totalMin,damage.totalMax),subtitle:(damage.skillName||damage.skillId)+'  Lv.'+damage.level,rows:shield?[]:damage.segments.flatMap((s,i)=>[
      row(pair('每段傷害','Damage per hit')+' '+(i+1),range(s.hitMin,s.hitMax)+' × '+s.hits),
      row(pair('各段總傷害','Segment total')+' '+(i+1),range(s.totalMin,s.totalMax)),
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
    {title:pair('裝備、卡片與附魔','Equipment, cards and enchants'),rows:Object.entries(d.equipment).filter(([,p])=>p.itemId||p.note).flatMap(([id,p])=>[
      ...(p.itemId?[row(slot(id),(p.refine?'+'+p.refine+' ':'')+(p.grade?['','D','C','B','A'][p.grade]+' ':'')+named(p.itemId))]:[]),
      ...p.cards.filter(Boolean).map(x=>row(pair('卡片','Card'),named(x))),
      ...p.enchants.filter(Boolean).map(x=>row(pair('附魔','Enchant'),named(x))),
      ...(p.note?[row(pair('自訂指令','Custom instructions'),p.note),...((v.effects?.notes??[]).find(n=>String(n.slot)===id)?.rows??[]).map(e=>row(locale==='en-US'?e.labelEn:e.label,locale==='en-US'?e.displayEn:e.display))]:[])
    ]).concat((d.slotEnchants??[]).map(a=>row(slot(a.slot)+' '+pair('附魔','Enchant'),named(a.itemId))),
      d.rune?[row(slot(100),named(d.rune.itemId)+' +'+d.rune.refine+' / '+pair('群組','Groups')+' '+d.rune.groups)]:[],
      d.pet?[row(slot(101),named(d.pet.itemId)+' / '+pair('親密度','Intimacy')+' '+d.pet.intimacy)]:[])},
    {title:pair('增益／料理及觸發','Buffs / consumables and triggers'),rows:[
      ...d.selectedBuffs.map(id=>row('Buff',[...v.buffOrder.priority,...v.buffOrder.regular].find(b=>b.id===id)?.label||id)),
      ...d.dynamicSkills.map(id=>row(pair('裝備技能','Granted skill'),v.skills.find(s=>String(s.id)===String(id))?.name||id)),
      ...d.attackSelections.map(s=>row(slot(s.slot),String(s.rule)))
    ]},
  ];
  const right=[
    {title:pair('敵方資訊','Target'),rows:[
      row(pair('目標','Target'),d.targetId?(report.targetName||'#'+d.targetId):pair('手動設定','Manual')),
      row(pair('種族','Race'),targetName('race',t.race)),row(pair('階級','Class'),targetName('class',t.class)),
      row(pair('體型','Size'),targetName('size',t.size)),row(pair('屬性／等級','Element / level'),targetName('element',t.element)+' / '+t.element_level),
      row(pair('前 DEF','Soft DEF'),t.defc),row(pair('後 DEF','Hard DEF'),t.def),row(pair('後 MDEF','Hard MDEF'),t.mdef),...['res','mres','luk'].map(k=>row(k.toUpperCase(),t[k]))
    ]},
    {title:pair('減傷','Defense'),rows:v.calculation.defense?displayRows(defenseText(v.calculation,tr,locale==='en-US')): [row(pair('不可用','Unavailable'),v.calculation.defenseError)]},
    {title:pair('攻擊數值及各乘區','Attack values and damage stages'),rows:displayRows(damageText(v.calculation,tr,locale==='en-US'))},
    {title:pair('總體效果','Evaluated effects'),rows:(v.effects?.total??[]).map(e=>row(locale==='en-US'?e.labelEn:e.label,locale==='en-US'?e.displayEn:e.display)).concat(v.effects?.truncated?[row('…',pair('效果顯示超過上限','Effect presentation truncated'))]:[])},
    ...(v.warnings?.length?[{title:pair('計算診斷','Calculation diagnostics'),rows:v.warnings.map(w=>row('•',w))}]:[])
  ];
  return {title,header:'RO ITEM SEARCH APP  |  '+pair('角色傷害報告','Character damage report'),subtitle:d.region+'  ·  '+jobName+'  ·  Base Lv.'+d.baseLevel+' / Job Lv.'+d.jobLevel,left,right};
}

const font=(size,bold=false)=>`${bold?'600':'400'} ${size}px "Microsoft JhengHei", "Noto Sans CJK TC", sans-serif`;
function wrap(ctx,text,width){
  const lines=[];let line='';
  for(const ch of String(text)){
    if(ch==='\n'||(line&&ctx.measureText(line+ch).width>width)){lines.push(line);line=ch==='\n'?'':ch;}
    else line+=ch;
    if(lines.length>12000/22)throw new Error('Project image content is too long');
  }
  lines.push(line);return lines;
}
export function paintReport(canvas,report,locale){
  const spec=reportSections(report,locale),ctx=canvas.getContext('2d',{alpha:false});
  const measure=(sections,w)=>sections.map(section=>{
    ctx.font=font(18);
    const rows=section.rows.map(row=>({label:wrap(ctx,row.label,w*.41-18),value:wrap(ctx,row.value,w*.59-20)}));
    const h=56+(section.hero?100:0)+rows.reduce((n,r)=>n+Math.max(r.label.length,r.value.length)*25+8,0)+12;
    return {...section,rows,h};
  });
  const w=(WIDTH-MARGIN*2-GAP)/2,left=measure(spec.left,w),right=measure(spec.right,w);
  const height=160+Math.max(...[left,right].map(col=>col.reduce((n,s)=>n+s.h+GAP,0)));
  if(height>MAX_HEIGHT)throw new Error('Project image content is too long');
  canvas.width=WIDTH;canvas.height=height;
  ctx.fillStyle='#050e20';ctx.fillRect(0,0,WIDTH,height);
  const text=(str,x,y,size,color,bold=false)=>{ctx.font=font(size,bold);ctx.fillStyle=color;ctx.fillText(str,x,y);};
  text(spec.header,MARGIN,38,23,'#d8efff',true);
  ctx.font=font(30,true);const titleLines=wrap(ctx,spec.title,WIDTH-2*MARGIN);
  if(titleLines.length>2)throw new Error('Project image title is too long');
  titleLines.forEach((line,i)=>text(line,MARGIN,75+i*32,30,'#f0f8ff',true));
  text(spec.subtitle,MARGIN,140,20,'#aacbe8');
  function column(sections,x){
    let y=154;
    for(const section of sections){
      ctx.fillStyle='#10223a';ctx.fillRect(x,y,w,section.h);
      text(section.title,x+18,y+31,20,'#d8efff',true);
      let cursor=y+55;
      if(section.hero){
        text(section.subtitle,x+18,cursor+20,19,'#b6d5ef');
        let size=42;ctx.font=font(size,true);
        while(size>18&&ctx.measureText(section.hero).width>w-36){ctx.font=font(--size,true);}
        text(section.hero,x+18,cursor+72,size,'#e6f6ff',true);cursor+=100;
      }
      for(const r of section.rows){
        const n=Math.max(r.label.length,r.value.length);
        r.label.forEach((line,i)=>text(line,x+18,cursor+19+i*25,18,'#a8c6df'));
        r.value.forEach((line,i)=>text(line,x+w*.41+12,cursor+19+i*25,18,'#edf6ff'));
        cursor+=n*25+8;
        ctx.fillStyle='#1b3653';ctx.fillRect(x+18,cursor-3,w-36,1);
      }
      y+=section.h+GAP;
    }
  }
  column(left,MARGIN);column(right,MARGIN+w+GAP);
}
export async function renderProjectImage(report,locale){
  const canvas=document.createElement('canvas');
  paintReport(canvas,report,locale);
  const blob=await new Promise(resolve=>canvas.toBlob(resolve,'image/png'));
  if(!blob||blob.size>16*1024*1024)throw new Error('Failed to render bounded PNG');
  return await new Promise((resolve,reject)=>{
    const reader=new FileReader();
    reader.onerror=()=>reject(new Error('Failed to encode project PNG'));
    reader.onload=()=>resolve(String(reader.result).split(',')[1]);
    reader.readAsDataURL(blob);
  });
}
