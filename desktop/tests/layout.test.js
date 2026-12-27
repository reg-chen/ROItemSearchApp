import test from 'node:test';
import assert from 'node:assert/strict';
import {defaultLayout,restoreLayout,moveTab,tabColumn,resizeDivider,COLUMN_IDS,DEFAULT_TABS,MIN_WIDTHS} from '../ui/state/layout.js';
const flat=layout=>COLUMN_IDS.flatMap(c=>layout.tabs[c]);
const allIds=Object.values(DEFAULT_TABS).flat().sort();
test('reorder within a pane, including adjacent and append targets',()=>{
  const layout=defaultLayout();
  assert.ok(moveTab(layout,'character','left','buff'));
  assert.deepEqual(layout.tabs.left,['equipment','character','buff']);
  assert.ok(moveTab(layout,'character','left',null));
  assert.deepEqual(layout.tabs.left,['equipment','buff','character']);
  assert.ok(moveTab(layout,'character','left','character'));
  assert.deepEqual(flat(layout).sort(),allIds);
});
test('cross-pane active tab, empty pane and restore without losing IDs',()=>{
  const layout=defaultLayout();
  for(const id of [...layout.tabs.left]) assert.ok(moveTab(layout,id,'right'));
  assert.deepEqual(layout.tabs.left,[]);
  assert.equal(layout.active.left,null);
  assert.ok(moveTab(layout,'search','left'));
  assert.equal(tabColumn(layout,'search'),'left');
  assert.equal(layout.active.center,'function');
  assert.equal(layout.active.left,'search');
  assert.deepEqual(flat(layout).sort(),allIds);
  assert.deepEqual(restoreLayout(JSON.parse(JSON.stringify({version:1,...layout}))),layout);
});
test('malformed or stale persisted layouts fall back without duplicated/lost tabs',()=>{
  const layout=defaultLayout();
  layout.tabs.left.push('search');
  assert.deepEqual(restoreLayout({version:1,...layout}),defaultLayout());
  assert.deepEqual(restoreLayout({version:2,...defaultLayout()}),defaultLayout());
  const valid=defaultLayout();valid.active.left='damage';valid.widths=[0,10,90];
  assert.deepEqual(restoreLayout({version:1,...valid}),defaultLayout());
  assert.equal(moveTab(valid,'unknown','left'),false);
  assert.equal(moveTab(valid,'search','missing'),false);
  assert.equal(moveTab(valid,'search','right','character'),false);
});
test('divider adjusts only adjacent pair, clamps both sides and preserves total',()=>{
  const original=[300,400,300];
  for(const i of [0,1])for(const d of [-99999,-16,16,99999]){
    const adjusted=resizeDivider(original,i,d);
    const px=adjusted.map(n=>10*n);
    assert.ok(Math.abs(px.reduce((a,b)=>a+b,0)-1000)<1e-9);
    assert.ok(px.every((p,j)=>p>=MIN_WIDTHS[j]-1e-9));
    assert.ok(Math.abs(px[i===0?2:0]-300)<1e-9);
  }
  assert.equal(resizeDivider([100,100,100],0,20),null);
});
