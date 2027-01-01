// One shared menu policy for all toolbar details, including the tool menu.
export function dismissToolbarMenus(toolbar,target=null){
 const keep=target?.closest?.('details.tools-menu');
 for(const node of toolbar.querySelectorAll('details.tools-menu[open]')){
   if(node!==keep)node.open=false;
 }
}
export function bindToolbarMenus(toolbar,document){
 document.addEventListener('pointerdown',event=>dismissToolbarMenus(toolbar,event.target));
 document.addEventListener('focusin',event=>dismissToolbarMenus(toolbar,event.target));
 toolbar.addEventListener('toggle',event=>{
   if(event.target.matches?.('details.tools-menu')&&event.target.open)dismissToolbarMenus(toolbar,event.target);
 },true);
 document.addEventListener('keydown',event=>{
   if(event.key!=='Escape')return;
   const open=toolbar.querySelector('details.tools-menu[open]');
   if(!open)return;
   dismissToolbarMenus(toolbar);open.querySelector('summary')?.focus();
   event.preventDefault();
 });
}
