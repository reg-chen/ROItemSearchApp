// Standalone tools render directly into their own native WebView document.
// The dialog path is retained only for browser preview and editor-bound use.
export function toolSurface(element,{hostContainer=null,onClose=null,className='analysis-dialog',label}){
  const node=element(hostContainer?'section':'dialog',{class:hostContainer?'native-tool-surface '+className:className,'aria-label':label});
  return {
    node,
    mount(){if(hostContainer)hostContainer.replaceChildren(node);else document.body.append(node);},
    show(){if(!hostContainer)node.showModal();},
    close(){
      if(!hostContainer){node.close();return;}
      node.dispatchEvent(new Event('close'));onClose?.();
    }
  };
}
