import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {translate} from '../ui/presentation/strings.js';
import {skillTreeScopeMatches,skillPointBalance,stageName,skillIconUrl} from '../ui/presentation/skill-tree.js';
test('all actual skill-tree lineage groups are localized without changing stable codes',async()=>{
 const profile=JSON.parse(await readFile(new URL('../../data/json/skill_tree_profile.json',import.meta.url),'utf8'));
 for(const job of Object.values(profile.jobs))for(const group of job.groups)for(const code of group){
  assert.notEqual(translate('zh-TW','skillJob.'+code),'skillJob.'+code);
  assert.notEqual(translate('en-US','skillJob.'+code),'skillJob.'+code);
 }
 assert.equal(stageName(['Supernovice2'],key=>translate('zh-TW',key),1),'超級初學者（等級擴充）');
 assert.deepEqual(skillPointBalance({maximum:49,skill_cost:51,used:49}),{raw:'-2',funded:'+0'});
 assert.equal(skillIconUrl('123'),'./assets/skills/placeholder.svg');
 assert.equal(skillIconUrl('../../outside'),'./assets/skills/placeholder.svg');
});
test('skill-tree edits are scoped to exact originating project/session and levels',()=>{
 const draft={jobId:4307,skills:[{id:'1',level:2}]};
 const p={id:1,nativeId:'p1',draft},scope={projectId:1,nativeId:'p1',jobId:4307,levels:[{id:'1',level:2}]};
 assert.ok(skillTreeScopeMatches(p,scope));
 assert.ok(!skillTreeScopeMatches({...p,id:2},scope));
 assert.ok(!skillTreeScopeMatches({...p,nativeId:'p2'},scope));
 assert.ok(!skillTreeScopeMatches({...p,draft:{...draft,jobId:4252}},scope));
 assert.ok(!skillTreeScopeMatches({...p,draft:{...draft,skills:[{id:'1',level:3}]}},scope));
});

test('local skill icons accept only bounded PNG bytes and scoped stable IDs',async()=>{
 const {skillIconDataUrl,skillIconIds}=await import('../ui/presentation/skill-tree.js');
 const bytes=[137,80,78,71,13,10,26,10,...Array(37).fill(0)];
 assert.match(skillIconDataUrl(bytes),/^data:image\/png;base64,/);
 assert.equal(skillIconDataUrl('https://example.net/icon.png'),null);
 assert.equal(skillIconDataUrl([137,80]),null);
 assert.equal(skillIconDataUrl([...bytes,300]),null);
 assert.equal(skillIconDataUrl([...bytes,...Array(65536).fill(0)]),null);
 assert.deepEqual(skillIconIds({tree:{nodes:[{id:'123'},{id:'123'},{id:'0'},{id:'../123'},{id:'4294967296'}]},scope:{levels:[{id:'456'},{id:'789'}]},names:{456:'resolved'}}),[123,456]);
});
