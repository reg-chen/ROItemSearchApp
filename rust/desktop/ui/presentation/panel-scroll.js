// Preserve the visible equipment row rather than an obsolete absolute offset
// when a rebuild or evaluated note/attachment changes the heights above it.
export function captureEquipmentScroll(panel){
 if(panel?.dataset.tab!=='equipment')return null;
 const top=panel.scrollTop;
 if(top<=0)return {top};
 const edge=panel.getBoundingClientRect().top+panel.clientTop;
 const row=[...panel.querySelectorAll('.equipment-row[id]')].find(node=>node.getBoundingClientRect().bottom>edge);
 return row?{top,id:row.id,offset:row.getBoundingClientRect().top-edge}:{top};
}
export function restoreEquipmentScroll(panel,anchor){
 if(panel?.dataset.tab!=='equipment'||!anchor)return;
 const row=anchor.id?[...panel.querySelectorAll('.equipment-row[id]')].find(node=>node.id===anchor.id):null;
 const edge=panel.getBoundingClientRect().top+panel.clientTop;
 const top=row?panel.scrollTop+row.getBoundingClientRect().top-edge-anchor.offset:anchor.top;
 // Avoid an unnecessary assignment (and cancellation of deliberate smooth
 // quick-navigation scrolling) if native scroll anchoring already did it.
 const next=Math.max(0,Math.min(panel.scrollHeight-panel.clientHeight,top));
 if(Math.abs(panel.scrollTop-next)>0.5)panel.scrollTop=next;
}
export function updateEquipmentSearchScope(panel,slot,socket){
 if(panel?.dataset.tab!=='equipment')return;
 for(const field of panel.querySelectorAll('[data-search-slot]')){
  field.classList.toggle('active',slot!==null&&field.dataset.searchSlot===String(slot)&&field.dataset.searchSocket===(socket==null?'':String(socket)));
 }
}
