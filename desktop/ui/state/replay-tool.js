// Presentation-only session. All file decoding, source inference, damage aggregation
// and timeline projections belong to the replay application adapter.
export const replayTabs=Object.freeze(['statistics','history','drops','death','packets']);
export const replayCharts=Object.freeze(['total','line','stacked','stairs']);
export const emptyReplayAdapter=Object.freeze({});
export const replayPageSize=100;

export function newReplaySession(){
  return {file:null, metadata:null, tab:'statistics', chart:'total', source:null,target:null,
    start:null,end:null,cursor:null,rate:1,refresh:0,latest:false,page:0,selectedPacket:null,
    options:{abilities:false,zeroDamage:false,status:false,stateChange:false,packets:false,
      groundDirection:'both',groundWindowMs:20,sharedWindowMs:100,vanish:[]}};
}
export function setReplayFile(s,meta){
  if(!meta||typeof meta.id!=='string'||!Number.isSafeInteger(meta.startMs)||!Number.isSafeInteger(meta.endMs)||meta.startMs>meta.endMs)throw new TypeError('Invalid replay metadata');
  s.file=meta.id;s.metadata=meta;s.start=null;s.end=null;s.cursor=null;
  s.page=0;s.source=null;s.target=null;s.selectedPacket=null;
}
export function queryReplay(s){
  return {file:s.file,tab:s.tab,chart:s.chart,source:s.source,target:s.target,
    startMs:s.start,endMs:s.end,cursorMs:s.cursor,page:s.page,pageSize:replayPageSize,
    options:{...s.options,vanish:[...s.options.vanish]}};
}
export function setReplayRange(s,start,end){
  if(!s.metadata)return false;
  const {startMs,endMs}=s.metadata;
  if(start!==null&&(!Number.isSafeInteger(start)||start<startMs||start>endMs))return false;
  if(end!==null&&(!Number.isSafeInteger(end)||end<startMs||end>endMs))return false;
  if(start!==null&&end!==null&&start>end)return false;
  s.start=start;s.end=end;s.cursor=null;s.page=0;return true;
}
export function seekReplay(s,value){
  if(!s.metadata||!Number.isFinite(value))return false;
  const start=s.start??s.metadata.startMs,end=s.end??s.metadata.endMs;
  s.cursor=Math.max(start,Math.min(end,Math.round(value)));s.page=0;return true;
}
export function selectReplayTab(s,tab){
  if(!replayTabs.includes(tab)||tab==='packets'&&!s.options.packets)return false;
  s.tab=tab;s.page=0;s.selectedPacket=null;return true;
}
export function formatReplayTime(ms){
  if(!Number.isSafeInteger(ms)||ms<0)return '—';
  const p=(v,n=2)=>String(v).padStart(n,'0');
  const seconds=Math.floor(ms/1000);
  return [p(Math.floor(seconds/3600)),p(Math.floor(seconds/60)%60),p(seconds%60)].join(':')+'.'+p(ms%1000,3);
}
export function formatReplayValue(value){
  // u64/i64 damage/ID values are transported as strings by the adapter.
  if(value==null)return '—';
  if(typeof value==='string'||typeof value==='number'||typeof value==='boolean')return String(value);
  return '—';
}
