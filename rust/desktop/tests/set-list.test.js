import test from 'node:test';
import assert from 'node:assert/strict';
import {formatSetRequirements} from '../ui/presentation/set-list.js';
import {translate} from '../ui/presentation/strings.js';
test('source requirements stay in official order and do not imply calculated membership',()=>{
 const set={id:'2000003066',members:[{id:'311426',name:'魔咒攻擊石(披肩)',present:false},{id:'311425',name:'魔力石(雙重)',present:true}]};
 const t=(key,args)=>translate('zh-TW',key,args);
 assert.equal(formatSetRequirements([set],t),'🧩 套裝ID 2000003066\n↳  需求：魔咒攻擊石(披肩)、魔力石(雙重)');
 assert.match(formatSetRequirements([{id:'7',members:[]}],t),/找不到需求資料/);
 assert.equal(formatSetRequirements([set,set],t).split('\n').length,4);
});
