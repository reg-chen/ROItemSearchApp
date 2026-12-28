// Narrow renderer-to-host command map. No caller can supply a filesystem path,
// execution command, plugin capability or arbitrary command name through this adapter.
export function createNativeHost(invoke){
  if(typeof invoke!=='function')throw new TypeError('Native invoke unavailable');
  const call=async(command,args={})=>{
    try{return await invoke(command,args);}
    catch(error){throw new Error(typeof error==='string'?error:error?.message??'Native host operation failed');}
  };
  return Object.freeze({
    analysis:Object.freeze({available:true,compare:request=>call('project_compare',{request}),rotation:request=>call('project_rotation',{request})}),
    toolWindow:Object.freeze({open:(kind,workspace=null,player=null)=>call('tool_window_open',{kind,workspace,player}),logUpdate:log=>call('tool_window_log_update',{log}),traceUpdate:trace=>call('tool_window_trace_update',{trace}),context:()=>call('tool_window_context'),requestRefresh:()=>call('tool_window_request_refresh'),ready:background=>call('tool_window_ready',{background}),close:()=>call('tool_window_close')}),
    status:()=>call('host_status'),
    batch:Object.freeze({scan:(mode,player)=>call('batch_scan',{mode,player}),execute:id=>call('batch_execute',{id}),cancel:id=>call('batch_cancel',{id})}),
    mainWindowTitle:locale=>call('main_window_title',{locale}),
    about:()=>call('desktop_about'),
    mainWindowReady:background=>call('main_window_ready',{background}),
    selectCatalog:()=>call('catalog_select'),
    openProject:()=>call('project_open'),
    restoreWorkspace:()=>call('workspace_restore'),
    closeWorkspace:request=>call('workspace_close',{request}),
    newProject:()=>call('project_new'),
    saveCurrent:(id,draft)=>call('project_save_current',{id,draft}),
    exportRoc:(id,draft)=>call('project_export_roc',{id,draft}),
    exportPng:id=>call('project_export_png',{id}),
    names:ids=>call('catalog_names',{ids}),
    monsterNames:ids=>call('monster_names',{ids}),
    runeChoices:()=>call('rune_choices'),
    buffs:()=>call('buff_choices'),
    triggers:draft=>call('available_attack_triggers',{draft}),
    diagnoseProject:()=>call('project_diagnose'),
    saveProject:(id,draft)=>call('project_save',{id,draft}),
    duplicateProject:id=>call('project_duplicate',{id}),
    closeProject:id=>call('project_close',{id}),
    jobTree:jobId=>call('job_tree',{jobId}),
    monsterSnapshot:id=>call('monster_snapshot',{id}),
    skillAllocation:(jobId,levels,id=null,desired=null)=>call('skill_allocation_view',{jobId,levels,id,desired}),
    search:request=>call('catalog_search',{request}),
    choices:request=>call('catalog_choices',{request}),
    characterStats:(draft,id=null)=>call('character_stats',{draft,id}),
    betelgeuseReduction:(stars,souls)=>call('betelgeuse_reduction',{stars,souls}),
    enchantSlots:ids=>call('enchant_slots',{ids}),
    queryWindow:Object.freeze({
      open:(kind,token,scope=null,lapineScope=null,menuScopes=null)=>call('query_window_open',{kind,token,scope,lapineScope,menuScopes}),
      context:()=>call('query_window_context'),ready:background=>call('query_window_ready',{background}),close:()=>call('query_window_close'),
      submit:(token,selection)=>call('query_window_submit',{token,selection}),
      apply:(token,draft)=>call('query_window_apply',{token,draft}),
      finish:(token,success,message='')=>call('query_window_finish',{token,success,message})
    }),
    lapine:Object.freeze({
      profile:(targetId,routeId)=>call('lapine_profile',{targetId,routeId}),
      roll:(targetId,routeId,key)=>call('lapine_roll',{targetId,routeId,key}),
      save:(targetId,routeId,key,profile,confirmOverflow=false)=>call('lapine_profile_save',{targetId,routeId,key,profile,confirmOverflow}),
      reload:()=>call('lapine_profile_reload'),
      preview:(targetId,routeId,key,profile)=>call('lapine_profile_preview',{targetId,routeId,key,profile})
    }),
    itemSources:ids=>call('item_sources',{ids}),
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
      refresh:request=>call('replay_refresh',{request}),
      query:request=>call('replay_query',{request}),
      packetDetail:request=>call('replay_packet',{request}),
      close:id=>call('replay_close',{id})
    }),
    functions:Object.freeze({catalog:()=>call('function_catalog'),generate:(id,args)=>call('function_generate',{id,args}),preview:source=>call('function_preview',{source})}),
    presets:Object.freeze({list:slot=>call('preset_list',{slot}),remove:(slot,name)=>call('preset_delete',{slot,name})}),
    categoryPreset:Object.freeze({open:(kind,name)=>call('category_preset_open',{kind,name}),save:(preset,suggestedName,replace=false,legacyName=null)=>call('category_preset_save',{preset,suggestedName,replace,legacyName})}),
    equipment:Object.freeze({
      preview:request=>call('equipment_enhancement_preview',{request}),
      open:(slot,player,name)=>call('equipment_open',{slot,player,name}),
      save:(slot,piece,player,suggestedName,replace=false,legacyName=null)=>call('equipment_save',{slot,piece,player,suggestedName,replace,legacyName})
    })
  });
}
