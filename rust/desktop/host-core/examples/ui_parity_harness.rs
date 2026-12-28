use ro_core::core::io::catalog_search::SearchRequest;
use ro_core::legality::Player;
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
    let skills = data.skills;
    let catalog = data.catalog;
    // Simulate only the platform window lifecycle/events; all query/application
    // and persistence operations below use real portable Rust services.
    let mut scope: Option<EnchantApplyContext> = None;
    let mut token = String::new();
    let mut selection: Option<EnchantSelection> = None;
    let mut patch: Option<EnchantPatch> = None;
    let mut p = Persistence::new(data.persistence_catalogs);
    p.replace_runtime(Some(data.runtime));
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
                "project_new" => value(p.new_project()?),
                "project_open" => value(p.open_project(&args[1], None)?),
                "project_save" => {
                    let id: Option<String> = arg(a, "id")?;
                    let d: Draft = arg(a, "draft")?;
                    value(p.save_project(&args[2], id.as_deref(), &d, None)?)
                }
                "project_save_current" => {
                    let id: String = arg(a, "id")?;
                    let d: Draft = arg(a, "draft")?;
                    value(p.save_current(&id, &d, None)?)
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
                "character_stats" => {
                    let d: Draft = arg(a, "draft")?;
                    value(ro_host_core::status_projection::project(
                        p.runtime().unwrap(),
                        &d,
                    )?)
                }
                "enchant_slots" => {
                    let ids: Vec<String> = arg(a, "ids")?;
                    let mut out = std::collections::BTreeMap::new();
                    for id in ids {
                        let slots = catalog
                            .routes(ro_core::core::tools::QueryKind::Enchant, &id, false)?
                            .iter()
                            .filter_map(|r| r.id.rsplit_once(':')?.1.parse::<u8>().ok())
                            .filter(|s| *s < 4)
                            .collect::<std::collections::BTreeSet<_>>();
                        out.insert(id, slots);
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
                    selection = Some(arg(a, "selection")?);
                    Ok(Value::Null)
                }
                "query_window_apply" => {
                    if arg::<String>(a, "token")? != token {
                        return Err("stale context".into());
                    }
                    let d: Draft = arg(a, "draft")?;
                    let result = p.apply_enchant(
                        &catalog,
                        &d,
                        scope.as_ref().ok_or("missing scope")?,
                        selection.as_ref().ok_or("missing selection")?,
                    )?;
                    patch = Some(result.clone());
                    value(result)
                }
                "query_window_finish" => {
                    if arg::<String>(a, "token")? != token {
                        return Err("stale context".into());
                    }
                    let success: bool = arg(a, "success")?;
                    if success {
                        scope.as_mut().ok_or("missing scope")?.expected_item_id =
                            Some(patch.as_ref().ok_or("missing patch")?.item_id.clone());
                    }
                    selection = None;
                    patch = None;
                    let ctx = scope.as_ref().ok_or("missing scope")?;
                    Ok(
                        json!({"token":token,"success":success,"message":arg::<String>(a,"message")?,"context":{"token":token,"kind":"enchant","initialTargetId":ctx.host_id,"socket":ctx.socket,"selectedItemId":ctx.expected_item_id,"scoped":true}}),
                    )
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
                "equipment_enhancement_preview" => {
                    let r = &a["request"];
                    let player = player(&r["player"])?;
                    let id: String = arg(r, "itemId")?;
                    value(p.preview_enhancement(
                        arg(r, "slot")?,
                        &id,
                        arg(r, "refine")?,
                        arg(r, "grade")?,
                        player,
                    )?)
                }
                "equipment_open" => value(p.open_equipment_for_player(
                    &args[3],
                    arg(a, "slot")?,
                    player(&a["player"])?,
                )?),
                "equipment_save" => {
                    let piece: EquipmentDraft = arg(a, "piece")?;
                    p.save_equipment_for_player(
                        &args[3],
                        arg(a, "slot")?,
                        &piece,
                        player(&a["player"])?,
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
