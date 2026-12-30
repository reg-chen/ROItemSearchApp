import test from 'node:test';
import assert from 'node:assert/strict';
import {pendingProjection,visualProjection,statNextCostText,statBonusHeaderKey} from '../ui/state/projection-view.js';
test('pending edits preserve last genuine display without making it an active calculation',()=>{
 const project={id:1},draft={baseLevel:264},result={complete:true,calculation:{damage:{totalMax:'35'}}};
 let entry={key:'a',project,draft,data:result,error:''};
 const next=pendingProjection(entry,'b',project,{baseLevel:265});
 assert.equal(next.data,null);
 assert.equal(visualProjection(next,'b').data,result);
 assert.equal(visualProjection(next,'b').pending,true);
 const third=pendingProjection(next,'c',project,{baseLevel:266});
 assert.equal(visualProjection(third,'c').data,result);
 assert.equal(visualProjection(third,'c').draft,draft);
 third.data={complete:true,calculation:{damage:{totalMax:'36'}}};
 assert.equal(visualProjection(third,'c').pending,false);
 assert.equal(visualProjection(third,'c').data.calculation.damage.totalMax,'36');
 const failed=pendingProjection(third,'d',project,{baseLevel:267});
 failed.error='rejected';
 assert.equal(visualProjection(failed,'d').data,null);
 assert.equal(visualProjection(failed,'d').pending,false);
});

test('ordinary marginal cost follows the base snapshot and does not show stale or trait costs',()=>{
 const row={stat:'STR',base:'80',nextCost:'9'};
 assert.equal(statNextCostText(row,80),'9');
 assert.equal(statNextCostText(row,81),'—');
 assert.equal(statNextCostText({base:'81',nextCost:'10'},81),'10');
 assert.equal(statNextCostText({base:'0',nextCost:'0'},0),'0');
 assert.equal(statNextCostText({base:'10',nextCost:null},10),'—');
 assert.equal(statBonusHeaderKey(true),'workspace.statBonusShort');
 assert.equal(statBonusHeaderKey(false),'workspace.statJobShort');
});
