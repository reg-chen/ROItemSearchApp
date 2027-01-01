// Structural dependencies of the mounted workspace tabs. Calculation outputs
// are painted separately from the native projection, never rebuilt just
// because their numeric values changed. Unknown fields keep the conservative
// fallback until their UI dependency is explicitly defined.
const allTabs=['character','equipment','search','function','buff','triggers','damage','defense','current_effect','set_effect','total_effect'];
const dependencies={
 jobId:['character','equipment','search','function','damage','defense','triggers'],
 baseLevel:['character','equipment','search'],
 jobLevel:['character'],stats:['character'],includeJobBonus:['character'],
 mhp:['character'],msp:['character'],hpPercent:['character'],spPercent:['character'],
 equipment:['equipment','search','function','triggers'],
 slotEnchants:['equipment','search','function','triggers'],
 skills:['equipment','search','damage'],
 force:['equipment','search','function'],region:['equipment','search','damage','defense'],
 rune:['equipment','search'],pet:['equipment','search'],
 attackSkill:['damage'],attackLevel:['damage'],formulaOverride:['damage'],
 targetId:['damage','defense','search'],
 selectedBuffs:[],selectedBuffLevels:[],dynamicSkills:[],
 attackSelections:['triggers']
};
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
export function affectedDraftTabs(before,after){
 if(!before||!after)return [];
 const tabs=new Set();
 for(const key of new Set([...Object.keys(before),...Object.keys(after)])){
  if(same(before[key],after[key]))continue;
  if(key==='combatSettings'){
   const old=before[key]??{},next=after[key]??{};
   for(const name of new Set([...Object.keys(old),...Object.keys(next)])){
    if(same(old[name],next[name]))continue;
    if(['hpsp_input_widget','use_logout_hpsp'].includes(name))tabs.add('character');
    else {tabs.add('damage');tabs.add('defense');}
   }
  }else for(const tab of dependencies[key]??allTabs)tabs.add(tab);
 }
 return [...tabs];
}
export function affectedColumns(layout,tabs){
 const dirty=new Set(tabs);
 return Object.keys(layout.active).filter(column=>dirty.has(layout.active[column]));
}
