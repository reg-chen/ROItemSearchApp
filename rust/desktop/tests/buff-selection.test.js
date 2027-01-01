import test from 'node:test';
import assert from 'node:assert/strict';
import {applyBuffSelection,buffSelectionState,clearAllBuffSelections} from '../ui/state/buff-selection.js';

test('overlapping food presets share actual status IDs, respect exclusivity and represent partial selection',()=>{
 const rows=new Map([['scroll',{}],['perfume',{}],['limit',{}],['cake',{exclusiveGroups:['allfood']}],['ultimate',{exclusiveGroups:['allfood']}],['tyr',{}],['unrelated',{}]]);
 const basic=['scroll','perfume','limit'];
 const enhanced=[...basic,'cake','tyr'];
 let selected=applyBuffSelection(['ultimate','unrelated','perfume'],basic,true,rows);
 assert.equal(new Set(selected).size,selected.length);
 assert.deepEqual(buffSelectionState(selected,basic),{checked:true,partial:false});
 assert.deepEqual(buffSelectionState(selected,enhanced),{checked:false,partial:true});
 selected=applyBuffSelection(selected,enhanced,true,rows);
 assert.equal(selected.includes('ultimate'),false);assert.equal(selected.includes('unrelated'),true);
 assert.deepEqual(buffSelectionState(selected,basic),{checked:true,partial:false});
 assert.deepEqual(buffSelectionState(selected,enhanced),{checked:true,partial:false});
 assert.equal(new Set(selected).size,selected.length);
 selected=applyBuffSelection(selected,['perfume'],false,rows);
 assert.deepEqual(buffSelectionState(selected,basic),{checked:false,partial:true});
 assert.deepEqual(buffSelectionState(selected,enhanced),{checked:false,partial:true});
 assert.deepEqual(applyBuffSelection(selected,enhanced,false,rows),['unrelated']);
});

test('clear all unchecks hidden and legacy Buffs but preserves learned skills, level preferences and unrelated settings',()=>{
 const draft={selectedBuffs:['visible','hidden'],dynamicSkills:[123],selectedBuffLevels:{visible:3},skills:[{id:1,level:10}],equipment:{1:{itemId:'10'}},combatSettings:{movement:{cart:true,consumable_ids:[500]},target_conditions:['frost'],special:{wanzih:true},damage_multiplier_percent:99}};
 clearAllBuffSelections(draft);
 assert.deepEqual(draft,{selectedBuffs:[],dynamicSkills:[],selectedBuffLevels:{visible:3},skills:[{id:1,level:10}],equipment:{1:{itemId:'10'}},combatSettings:{special:{wanzih:true},damage_multiplier_percent:99}});
});
