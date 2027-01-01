use ro_core::core::io::catalog_search::SearchRequest;
use ro_core::legality::{PlacementMode, Player};
use ro_host_core::{
    persistence::{
        Draft, EnchantApplyContext, EnchantPatch, EnchantSelection, EquipmentDraft, Persistence,
    },
    startup::LoadedData,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::{
    io::{BufRead, Write},
    path::PathBuf,
};
fn arg<T: DeserializeOwned>(v: &Value, key: &str) -> Result<T, String> {
    serde_json::from_value(v.get(key).cloned().unwrap_or(Value::Null)).map_err(|e| e.to_string())
}
fn value<T: serde::Serialize>(v: T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}
fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    assert_eq!(
        args.len(),
        4,
        "data dir, opened project fixture, save-as path, preset path"
    );
    let data = LoadedData::load(&args[0], args[2].with_extension("skills.json")).unwrap();
    let mut skills = data.skills;
    let mut catalog =
        ro_host_core::catalog::CatalogService::load_with_runtime(&args[0], &data.runtime).unwrap();
    // Simulate only the platform window lifecycle/events; all query/application
    // and persistence operations below use real portable Rust services.
    let mut scope: Option<EnchantApplyContext> = None;
    let mut token = String::new();
    let mut selection: Option<Value> = None;
    let mut patch: Option<EnchantPatch> = None;
    let store = ro_host_core::preset_store::PresetStore::new(
        &args[3].parent().unwrap().join("equip_presets"),
    )
    .unwrap();
    let mut p = Persistence::new(data.persistence_catalogs);
    p.replace_runtime(Some(data.runtime));
    let mut pending_png = None;
    let mut next_png: u64 = 1;
    let mut batch = ro_host_core::batch_migration::BatchService::default();
    let input = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in input.lock().lines() {
        let message: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let a = &message["args"];
        let result = (|| -> Result<Value, String> {
            match message["command"].as_str().unwrap_or("") {
                "host_status" => Ok(
                    json!({"catalogReady":true,"skillsReady":true,"legacyCatalogReady":true,"equipmentReady":true,"replayReady":true}),
                ),
                "workspace_restore" | "main_window_title" => Ok(Value::Null),
                "desktop_about" => Ok(
                    json!({"version":"0.1.0","projectLicense":"GPL v3","thirdPartyLicenses":null}),
                ),
                "project_new" => value(p.new_project()?),
                "project_open" => value(p.open_project(&args[1], None)?),
                "project_custom_cover" => value(p.custom_cover_base64(&arg::<String>(a, "id")?)?),
                "project_save" => {
                    let id: Option<String> = arg(a, "id")?;
                    let d: Draft = arg(a, "draft")?;
                    if args[2].extension().is_some_and(|ext| ext == "png") {
                        let custom = a["customCover"].as_bool().unwrap_or(false);
                        let staged = p.stage_png_save(&args[2], id.as_deref(), &d, false)?;
                        let (prepared, result) =
                            staged.try_calculate(p.runtime().unwrap(), skills.rules());
                        let (report, report_error) = match result {
                            Ok(report) => (Some(report), None),
                            Err(error) if custom => (None, Some(error)),
                            Err(error) => return Err(error),
                        };
                        let token = next_png.to_string();
                        next_png += 1;
                        pending_png = Some((token.clone(), prepared));
                        Ok(
                            json!({"token":token,"report":report,"report_error":report_error,"custom_cover":custom}),
                        )
                    } else {
                        value(p.save_project(&args[2], id.as_deref(), &d, None)?)
                    }
                }
                "project_save_current" => {
                    let id: String = arg(a, "id")?;
                    let d: Draft = arg(a, "draft")?;
                    if let Some(path) = p.current_png_path(&id)? {
                        let custom = a["customCover"].as_bool().unwrap_or(false);
                        let staged = p.stage_png_save(&path, Some(&id), &d, true)?;
                        let (prepared, result) =
                            staged.try_calculate(p.runtime().unwrap(), skills.rules());
                        let (report, report_error) = match result {
                            Ok(report) => (Some(report), None),
                            Err(error) if custom => (None, Some(error)),
                            Err(error) => return Err(error),
                        };
                        let token = next_png.to_string();
                        next_png += 1;
                        pending_png = Some((token.clone(), prepared));
                        Ok(
                            json!({"token":token,"report":report,"report_error":report_error,"custom_cover":custom}),
                        )
                    } else {
                        value(p.save_current(&id, &d, None)?)
                    }
                }
                "project_finish_png" => {
                    let token: String = arg(a, "token")?;
                    if !pending_png
                        .as_ref()
                        .is_some_and(|(expected, _)| expected == &token)
                    {
                        return Err("unknown or expired project image save".into());
                    }
                    let (_, prepared) = pending_png.take().unwrap();
                    let image: Option<String> = arg(a, "image")?;
                    match image {
                        Some(image) => value(p.commit_png_base64_mode(
                            prepared,
                            &image,
                            a["customOnly"].as_bool(),
                            a["originalCover"].as_str(),
                        )?),
                        None => Ok(Value::Null),
                    }
                }
                "project_close" => {
                    let id: String = arg(a, "id")?;
                    p.release(&id);
                    Ok(Value::Null)
                }
                "project_duplicate" => {
                    let id: String = arg(a, "id")?;
                    value(p.duplicate(&id)?)
                }
                "catalog_search" => {
                    let r: SearchRequest = arg(a, "request")?;
                    value(p.runtime().unwrap().search(&r)?)
                }
                "catalog_choices" => {
                    let r: SearchRequest = arg(a, "request")?;
                    value(p.runtime().unwrap().search_choices(&r)?)
                }
                "betelgeuse_reduction" => value(ro_core::damage::betelgeuse_reduction(
                    arg(a, "stars")?,
                    arg(a, "souls")?,
                )?),
                "project_compare" => {
                    ro_host_core::analysis::compare(&p, skills.rules(), arg(a, "request")?)
                }
                "rotation_catalog" => value(ro_host_core::analysis::rotation_catalog(
                    p.runtime().unwrap(),
                    &skills,
                    arg(a, "jobId")?,
                )),
                "project_rotation" => {
                    ro_host_core::analysis::rotation(&p, skills.rules(), arg(a, "request")?)
                }
                "project_export_roc" => {
                    let id: Option<String> = arg(a, "id")?;
                    let d: Draft = arg(a, "draft")?;
                    let prepared =
                        ro_host_core::roc_export::prepare(&p, id.as_deref(), &d, skills.rules())
                            .map_err(|e| e.to_string())?;
                    prepared.write(&args[2].with_extension("roc"))?;
                    Ok(
                        json!({"hasUnexportableFormula":prepared.has_unexportable_formula,"issues":prepared.issues}),
                    )
                }
                "character_stats" => {
                    let d: Draft = arg(a, "draft")?;
                    let mut projection = ro_host_core::status_projection::project_live(
                        &p,
                        arg::<Option<String>>(a, "id")?.as_deref(),
                        &d,
                        skills.rules(),
                    )?;
                    skills.annotate_damage_choices(&mut projection.damage_skills);
                    value(projection)
                }
                "batch_scan" => {
                    use ro_host_core::batch_migration::BatchMode;
                    let mode: BatchMode = arg(a, "mode")?;
                    let player = Player {
                        job_id: arg(&a["player"], "jobId")?,
                        base_level: arg(&a["player"], "baseLevel")?,
                    };
                    let parent = args[3].parent().unwrap();
                    let folder = parent.join(match mode {
                        BatchMode::Projects => "projects",
                        BatchMode::Presets => "equip_presets",
                    });
                    value(batch.scan(&mut p, &folder, mode, player, None)?)
                }
                "batch_execute" => value(batch.execute(&mut p, arg(a, "id")?, None)?),
                "batch_cancel" => {
                    batch.cancel(arg(a, "id")?);
                    Ok(Value::Null)
                }
                "preset_list" => value(store.list(arg(a, "slot")?)?),
                "preset_delete" => {
                    store.delete(arg(a, "slot")?, a["name"].as_str().ok_or("missing name")?)?;
                    Ok(Value::Null)
                }
                "category_preset_open" => {
                    let kind = arg(a, "kind")?;
                    let slot = match a["kind"].as_str() {
                        Some("rune") => 100,
                        Some("pet") => 101,
                        Some("skill") => 102,
                        _ => return Err("unknown category".into()),
                    };
                    let name = a["name"].as_str().ok_or("missing name")?;
                    value(store.open_category(&p, slot, name, kind)?)
                }
                "category_preset_save" => {
                    let preset: ro_host_core::persistence::CategoryPresetDraft = arg(a, "preset")?;
                    let slot = match a["preset"]["kind"].as_str() {
                        Some("rune") => 100,
                        Some("pet") => 101,
                        Some("skill") => 102,
                        _ => return Err("unknown category".into()),
                    };
                    store.save_migrating(
                        slot,
                        a["suggestedName"].as_str().ok_or("missing name")?,
                        a["replace"].as_bool().unwrap_or(false),
                        a["legacyName"].as_str(),
                        |path| p.save_category_preset(path, &preset),
                    )?;
                    Ok(json!(true))
                }
                "function_catalog" => value(ro_host_core::function_catalog::catalog(
                    p.runtime().map(|r| &r.skills),
                )?),
                "function_generate" => value(ro_host_core::function_catalog::generate(
                    p.runtime().map(|r| &r.skills),
                    &arg::<String>(a, "id")?,
                    &arg::<Vec<ro_host_core::function_catalog::ArgumentInput>>(a, "args")?,
                )?),
                "function_preview" => value(ro_host_core::function_catalog::preview(
                    &arg::<String>(a, "source")?,
                )),
                "enchant_slots" => {
                    let ids: Vec<String> = arg(a, "ids")?;
                    let runtime = p.runtime().ok_or("runtime unavailable")?;
                    let mut out = std::collections::BTreeMap::new();
                    for id in ids {
                        let parsed = ro_core::core::entities::build::parse_official_id(&id)
                            .ok_or("invalid item identity")?;
                        out.insert(id, runtime.enchant_slot_hints(parsed.get()).to_vec());
                    }
                    value(out)
                }
                "lapine_targets" => {
                    let ids: Vec<String> = arg(a, "ids")?;
                    let runtime = p.runtime().ok_or("runtime unavailable")?;
                    let mut out = std::collections::BTreeMap::new();
                    for id in ids {
                        let parsed = ro_core::core::entities::build::parse_official_id(&id)
                            .ok_or("invalid item identity")?;
                        out.insert(id, runtime.lapine_target_hint(parsed.get())?);
                    }
                    value(out)
                }
                "catalog_targets" => {
                    let r = &a["request"];
                    value(catalog.targets(
                        arg(r, "kind")?,
                        &arg::<String>(r, "query")?,
                        arg(r, "showAll")?,
                    )?)
                }
                "catalog_routes" => {
                    let r = &a["request"];
                    value(catalog.routes(
                        arg(r, "kind")?,
                        &arg::<String>(r, "targetId")?,
                        arg(r, "showAll")?,
                    )?)
                }
                "catalog_detail" => {
                    let r = &a["request"];
                    value(catalog.detail(
                        arg(r, "kind")?,
                        &arg::<String>(r, "targetId")?,
                        &arg::<String>(r, "routeId")?,
                    )?)
                }
                "query_window_open" => {
                    scope = arg(a, "scope")?;
                    token = arg(a, "token")?;
                    selection = None;
                    patch = None;
                    Ok(Value::Null)
                }
                "query_window_context" => {
                    let ctx = scope.as_ref().ok_or("missing scope")?;
                    Ok(
                        json!({"token":token,"kind":"enchant","initialTargetId":ctx.host_id,"socket":ctx.socket,"selectedItemId":ctx.expected_item_id,"scoped":true}),
                    )
                }
                "query_window_ready" | "query_window_close" => Ok(Value::Null),
                "query_window_submit" => {
                    if arg::<String>(a, "token")? != token || selection.is_some() {
                        return Err("stale/busy context".into());
                    }
                    selection = Some(a["selection"].clone());
                    Ok(Value::Null)
                }
                "query_window_apply" => {
                    if arg::<String>(a, "token")? != token {
                        return Err("stale context".into());
                    }
                    let d: Draft = arg(a, "draft")?;
                    let sel = selection.as_ref().ok_or("missing selection")?;
                    let ctx = scope.as_ref().ok_or("missing scope")?;
                    if sel["kind"] == "random" {
                        let result = p.random_enchant(
                            &catalog,
                            &d,
                            ctx,
                            &arg::<String>(sel, "targetId")?,
                            &arg::<String>(sel, "routeId")?,
                        )?;
                        patch = result.patch.clone();
                        Ok(
                            json!({"patch":result.patch,"lapinePatch":null,"outcome":result.outcome}),
                        )
                    } else {
                        let direct: EnchantSelection =
                            serde_json::from_value(sel.clone()).map_err(|e| e.to_string())?;
                        let result = p.apply_enchant(&catalog, &d, ctx, &direct)?;
                        patch = Some(result.clone());
                        Ok(json!({"patch":result,"lapinePatch":null,"outcome":null}))
                    }
                }
                "query_window_finish" => {
                    if arg::<String>(a, "token")? != token {
                        return Err("stale context".into());
                    }
                    let success: bool = arg(a, "success")?;
                    if success {
                        if let Some(patch) = patch.as_ref() {
                            scope.as_mut().ok_or("missing scope")?.expected_item_id =
                                Some(patch.item_id.clone());
                        }
                    }
                    selection = None;
                    patch = None;
                    let ctx = scope.as_ref().ok_or("missing scope")?;
                    Ok(
                        json!({"token":token,"success":success,"message":arg::<String>(a,"message")?,"context":{"token":token,"kind":"enchant","initialTargetId":ctx.host_id,"socket":ctx.socket,"selectedItemId":ctx.expected_item_id,"scoped":true}}),
                    )
                }
                "lapine_profile" => value(catalog.lapine_profile(
                    &arg::<String>(a, "targetId")?,
                    &arg::<String>(a, "routeId")?,
                )?),
                "lapine_roll" => value(catalog.roll_lapine(
                    &arg::<String>(a, "targetId")?,
                    &arg::<String>(a, "routeId")?,
                    &arg::<String>(a, "key")?,
                )?),
                "lapine_profile_preview" => {
                    value(catalog.probability_preview(&arg(a, "profile")?)?)
                }
                "lapine_profile_save" => value(catalog.update_probability_profile(
                    &args[3].with_file_name("lapine-overlay.json"),
                    &arg::<String>(a, "targetId")?,
                    &arg::<String>(a, "routeId")?,
                    &arg::<String>(a, "key")?,
                    arg(a, "profile")?,
                    arg(a, "confirmOverflow")?,
                )?),
                "lapine_profile_reload" => {
                    catalog
                        .load_probability_overlay(&args[3].with_file_name("lapine-overlay.json"))?;
                    Ok(Value::Null)
                }
                "item_sources" => {
                    let ids: Vec<String> = arg(a, "ids")?;
                    value(p.runtime().unwrap().item_sources(&ids)?)
                }
                "catalog_names" => {
                    let ids: Vec<String> = arg(a, "ids")?;
                    value(p.item_names(&ids)?)
                }
                "job_tree" => {
                    let id: u32 = arg(a, "jobId")?;
                    let rt = p.runtime().unwrap();
                    value(rt.trees.for_job(id, &rt.skills)?)
                }
                "monster_snapshot" => {
                    let id: String = arg(a, "id")?;
                    let id: u32 = id.parse().map_err(|_| "Invalid monster ID")?;
                    value(p.runtime().unwrap().monster_snapshot(id)?)
                }
                "skill_allocation_view" => {
                    let job: u32 = arg(a, "jobId")?;
                    let levels = arg(a, "levels")?;
                    let id: Option<u32> = arg(a, "id")?;
                    let desired: Option<u16> = arg(a, "desired")?;
                    value(ro_host_core::skill_allocation_view::apply(
                        p.runtime().unwrap(),
                        job,
                        levels,
                        id.zip(desired),
                    )?)
                }
                "monster_names" => {
                    let ids: Vec<String> = arg(a, "ids")?;
                    value(p.monster_names(&ids)?)
                }
                "rune_choices" => value(p.rune_choices()?),
                "buff_choices" => value(p.buff_choices()?),
                "available_attack_triggers" => {
                    let d: Draft = arg(a, "draft")?;
                    value(p.available_attack_triggers(&d)?)
                }
                "skill_rows" => value(skills.rows()),
                "skill_official" => value(skills.official(&arg::<String>(a, "id")?)?),
                "skill_set" => {
                    value(skills.set(arg::<String>(a, "id")?, arg(a, "name")?, arg(a, "spec")?)?)
                }
                "skill_remove" => value(skills.remove(&arg::<String>(a, "id")?)?),
                "skill_restore" => value(skills.restore(&arg::<String>(a, "id")?)?),
                "equipment_enhancement_preview" => {
                    let r = &a["request"];
                    let player = player(&r["player"])?;
                    let id: String = arg(r, "itemId")?;
                    value(p.preview_enhancement_with_mode(
                        arg(r, "slot")?,
                        &id,
                        arg(r, "refine")?,
                        arg(r, "grade")?,
                        player,
                        mode(r)?,
                    )?)
                }
                "equipment_open" => {
                    let slot = arg(a, "slot")?;
                    value(store.open_equipment_with_mode(
                        &p,
                        slot,
                        a["name"].as_str().ok_or("missing name")?,
                        player(&a["player"])?,
                        mode(&a["player"])?,
                    )?)
                }
                "equipment_save" => {
                    let piece: EquipmentDraft = arg(a, "piece")?;
                    let slot = arg(a, "slot")?;
                    store.save_migrating(
                        slot,
                        a["suggestedName"].as_str().ok_or("missing name")?,
                        a["replace"].as_bool().unwrap_or(false),
                        a["legacyName"].as_str(),
                        |path| {
                            p.save_equipment_for_player_with_mode(
                                path,
                                slot,
                                &piece,
                                player(&a["player"])?,
                                mode(&a["player"])?,
                            )
                        },
                    )?;
                    Ok(json!(true))
                }
                _ => Err("command not covered by portable UI integration test".into()),
            }
        })();
        let response = match result {
            Ok(v) => json!({"ok":v}),
            Err(e) => json!({"error":e}),
        };
        writeln!(out, "{}", response).unwrap();
        out.flush().unwrap();
    }
}
fn player(a: &Value) -> Result<Player, String> {
    Ok(Player {
        job_id: arg(a, "jobId")?,
        base_level: arg(a, "baseLevel")?,
    })
}

fn mode(a: &Value) -> Result<PlacementMode, String> {
    if a.get("placementMode").is_none() {
        Ok(PlacementMode::Strict)
    } else {
        arg(a, "placementMode")
    }
}
