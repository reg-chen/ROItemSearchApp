import test from 'node:test';
import assert from 'node:assert/strict';
import {attackTooltipLines,buffTooltipLines} from '../ui/views/effect-tooltip.js';
import {translate} from '../ui/presentation/strings.js';
const t=(key,params)=>translate('zh-TW',key,params);
test('rescue angel and other eligible source details retain exact effects, duration and requirements',()=>{
 const lines=buffTooltipLines({sourceDetails:[
  {itemId:312405,itemName:'超級初學者石(頭下)',seconds:300,description:'全屬性魔法傷害 +15%',chancePct:null},
  {itemId:460133,itemName:'上古白金盾-LT',seconds:30,description:'魔法免疫',minimumGrade:4}
 ]},{t}).map(x=>x.text);
 assert.deepEqual(lines,['超級初學者石(頭下) #312405','全屬性魔法傷害 +15%','持續 300 秒','上古白金盾-LT #460133','魔法免疫','持續 30 秒','階級 ≥ A']);
});
test('literal ordinary buffs use bilingual modeled effects; conditional sources are not inferred',()=>{
 const effect={label:'力量 STR',labelEn:'STR',display:'+10',displayEn:'+10'};
 assert.deepEqual(buffTooltipLines({effectDetails:[effect]},{t}).map(x=>x.text),['此增益的模型效果','力量 STR · +10']);
 const lines=buffTooltipLines({sourceLines:['if (total_STR >= 100) then','AddExtParam(1,41,20)']},{t});
 assert.equal(lines[0].kind,'heading');
 assert.match(lines[0].text,/依條件/);
 assert.equal(lines[1].text,'if (total_STR >= 100) then');
 assert.ok(!buffTooltipLines({stale:true,sourceDetails:[]},{t}).some(x=>x.text.includes('秒')));
});
test('attack descriptions preserve exact source, omit unknown duration and chance',()=>{
 const lines=attackTooltipLines({attackLabel:'物理攻擊時',description:'有機率 ATK+50',seconds:10,chancePct:null},{t}).map(x=>x.text);
 assert.deepEqual(lines,['物理攻擊時','有機率 ATK+50','持續 10 秒']);
 assert.equal(attackTooltipLines({description:'已知效果',seconds:null,chancePct:0},{t}).length,1);
});
