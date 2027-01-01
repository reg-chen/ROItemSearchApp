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
   tag,attrs,children,textContent:attrs.text??'',append(...nodes){this.children.push(...nodes);}
 });
 const root={dataset:{},setAttribute(){},replaceChildren(...children){this.children=children;}};
 const info={
  noCast:{totalDex:'184',intPart:'77',score:'261',target:'265',reached:false,neededDex:'4',neededInt:'8'},
  timing:{fixedMs:0,fixedBaseMs:1000,fixedFlatDeltaMs:-1000,fixedPercentDelta:-50,variableEquipmentPercentDelta:-100,globalPostPercentDelta:-83,variableMs:0,variableBaseMs:500,globalPostMs:85,globalPostBaseMs:500,cooldownMs:300,cooldownBaseMs:300,castTotalMs:0},
  aspd:{rounded:195.182,attacksPerSecond:7.1428}
 };
 const words={'cast.noCastLabel':'素質無詠','cast.notReached':'⚠ 未達標','cast.gap':'還差：DEX +{dex} 或 INT +{int}','cast.equipmentVariable':'裝備變詠','cast.fixedFlat':'固詠秒數','cast.fixedPercent':'固詠百分比','cast.globalPostPercent':'共延百分比','cast.fixed':'固詠','cast.variable':'變詠','cast.gcd':'共通延遲','cast.cooldown':'技能冷卻','cast.hitsPerSecond':' 下/秒'};
 const t=(key,params={})=>(words[key]??key).replace(/\{(\w+)\}/g,(_,name)=>params[name]);
 paintCastStatus(root,{data:{complete:true,castInfo:info}},'text',{element,t});
 const text=node=>node.textContent+node.children.map(text).join('');
 assert.deepEqual(root.children.map(x=>x.attrs.class),['cast-text-no-cast','cast-text-timing','cast-text-aspd']);
 assert.match(text(root.children[0]),/素質無詠⚠ 未達標184 \+ 77 = 261 \/ 265還差：DEX \+4 或 INT \+8/);
 assert.equal(root.children[1].tag,'dl');
 assert.equal(root.children[1].children[0].attrs.title,'固詠秒數: -1s\n固詠百分比: -50%');
 assert.equal(root.children[1].children[1].attrs.title,'裝備變詠: -100%');
 assert.equal(root.children[1].children[2].attrs.title,'共延百分比: -83%');
 assert.deepEqual(root.children[1].children.map(text),['固詠0s (1s)','變詠0s (0.5s)','共通延遲0.085s (0.5s)','技能冷卻0.3s (0.3s)']);
 assert.equal(text(root.children[2]),'ASPD195.1827.14 下/秒');
 // Original bar rendering still uses the unmodified no-cast paragraphs and tracks.
 paintCastStatus(root,{data:{complete:true,castInfo:{...info,timing:null,aspd:null}}},'bar',{element,t});
 assert.equal(root.children[0].attrs.class,'cast-no-cast');
 assert.equal(root.children[1].attrs.class,'cast-no-cast-detail');
});
