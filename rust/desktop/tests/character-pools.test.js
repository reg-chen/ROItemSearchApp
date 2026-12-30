import test from 'node:test';
import assert from 'node:assert/strict';
import {poolPresentation,characterPoolsView} from '../ui/views/character-pools.js';
import {translate} from '../ui/presentation/strings.js';
import {STAT_CODES} from '../ui/state/workspace.js';
test('HP/SP bars display exact native values, including large integers, and clamp only the fill',()=>{
 assert.deepEqual(poolPresentation('25','100'),{text:'25 / 100',fill:25});
 assert.equal(poolPresentation('90071992547409930','180143985094819860').fill,50);
 assert.equal(poolPresentation('150','100').fill,100);
 assert.equal(poolPresentation('-2','100').fill,0);
 assert.equal(poolPresentation(null,'100').fill,null);
 assert.equal(poolPresentation(9007199254740992,'100').fill,null);
 const element=(tag,attrs={},children=[])=>({tag,attrs,children});const view=characterPoolsView({element});
 assert.deepEqual(view.children.map(row=>row.children[1].attrs['data-pool']),['HP','SP']);
 assert.ok(view.children.every(row=>row.children[1].attrs.role==='meter'));
});
test('all twelve attribute name hints are bilingual and skill-point values have a translated summary',()=>{
 for(const code of STAT_CODES)for(const locale of ['zh-TW','en-US'])assert.notEqual(translate(locale,'statHelp.'+code),'statHelp.'+code);
 assert.equal(translate('zh-TW','workspace.skillPointsRemaining',{remaining:0,total:225}),'技能點：0/225');
 assert.match(translate('en-US','workspace.skillPointsRemaining',{remaining:0,total:225}),/0\/225/);
});
