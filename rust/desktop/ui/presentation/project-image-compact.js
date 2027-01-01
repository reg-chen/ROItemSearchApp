import {buffLevelLabel} from '../state/buff-selection.js';
import {translate} from './strings.js';

// Compact build-card presentation: graphite surfaces, gold focal accents,
// independent food and buff chips, and an equipment-first three-column grid.
// It only formats values in the native report; it never estimates damage/DPS.
const C={bg:'#14171d',card:'#1b1f28',edge:'#2d323d',chip:'#282f39',text:'#e5e8ee',muted:'#9da8b8',gold:'#f6bd41',green:'#80c99b',blue:'#83c7f0',purple:'#c0a1f2',line:'#303640'};
const num=v=>v===null||v===undefined?'—':typeof v==='number'?v.toLocaleString('en-US',{maximumFractionDigits:2}):String(v);
const signed=v=>{try{const n=BigInt(v);return(n>=0n?'+':'')+n.toString();}catch{return '—';}};
const row=(label,value)=>({label,value:num(value)});
const nonzero=v=>!/^[-+]?0(?:\.0+)?%?$/.test(String(v).trim());
const EL=['neutral','water','earth','fire','wind','poison','holy','dark','ghost','undead'];

export function paintCompactReport(canvas,report,spec,locale,groups,{font,words,valueLines,gradient,round}){
 const en=locale==='en-US',L=(z,e)=>en?e:z,t=k=>translate(locale,k);
 const ctx=canvas.getContext('2d',{alpha:false}),width=1080,scale=2,m=20,g=14,W=width-2*m;
 const placements=[];const text=(v,x,y,w,size=16,bold=false,color=C.text,right=false)=>{
  v=String(v??'—');ctx.font=font(size,bold);while(size>10&&ctx.measureText(v).width>w)ctx.font=font(--size,bold);
  ctx.textAlign=right?'right':'left';ctx.fillStyle=color;ctx.fillText(v,right?x+w:x,y+size,w);ctx.textAlign='left';
 };
 const line=(x,y,w)=>{ctx.fillStyle=C.line;ctx.fillRect(x,y,w,1);};
 const card=(x,y,w,h,title)=>{
  round(ctx,x,y,w,h,11,C.card,C.edge);
  ctx.fillStyle=C.gold;ctx.fillRect(x+15,y+14,4,18);
  text(title,x+26,y+11,w-38,18,true);
 };
 const slot=key=>t('slot.'+key);
 const labelFor=b=>buffLevelLabel((en?b?.labelEn:b?.label)||b?.label||b?.id||'—',b);
 function sectionRows(title,rows,w){
  const inner=w-28,split=inner*.53;ctx.font=font(15);
  const measured=rows.map(r=>{
   if(r.heading)return{...r,height:26};
   const left=words(ctx,r.label,split-5),right=valueLines(ctx,r.value,inner-split-5);
   return{...r,left,right,height:Math.max(left.length,right.length)*19+5};
  });
  return{h:48+measured.reduce((s,r)=>s+r.height,0),draw(x,y,h){
   card(x,y,w,h,title);let yy=y+45;
   for(const r of measured){
    if(r.heading){line(x+14,yy,w-28);text(r.heading,x+15,yy+3,w-30,15,true,C.gold);yy+=r.height;continue;}
    r.left.forEach((v,i)=>text(v,x+14,yy+i*19,split-4,15,false,C.muted));
    r.right.forEach((v,i)=>text(v,x+14+split,yy+i*19,inner-split-3,15,true,C.text,true));
    yy+=r.height;
   }
  }};
 }
 function statsCard(w){
  const rows=report.view.rows??[],keys=[['STR','AGI','VIT','INT','DEX','LUK'],['POW','STA','WIS','SPL','CON','CRT']];
  return{h:188,draw(x,y,h){
   card(x,y,w,h,L('素質','Stats'));
   const cw=(w-30)/2;
   for(let col=0;col<2;col++)keys[col].forEach((k,i)=>{
    const r=rows.find(a=>a.stat===k);let delta='—';try{delta=signed(BigInt(r.total)-BigInt(r.base));}catch{}
    const xx=x+15+col*cw,yy=y+45+i*21;
    text(k,xx,yy,cw*.33,15,true,col?C.purple:C.blue);
    text(r?.base??'—',xx+cw*.34,yy,cw*.29,15,false,C.text,true);
    text(delta,xx+cw*.64,yy,cw*.32,15,false,C.green,true);
   });
  }};
 }
 function chipsCard(title,labels,w,highlight){
  const list=labels.length?labels:['—'];ctx.font=font(14);
  let xx=0,yy=0;const chips=[];
  for(const label of list){
   const tw=Math.min(w-30,Math.ceil(ctx.measureText(label).width)+18);
   if(xx&&xx+tw>w-30){xx=0;yy+=28;}
   chips.push({label,x:xx,y:yy,w:tw});xx+=tw+6;
  }
  return{h:Math.max(90,yy+80),draw(x,y,h){
   card(x,y,w,h,title);
   for(const c of chips){round(ctx,x+14+c.x,y+45+c.y,c.w,23,11,C.chip);text(c.label,x+22+c.x,y+49+c.y,c.w-15,13,false,highlight?C.green:C.muted);}
  }};
 }
 function equipmentCard(equipment,w){
  const badge=82,available=w-28-badge-10;ctx.font=font(15);
  const equipRows=equipment.rows.map(r=>{
   const [first,...rest]=String(r.compactValue??r.value).split('\n');const title=words(ctx,first,available);
   // Attachments and resolved notes are kept as separate display lines.
   const desc=rest.flatMap(line=>line.split(' / ')).flatMap(line=>words(ctx,'◆ '+line,available));
   return{label:r.label,title,desc,h:Math.max(24,title.length*20+desc.length*19)+12};
  });
  const sets=(report.view.effects?.sets??[]).map(s=>{
   const source=s.rows?.flatMap(r=>r.sources??[]).find(x=>x.id==='item:'+s.id);
   const name=(en?source?.labelEn:source?.label)||L('套裝 #','Set #')+s.id;
   return words(ctx,'✓ '+name.replace(/^(?:套裝：|Set:\s*)/,''),available);
  });
  const setHeight=sets.length?sets.reduce((n,r)=>n+r.length*19+2,0)+10:0;
  return{h:46+equipRows.reduce((n,r)=>n+r.h,0)+setHeight+12,draw(x,y,h){
   card(x,y,w,h,L('裝備','Equipment'));let yy=y+43;
   for(const r of equipRows){
    round(ctx,x+14,yy+1,badge,22,5,C.chip);text(r.label,x+18,yy+4,badge-8,13,false,C.muted);
    const xx=x+14+badge+10;
    r.title.forEach((s,i)=>text(s,xx,yy+i*20,available,15,true));
    r.desc.forEach((s,i)=>text(s,xx,yy+r.title.length*20+i*19,available,14,false,C.blue));
    yy+=r.h;line(x+14,yy-5,w-28);
   }
   if(sets.length){
    round(ctx,x+14,yy,badge,22,5,C.chip);text(L('套裝','Sets'),x+18,yy+3,badge-8,13,false,C.muted);
    let p=yy;for(const r of sets){r.forEach((s,i)=>text(s,x+14+badge+10,p+i*19,available,14,false,C.green));p+=r.length*19+2;}
   }
  }};
 }
 const add=(section,x,y,w,h=section.h)=>{placements.push({section,x,y,w,h});return y+h+g;};
 const stack=(sections,x,y,w)=>sections.reduce((p,s)=>add(s,x,p,w),y);
 const v=report.view,cal=v.calculation??{},damage=cal.damage,ci=v.castInfo??{},timing=ci.timing,aspd=ci.aspd;
 const pair=val=>val===null||val===undefined?'—':num(val);
 const seconds=ms=>Number.isFinite(ms)?num(ms/1000)+' s':'—';
 const percent=p=>Number.isFinite(p)?num(p)+'%':'—';
 const taken=f=>Number.isFinite(f)?percent(f*100):'—';
 let end;
 if(v.complete&&damage){
  const [hero,,,equip,buffs]=spec.left,[,,attack]=spec.right;
  const byId=new Map([...(v.buffOrder?.priority??[]),...(v.buffOrder?.regular??[])].map(b=>[b.id,b]));
  const chosen=(report.draft.selectedBuffs??[]).map(id=>byId.get(id)??{id});
  const food=chosen.filter(b=>b.category==='food').map(labelFor);
  const buff=chosen.filter(b=>b.category!=='food').map(labelFor);
  for(const id of report.draft.dynamicSkills??[]){const s=(v.skills??[]).find(s=>String(s.id)===String(id));if(s?.name&&!buff.includes(s.name))buff.push(s.name);}
  for(const r of buffs.rows.filter(r=>r.label!=='Buff'))if(!buff.includes(r.value))buff.push(r.value);
  const heroCard={h:117,draw(x,y,h){
   round(ctx,x,y,W,h,12,gradient(ctx,x,y,W,h,['#332a18','#1b2028']), '#71602f');
   text(hero.heroLabel??L('總傷害','Total damage'),x+17,y+12,W*.62,15,false,C.muted);
   text(hero.hero,x+17,y+35,W*.62,46,true,C.gold);
   const hit=hero.rows[0]?.value??'—',hits=hero.rows[1]?.value??'—';
   if(hero.rows.length)text(L('單次傷害','Damage per hit')+' '+hit+' × '+hits,x+18,y+90,W*.63,15,false,C.muted);
   const bw=(W*.34-12)/2,bx=x+W*.66;
   const metrics=[[L('ASPD','ASPD'),pair(aspd?.rounded)],damage.dps!=null?['DPS',pair(damage.dps)]:[L('冷卻','Cooldown'),seconds(timing?.cooldownMs)]];
   metrics.forEach(([label,value],i)=>{round(ctx,bx+i*(bw+7),y+22,bw,73,9,C.chip);text(label,bx+10+i*(bw+7),y+32,bw-20,14,false,C.muted);text(value,bx+10+i*(bw+7),y+53,bw-20,23,true,C.text);});
  }};
  let y=add(heroCard,m,110,W);
  const topW=[W*.30,W*.34,W-W*.64-2*g];
  const boxes=[statsCard(topW[0]),chipsCard('BUFF',buff,topW[1],true),chipsCard(L('消耗品','Consumables'),food,topW[2],false)];
  const topH=Math.max(...boxes.map(b=>b.h));let tx=m;
  for(let i=0;i<3;i++){add(boxes[i],tx,y,topW[i],topH);tx+=topW[i]+g;} y+=topH+g;
  const widths=[Math.floor((W-2*g)*.45),Math.floor((W-2*g)*.285)];widths.push(W-2*g-widths[0]-widths[1]);
  const x1=m+widths[0]+g,x2=x1+widths[1]+g;
  const panelRows=[...attack.rows];
  for(const gr of groups){
   const data=gr.rows.slice(1).filter(r=>r.active||r.cells.some(nonzero));
   if(!data.length)continue;panelRows.push({heading:gr.title});
   for(const r of data)panelRows.push({label:r.label,value:r.cells.join(' / ')});
  }
  const castRows=[
   row(L('裝備變詠','Equipment VCT'),percent(timing?.variableEquipmentPercentDelta)),
   row(L('固詠減少','Fixed cast reduction'),seconds(timing?.fixedFlatDeltaMs)+' / '+percent(timing?.fixedPercentDelta)),
   row(L('技能共延','Global delay'),percent(timing?.globalPostPercentDelta)),
   row(L('總詠唱','Total cast'),seconds(timing?.castTotalMs)),
   row(L('技能冷卻','Cooldown'),seconds(timing?.cooldownMs)),row('ASPD',aspd?.rounded),
   row(L('每秒攻擊','Attacks/s'),aspd?.attacksPerSecond),row(L('無詠分數','No-cast score'),ci.noCast?ci.noCast.score+' / '+ci.noCast.target:'—')
  ];
  const pool=cal.pools??{},surv=cal.survival??{},def=cal.defense??{};
  const survivalRows=[row(L('最大 HP','Max HP'),pool.hpMax),row('HP%',percent(surv.hpPercent)),row(L('最大 SP','Max SP'),pool.spMax),row('SP%',percent(surv.spPercent)),
   row('DEF',pair(def.front_def)+' + '+pair(def.after_def)),row('MDEF',pair(def.front_mdef)+' + '+pair(def.body_mdef)),row('RES',def.total_res),row('MRES',def.total_mres),
   row(L('近戰承傷','Melee damage taken'),taken(def.full_melee_multiplier)),row(L('遠距承傷','Ranged damage taken'),taken(def.full_range_multiplier)),row(L('魔法承傷','Magic damage taken'),taken(def.full_magic_multiplier)),
   row('FLEE',surv.flee),row(L('完全迴避','Perfect dodge'),surv.perfectDodge),row(L('HP 恢復／秒','HP recovery/s'),surv.hpPerSecond),row(L('SP 恢復／秒','SP recovery/s'),surv.spPerSecond),row(L('HP 藥水恢復','HP potion recovery'),percent(surv.hpPotionPercent)),row(L('SP 藥水恢復','SP potion recovery'),percent(surv.spPotionPercent)),row(L('SP 消耗','SP consumption'),percent(surv.spConsumptionPercent))];
  if(ci.movement?.speedPercent!=null)survivalRows.push(row(L('移動速度','Movement speed'),percent(ci.movement.speedPercent)));
  end=Math.max(add(equipmentCard(equip,widths[0]),m,y,widths[0]),add(sectionRows(L('面板','Combat panel'),panelRows,widths[1]),x1,y,widths[1]),stack([sectionRows(L('詠唱與延遲','Casting & delays'),castRows,widths[2]),sectionRows(L('生存','Survival'),survivalRows,widths[2])],x2,y,widths[2]));
  // Native diagnostics live in Log; do not append internal codes to a visual build card.
 }else{
  const w=(W-g)/2;end=Math.max(stack(spec.left.map(s=>sectionRows(s.title,s.rows,w)),m,104,w),stack(spec.right.map(s=>sectionRows(s.title,s.rows,w)),m+w+g,104,w));
 }
 const height=Math.ceil(end+26);if(height*scale>12000)throw Error('Project image content is too long');
 canvas.width=width*scale;canvas.height=height*scale;ctx.scale(scale,scale);
 ctx.fillStyle=C.bg;ctx.fillRect(0,0,width,height);
 text(report.jobName??spec.title,22,15,W*.43,29,true);
 text('Base Lv '+report.draft.baseLevel+' / Job Lv '+report.draft.jobLevel,22+W*.43,23,W*.28,17,false,C.muted);
 text(report.draft.region??'',width-148,16,124,19,true,C.gold,true);
 text(spec.title,22+W*.57,51,W*.43,16,true,C.muted,true);
 if(damage){
  const element=damage.segments?.[0]?.input?.attack_element;
  const label=EL[element]?t('target.'+EL[element]):'—';
  text((damage.skillName??damage.skillId)+' Lv.'+damage.level+'  ·  '+L('攻擊屬性','Attack element')+'：'+label,22,52,W*.56,17,false,C.blue);
  const r=spec.right[0]?.rows??[];
  const softMdef=damage.segments?.[0]?.steps?.find(s=>s.stage==='mdef_flat')?.max?.bonus;
  const target=[r[0]?.value,...r.slice(1,5).map(x=>x.value),'DEF '+(r[6]?.value??'—')+' + '+(r[5]?.value??'—'),'MDEF '+(r[7]?.value??'—')+' + '+num(softMdef)];
  text(target.filter(Boolean).join('  |  '),22,80,W,14,false,C.muted);
 }
 for(const p of placements)p.section.draw(p.x,p.y,p.h);
 text(L('ROItemSearchApp · PNG 內含 V3 配置，可讀取專案檔 · 配裝圖概念參考蘭格 ROCalculator','ROItemSearchApp · V3 project embedded · Build image concept: Landgris ROCalculator'),22,height-23,W,11,false,C.muted);
}
