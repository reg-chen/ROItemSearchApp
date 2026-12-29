import {confirmMessage} from '../presentation/confirmation.js';
import {createProbabilityDraft,rowsInGroup,addProbabilityGroup,renameProbabilityGroup,removeProbabilityGroup,addProbabilityRow,duplicateProbabilityRows,removeProbabilityRows,clearProbabilityGroup,parseProbabilityChoices,prepareProbabilityProfile} from '../state/lapine-probability-editor.js';

let nextId=0;

// Returns true only after persistent native Save succeeds. Cancel and close
// never mutate any stored probability. Native preview owns all rate totals,
// program formatting and overflow rules; the browser owns only form state.
export function openLapineProbabilityEditor({element:el,t,button,adapter,targetId,routeId}){
  return new Promise(resolve=>{
    const dialog=el('dialog',{class:'analysis-dialog lapine-probability-dialog','aria-label':t('lapine.editor')});
    const body=el('div',{class:'lapine-probability-body'});
    const status=el('p',{class:'lapine-probability-status','aria-live':'polite'});
    const title=el('input',{'aria-label':t('lapine.title')});
    const keyLabel=el('span',{class:'lapine-key'});
    const count=el('p',{class:'muted'});
    const groupTable=el('div',{class:'lapine-group-table'});
    const tabs=el('div',{class:'lapine-group-tabs',role:'tablist','aria-label':t('lapine.groupOptions')});
    const rowTable=el('div',{class:'lapine-row-table'});
    const groupTotal=el('span',{class:'lapine-group-total','aria-live':'polite'});
    const optionList=el('datalist',{id:'lapine-enumvar-'+(++nextId)});
    const saveButton=button(t('save'),save,true);
    const cancelButton=button(t('lapine.cancel'),()=>{if(!busy)dialog.close();});
    const addGroup=button(t('lapine.groupAdd'),()=>{active=addProbabilityGroup(draft);selected.clear();render();changed();});
    const deleteGroup=button(t('lapine.groupDelete'),async()=>{
      if(!active||!await confirmMessage(t,t('lapine.confirmDeleteGroup',{group:active})))return;
      active=removeProbabilityGroup(draft,active);selected.clear();render();changed();
    });
    const bulkPaste=button(t('lapine.bulkPaste'),()=>{},true);bulkPaste.title=t('lapine.bulkUnavailable');
    const addRow=button(t('lapine.addRow'),()=>{const row=addProbabilityRow(draft,active);if(row){selected=new Set([row]);renderRows();changed();}});
    const duplicateRow=button(t('lapine.duplicateRow'),()=>{selected=new Set(duplicateProbabilityRows(draft,selected));renderRows();changed();});
    const deleteRow=button(t('lapine.deleteRow'),()=>{removeProbabilityRows(draft,selected);selected.clear();renderRows();changed();});
    const clearGroup=button(t('lapine.clearGroup'),async()=>{
      if(!await confirmMessage(t,t('lapine.confirmClear',{group:active})))return;
      clearProbabilityGroup(draft,active);selected.clear();renderRows();changed();
    });
    const controls=[addGroup,deleteGroup,addRow,duplicateRow,deleteRow,clearGroup];
    const meta=el('div',{class:'lapine-probability-meta'},[el('label',{},[el('span',{text:t('lapine.title')}),title]),el('div',{},[el('span',{text:t('lapine.key')}),keyLabel]),count]);
    const groupBox=el('fieldset',{class:'lapine-group-box'},[el('legend',{text:t('lapine.groupOccurrence')}),groupTable,el('div',{class:'analysis-controls'},[addGroup,deleteGroup,bulkPaste])]);
    const optionBox=el('fieldset',{class:'lapine-option-box'},[el('legend',{text:t('lapine.groupOptions')}),tabs,rowTable,el('div',{class:'analysis-controls'},[addRow,duplicateRow,deleteRow,clearGroup,groupTotal])]);
    let draft=null,metadata=null,active=null,selected=new Set(),busy=false,saved=false,closed=false,revision=0,timer=null,lastPreview=null;
    let rowOutputs=new Map();
    const errorText=error=>{const key=String(error?.message??error);const label=t(key);return label===key?key:label;};
    const report=(message,invalid=false)=>{status.textContent=message;status.classList.toggle('invalid',invalid);};
    const number=(value,label,rate,update)=>el('input',{type:'number',min:rate?0:-999999999,max:rate?100:999999999,step:rate?0.001:1,value:Number.isFinite(value)?value:'','aria-label':label,oninput:e=>{
      update(e.target.value!==''&&e.target.validity.valid?Number(e.target.value):NaN);changed();
    }});
    const textInput=(value,label,update,extra={})=>el('input',{type:'text',value:value??'','aria-label':label,...extra,oninput:e=>{update(e.target.value);changed();}});
    const td=children=>el('td',{},Array.isArray(children)?children:[children]);
    const table=(headers,rows)=>el('table',{class:'lapine-probability-table'},[el('thead',{},[el('tr',{},headers.map(text=>el('th',{text}))) ]),el('tbody',{},rows)]);
    function setControls(){
      const valid=!!draft&&!busy;
      saveButton.disabled=!valid;cancelButton.disabled=busy;
      for(const control of controls)control.disabled=!valid;
      duplicateRow.disabled=deleteRow.disabled=!valid||!selected.size;
      clearGroup.disabled=!valid||!active||!rowsInGroup(draft,active).length;
      title.disabled=!valid;
    }
    function activate(name){if(!draft.groups.some(g=>g.name===name))return;active=name;selected.clear();render();paintPreview();}
    function renderGroups(){
      groupTable.replaceChildren(table(['',t('lapine.groupName'),t('lapine.groupRate')],draft.groups.map(group=>el('tr',{class:active===group.name?'selected':''},[
        td(el('input',{type:'radio',name:optionList.id+'-group',checked:active===group.name,'aria-label':t('lapine.selectGroup',{name:group.name}),onchange:()=>activate(group.name)})),
        td(el('input',{type:'text',value:group.name,'aria-label':t('lapine.groupName'),onchange:e=>{
          const previous=group.name,name=e.target.value.trim();
          if(!renameProbabilityGroup(draft,previous,name)){e.target.value=previous;report(t('lapine.invalidGroup'),true);return;}
          if(active===previous)active=name;render();changed();
        }})),
        td(number(group.probability,t('lapine.groupRate'),true,value=>group.probability=value))
      ]))));
      // Preserve the original compact group table and bring the selected row
      // into its own scroll viewport (never move the entire dialog).
      requestAnimationFrame(()=>{
        const row=groupTable.querySelector('tr.selected');
        if(closed||!row||!groupTable.isConnected)return;
        const bounds=groupTable.getBoundingClientRect(),selectedBounds=row.getBoundingClientRect();
        if(selectedBounds.bottom>bounds.bottom)groupTable.scrollTop+=selectedBounds.bottom-bounds.bottom;
        else if(selectedBounds.top<bounds.top)groupTable.scrollTop-=bounds.top-selectedBounds.top;
      });
    }
    function renderRows(){
      rowOutputs=new Map();
      const rows=rowsInGroup(draft,active);
      rowTable.replaceChildren(table(['',t('lapine.code'),t('lapine.min'),t('lapine.max'),t('lapine.choices'),t('lapine.rate'),t('lapine.effectPreview'),t('lapine.luaPreview'),t('lapine.rawEffect'),t('lapine.note')],rows.length?rows.map((row,index)=>{
        const effect=el('span',{class:'lapine-readonly'}),lua=el('span',{class:'lapine-readonly'});
        rowOutputs.set(row,{effect,lua});
        return el('tr',{class:selected.has(row)?'selected':''},[
          td(el('input',{type:'checkbox',checked:selected.has(row),'aria-label':t('lapine.selectRow',{index:index+1}),onchange:e=>{
            if(e.target.checked)selected.add(row);else selected.delete(row);e.target.closest('tr')?.classList.toggle('selected',e.target.checked);setControls();
          }})),
          td(textInput(row.option_code,t('lapine.code'),value=>row.option_code=value,{list:optionList.id,class:'lapine-code-input',spellcheck:'false'})),
          td(number(row.min_value,t('lapine.min'),false,value=>{row.min_value=value;row.value_choices=[];const input=rowOutputs.get(row)?.choices;if(input)input.value='';})),
          td(number(row.max_value,t('lapine.max'),false,value=>{row.max_value=value;row.value_choices=[];const input=rowOutputs.get(row)?.choices;if(input)input.value='';})),
          td((()=>{const input=textInput(Array.isArray(row.value_choices)?row.value_choices.join(','):row.value_choices,t('lapine.choices'),value=>{row.value_choices=parseProbabilityChoices(value)??value;},{placeholder:t('lapine.choicesPlaceholder')});rowOutputs.get(row).choices=input;return input;})()),
          td(number(row.probability,t('lapine.rate'),true,value=>row.probability=value)),
          td(effect),td(lua),
          td(textInput(row.raw_effect,t('lapine.rawEffect'),value=>row.raw_effect=value)),
          td(textInput(row.note,t('lapine.note'),value=>row.note=value))
        ]);
      }):[el('tr',{},[el('td',{colspan:'10',text:t('lapine.empty')})])]));
      setControls();paintPreview();
    }
    function render(){
      renderGroups();
      tabs.replaceChildren(...draft.groups.map(group=>el('button',{type:'button',role:'tab','aria-selected':String(group.name===active),text:group.name,onclick:()=>activate(group.name)})));
      renderRows();setControls();
    }
    function paintPreview(){
      const group=lastPreview?.groups?.find(x=>x.name===active);
      groupTotal.textContent=group?t('lapine.total',{group:active,total:group.total}):'';
      groupTotal.classList.toggle('invalid',!!group?.overflow);
      for(const [row,out] of rowOutputs){
        const data=lastPreview?.rows?.[draft.rows.indexOf(row)];
        out.effect.textContent=data?.display??'';
        out.lua.textContent=data?.effectTemplate??'';
      }
    }
    function changed(){
      revision++;clearTimeout(timer);lastPreview=null;paintPreview();
      if(!busy&&draft&&adapter?.preview)timer=setTimeout(refreshPreview,180);
    }
    async function refreshPreview(){
      if(closed||busy||!draft||!adapter?.preview)return;
      const ticket=revision;
      try{
        // Invalid intermediate numeric text is not serialized into a null.
        if(draft.groups.some(g=>!Number.isFinite(g.probability))||draft.rows.some(r=>![r.min_value,r.max_value,r.probability].every(Number.isFinite)||!Array.isArray(r.value_choices)))return;
        const result=await adapter.preview(targetId,routeId,metadata.key,structuredClone(draft));
        if(closed||ticket!==revision)return;
        lastPreview=result;paintPreview();
      }catch(error){if(!closed&&ticket===revision)report(errorText(error),true);}
    }
    async function load(){
      report(t('lapine.loading'));setControls();
      try{
        if(!adapter?.profile||!adapter?.save)throw Error('lapine.metadataMissing');
        const data=await adapter.profile(targetId,routeId);
        if(closed)return;
        if(typeof data?.key!=='string'||!data.key||!Array.isArray(data.options))throw Error('lapine.metadataMissing');
        metadata=data;draft=createProbabilityDraft(data.profile??{});
        active=draft.groups[0].name;
        title.value=draft.title;title.addEventListener('input',()=>{draft.title=title.value;changed();});
        keyLabel.textContent=data.key;
        count.textContent=t('lapine.optionCount',{count:data.options.length});
        const options=document.createDocumentFragment();for(const item of data.options)options.append(el('option',{value:item.code,label:item.label}));
        optionList.replaceChildren(options);
        report('');body.replaceChildren(meta,groupBox,optionBox,optionList);render();changed();
      }catch(error){if(!closed){report(errorText(error),true);setControls();}}
    }
    async function save(){
      if(busy||closed||!draft)return;
      let prepared;
      try{prepared=prepareProbabilityProfile(draft);}catch(error){report(errorText(error),true);return;}
      if(!prepared.rows.length&&!await confirmMessage(t,t('lapine.confirmDeleteProfile')))return;
      busy=true;clearTimeout(timer);revision++;setControls();body.inert=true;report(t('lapine.saving'));
      try{
        let confirmOverflow=false;
        if(adapter?.preview&&prepared.rows.length){
          const result=await adapter.preview(targetId,routeId,metadata.key,prepared);
          const overflow=(result?.groups??[]).filter(g=>g.overflow);
          if(overflow.length){
            if(!await confirmMessage(t,t('lapine.confirmOverflow',{names:overflow.map(g=>g.name+'='+g.total+'%').join('、')}))){report('');return;}
            confirmOverflow=true;
          }
        }
        await adapter.save(targetId,routeId,metadata.key,prepared,confirmOverflow);
        saved=true;dialog.close();
      }catch(error){if(!closed)report(errorText(error),true);}
      finally{busy=false;if(!closed){body.inert=false;setControls();}}
    }
    dialog.append(el('header',{class:'analysis-head'},[el('h2',{text:t('lapine.editor')})]),body,el('footer',{class:'lapine-probability-footer'},[status,saveButton,cancelButton]));
    dialog.addEventListener('cancel',event=>{if(busy)event.preventDefault();});
    dialog.addEventListener('close',()=>{closed=true;revision++;clearTimeout(timer);dialog.remove();resolve(saved);},{once:true});
    document.body.append(dialog);dialog.showModal();load();
  });
}
