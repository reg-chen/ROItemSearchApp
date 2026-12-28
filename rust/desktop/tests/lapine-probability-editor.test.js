import test from 'node:test';
import assert from 'node:assert/strict';
import {createProbabilityDraft,rowsInGroup,addProbabilityGroup,renameProbabilityGroup,removeProbabilityGroup,addProbabilityRow,duplicateProbabilityRows,removeProbabilityRows,clearProbabilityGroup,parseProbabilityChoices,prepareProbabilityProfile} from '../ui/state/lapine-probability-editor.js';
import {lapineProbabilityZhTW,lapineProbabilityEnUS} from '../ui/presentation/locales/lapine-probability-editor.js';
const input={title:'existing',box_item_id:123,unknown:{server:'metadata'},groups:[{name:'A',probability:20,future:8},{name:'B',probability:80}],rows:[{group:'A',option_code:'STR',min_value:1,max_value:4,value_choices:[1,4],probability:29.123,raw_effect:'original',note:'note',match_score:0.9},{group:'B',option_code:'INT',min_value:0,max_value:7,value_choices:[],probability:51,raw_effect:''}]};
test('editable clone preserves unknown scope, group, row fields and exact probability',()=>{
 const draft=createProbabilityDraft(input);
 assert.notEqual(draft,input);draft.title='edited';
 assert.equal(input.title,'existing');
 assert.deepEqual(prepareProbabilityProfile(draft),{...input,title:'edited'});
});
test('rename group moves complete rows and preserves metadata, does not affect other groups',()=>{
 const draft=createProbabilityDraft(input);
 assert.equal(renameProbabilityGroup(draft,'A','B'),false);
 assert.equal(renameProbabilityGroup(draft,'A','C'),true);
 assert.equal(rowsInGroup(draft,'C').length,1);
 assert.equal(rowsInGroup(draft,'B').length,1);
 assert.equal(draft.groups[0].future,8);
 assert.equal(draft.rows[0].match_score,0.9);
});
test('group and row create duplicate delete actions are scoped and ordered',()=>{
 const draft=createProbabilityDraft(input),group=addProbabilityGroup(draft);
 const blank=addProbabilityRow(draft,group);
 assert.notEqual(blank,null);
 assert.equal(prepareProbabilityProfile(draft).rows.length,2);
 const selected=new Set([draft.rows[0]]);
 const copies=duplicateProbabilityRows(draft,selected);
 assert.notEqual(copies[0],draft.rows[0]);assert.deepEqual(copies[0],draft.rows[0]);
 removeProbabilityRows(draft,new Set(copies));
 assert.equal(draft.rows.length,3);
 assert.equal(removeProbabilityGroup(draft,'A'),'B');
 assert.equal(rowsInGroup(draft,'A').length,0);
 clearProbabilityGroup(draft,'B');assert.equal(prepareProbabilityProfile(draft).rows.length,0);
});
test('legacy group map and implicit row group are interpreted using original Core naming rules',()=>{
 const draft=createProbabilityDraft({title:'legacy',groups:{'A':31},rows:[{group:'B'},{group:''}]});
 assert.deepEqual(draft.groups,[{name:'A',probability:31},{name:'B',probability:100},{name:'1',probability:100}]);
 assert.deepEqual(draft.rows.map(r=>r.group),['B','1']);
});
test('validation blocks incomplete or invalid values but never computes probabilities',()=>{
 const draft=createProbabilityDraft(input);
 const row=addProbabilityRow(draft,'A');row.probability=10;
 assert.throws(()=>prepareProbabilityProfile(draft),/invalidCode/);
 row.option_code='STR';row.min_value=9;
 assert.throws(()=>prepareProbabilityProfile(draft),/invalidValue/);
 row.max_value=10;row.probability=101;
 assert.throws(()=>prepareProbabilityProfile(draft),/invalidProbability/);
 row.probability=90;
 assert.equal(prepareProbabilityProfile(draft).rows.length,3,'overflow remains native concern');
});
test('discrete values preserve order and reject malformed entries',()=>{
 assert.deepEqual(parseProbabilityChoices('200, 400、-7'),[200,400,-7]);
 assert.deepEqual(parseProbabilityChoices(''),[]);
 assert.equal(parseProbabilityChoices('foo'),null);
 assert.equal(parseProbabilityChoices('1,2.3'),null);
});
test('both locales expose identical labels',()=>assert.deepEqual(Object.keys(lapineProbabilityZhTW).sort(),Object.keys(lapineProbabilityEnUS).sort()));
