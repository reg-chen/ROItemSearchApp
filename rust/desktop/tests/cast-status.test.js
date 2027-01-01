import test from 'node:test';
import assert from 'node:assert/strict';
import {castTracks,castTrackOffsets,paintCastStatus} from '../ui/views/cast-status.js';
test('actual evaluated tracks preserve source times and only positive durations are rendered',()=>{
 const rows=castTracks({timing:{fixedMs:100,fixedBaseMs:500,variableMs:0,variableBaseMs:200,castTotalMs:100,globalPostMs:200,globalPostBaseMs:500,cooldownMs:0,cooldownBaseMs:100},aspd:{rounded:193,attacksPerSecond:5}});
 assert.deepEqual(rows.map(r=>[r.id,r.ms]),[['cast',100],['gcd',200],['aspd',200]]);
 assert.deepEqual(rows[0].parts,[100,500,0,200]);
 const offsets=castTrackOffsets(rows);
 assert.deepEqual(offsets.map(r=>r.cycle),[300,300,300]);
 assert.equal(offsets[1].start,1/3);assert.equal(offsets[2].start,1/3);
 assert.equal(offsets[0].end,1/3);assert.equal(offsets[1].end,1);
});
test('no selected skill still renders actual attack speed, missing data has no invented durations',()=>{
 assert.deepEqual(castTracks({}),[]);
 assert.deepEqual(castTracks({aspd:{rounded:190,attacksPerSecond:5}}).map(r=>r.ms),[200]);
 assert.deepEqual(castTracks({aspd:{rounded:190,attacksPerSecond:0}}),[]);
});

