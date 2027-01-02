import {differenceParts} from '../presentation/signed-difference.js';
import {UNKNOWN,comparisonScalar,numericDelta} from '../presentation/comparison-result.js';

// Expanded details preserve both sides and keys from Core. Build only when
// expanded so a large comparison doesn't eagerly render every trace lane.
export function comparisonDetails(column,name,{el,t,table,textCell}){
  const delta=column.delta;
  if(!delta?.damage?.length&&!delta?.unpaired_damage?.length)return null;
  const translateKey=(prefix,key)=>{const lookup=prefix+key,value=t(lookup);return value===lookup?String(key):value;};
  const skill=(id,level)=>id==null?UNKNOWN:'#'+id+' Lv.'+level;
  const disclosure=(title,build)=>{
    const node=el('details',{},[el('summary',{text:title})]);let rendered=false;
    node.addEventListener('toggle',()=>{if(node.open&&!rendered){rendered=true;node.append(...build());}});
    return node;
  };
  const headers=[t('compare.field'),t('compare.baseline'),t('compare.current'),t('compare.delta')];
  const row=(label,base,current,difference)=>el('tr',{},[el('th',{scope:'row',text:label}),textCell(base),textCell(current),textCell(el('span',{},differenceParts(el,difference)))]);
  const scalar=(label,base,current,difference)=>row(label,comparisonScalar(base),comparisonScalar(current),numericDelta(difference,t));
  const rangeRows=(label,base,current,difference)=>['minimum','maximum'].map(side=>scalar(label+' · '+t(side==='minimum'?'compare.min':'compare.max'),base?.[side],current?.[side],difference?.[side]));
  const segmentView=s=>{
    const key=s.key,caption=t('compare.segment',{label:translateKey('compare.segment.',key.label),round:key.round,occurrence:key.occurrence+1});
    return disclosure(caption,()=>{
      const a=s.baseline,b=s.current;
      const resultRows=[
        row(t('compare.formulaSource'),a?.source??UNKNOWN,b?.source??UNKNOWN,UNKNOWN),
        scalar(t('compare.element'),a?.input?.attack_element,b?.input?.attack_element,null),
        scalar(t('compare.skillResult'),a?.skill_result,b?.skill_result,s.skill_result),
        scalar(t('compare.hits'),a?.hits,b?.hits,s.hits),
        ...rangeRows(t('compare.perHit'),a?.per_hit,b?.per_hit,s.per_hit),
        ...rangeRows(t('compare.total'),a?.total,b?.total,s.total)
      ];
      const stages=disclosure(t('compare.steps'),()=>[table(headers,(s.stages??[]).flatMap(stage=>{
        const k=stage.key,label=translateKey('compare.stage.',k.stage)+' · '+k.attack_kind+' / '+k.operation+' #'+(k.occurrence+1);
        return [['max','maximum','calc.max'],['min','minimum','calc.min']].flatMap(([lane,difference,laneLabel])=>{
          const a=stage.baseline?.[lane],b=stage.current?.[lane],d=stage[difference];
          if(!a&&!b)return [];
          return ['before','bonus','unrounded','after'].map(field=>scalar(label+' · '+t(laneLabel)+' · '+t('calc.'+field),a?.[field],b?.[field],d?.[field]));
        });
      }))]);
      return [table(headers,resultRows),stages];
    });
  };
  return disclosure(name+' · '+t('compare.branch'),()=>[
    ...(delta.damage??[]).map(d=>disclosure(t('tool.skill')+' '+(d.selection_index+1)+': '+skill(d.baseline_skill,d.baseline_level)+' → '+skill(d.current_skill,d.current_level),()=>[
      table(headers,rangeRows(t('compare.total'),d.totals?.baseline,d.totals?.current,{minimum:d.minimum,maximum:d.maximum})),
      ...(d.segments??[]).map(segmentView)
    ])),
    ...(delta.unpaired_damage??[]).map(d=>el('p',{class:'muted',text:t('compare.unpaired')+' '+(d.selection_index+1)+': '+skill(...(d.baseline??[]))+' → '+skill(...(d.current??[]))}))
  ]);
}
