import {toolSurface} from './tool-surface.js';
// Formula source is opaque text/JSON to the renderer; Core validates and persists.
export function openSkillEditor({element:el,t,button,adapter,onChanged=()=>{},hostContainer=null,onClose=null}){
 const surface=toolSurface(el,{hostContainer,onClose,label:t('skills.title')});
 const modal=surface.node;
 const status=el('p',{'aria-live':'polite'}),body=el('div',{class:'analysis-body'});
 modal.append(...(hostContainer?[]:[el('header',{class:'analysis-head'},[el('h2',{text:t('skills.title')}),button(t('tool.close'),()=>surface.close())])]),body);
 surface.mount();let rows=[],selected=null,busy=false,closed=false,dirty=false;
 modal.addEventListener('close',()=>{closed=true;modal.remove();},{once:true});
 if(!adapter){body.append(el('p',{class:'notice',text:t('skills.pending')}));surface.show();return;}
 const filter=el('input',{type:'search',placeholder:t('skills.search'),oninput:()=>renderList()});
 const list=el('select',{size:12,'aria-label':t('skills.search'),onchange:e=>choose(e.target.value)});
 const name=el('input',{'aria-label':t('skills.name'),oninput:()=>{dirty=true;}});
 const source=el('textarea',{rows:18,'aria-label':t('skills.spec'),oninput:()=>{dirty=true;}});
 const selectedLabel=el('p');
 const renderList=()=>{const query=filter.value.toLowerCase();list.replaceChildren(...rows.filter(r=>(r.id+' '+r.name).toLowerCase().includes(query)).map(r=>el('option',{value:r.id,text:r.name+' #'+r.id+' ('+t('skills.'+r.source)+')'})));list.value=selected?.id??'';};
 const choose=id=>{if(dirty&&!globalThis.confirm(t('skills.discard'))){list.value=selected?.id??'';return;}selected=rows.find(r=>r.id===id)??null;display();};
 function display(){dirty=false;selectedLabel.textContent=selected?selected.id+' · '+t('skills.'+selected.source):'';name.value=selected?.name??'';name.disabled=!selected||!selected.id.startsWith('custom:');source.value=selected?.spec?JSON.stringify(selected.spec,null,2):'';}
 async function run(action){if(busy)return;busy=true;try{await action();if(!closed)status.textContent=t('skills.ok');}catch(error){if(!closed)status.textContent=error.message??String(error);}finally{busy=false;}}
 async function refresh(id){rows=await adapter.rows();if(closed)return;selected=rows.find(r=>r.id===id)??rows[0]??null;renderList();display();}
 const actions=[
 button(t('skills.new'),()=>run(async()=>{if(!selected?.spec)throw new Error(t('skills.choose'));if(dirty&&!globalThis.confirm(t('skills.discard')))return;const id='custom:'+crypto.randomUUID().replaceAll('-','');selected={id,name:t('skills.custom'),source:'custom',spec:structuredClone(selected.spec)};display();dirty=true;renderList();})),
 button(t('save'),()=>run(async()=>{if(!selected)throw new Error(t('skills.choose'));await adapter.set(selected.id,name.value,JSON.parse(source.value));await refresh(selected.id);onChanged();})),
 button(t('skills.remove'),()=>run(async()=>{if(!selected||!globalThis.confirm(t('skills.confirmRemove')))return;await adapter.remove(selected.id);await refresh(selected.id);onChanged();})),
 button(t('skills.restore'),()=>run(async()=>{if(!selected||selected.id.startsWith('custom:'))throw new Error(t('skills.chooseOfficial'));if(!globalThis.confirm(t('skills.confirmRestore')))return;await adapter.restore(selected.id);await refresh(selected.id);onChanged();})),
 button(t('skills.original'),()=>run(async()=>{if(!selected)throw new Error(t('skills.chooseOfficial'));const spec=await adapter.official(selected.id);source.value=JSON.stringify(spec,null,2);dirty=true;}))
 ];
 body.append(el('p',{class:'notice',text:t('skills.boundary')}),filter,el('div',{class:'analysis-split'},[list,el('section',{},[selectedLabel,name,source,el('div',{class:'analysis-controls'},actions)])]),status);
 surface.show();run(()=>refresh(null));return modal;
}
