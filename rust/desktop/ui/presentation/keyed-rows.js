// Preserve connected controls while their identity and presentation remain
// unchanged. Only insert/move/remove rows whose structure actually changed.
export function reconcileKeyedRows(container, entries, previous, create, update){
 const wanted=new Set(entries.map(entry=>entry.key));
 const next=new Map();
 for(const [key,record] of previous)if(!wanted.has(key))record.node.remove();
 let cursor=container.firstChild;
 for(const entry of entries){
   let record=previous.get(entry.key);
   if(!record){
     record={node:create(entry),entry};
   }
   update(record,entry);
   record.entry=entry;
   if(record.node!==cursor)container.insertBefore(record.node,cursor);
   cursor=record.node.nextSibling;
   next.set(entry.key,record);
 }
 // Loading/diagnostic placeholder text can precede the first real render.
 while(cursor){const node=cursor;cursor=cursor.nextSibling;node.remove();}
 return next;
}
