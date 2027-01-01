// One HTML element builder for every renderer entry point. Keep event
// listeners and live form state separate from attribute strings.
const booleanProperties=new Map([
 ['checked','checked'],['disabled','disabled'],['open','open'],
 ['readOnly','readOnly'],['readonly','readOnly'],['inert','inert'],
 ['hidden','hidden'],['required','required'],['multiple','multiple'],
 ['selected','selected']
]);

export function element(tag,props={},children=[]){
 const node=document.createElement(tag);
 const liveValue=['input','select','textarea'].includes(tag.toLowerCase());
 for(const [key,value] of Object.entries(props)){
  if(value==null)continue;
  if(key==='text')node.textContent=value;
  else if(key==='class')node.className=value;
  else if(key.startsWith('on'))node.addEventListener(key.slice(2),value);
  else if(key==='hidden'&&value==='until-found')node.setAttribute(key,value);
  else if(booleanProperties.has(key)){
   // Both JS true and the HTML empty-string presence convention enable
   // boolean properties; false is genuinely false, not a present attribute.
   node[booleanProperties.get(key)]=value===false?false:value===''||Boolean(value);
  }else if(key==='value'&&liveValue){
   // A select can only resolve its value once its options exist.
   continue;
  }else node.setAttribute(key,value);
 }
 node.append(...children);
 if(liveValue&&props.value!=null)node.value=String(props.value);
 return node;
}

export const button=(text,action,disabled=false)=>element('button',{type:'button',text,onclick:action,disabled});
