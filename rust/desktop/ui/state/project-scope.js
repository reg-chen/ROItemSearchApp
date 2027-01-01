// Project-owned registries are declared with the state, not manually listed
// at each close path. A key may identify a project or a project/slot pair.
export function createProjectScope(){
 const releases=[];
 function map({slot=false,dispose=()=>{}}={}){
  const entries=new class extends Map {
   delete(key){if(this.has(key))dispose(this.get(key));return super.delete(key);}
   clear(){for(const value of this.values())dispose(value);super.clear();}
   set(key,value){if(this.has(key)&&this.get(key)!==value)dispose(this.get(key));return super.set(key,value);}
  }();
  const owner=key=>slot?String(key).split(':',1)[0]:String(key);
  releases.push(id=>{for(const key of entries.keys())if(owner(key)===String(id))entries.delete(key);});
  return entries;
 }
 return {map,register:release=>releases.push(release),release:id=>{for(const release of releases)release(id);}};
}
export function disposeTimer(entry){
 if(entry?.timer!=null)clearTimeout(entry.timer);
}
export function clearEffectPreview(state){
 disposeTimer(state.projection.effectPreview);state.projection.effectPreview=null;
}
export function clearProjectSelection(state){
 Object.assign(state.selection,{slot:null,socket:null,preview:null,effectFocus:null});
 clearEffectPreview(state);
}
export function releaseProject(state,project){
 state.projectScope.release(project.id);
 state.catalog.generatedNotes.delete(project);
 for(const key of ['activeEnchant','activeLapine'])if(state.catalog[key]?.project===project)state.catalog[key]=null;
 if(state.projection.effectPreview?.project===project)clearEffectPreview(state);
 if(state.selection.effectFocus?.projectId===project.id)state.selection.effectFocus=null;
}
