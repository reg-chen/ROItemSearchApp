import {installContextMenus} from './context-menu.js';
// Select one read-only output pane, leaving native text editors and interactive
// controls untouched. Delegated events survive workspace/tool rerenders.
const paneSelector=[
  '.native-textbox','.analysis-table-wrap','.query-description',
  '.query-log-pane','.migration-list','.rotation-timeline',
  '[data-selectable-output]'
].join(',');
const interactive='input,textarea,select,button,a[href],[contenteditable]:not([contenteditable="false"]),[role="textbox"],[role="combobox"]';
const paneFor=node=>node?.closest?.(paneSelector)??null;
export function selectOutputPane(event, doc=globalThis.document){
  if(event.defaultPrevented||!event.ctrlKey||event.altKey||event.metaKey||event.shiftKey||event.key.toLowerCase()!=='a')return false;
  const active=doc.activeElement;
  if(active?.closest?.(interactive))return false;
  const pane=paneFor(active);
  if(!pane)return false;
  const selection=doc.getSelection();
  if(!selection)return false;
  const range=doc.createRange();range.selectNodeContents(pane);
  selection.removeAllRanges();selection.addRange(range);event.preventDefault();
  return true;
}
export function installScopedSelection(doc=globalThis.document){
  if(!doc?.documentElement)return;
  installContextMenus(doc);
  const makeFocusable=root=>{
    const panes=[...(root.matches?.(paneSelector)?[root]:[]),...Array.from(root.querySelectorAll?.(paneSelector)??[])];
    for(const pane of panes)if(!pane.hasAttribute('tabindex'))pane.setAttribute('tabindex','0');
  };
  makeFocusable(doc);
  // Only inspect newly inserted subtrees, not text or attribute changes.
  const observer=new MutationObserver(records=>{
    for(const record of records)for(const node of record.addedNodes)if(node.nodeType===1)makeFocusable(node);
  });
  observer.observe(doc.documentElement,{childList:true,subtree:true});
  doc.addEventListener('pointerdown',event=>{
    if(event.button!==0||event.target.closest?.(interactive))return;
    const pane=paneFor(event.target);
    if(pane&&doc.activeElement!==pane)pane.focus({preventScroll:true});
  });
  doc.addEventListener('keydown',event=>selectOutputPane(event,doc));
}
