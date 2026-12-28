// Exact game-oriented 6×4 quick-navigation order from ItemSearchApp.py.
// This is a hover popup (with accessible button/keyboard activation), not a
// select control. Use the top layer so the narrow equipment panel cannot clip it.
export const PART_NAV_ROWS=Object.freeze([
 [10,11,41,42],[12,2,43,30],[4,3,31,32],
 [5,6,44,33],[7,8,34,35],[100,101,102,110]
]);
let flashSerial=0;
let flashed=null;
export function jumpToEquipment(slot,doc=globalThis.document){
 const target=doc.getElementById('equip-'+slot),panel=target?.closest('.panel-body');
 if(!target||!panel)return;
 const serial=++flashSerial;
 if(flashed){flashed.classList.remove('part-nav-flash');flashed=null;}
 const header=panel.querySelector('.equipment-top'),top=Math.max(0,Math.min(panel.scrollHeight-panel.clientHeight,panel.scrollTop+target.getBoundingClientRect().top-panel.getBoundingClientRect().top-(header?.offsetHeight??0)-8));
 let timer;
 const flash=()=>{
   panel.removeEventListener('scrollend',flash);clearTimeout(timer);
   if(serial!==flashSerial||!target.isConnected)return;
   flashed=target;target.classList.add('part-nav-flash');
   setTimeout(()=>{if(serial===flashSerial){target.classList.remove('part-nav-flash');flashed=null;}},1700);
 };
 if(Math.abs(panel.scrollTop-top)<1){flash();return;}
 panel.addEventListener('scrollend',flash,{once:true});
 timer=setTimeout(flash,650);
 panel.scrollTo({top,behavior:globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches?'instant':'smooth'});
}
export function partNavigation({element,t,slots,jump=jumpToEquipment}){
 const allowed=new Set(slots.map(slot=>Number(slot.id)));
 const rows=PART_NAV_ROWS.map(row=>row.filter(id=>allowed.has(id))).filter(row=>row.length);
 const menu=element('div',{class:'part-nav-popup',popover:'auto','aria-label':t('workspace.quickPart')});
 const trigger=element('button',{type:'button',class:'part-nav-trigger',text:t('workspace.quickPart'),'aria-expanded':'false','aria-controls':'part-nav-popup'});
 menu.id='part-nav-popup';
 let opened=false,timer;
 const visible=()=>opened;
 const place=()=>{
  const rect=trigger.getBoundingClientRect(),w=menu.offsetWidth,h=menu.offsetHeight;
  menu.style.left=Math.max(8,Math.min(rect.left,globalThis.innerWidth-w-8))+'px';
  menu.style.top=Math.max(8,rect.bottom+2+h<=globalThis.innerHeight-8?rect.bottom+2:rect.top-h-2)+'px';
 };
 const show=()=>{
  clearTimeout(timer);
  if(!trigger.isConnected||visible())return;
  opened=true;
  trigger.setAttribute('aria-expanded','true');
  if(typeof menu.showPopover==='function')menu.showPopover();
  else menu.classList.add('fallback-open');
  place();
 };
 const hide=()=>{
  clearTimeout(timer);
  if(!visible())return;
  opened=false;trigger.setAttribute('aria-expanded','false');
  if(typeof menu.hidePopover==='function'&&menu.matches(':popover-open'))menu.hidePopover();
  menu.classList.remove('fallback-open');
 };
 const leave=()=>{clearTimeout(timer);timer=setTimeout(()=>{if(!trigger.matches(':hover')&&!menu.matches(':hover')&&!menu.contains(document.activeElement))hide();},150);};
 for(const row of rows){
  const line=element('div',{class:'part-nav-row'},row.map(id=>element('button',{type:'button',text:t('slot.'+id),onclick:()=>{hide();jump(id);}})));
  menu.append(line);
 }
 trigger.addEventListener('pointerenter',show);
 trigger.addEventListener('pointerleave',leave);
 trigger.addEventListener('click',e=>{if(e.detail===0&&visible())menu.querySelector('button')?.focus();else show();});
 menu.addEventListener('pointerenter',()=>clearTimeout(timer));
 menu.addEventListener('pointerleave',leave);
 menu.addEventListener('focusout',leave);
 menu.addEventListener('toggle',e=>{if(e.newState==='closed'){opened=false;trigger.setAttribute('aria-expanded','false');}});
 menu.addEventListener('keydown',e=>{if(e.key==='Escape'){e.preventDefault();hide();trigger.focus();}});
 return element('div',{class:'part-nav'},[trigger,menu]);
}