test('compact text mode keeps exact evaluated score, remaining stats, all current/base timing and ASPD',()=>{
 const element=(tag,attrs={},children=[])=>({
   tag,attrs,children,textContent:attrs.text??'',style:{},setAttribute(key,value){this.attrs[key]=value;},append(...nodes){this.children.push(...nodes);}
 });
 const root={dataset:{},setAttribute(){},replaceChildren(...children){this.children=children;}};
 const info={
  noCast:{totalDex:'184',intPart:'77',score:'261',target:'265',reached:false,neededDex:'4',neededInt:'8'},
  timing:{fixedMs:0,fixedBaseMs:1000,fixedFlatDeltaMs:-1000,fixedPercentDelta:-50,variableEquipmentPercentDelta:-100,globalPostPercentDelta:-83,variableMs:0,variableBaseMs:500,globalPostMs:85,globalPostBaseMs:500,cooldownMs:300,cooldownBaseMs:500,cooldownFlatDeltaMs:-200,castTotalMs:0},
  aspd:{rounded:195.182,attacksPerSecond:7.1428}
 };
 const words={'cast.noCastLabel':'素質無詠','cast.uninterruptible':'(不中斷)','cast.notReached':'⚠ 未達標','cast.gap':'還差：DEX +{dex} 或 INT +{int}','cast.equipmentVariable':'裝備變詠','cast.gcdModifier':'共延','cast.fixed':'固詠','cast.variable':'變詠','cast.gcd':'共通延遲','cast.cooldown':'技能冷卻','cast.hitsPerSecond':' 下/秒','cast.skillFrequencyLabel':'技能頻率','cast.skillFrequencyRate':'{rate} 次/秒'};
 const t=(key,params={})=>(words[key]??key).replace(/\{(\w+)\}/g,(_,name)=>params[name]);
 paintCastStatus(root,{data:{complete:true,castInfo:info}},'text',{element,t});
 const text=node=>node.textContent+node.children.map(text).join('');
 assert.deepEqual(root.children.map(x=>x.attrs.class),['cast-text-no-cast','cast-mode-stack']);
 assert.match(text(root.children[0]),/素質無詠⚠ 未達標184 \+ 77 = 261 \/ 265還差：DEX \+4 或 INT \+8/);
 assert.equal(root.children[1].children[0].tag,'dl');
 assert.equal(root.children[1].children[0].children[0].attrs.title,'固詠: -1s / -50%');
 assert.equal(root.children[1].children[0].children[1].attrs.title,'裝備變詠: -100%');
 assert.equal(root.children[1].children[0].children[2].attrs.title,'共延: -83%');
 assert.equal(root.children[1].children[0].children[3].attrs.title,'技能冷卻: -0.2s');
 assert.deepEqual(root.children[1].children[0].children.map(text),['固詠0s (1s)','變詠0s (0.5s)','共通延遲0.085s (0.5s)','技能冷卻0.3s (0.5s)','ASPD195.182 (7.14 下/秒)','技能頻率—']);
 // A capped cooldown must still expose its original modifier.
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,timing:{...info.timing,cooldownMs:0,cooldownBaseMs:500,cooldownFlatDeltaMs:-1000}}}},'text',{element,t});
 assert.equal(root.children[1].children[0].children[3].attrs.title,'技能冷卻: -1s');
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,timing:{...info.timing,cooldownFlatDeltaMs:0}}}},'text',{element,t});
 assert.equal(root.children[1].children[0].children[3].attrs.title,'技能冷卻: -0s');
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,timing:{...info.timing,cooldownFlatDeltaMs:null}}}},'text',{element,t});
 assert.equal(root.children[1].children[0].children[3].attrs.title,'技能冷卻: —');
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,uninterruptibleCast:true}}},'text',{element,t});
 assert.match(text(root.children[0]),/素質無詠 \(不中斷\)/);
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,uninterruptibleCast:true,timing:null,aspd:null}}},'bar',{element,t});
 assert.match(text(root.children[0]),/\(不中斷\)/);
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,uninterruptibleCast:false}}},'text',{element,t});
 assert.doesNotMatch(text(root.children[0]),/不中斷/);
 // Both modes share the same summary. The bars don't repeat their actual times.
 paintCastStatus(root,{data:{complete:true,castInfo:info}},'bar',{element,t});
 assert.equal(root.children[0].attrs.class,'cast-text-no-cast');
 const tracks=root.children[1].children[1];
 assert.deepEqual(tracks.children.map(x=>x.attrs['data-cast-track']),['gcd','cooldown','aspd']);
 assert.equal(text(tracks.children[0]),'共通延遲0.085s(0.5s)');
 assert.equal(text(tracks.children[1]),'技能冷卻0.3s(0.5s)');
 assert.match(text(tracks.children[2]),/195.1827.14 下\/秒 · 0.14s/);
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,timing:{...info.timing,cooldownBaseMs:300}}}},'bar',{element,t});
 assert.equal(text(root.children[1].children[1].children[1]),'技能冷卻0.3s');
 Object.assign(words,{'cast.skillFrequency':'技能 {rate} 次/秒','cast.aspdEarly':'低轉技能／攻速藥水','cast.aspdGeneral':'一般裝備／技能','cast.aspdEffective':'生效 ASPD'});
 const enriched={...info,timing:{...info.timing,frequency:{castsPerSecond:3.3333333333,intervalMs:300}},aspd:{...info.aspd,cappedInt:'193',earlyRatePercent:20,earlyFlat:2,generalRatePercent:35,generalFlat:5}};
 paintCastStatus(root,{data:{complete:true,castInfo:enriched}},'text',{element,t});
 assert.deepEqual(root.children[1].children[0].children.slice(4).map(text),['ASPD195.182 (7.14 下/秒)','技能頻率3.33 次/秒']);
 assert.ok(root.children[1].children[0].children.every(cell=>cell.attrs.class==='cast-text-timing-cell'));
 assert.equal(root.children[1].children[0].children[4].attrs.title,'低轉技能／攻速藥水: +20% / +2 ASPD\n一般裝備／技能: +35% / +5 ASPD\n生效 ASPD: 193');
 const sameStack=root.children[1],sameText=sameStack.children[0],sameBar=sameStack.children[1];
 assert.equal(sameText.inert,false);assert.equal(sameBar.inert,true);
 paintCastStatus(root,{data:{complete:true,castInfo:enriched}},'bar',{element,t});
 assert.equal(root.children[1],sameStack);
 assert.equal(sameStack.children[0],sameText);assert.equal(sameStack.children[1],sameBar);
 assert.equal(sameText.attrs['aria-hidden'],'true');assert.equal(sameBar.attrs['aria-hidden'],'false');
 assert.equal(sameText.inert,true);assert.equal(sameBar.inert,false);
 const aspdBar=root.children[1].children[1].children[2];
 assert.match(text(aspdBar),/195.1827.14 下\/秒技能 3.33 次\/秒/);
 assert.doesNotMatch(text(aspdBar),/0.14s/);

});
