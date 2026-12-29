import {toolSurface} from './tool-surface.js';
import {skillRuleForm} from './skill-rule-form.js';
// Form inputs are converted to SkillRuleSpec; Core alone compiles and persists.
export function openSkillEditor({element:el,t,button,adapter,onChanged=()=>{},hostContainer=null,onClose=null}){
 const surface=toolSurface(el,{hostContainer,onClose,className:'analysis-dialog skill-editor-dialog',label:t('skills.title')});
 const modal=surface.node;
 const status=el('p',{class:'skill-form-status','aria-live':'polite'}),body=el('div',{class:'analysis-body skill-editor-body'});
 modal.append(...(hostContainer?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('skills.title')}),button(t('tool.close'),()=>surface.close())])]),body);
 surface.mount();let rows=[],labels=null,selected=null,busy=false,closed=false,dirty=false;
 modal.addEventListener('close',()=>{closed=true;modal.remove();},{once:true});
 if(!adapter){body.append(el('p',{class:'notice',text:t('skills.pending')}));surface.show();return;}
 const filter=el('input',{type:'search',placeholder:t('skills.search'),oninput:()=>renderList()});
 const list=el('select',{size:12,'aria-label':t('skills.search'),onchange:e=>choose(e.target.value)});
 const name=el('input',{'aria-label':t('skillForm.name'),oninput:()=>{dirty=true;}});
 const formRoot=el('div',{class:'skill-editor-fields'}),selectedLabel=el('p',{class:'skill-editor-selection'});
 const triggerListId='skill-editor-trigger-catalog',triggerList=el('datalist',{id:triggerListId});
 let form=null;
 const renderList=()=>{const query=filter.value.toLowerCase();list.replaceChildren(...rows.filter(r=>(r.id+' '+r.name).toLowerCase().includes(query)).map(r=>el('option',{value:r.id,text:r.name+' #'+r.id+' ('+t('skills.'+r.source)+')'})));list.value=selected?.id??'';};
 const choose=id=>{if(busy){list.value=selected?.id??'';return;}if(dirty&&!globalThis.confirm(t('skills.discard'))){list.value=selected?.id??'';return;}selected=rows.find(r=>r.id===id)??null;display();};
 function showForm(spec){form=spec?skillRuleForm({el,t,spec,rows:labels??rows,triggerListId,onDirty:()=>{dirty=true;}}):null;formRoot.replaceChildren(form?.node??el('p',{class:'notice',text:t('skills.choose')}));}
 function display(){dirty=false;const gap=selected?.source_gap;const missing=[gap?.missing_max_level?t('skillForm.max_level'):null,gap?.missing_main_formula?t('skillForm.formula'):null].filter(Boolean);selectedLabel.textContent=selected?selected.id+' · '+t('skills.'+selected.source)+(missing.length?' · '+t('skills.sourceMissing')+': '+missing.join(' / '):''):'';name.value=selected?.name??'';name.disabled=!selected||!selected.id.startsWith('custom:');showForm(selected?.spec??selected?.source_draft);}
 async function run(action){if(busy)return;busy=true;list.disabled=true;formRoot.inert=true;name.disabled=true;try{const result=await action();if(!closed&&result!==false)status.textContent=t('skills.ok');}catch(error){if(!closed)status.textContent=error.message??String(error);}finally{busy=false;list.disabled=false;formRoot.inert=false;name.disabled=!selected||!selected.id.startsWith('custom:');}}
 async function refresh(id){const [fresh,allLabels]=await Promise.all([adapter.rows(),labels===null&&adapter.labels?adapter.labels():Promise.resolve(labels)]);rows=fresh;if(closed)return;if(labels===null){labels=allLabels??fresh;triggerList.replaceChildren(...labels.filter(r=>/^\d+$/.test(r.id)).map(r=>el('option',{value:r.id,label:r.name,text:r.name})));}selected=rows.find(r=>r.id===id)??rows[0]??null;renderList();display();}
 async function save(close=false){if(!selected||!form)throw new Error(t('skills.choose'));await adapter.set(selected.id,name.value,form.read());await refresh(selected.id);onChanged();if(close)surface.close();}
 const actions=[
 button(t('skills.new'),()=>run(async()=>{if(!selected?.spec)throw new Error(t('skills.choose'));if(dirty&&!globalThis.confirm(t('skills.discard')))return false;const id='custom:'+crypto.randomUUID().replaceAll('-','');selected={id,name:t('skills.custom'),source:'custom',spec:structuredClone(selected.spec)};display();dirty=true;renderList();})),
 button(t('save'),()=>run(()=>save())),
 button(t('skillForm.saveClose'),()=>run(()=>save(true))),
 button(t('skills.remove'),()=>run(async()=>{if(!selected||!globalThis.confirm(t('skills.confirmRemove')))return false;await adapter.remove(selected.id);await refresh(selected.id);onChanged();})),
 button(t('skills.restore'),()=>run(async()=>{if(!selected||selected.id.startsWith('custom:'))throw new Error(t('skills.chooseOfficial'));if(!globalThis.confirm(t('skills.confirmRestore')))return false;await adapter.restore(selected.id);await refresh(selected.id);onChanged();})),
 button(t('skills.original'),()=>run(async()=>{if(!selected||selected.id.startsWith('custom:'))throw new Error(t('skills.chooseOfficial'));if(dirty&&!globalThis.confirm(t('skills.discard')))return false;const spec=selected.source_draft??await adapter.official(selected.id);showForm(spec);dirty=true;}))
 ];
 body.append(triggerList,el('p',{class:'notice',text:t('skills.boundary')}),el('div',{class:'skill-editor-layout'},[el('aside',{class:'skill-editor-list'},[filter,list]),el('section',{class:'skill-editor-detail'},[selectedLabel,el('label',{class:'skill-form-field'},[el('span',{text:t('skillForm.name')}),name]),formRoot])]),el('div',{class:'skill-editor-footer'},[el('div',{class:'analysis-controls'},actions),status]));
 surface.show();run(()=>refresh(null));return modal;
}
