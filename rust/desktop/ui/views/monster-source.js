// Bind attribution to the response, not the currently selected preference.
export const sourceProvider=source=>source==='ragnaplace_live'||source==='ragnaplace_cache'?'ragnaplace':source==='api_live'||source==='api_cache'?'divine_pride':null;

export function monsterSourceText(result,t){
 const source=t('monster.apiSource.'+result.source);
 const classification=result.classSource==='local'||result.classSource==='mvp_evidence'?t('monster.classSource.'+result.classSource):'';
 return [source,classification,result.fetchedAt?new Date(result.fetchedAt*1000).toLocaleString():''].filter(Boolean).join(' · ');
}
