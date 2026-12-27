import {equipmentBaseline,applyEquipmentPreset} from '../state/equipment-preset.js';

function downloadText(text,slot){
  const url=URL.createObjectURL(new Blob([text],{type:'application/json'}));
  const link=document.createElement('a');
  link.href=url;link.download='equipment-slot-'+slot+'.json';
  document.body.append(link);link.click();link.remove();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
}

export function openEquipmentPreset(mode,{project,slot,element:el,t,button,adapter,isActive,onChanged,saveText=downloadText}){
  const baseline=equipmentBaseline(project,slot),piece=structuredClone(project.draft.equipment[slot]);
  const dialog=el('dialog',{class:'skin-editor equipment-preset-dialog','aria-label':t('preset.'+mode)});
  const preview=el('pre',{class:'preset-preview'}),status=el('p',{'aria-live':'polite'});
  let ticket=0,closed=false,candidate=null;
  const close=()=>dialog.close();
  const showError=error=>{status.textContent=t('preset.invalid')+(typeof error?.message==='string'?' '+error.message:'');};
  const validTarget=()=>isActive(project)&&equipmentBaseline(project,slot)===baseline;
  const finish=button(t('preset.apply'),()=>{
    if(!candidate||!validTarget()){status.textContent=t('preset.changed');return;}
    try{applyEquipmentPreset(project,slot,candidate,baseline);onChanged();close();}
    catch(error){showError(error);}
  },true);
  const reset=()=>{candidate=null;finish.disabled=true;preview.textContent='';};
  const detail=raw=>{
    // Preview is only stable IDs and already validated draft values, not game-data interpretation.
    const lines=[t('itemId')+': '+raw.itemId,t('refine')+': '+raw.refine,t('grade')+': '+['N','D','C','B','A'][raw.grade]];
    for(let i=0;i<4;i++)if(raw.cards[i]||raw.enchants[i])lines.push(t('attachmentLabel',{index:i+1})+': '+t(raw.cards[i]?'card':'enchant')+' #'+(raw.cards[i]??raw.enchants[i]));
    if(raw.note)lines.push(t('preset.note')+': '+raw.note);
    return lines.join('\n');
  };
  const file=el('input',{type:'file',accept:'.json,application/json','aria-label':t('preset.choose'),disabled:!adapter.available,onchange:async e=>{
    const selected=e.target.files?.[0],request=++ticket;reset();
    if(!selected)return;
    status.textContent=t('preset.reading');
    try{
      // Do not parse or coerce numeric IDs in JS. Core dispatches legacy vs native.
      const bytes=await selected.arrayBuffer();
      const text=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
      const raw=await adapter.decode(slot,text);
      if(closed||request!==ticket)return;
      if(!validTarget()){status.textContent=t('preset.changed');return;}
      candidate=raw;preview.textContent=detail(raw);finish.disabled=false;status.textContent=t('preset.confirm');
    }catch(error){if(!closed&&request===ticket)showError(error);}
  }});
  const save=button(t('preset.download'),async()=>{
    if(!validTarget()){status.textContent=t('preset.changed');return;}
    save.disabled=true;status.textContent=t('preset.writing');
    try{
      const text=await adapter.encode(slot,piece);
      if(closed)return;
      if(!validTarget()){status.textContent=t('preset.changed');return;}
      await saveText(text,slot);status.textContent=t('preset.exported');
    }catch(error){if(!closed)showError(error);}
    finally{if(!closed)save.disabled=false;}
  },!adapter.available||!piece?.itemId);
  dialog.append(el('h2',{text:t('preset.'+mode)}),
    el('p',{text:t('preset.target',{project:project.name,slot:t('slot.'+slot)})}),
    ...(mode==='import'?[file,preview]:[el('p',{text:t('preset.exportInfo')})]),status,
    el('div',{class:'skin-actions'},[button(t('tool.close'),close),mode==='import'?finish:save]));
  if(!adapter.available)status.textContent=t('preset.pending');
  dialog.addEventListener('close',()=>{closed=true;ticket++;dialog.remove();},{once:true});
  document.body.append(dialog);dialog.showModal();return dialog;
}
