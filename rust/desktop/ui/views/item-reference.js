// All related-item controls use the same typed item reference. Never extract
// IDs from display names or coerce an unsafe JavaScript integer.
export function itemReferenceId(value){
 if(typeof value==='number'){if(!Number.isSafeInteger(value)||value<=0)return null;value=String(value);}
 if(typeof value!=='string'||!/^[1-9]\d{0,19}$/.test(value))return null;
 return BigInt(value)<=18446744073709551615n?value:null;
}
export function itemReference({element,t,open,onError=()=>{},id,content}){
 const key=itemReferenceId(id);
 if(!key||typeof open!=='function')return content;
 return element('button',{type:'button',class:'item-reference-button','data-item-id':key,title:t('item.referenceHint',{id:key}),onclick:e=>{
  e.stopPropagation();
  Promise.resolve().then(()=>open(key)).catch(onError);
 }},[content]);
}
