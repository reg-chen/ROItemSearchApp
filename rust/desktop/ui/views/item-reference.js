// All related-item controls use the same typed item reference. Never extract
// IDs from display names or coerce an unsafe JavaScript integer.
import {officialId} from '../state/catalog-identity.js';
export const itemReferenceId=officialId;
export function itemReference({element,t,open,onError=()=>{},id,content,iconOnly=false,focusPrice=false}){
 const key=itemReferenceId(id);
 if(!key||typeof open!=='function')return content;
 return element('button',{type:'button',class:'item-reference-button','data-item-id':key,...(iconOnly?{'aria-label':t('item.referenceHint',{id:key})}:{}),onclick:e=>{
  e.stopPropagation();
  Promise.resolve().then(()=>focusPrice?open(key,{focusPrice:true}):open(key)).catch(onError);
 }},[content]);
}
