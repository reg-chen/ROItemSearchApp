import test from 'node:test';
import assert from 'node:assert/strict';
import {newReplaySession,setReplayFile,updateReplayMetadata,queryReplay,setReplayRange,seekReplay,selectReplayTab,formatReplayTime,formatReplayValue,replayPageSize,emptyReplayAdapter} from '../ui/state/replay-tool.js';
test('replay controls cannot create fake backend and metadata validation rejects malformed files',()=>{
 const s=newReplaySession();assert.deepEqual(emptyReplayAdapter,{});
 assert.equal(seekReplay(s,100),false);assert.throws(()=>setReplayFile(s,{id:'x',startMs:100,endMs:0}));
 assert.equal(queryReplay(s).file,null);assert.equal(queryReplay(s).pageSize,replayPageSize);
});
test('replay range, playback and packet tabs use stable IDs and leave calculation to adapter',()=>{
 const s=newReplaySession();setReplayFile(s,{id:'f1',startMs:1000,endMs:9000});
 assert.equal(setReplayRange(s,0,9000),false);assert.equal(setReplayRange(s,8000,3000),false);
 assert.equal(setReplayRange(s,2000,8000),true);assert.equal(seekReplay(s,9000),true);
 assert.equal(queryReplay(s).cursorMs,8000);assert.equal(seekReplay(s,1),true);assert.equal(s.cursor,2000);
 assert.equal(selectReplayTab(s,'packets'),false);s.options.packets=true;
 assert.equal(selectReplayTab(s,'packets'),true);assert.equal(queryReplay(s).tab,'packets');
 s.options.vanish.push(1);const q=queryReplay(s);q.options.vanish.push(2);assert.deepEqual(s.options.vanish,[1]);
 setReplayFile(s,{id:'f2',startMs:10,endMs:20});assert.equal(s.cursor,null);assert.equal(s.start,null);
});
test('raw observed values are not guessed, rounded or converted to JS floating point',()=>{
 assert.equal(formatReplayValue('18446744073709551615'),'18446744073709551615');assert.equal(formatReplayValue(null),'—');
 assert.equal(formatReplayTime(3661234),'01:01:01.234');assert.equal(formatReplayTime(-1),'—');
});

import {validReplayMark} from '../ui/views/replay-chart.js';
test('chart accepts bounded backend geometry without interpreting damage values',()=>{
 assert.equal(validReplayMark({type:'rect',x:.1,y:.2,width:.4,height:.7}),true);
 assert.equal(validReplayMark({type:'rect',x:.8,y:0,width:.4,height:1}),false);
 assert.equal(validReplayMark({type:'line',points:[[0,0],[1,1]]}),true);
 assert.equal(validReplayMark({type:'line',points:[[0,0],[Infinity,1]]}),false);
 assert.equal(validReplayMark({type:'script'}),false);
});

test('refresh keeps the same replay filters and clips stale bounds, but resets on a new file',()=>{
 const s=newReplaySession();
 setReplayFile(s,{id:'f1',startMs:1000,endMs:9000,sources:[{id:'1'}],targets:[{id:'2'}]});
 s.source='1';s.target='2';setReplayRange(s,2000,8000);seekReplay(s,6000);
 updateReplayMetadata(s,{id:'f1',startMs:1000,endMs:5000,sources:[{id:'1'}],targets:[]});
 assert.equal(s.source,'1');assert.equal(s.target,null);assert.equal(s.end,null);assert.equal(s.cursor,5000);
 updateReplayMetadata(s,{id:'f2',startMs:0,endMs:100,sources:[],targets:[]});
 assert.equal(s.file,'f2');assert.equal(s.cursor,null);assert.equal(s.source,null);
});
