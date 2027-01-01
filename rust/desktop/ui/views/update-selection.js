// Render the native UpdateChoice tree. Selection and dependency expansion
// live in the native plan; the renderer sends just the choice ID and intent.
export function updateSelectionView({rows,el,t,onToggle}){
 const item=row=>{
  const check=el('input',{
   type:'checkbox',checked:row.checked,disabled:row.disabled,
   'aria-label':row.change==null?t(row.label):row.label,'data-update-id':row.id,
   onchange:e=>onToggle(row.id,e.target.checked)
  });
  check.indeterminate=row.indeterminate;
  const status=row.change?el('span',{class:'muted',text:t('workspace.updateFile.'+row.change)}):null;
  return el('li',{},[
   el('label',{class:'check',...(row.atomic?{title:t('workspace.updateAtomicGroup')}:{})},
    [check,el('span',{class:'update-choice-label',text:row.change==null?t(row.label):row.label}),...(status?[status]:[])]),
   ...(row.children.length?[el('ul',{class:'update-choice-list'},row.children.map(item))]:[])
  ]);
 };
 return el('ul',{class:'update-choice-list update-choice-root','aria-label':t('workspace.updateFiles')},rows.map(item));
}
