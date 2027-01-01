import {normalizeLocale,translate} from './strings.js';
// Shared themed context menu: all entries are explicit renderer actions.
// No browser navigation, arbitrary IPC command, shell, or inspection menu.
let active=null;
export function closeContextMenu(restore=false){
 const old=active;if(!old)return;
 active=null;old.menu.remove();
 old.listeners.forEach(([target,type,fn])=>target.removeEventListener(type,fn));
 if(restore&&old.previous?.isConnected)old.previous.focus?.({preventScroll:true});
}
export function openContextMenu(event,items){
 event.preventDefault();event.stopPropagation();closeContextMenu();
 if(!items.length)return;
 const doc=event.target.ownerDocument??document;
 const previous=doc.activeElement,menu=doc.createElement('div');
 menu.className='ro-context-menu';menu.setAttribute('role','menu');
 const buttons=[];
 for(const item of items){
  if(item.separator){const divider=doc.createElement('hr');divider.setAttribute('role','separator');menu.append(divider);continue;}
  const b=doc.createElement('button');b.type='button';b.setAttribute('role','menuitem');b.textContent=item.label;b.disabled=!!item.disabled;
  b.addEventListener('click',()=>{if(b.disabled)return;closeContextMenu(true);void item.action?.();});
  buttons.push(b);menu.append(b);
 }
 (event.target.closest?.("dialog[open]")??doc.body).append(menu);
 const bounds=menu.getBoundingClientRect(),anchor=event.target.getBoundingClientRect?.();
 const x=event.clientX||anchor?.left||8,y=event.clientY||anchor?.bottom||8;
 menu.style.left=Math.max(4,Math.min(x,innerWidth-bounds.width-4))+'px';
 menu.style.top=Math.max(4,Math.min(y,innerHeight-bounds.height-4))+'px';
 const enabled=()=>buttons.filter(b=>!b.disabled);
 const key=e=>{
  if(e.key==='Escape'){e.preventDefault();closeContextMenu(true);return;}
  if(e.key==='Tab'){closeContextMenu(true);return;}
  if(!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;
  e.preventDefault();const choices=enabled(),index=choices.indexOf(doc.activeElement);
  if(!choices.length)return;
  choices[e.key==='Home'?0:e.key==='End'?choices.length-1:(index+(e.key==='ArrowDown'?1:-1)+choices.length)%choices.length].focus();
 };
 const outside=e=>{if(!menu.contains(e.target))closeContextMenu();};
 const dismiss=()=>closeContextMenu();
 const listeners=[[doc,'pointerdown',outside],[doc,'keydown',key],[globalThis,'blur',dismiss],[globalThis,'resize',dismiss]];
 for(const [target,type,fn] of listeners)target.addEventListener(type,fn);
 active={menu,previous,listeners};enabled()[0]?.focus({preventScroll:true});
}
export function installContextMenus(doc=globalThis.document){
 if(!doc?.documentElement)return;
 const t=key=>{let locale;try{locale=localStorage.getItem('ro-desktop-locale-v1');}catch{}return translate(normalizeLocale(locale),key);};
 doc.addEventListener('contextmenu',event=>{
  if(event.defaultPrevented)return;
  const target=event.target;
  const editable=target.closest?.('textarea,input:not([type]),input[type="text"],input[type="search"],input[type="number"],input[type="password"],[contenteditable="true"]');
  const output=target.closest?.('.native-textbox,.analysis-table-wrap,.query-description,.query-log-pane,[data-selectable-output]');
  const selection=doc.getSelection();
  const isText=editable&&editable.type!=='number'&&editable.type!=='password';
  const selected=isText?editable.selectionStart!==editable.selectionEnd:!!selection?.toString();
  const writable=!!editable&&!editable.readOnly&&!editable.disabled;
  const entries=[];
  const focus=()=>editable?.focus({preventScroll:true});
  const command=op=>{focus();doc.execCommand(op);};
  if(editable){
   if(writable&&isText)entries.push({label:t('context.cut'),disabled:!selected,action:()=>command('cut')});
   entries.push({label:t('context.copyText'),disabled:!selected,action:()=>command('copy')});
   if(writable)entries.push({label:t('context.paste'),action:async()=>{focus();try{const value=await navigator.clipboard.readText();if(doc.activeElement===editable&&editable.isConnected)doc.execCommand('insertText',false,value);}catch{/* No clipboard access without trusted user interaction. */}}});
   entries.push({label:t('context.selectAll'),action:()=>{focus();editable.select?.();}});
  }else if(output||selected){
   entries.push({label:t('context.copyText'),disabled:!selected,action:()=>doc.execCommand('copy')});
   if(output)entries.push({label:t('context.selectAll'),action:()=>{const range=doc.createRange();range.selectNodeContents(output);selection?.removeAllRanges();selection?.addRange(range);}});
  }
  openContextMenu(event,entries);
 });
}
