// Narrow renderer-to-host command map. No caller can supply a filesystem path,
// execution command, plugin capability or arbitrary command name through this adapter.
export function createNativeHost(invoke){
  if(typeof invoke!=='function')throw new TypeError('Native invoke unavailable');
  const call=async(command,args={})=>{
    try{return await invoke(command,args);}
    catch(error){throw new Error(typeof error==='string'?error:error?.message??'Native host operation failed');}
  };
  return Object.freeze({
    status:()=>call('host_status'),
    selectCatalog:()=>call('catalog_select'),
    openProject:()=>call('project_open'),
    diagnoseProject:()=>call('project_diagnose'),
    saveProject:(id,draft)=>call('project_save',{id,draft}),
    duplicateProject:id=>call('project_duplicate',{id}),
    closeProject:id=>call('project_close',{id}),
    jobTree:jobId=>call('job_tree',{jobId}),
    search:request=>call('catalog_search',{request}),
    skills:Object.freeze({
      rows:()=>call('skill_rows'),
      official:id=>call('skill_official',{id}),
      set:(id,name,spec)=>call('skill_set',{id,name,spec}),
      remove:id=>call('skill_remove',{id}),
      restore:id=>call('skill_restore',{id})
    }),
    query:Object.freeze({
      targets:request=>call('catalog_targets',{request}),
      routes:request=>call('catalog_routes',{request}),
      detail:request=>call('catalog_detail',{request})
    }),
    replay:Object.freeze({
      open:()=>call('replay_open'),
      query:request=>call('replay_query',{request}),
      packetDetail:request=>call('replay_packet',{request}),
      close:id=>call('replay_close',{id})
    }),
    equipment:Object.freeze({
      preview:request=>call('equipment_enhancement_preview',{request}),
      open:(slot,player)=>call('equipment_open',{slot,player}),
      save:(slot,piece,player)=>call('equipment_save',{slot,piece,player})
    })
  });
}
