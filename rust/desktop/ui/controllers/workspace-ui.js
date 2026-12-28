// Shared DOM builders and current-locale text helpers.
import {translate} from '../presentation/strings.js';
import {parseOfficialId} from '../state/workspace.js';

export function createWorkspaceUi({state}){
  const t=(key,params)=>translate(state.settings.locale,key,params);
  const $=id=>document.getElementById(id);
  function element(tag,props={},children=[]) {
    const node=document.createElement(tag);
    for(const [key,val] of Object.entries(props)) {
      if(key==='text') node.textContent=val;
      else if(key==='class') node.className=val;
      else if(key.startsWith('on')) node.addEventListener(key.slice(2),val);
      else if(key==='value') node.value=val;
      else if(key==='checked'||key==='disabled'||key==='open') node[key]=val;
      else node.setAttribute(key,val);
    }
    node.append(...children);
    return node;
  }
  const button=(label,action,disabled=false)=>element('button',{type:'button',text:label,onclick:action,disabled});
  const title=key=>element('h2',{text:t(key)});
  const heading=key=>element('h3',{text:t(key)});
  function numberField(label,value,onChange,min=0,max=999999999) {
    return element('label',{class:'field'},[
      element('span',{text:label}),
      element('input',{type:'number',min,max,step:1,value:value??'',onchange:e=>{
        const x=e.target; if(x.validity.valid) onChange(x.value===''?null:Number(x.value));
      }})
    ]);
  }
  function idField(label,value,onChange) {
    return element('label',{class:'field'},[
      element('span',{text:label}),
      element('input',{type:'text',inputmode:'numeric',value:value??'',oninput:e=>e.target.setCustomValidity(''),onchange:e=>{
        try{onChange(parseOfficialId(e.target.value));}catch{e.target.setCustomValidity(t('invalidOfficialId')); e.target.reportValidity();}
      }})
    ]);
  }
  function check(label,checked,change,disabled=false){
    return element('label',{class:'check'},[element('input',{type:'checkbox',checked,disabled,onchange:e=>change(e.target.checked)}),document.createTextNode(label)]);
  }
  function notice(){
    return element('div',{class:'notice'},[element('strong',{text:t('pending')}),document.createTextNode(t('pendingDetail'))]);
  }

  return {
   $,
   button,
   check,
   element,
   notice,
   numberField,
   t,
   title
  };
}
