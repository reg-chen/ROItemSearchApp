// The exact current/max values come from Core. Ratios below are strictly a
// visual fill fraction, using integer arithmetic even beyond JS safe range.
const exact=v=>typeof v==='number'&&!Number.isSafeInteger(v)?null:/^-?\d+$/.test(String(v??''))?BigInt(v):null;
export function poolPresentation(current,maximum){
 const a=exact(current),b=exact(maximum);
 if(a===null||b===null||b<0n)return {text:'— / —',fill:null};
 const ratio=b>0n?(a<0n?0n:a>b?b:a)*10000n/b:0n;
 return {text:a.toLocaleString()+' / '+b.toLocaleString(),fill:Number(ratio)/100};
}
function displayPool(track,p){
 track.querySelector('[data-pool-fill]').style.width=(p.fill??0)+'%';
 track.querySelector('[data-pool-value]').textContent=p.text;
 const input=track.querySelector('[data-pool-slider]');
 if(input)input.setAttribute('aria-valuetext',p.text+' ('+input.value+'%)');
 else {
  if(p.fill===null)track.removeAttribute('aria-valuenow');else track.setAttribute('aria-valuenow',String(p.fill));
  track.setAttribute('aria-valuetext',p.text);
 }
}
export function characterPoolsView({element,percentages={},onChange=null}){
 const endPreview=input=>{
  const track=input.parentElement;
  if(!track||!track.dataset.dragging)return;
  delete track.dataset.dragging;
  displayPool(track,track.dataset.signature?JSON.parse(track.dataset.signature):{text:'— / —',fill:null});
 };
 const slider=key=>element('input',{type:'range',min:0,max:100,step:1,value:percentages[key]??100,
  class:'character-pool-slider','aria-label':key+' %','data-pool-slider':'',
  oninput:e=>{
   const input=e.target,track=input.parentElement;
   track.dataset.dragging='true';
   track.querySelector('[data-pool-fill]').style.width=input.value+'%';
   track.querySelector('[data-pool-value]').textContent=input.value+'%';
   input.setAttribute('aria-valuetext',input.value+'%');
  },
  onchange:e=>{
   endPreview(e.target);
   onChange(key,Number(e.target.value));
  },
  onpointerup:e=>endPreview(e.target),onpointercancel:e=>endPreview(e.target),onblur:e=>endPreview(e.target)
 });

 const bar=key=>element('div',{class:'character-pool'},[
  element('span',{class:'character-pool-label',text:key}),
  element('div',{class:'character-pool-track'+(onChange?' editable':''),'data-pool':key,...(!onChange?{role:'meter','aria-label':key,'aria-valuemin':'0','aria-valuemax':'100'}:{})},[
   element('span',{class:'character-pool-fill','data-pool-fill':''}),
   element('span',{class:'character-pool-value','data-pool-value':'',text:'— / —'}),
   ...(onChange?[slider(key)]:[])
  ])
 ]);
 return element('div',{id:'calculation-pools',class:'character-pools','aria-live':'polite'},[bar('HP'),bar('SP')]);
}
export function paintCharacterPools(node,pools){
 if(!node)return;
 for(const [key,current,maximum] of [['HP',pools?.hpCurrent,pools?.hpMax],['SP',pools?.spCurrent,pools?.spMax]]){
  const track=node.querySelector('[data-pool="'+key+'"]');if(!track||track.dataset.dragging)continue;
  const p=poolPresentation(current,maximum),signature=JSON.stringify(p);
  if(track.dataset.signature===signature)continue;
  track.dataset.signature=signature;displayPool(track,p);
 }
}
