import {itemSearch,exactItemQuery} from '../state/item-search.js';
import {formatDisplayName} from '../state/display-names.js';
import {itemReference} from './item-reference.js';
import {catalogId} from '../state/catalog-identity.js';
import {roRichText} from '../presentation/ro-rich-text.js';

export function filterPets(rows,query,category){
 const match=itemSearch(query);
 return rows.filter(pet=>(!category||pet.category===category)&&match(pet.id,pet.name,
  [...(pet.description??[]),...['tame','food','accessory','evolveFrom'].map(key=>pet[key]?.name??''),...(pet.exchangeMaterials??[]).map(x=>x.name),...(pet.evolutionMaterials??[]).map(x=>x.name)]));
}
export async function openPetTool({element:el,t,hostContainer,adapter,initialId=null}){
 const root=el('section',{class:'native-tool-surface','aria-label':t('pet.title')});
 const status=el('p',{class:'notice','aria-live':'polite',hidden:''});
 const search=el('input',{type:'search',value:exactItemQuery(initialId),placeholder:t('itemLookup.search'),'aria-label':t('itemLookup.search')});
 const categories=['','normal','evolved','mvp'];let category='';
 const categoryButtons=categories.map(v=>el('button',{type:'button',text:t(v?'pet.category.'+v:'pet.all'),'aria-pressed':String(v===category),onclick:()=>{category=v;paintCategory();refresh();}}));
 const group=el('div',{class:'lookup-category-buttons','aria-label':t('pet.category')},categoryButtons);
 const paintCategory=()=>categoryButtons.forEach((b,i)=>b.setAttribute('aria-pressed',String(categories[i]===category)));
 const list=el('select',{size:14,'aria-label':t('pet.title')});
 const count=el('span',{class:'muted'});
 const detail=el('section',{class:'pet-tool-detail lookup-pane','data-selectable-output':''});
 const sidebar=el('section',{class:'pet-tool-list lookup-pane'},[group,search,list,count]);
 const showError=error=>{status.textContent=String(error.message??error);status.hidden=false;};
 const names=new Map();
 const ref=(value,quantity=false)=>{
  if(!value)return el('span',{class:'muted',text:'—'});
  const label=formatDisplayName(value.name,value.id)+(quantity?' × '+value.quantity:'')+(value.id?'  #'+value.id:'');
  if(!value.id)return el('span',{class:'muted'},[el('span',{text:label+' · '+t('pet.unresolved')}),...(value.candidates??[]).map(id=>itemReference({element:el,t,id,open:adapter.openItem,onError:showError,content:el('span',{text:formatDisplayName(names.get(catalogId(id)),id)})}))]);
  return itemReference({element:el,t,id:value.id,open:adapter.openItem,onError:showError,content:el('span',{text:label})});
 };
 let data=null,rows=[],selected=initialId;
 function paint(){
  const p=rows.find(x=>x.id===selected);
  if(!p){detail.replaceChildren(el('p',{class:'muted',text:t('pet.select')}));return;}
  const field=(key,value,quantity=false)=>el('div',{class:'pet-relation-row'},[el('span',{class:'muted',text:t(key)}),ref(value,quantity)]);
  const materials=(key,items)=>items?.length?[el('section',{class:'pet-relation-section'},[el('h3',{text:t(key)}),el('div',{class:'pet-material-list'},items.map(x=>ref(x,true)))])]:[];
  detail.replaceChildren(
   el('div',{class:'pet-detail-heading'},[itemReference({element:el,t,id:p.id,open:adapter.openItem,onError:showError,content:el('strong',{text:formatDisplayName(p.name,p.id,{includeId:true,idStyle:'hash'})})}),...(p.category?[el('span',{class:'pet-category-badge',text:t('pet.category.'+p.category)})]:[])]),
   el('section',{class:'pet-description-section'},[
    el('h3',{text:t('pet.effects')}),
    el('div',{class:'query-description'},[roRichText((p.description??[]).join('\n'),document,'window')])
   ]),
   el('section',{class:'pet-relations-section'},[
    el('h3',{text:t('pet.relationships')}),
    el('div',{class:'pet-relation-grid'},[
     ...(p.tame?[field('pet.tame',p.tame)]:[]),...(p.food?[field('pet.food',p.food)]:[]),...(p.accessory?[field('pet.accessory',p.accessory)]:[]),...(p.evolveFrom?[field('pet.evolveFrom',p.evolveFrom)]:[]),
     ...(p.autoFeed?[el('span',{class:'muted',text:t('pet.autoFeed')})]:[])
    ]),
    ...materials('pet.exchange',p.exchangeMaterials),...materials('pet.evolution',p.evolutionMaterials)
   ])
  );
 }
 function refresh(){
  rows=filterPets(data?.pets??[],search.value,category);
  if(!rows.some(x=>x.id===selected))selected=rows[0]?.id??null;
  list.replaceChildren(...rows.map(x=>el('option',{value:x.id,text:formatDisplayName(x.name,x.id,{includeId:true,idStyle:'hash'})})));list.value=selected??'';
  count.textContent=t('pet.count',{count:rows.length});paint();
 }
 search.addEventListener('input',refresh);list.addEventListener('change',()=>{selected=list.value;paint();});
 root.append(el('div',{class:'analysis-body pet-tool-body'},[status,el('div',{class:'pet-tool-grid'},[sidebar,detail])]));
 hostContainer.replaceChildren(root);
 try{
  data=await adapter.catalog();
  // Only unresolved candidate IDs need a local name index. Every known
  // relation already owns a named DTO.
  const pets=data.pets??[];
  for(const p of pets)for(const ref of [p,p.tame,p.food,p.accessory,p.evolveFrom,...(p.exchangeMaterials??[]),...(p.evolutionMaterials??[])]){
   const id=catalogId(ref?.id),name=formatDisplayName(ref?.name,id,{fallback:''});
   if(id&&name)names.set(id,name);
  }
  refresh();if(data.relationWarning)showError(t('pet.relationsUnavailable')+' · '+data.relationWarning);
 }catch(error){showError(error);}
 return {select(id){selected=id;search.value=exactItemQuery(id);category='';paintCategory();refresh();}};
}
