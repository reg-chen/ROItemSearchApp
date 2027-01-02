import {readLocale} from '../presentation/locale-preference.js';
import {officialId,officialMonsterId} from '../state/catalog-identity.js';
import {workspacePrompt,choosePngReportStyle} from '../presentation/confirmation.js';
import {renderProjectImage} from '../presentation/project-image.js';
// Narrow renderer-to-host command map. No caller can supply a filesystem path,
// execution command, plugin capability or arbitrary command name through this adapter.
export function createNativeHost(invoke,renderPng=renderProjectImage,chooseLayout=choosePngReportStyle){
  if(typeof invoke!=='function')throw new TypeError('Native invoke unavailable');
  const call=async(command,args={})=>{
    try{return await invoke(command,args);}
    catch(error){const failure=new Error(typeof error==='string'?error:error?.message??'Native host operation failed');if(Array.isArray(error?.issues))failure.issues=error.issues;throw failure;}
  };
  async function finishSave(result,locale,cover,preselected){
    if(!result?.token)return result;
    let image,originalCover,mode;
    const finish=(image,extra={})=>call('project_finish_png',{token:result.token,image,...extra});
    try{
      if(!result.report&&!cover)throw new Error('Missing project image report');
      const choice=preselected??await chooseLayout(locale,!!cover);
      if(!choice){await finish(null);return null;}
      const {style,mode:content}=typeof choice==='string'?{style:choice,mode:'report'}:choice;
      mode=content;
      if(!['report','combined','custom'].includes(mode))throw Error('Unknown project image content');
      if(mode!=='report'){
        if(!cover)throw Error('Missing selected custom cover');
        originalCover=typeof cover==='function'?await cover():cover;
      }
      if(mode==='custom')image=originalCover;
      else{
        if(!result.report)throw Error(result.report_error||'Missing project image report');
        image=await renderPng(result.report,locale,style,mode==='combined'?originalCover:null);
      }
    }catch(error){await finish(null);throw error;}
    const saved=await finish(image,mode==='custom'?{customOnly:true}:mode==='combined'?{originalCover}:{});
    if(!saved?.id)throw new Error('Project PNG was not saved');
    return saved;
  }
  const compareBaseline=(source,synchronized)=>call('damage_baseline_sync',{source,synchronized});
  const budgetBegin=()=>call('budget_trial_begin');
  const budgetCancel=runId=>call('budget_trial_cancel',{runId});
  return Object.freeze({
    refinement:Object.freeze({
      options:()=>call('refinement_options'),
      rules:request=>call('refinement_rules',{request}),
      candidates:request=>call('refinement_candidates',{request}),
      budget:(request,runId=null)=>call('refinement_budget',{request,...(runId===null?{}:{runId})}),
      budgetBegin,budgetCancel
    }),
    updater:Object.freeze({check:programOnly=>call('updater_check',{programOnly}),toggle:(id,checked)=>call('updater_toggle',{id,checked}),apply:()=>call('updater_apply'),cancel:()=>call('updater_cancel')}),
    analysis:Object.freeze({available:true,compare:request=>call('project_compare',{request}),rotation:request=>call('project_rotation',{request}),rotationCatalog:jobId=>call('rotation_catalog',{jobId})}),
    damageBaseline:Object.freeze({restore:()=>call('damage_baseline_restore'),save:source=>call('damage_baseline_save',{source}),sync:source=>compareBaseline(source,true),compare:source=>compareBaseline(source,false)}),
    defenseBaseline:Object.freeze({restore:()=>call('defense_baseline_restore'),save:source=>call('defense_baseline_save',{source}),compare:source=>call('defense_baseline_compare',{source})}),
    toolWindow:Object.freeze({open:(kind,workspace=null,player=null,refreshOnly=false,coverPreview=null)=>call('tool_window_open',{kind,workspace,player,refreshOnly,...(coverPreview?{coverPreview}:{})}),logUpdate:log=>call('tool_window_log_update',{log}),traceUpdate:trace=>call('tool_window_trace_update',{trace}),context:()=>call('tool_window_context'),requestRefresh:()=>call('tool_window_request_refresh'),ready:(background,locale)=>call('tool_window_ready',{background,locale}),close:()=>call('tool_window_close')}),
    petCatalog:()=>call('pet_catalog'),
    itemReference:Object.freeze({open:(id=null,{focusPrice=false}={})=>call('item_reference_open',{id,...(focusPrice?{focusPrice:true}:{})}),context:()=>call('item_reference_context'),search:(query,offset=0,category=null,slot=null,weaponClass=null)=>call('item_reference_search',{query,offset,category,...(slot==null?{}:{slot}),...(weaponClass==null?{}:{weaponClass})}),detail:id=>call('item_reference_detail',{id}),relatedScope:(active,windowGeneration)=>call('item_reference_related_scope',{active,windowGeneration}),related:(id,offset=0)=>call('item_reference_related',{id,offset}),relatedOpen:(id,kind,targetId,routeId)=>call('item_reference_related_open',{id,kind,targetId,routeId}),ready:(background,locale)=>call('item_reference_ready',{background,locale})}),
    monsterWindow:Object.freeze({open:scope=>call('monster_window_open',{scope}),context:()=>call('monster_window_context'),mode:(token,mode)=>call('monster_window_mode',{token,mode}),search:(token,query)=>call('monster_window_search',{token,query,locale:readLocale()}),locations:(token,kind,id)=>call('monster_window_locations',{token,kind,id,locale:readLocale()}),presets:token=>call('monster_window_presets',{token,locale:readLocale()}),lookup:(token,id,fresh)=>call('monster_window_lookup',{token,id,fresh,locale:readLocale()}),drops:(token,id,fresh=false)=>call('monster_window_drops',{token,id,fresh}),save:(token,saveToken,accepted)=>call('monster_window_save',{token,saveToken,accepted}),submit:(token,id,manual=null,detach=false)=>call('monster_window_submit',manual===null?{token,id}:{token,id,manual,...(detach?{detach:true}:{})}),pending:token=>call('monster_window_pending',{token}),finish:(token,accepted)=>call('monster_window_finish',{token,accepted}),ready:(background,locale)=>call('monster_window_ready',{background,locale}),close:()=>call('monster_window_close')}),
    skillTreeWindow:Object.freeze({open:scope=>call('skill_tree_window_open',{scope}),context:()=>call('skill_tree_window_context'),icons:(token,ids)=>call('skill_tree_window_icons',{token,ids}),edit:(token,id,delta)=>call('skill_tree_window_edit',{token,id,delta}),exportAllocation:token=>call('skill_tree_window_export',{token}),finishExport:(token,pngToken,image)=>call('skill_tree_window_finish_export',{token,pngToken,image}),importAllocation:token=>call('skill_tree_window_import',{token}),applyImport:(token,accepted)=>call('skill_tree_window_apply_import',{token,accepted}),pending:token=>call('skill_tree_window_pending',{token}),finish:(token,accepted)=>call('skill_tree_window_finish',{token,accepted}),ready:(background,locale)=>call('skill_tree_window_ready',{background,locale}),close:()=>call('skill_tree_window_close')}),
    workspacePrompt,
    status:()=>call('host_status'),
    batch:Object.freeze({scan:(mode,player)=>call('batch_scan',{mode,player}),execute:id=>call('batch_execute',{id}),cancel:id=>call('batch_cancel',{id})}),
    mainWindowTitle:locale=>call('main_window_title',{locale}),
    about:()=>call('desktop_about'),
    mainWindowReady:background=>call('main_window_ready',{background}),
    selectCatalog:()=>call('catalog_select'),
    openProject:()=>call('project_open'),
    restoreWorkspace:()=>call('workspace_restore'),
    closeWorkspace:(request,updateId=null)=>call('workspace_close',{request,updateId}),
    cancelWorkspaceClose:updateId=>call('workspace_close_cancel',{updateId}),
    newProject:()=>call('project_new'),
    importRrf:()=>call('project_import_rrf'),
    reviewRrf:(id,draft)=>call('project_review_rrf',{id,draft}),
    customCover:id=>call('project_custom_cover',{id}),
    saveCurrent:async(id,draft,locale,cover=null)=>finishSave(await call('project_save_current',{id,draft,...(cover?{customCover:true}:{})}),locale,cover),
    exportRoc:(id,draft)=>call('project_export_roc',{id,draft}),
    names:ids=>call('catalog_names',{ids}),
    monsterNames:ids=>call('monster_names',{ids,locale:readLocale()}),
    runeChoices:()=>call('rune_choices'),
    buffs:()=>call('buff_choices'),
    triggers:draft=>call('available_attack_triggers',{draft}),
    diagnoseProject:()=>call('project_diagnose'),
    saveProject:async(id,draft,preferredName=null,locale,cover=null,format='json')=>{
      // Choose image content before Windows opens its native Save As dialog.
      // Cancel before reserving a path or preparing a native save token.
      const choice=format==='png'?await chooseLayout(locale,!!cover):undefined;
      if(format==='png'&&!choice)return null;
      return finishSave(await call('project_save',{id,draft,preferredName,format,...(cover?{customCover:true}:{})}),locale,cover,choice);
    },
    duplicateProject:id=>call('project_duplicate',{id}),
    closeProject:id=>call('project_close',{id}),
    jobTree:jobId=>call('job_tree',{jobId}),
    monsterSnapshot:id=>call('monster_snapshot',{id}),
    // Provider-neutral reference API. Preserve each native window's scoped
    // command and its ACL; the caller never supplies an arbitrary URL.
    database:Object.freeze({
      open:({kind,id,provider=null,scope='workspace',token=null})=>{
        id=kind==='monster'?officialMonsterId(id):officialId(id);
        if(!id)throw new TypeError('Invalid database reference ID');
        if(scope==='itemReference'&&kind==='item')return call('item_reference_link',{id});
        if(scope==='monsterWindow'&&kind==='monster'&&token!=null)return call('monster_window_link',{token,id,provider});
        if(scope==='workspace')return call('divine_pride_open',{kind,id,provider});
        throw new TypeError('Invalid database reference scope');
      },
      preferences:(action,key=null,remember=null,provider=null)=>call('divine_pride_preferences',{action,key,remember,provider}),
      config:()=>call('divine_pride_config'),
      lookup:(id,fresh=false)=>call('divine_pride_monster',{id,fresh})
    }),
    skillAllocation:(jobId,levels,id=null,desired=null)=>call('skill_allocation_view',{jobId,levels,id,desired}),
    search:request=>call('catalog_search',{request}),
    choices:request=>call('catalog_choices',{request}),
    characterStats:(draft,id=null)=>call('character_stats',{draft,id}),
    betelgeuseReduction:(stars,souls)=>call('betelgeuse_reduction',{stars,souls}),
    enchantSlots:ids=>call('enchant_slots',{ids}),
    lapineTargets:ids=>call('lapine_targets',{ids}),
    queryWindow:Object.freeze({
      open:(kind,token,scope=null,lapineScope=null,menuScopes=null,budgetInitial=null)=>call('query_window_open',{request:{kind,token,scope,lapineScope,menuScopes,budgetInitial}}),
      context:()=>call('query_window_context'),ready:(background,locale)=>call('query_window_ready',{background,locale}),close:()=>call('query_window_close'),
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
      labels:()=>call('skill_labels'),
      official:id=>call('skill_official',{id}),
      set:(id,name,spec)=>call('skill_set',{id,name,spec}),
      remove:id=>call('skill_remove',{id}),
      restore:id=>call('skill_restore',{id})
    }),
    query:Object.freeze({
      targets:request=>call('catalog_targets',{request}),
      routes:request=>call('catalog_routes',{request}),
      detail:request=>call('catalog_detail',{request}),
      openBudget:(targetId,routeId,rowId=null)=>call('enchant_budget_open',{targetId,routeId,rowId}),
      budget:(request,runId=null)=>call('catalog_enchant_budget',{request,...(runId===null?{}:{runId})}),
      budgetBegin,budgetCancel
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
