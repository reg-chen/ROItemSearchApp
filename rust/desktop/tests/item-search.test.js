import test from 'node:test';
import assert from 'node:assert/strict';
import {itemSearch,exactItemQuery} from '../ui/state/item-search.js';

test('market syntax uses exact identities, literal quotes and Unicode wildcard matching',()=>{
 assert.equal(exactItemQuery('9007199254740993'),'"9007199254740993"');
 assert.equal(exactItemQuery(9007199254740992),'');
 assert.ok(itemSearch('"501"')('501','Item'));
 assert.equal(itemSearch('"501"')('1501','501'),false);
 assert.ok(itemSearch('"鐵錘"')('1','鐵錘',['大鐵錘']));
 assert.equal(itemSearch('"鐵錘"')('1','大鐵錘',['鐵錘']),false);
 assert.ok(itemSearch('封印%卡片')('1','封印火焰卡片'));
 assert.ok(itemSearch('封印%卡片')('1','封印卡片'));
 assert.ok(itemSearch('愛子____卡片')('1','愛子甲乙丙丁卡片'));
 assert.equal(itemSearch('愛子____卡片')('1','愛子甲乙丙卡片'),false);
 assert.ok(itemSearch('愛子_卡片')('1','愛子🌙卡片'));
 assert.ok(itemSearch('"A_B%"')('1','a_b%'));
 assert.equal(itemSearch('"A_B%"')('1','axbxyz'),false);
 assert.ok(itemSearch('one two')('123','one',['two']));
 assert.equal(itemSearch('""')('1',''),false);
});
