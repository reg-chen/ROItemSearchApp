import {createFunctionEditorSession,syncFunctionEditorSession,selectedFunction,chooseFunction,updateFunctionArg,updateFunctionText,appendFunctionSource,functionRequest,matchingFunctionChoices} from '../state/function-editor.js';

export {createFunctionEditorSession,syncFunctionEditorSession};

// Adapter functions are scoped native IPC: catalog(), generate(id,args),
// preview(source). Syntax generation/validation runs in the host. This view
// never evaluates Lua, computes effects, or writes any project directly.
export function functionEditorView({
  element:el,t,button,adapter=null,session=createFunctionEditorSession(),
  slotLabel=null,source='',onApply=()=>{},onClear=()=>{},isCurrent=()=>true
}){
  syncFunctionEditorSession(session,source);
  const ready=!!(adapter?.catalog&&adapter?.generate&&adapter?.preview);
  let request=0,timer=null,busy=false,valid=false;
  let catalog=session.catalog??null;
  const root=el('section',{class:'function-editor'});
  const current=()=>root.isConnected&&isCurrent();
  const status=el('p',{class:'function-editor-status','aria-live':'polite'});
  const showStatus=(text,invalid=false)=>{status.textContent=text;status.classList.toggle('invalid',invalid);};
  const sourceBox=el('textarea',{class:'function-source',rows:9,spellcheck:'false','aria-label':t('functionEditor.source'),'aria-describedby':'function-editor-status'});
  sourceBox.value=session.source;
  status.id='function-editor-status';
  const preview=el('pre',{class:'function-preview',role:'status','aria-label':t('functionEditor.result'),'aria-live':'polite'});
  const apply=button(t('functionEditor.apply'),()=>applyCurrent(),true);
  const clear=button(t('clear'),()=>{
    if(!current()||slotLabel==null)return;
    request++;clearTimeout(timer);
    if(onClear()===false){showStatus(t('functionEditor.stale'),true);return;}
    updateFunctionText(session,'');sourceBox.value='';session.initialSource='';
    if(root.isConnected)refreshPreview();
  },slotLabel==null);
  const choice=el('select',{class:'function-choice','aria-label':t('functionEditor.function'),disabled:true});
  const params=el('div',{class:'function-args'});
  const skillFilter=el('input',{type:'search',class:'function-skill-filter',placeholder:t('functionEditor.searchSkill'),'aria-label':t('functionEditor.searchSkill'),hidden:true});
  skillFilter.value=session.keyword??'';
  const generate=button(t('functionEditor.generate'),()=>generateOne(),true);
  const setButtons=()=>{
    apply.disabled=busy||!ready||!valid||slotLabel==null;
    generate.disabled=busy||!ready||!selectedFunction(catalog,session)||session.args.some(arg=>!arg.value);
  };
  function editSource(value){
    updateFunctionText(session,value);
    valid=false;
    setButtons();
    schedulePreview();
  }
  sourceBox.addEventListener('input',()=>editSource(sourceBox.value));
  choice.addEventListener('change',()=>{
    chooseFunction(session,catalog.functions.find(row=>row.id===choice.value));
    skillFilter.value=session.keyword;
    renderParams();
    setButtons();
  });
  skillFilter.addEventListener('input',()=>{
    session.keyword=skillFilter.value;
    // Only option controls are replaced; source and variable fields remain.
    for(const [index,arg] of (selectedFunction(catalog,session)?.args??[]).entries()){
      if(!arg.searchable)continue;
      const select=params.querySelector('select[data-arg="'+index+'"]');
      if(select)fillChoices(select,arg,index);
    }
    setButtons();
  });
  function fillChoices(select,arg,index){
    const options=document.createDocumentFragment();
    const rows=matchingFunctionChoices(arg,arg.searchable?session.keyword:'');
    const previous=session.args[index]?.value;
    const retained=rows.some(row=>String(row.value)===previous);
    // Keep the native selected value only if it exists in visible choices.
    // A filter that eliminates all choices cannot produce an accidental ID.
    if(!rows.length){
      options.append(el('option',{value:'',text:t('functionEditor.noChoice')}));
      updateFunctionArg(session,index,'value','');
    }else{
      for(const row of rows)options.append(el('option',{value:String(row.value),text:String(row.label)}));
      if(!retained)updateFunctionArg(session,index,'value',String(rows[0].value));
    }
    select.replaceChildren(options);
    select.value=session.args[index]?.value??'';
    select.disabled=!rows.length;
  }
  function renderParams(){
    params.replaceChildren();
    const row=selectedFunction(catalog,session);
    skillFilter.hidden=!(row?.args??[]).some(arg=>arg.searchable&&!arg.hidden);
    if(!row)return;
    for(const [index,arg] of row.args.entries()){
      if(arg.hidden)continue;
      const label=el('span',{text:arg.label??''});
      const holder=el('label',{class:'function-arg'},[label]);
      if(arg.kind==='fixed'){
        holder.append(el('span',{text:t('functionEditor.fixed',{value:session.args[index].value})}));
      }else if(arg.kind==='number'){
        const input=el('input',{type:'number',step:1,min:arg.min??0,max:arg.max??999,'aria-label':arg.label??t('functionEditor.function')});
        input.value=session.args[index].value;
        input.addEventListener('input',()=>{
          updateFunctionArg(session,index,'value',input.validity.valid?input.value:'');
          setButtons();
        });
        holder.append(input);
      }else if(arg.kind==='choice'||arg.kind==='variable'){
        if(arg.kind==='variable'){
          const variable=el('input',{class:'function-var',placeholder:t('functionEditor.variable'),'aria-label':t('functionEditor.variable')});
          variable.value=session.args[index].variable??'';
          variable.addEventListener('input',()=>updateFunctionArg(session,index,'variable',variable.value));
          holder.append(variable,el('span',{text:'='}));
        }
        const select=el('select',{'data-arg':index,'aria-label':arg.label??t('functionEditor.function')});
        fillChoices(select,arg,index);
        select.addEventListener('change',()=>{updateFunctionArg(session,index,'value',select.value);setButtons();});
        holder.append(select);
      }else{
        // Unknown metadata types are never converted into guessed commands.
        updateFunctionArg(session,index,'value','');
        holder.append(el('span',{text:t('functionEditor.unavailable')}));
      }
      params.append(holder);
    }
  }
  function renderCatalog(){
    const groups=new Map();
    for(const row of catalog?.functions??[]){
      const key=String(row.group??'');
      if(!groups.has(key))groups.set(key,[]);
      groups.get(key).push(el('option',{value:row.id,text:row.label??row.id}));
    }
    choice.replaceChildren(...[...groups].flatMap(([group,options])=>group?[el('optgroup',{label:group},options)]:options));
    chooseFunction(session,selectedFunction(catalog,session));
    choice.value=session.functionId??'';
    choice.disabled=!catalog?.functions?.length;
    skillFilter.value=session.keyword??'';
    renderParams();
    setButtons();
  }
  async function loadCatalog(){
    if(!current())return;
    if(!ready){showStatus(t('functionEditor.unavailable'));return;}
    if(catalog){renderCatalog();await refreshPreview();return;}
    showStatus(t('functionEditor.loading'));
    try{
      const data=await adapter.catalog();
      if(!current())return;
      if(!Array.isArray(data?.functions))throw Error(t('functionEditor.unavailable'));
      session.catalog=catalog=data;
      renderCatalog();
      await refreshPreview();
    }catch(error){if(current())showStatus(error.message??String(error),true);}
  }
  function schedulePreview(){
    clearTimeout(timer);
    request++;
    timer=setTimeout(refreshPreview,180);
  }
  async function validate(value){
    if(!ready)return {valid:false,lines:[t('functionEditor.unavailable')]};
    if(!value.trim())return {valid:true,lines:[]};
    const result=await adapter.preview(value);
    if(typeof result?.valid!=='boolean'||!Array.isArray(result.lines))throw Error(t('functionEditor.invalid'));
    return result;
  }
  async function refreshPreview(){
    if(!current())return;
    const value=session.source,ticket=++request;
    valid=false;setButtons();showStatus(t('functionEditor.validating'));
    try{
      const result=await validate(value);
      if(!current()||ticket!==request||value!==session.source)return;
      valid=result.valid;
      preview.textContent=result.lines.map(String).join('\n');
      showStatus(valid?(value.trim()?t('functionEditor.parsed'):''):t('functionEditor.invalid'),!valid);
    }catch(error){
      if(!current()||ticket!==request)return;
      preview.textContent='';showStatus(error.message??String(error),true);
    }finally{if(current()&&ticket===request)setButtons();}
  }
  async function generateOne(){
    if(!current()||generate.disabled)return;
    const req=functionRequest(session),revision=session.revision;
    busy=true;setButtons();showStatus(t('functionEditor.validating'));
    let generated=false;
    try{
      const result=await adapter.generate(req.id,req.args);
      if(!current()||revision!==session.revision)return;
      if(!appendFunctionSource(session,result?.source))throw Error(t('functionEditor.invalid'));
      sourceBox.value=session.source;
      sourceBox.scrollTop=sourceBox.scrollHeight;
      generated=true;
    }catch(error){if(current())showStatus(error.message??String(error),true);}
    finally{busy=false;if(current())setButtons();}
    if(generated)await refreshPreview();
  }
  async function applyCurrent(){
    if(!current()||apply.disabled||slotLabel==null)return;
    clearTimeout(timer);request++;
    const value=session.source.trim(),revision=session.revision;
    busy=true;setButtons();
    try{
      const result=await validate(value);
      if(!current()||revision!==session.revision)return;
      preview.textContent=result.lines.map(String).join('\n');
      valid=result.valid;
      if(!valid){showStatus(t('functionEditor.invalid'),true);return;}
      // Apply through caller's exact selected-slot guard and one undo commit.
      // Do not mutate persisted state before successful native validation.
      if(onApply(value)===false){showStatus(t('functionEditor.stale'),true);return;}
      session.initialSource=value;session.source=value;sourceBox.value=value;
      showStatus(t('functionEditor.parsed'));
    }catch(error){if(current())showStatus(error.message??String(error),true);}
    finally{busy=false;if(current())setButtons();}
  }
  root.append(
    el('div',{class:'function-top'},[
      el('span',{class:'function-target',text:slotLabel==null?t('functionEditor.noTarget'):t('functionEditor.target',{slot:slotLabel})}),
      skillFilter,
      ...(slotLabel==null?[]:[el('div',{class:'function-actions'},[clear,apply])])
    ]),
    el('div',{class:'function-controls'},[choice,params]),
    generate,
    el('span',{class:'function-editor-label',text:t('functionEditor.source')}),sourceBox,
    el('span',{class:'function-editor-label',text:t('functionEditor.result')}),preview,status
  );
  // Let the parent attach synchronous DOM before the native response is painted.
  queueMicrotask(loadCatalog);
  return [root];
}
