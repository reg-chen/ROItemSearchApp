//! Modeless monster lookup, bound to an originating editor target.
//! Native-verified snapshots and validated manual scenario fields may be submitted.
use crate::commands::{lock, worker, HostState};
use ro_core::{
    core::io::{
        catalog_search::{SearchKind, SearchRequest},
        monster_navigation::{Hit, Spawn},
    },
    monster::Monster,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Mutex,
};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
const LABEL: &str = "tool-monster";

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scope {
    project_id: u64,
    native_id: Option<String>,
    target_id: Option<String>,
    pane: String,
    baseline: String,
    current_snapshot: Option<Monster>,
    mode: Option<String>,
    manual: Option<ManualTarget>,
}
/// Only existing scenario fields are editable; no arbitrary project patch,
/// file path, monster identity or unverified API snapshot can cross this IPC.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ManualTarget {
    size: u8,
    element: u8,
    element_lv: u8,
    race: u8,
    #[serde(rename = "class")]
    class_id: u8,
    defc: u32,
    def: u32,
    res: u32,
    mdefc: u32,
    mdef: u32,
    mres: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    monster_luk: Option<f64>,
    monster_attack_element: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enemy_flee: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enemy_required_cri: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    enemy_luck: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    target_conditions: Vec<ro_core::skill_rules::TargetCondition>,
}
impl ManualTarget {
    fn valid(&self) -> bool {
        self.size <= 2
            && self.element <= 9
            && (1..=4).contains(&self.element_lv)
            && self.race <= 9
            && self.class_id <= 2
            && self.monster_attack_element <= 9
            && [
                self.defc, self.def, self.res, self.mdefc, self.mdef, self.mres,
            ]
            .iter()
            .all(|n| *n <= 1_000_000)
            && self
                .monster_luk
                .is_none_or(|n| (0.0..=1_000_000.0).contains(&n))
            && self
                .enemy_flee
                .is_none_or(|n| (0.0..=1_000_000.0).contains(&n))
            && self
                .enemy_luck
                .is_none_or(|n| (0.0..=1_000_000.0).contains(&n))
            && self.target_conditions.len() <= 4
            && self
                .enemy_required_cri
                .is_none_or(|n| (100.0..=1_000_000.0).contains(&n))
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    token: u32,
    scope: Scope,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    token: u32,
    scope: Scope,
    monster: Option<Monster>,
    manual: Option<ManualTarget>,
    detach: bool,
}
#[derive(Clone)]
struct PendingSelection {
    monster: Option<Monster>,
    manual: Option<ManualTarget>,
    detach: bool,
}
struct Session {
    view: View,
    revision: u64,
    resolved: Option<Monster>,
    pending: Option<PendingSelection>,
    pending_save: Option<(String, ro_host_core::monster_api::PreparedMonsterJson)>,
    claimed: bool,
}
#[derive(Default)]
pub struct MonsterWindow {
    inner: Mutex<(u32, Option<Session>)>,
}
fn require(window: &WebviewWindow, label: &str) -> Result<(), String> {
    if window.label() != label {
        Err("wrong monster lookup window".into())
    } else {
        Ok(())
    }
}
fn check(window: &WebviewWindow, token: u32) -> Result<(), String> {
    require(window, LABEL)?;
    let state = window.app_handle().state::<MonsterWindow>();
    let guard = lock(&state.inner)?;
    if !guard.1.as_ref().is_some_and(|s| s.view.token == token) {
        return Err("stale monster lookup scope".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn monster_window_open(
    app: AppHandle,
    window: WebviewWindow,
    scope: Scope,
) -> Result<(), String> {
    require(&window, "main")?;
    if scope.project_id == 0
        || !matches!(scope.pane.as_str(), "damage" | "defense")
        || scope
            .mode
            .as_ref()
            .is_some_and(|m| !matches!(m.as_str(), "edit" | "lookup"))
        || scope.baseline.len() > 64 * 1024
        || scope.current_snapshot.as_ref().is_some_and(|m| {
            scope.target_id.as_deref() != Some(m.monster_id.to_string().as_str())
                || m.name.len() > 4096
        })
    {
        return Err("invalid monster lookup scope".into());
    }
    let state = app.state::<MonsterWindow>();
    let mut guard = lock(&state.inner)?;
    if guard.1.as_ref().is_some_and(|s| s.pending.is_some()) {
        return Err("monster selection pending".into());
    }
    if guard.1.is_some() && app.get_webview_window(LABEL).is_none() {
        return Err("monster lookup is opening".into());
    }
    guard.0 = guard.0.checked_add(1).ok_or("monster token exhausted")?;
    let token = guard.0;
    guard.1 = Some(Session {
        view: View { token, scope },
        revision: 0,
        resolved: None,
        pending: None,
        pending_save: None,
        claimed: false,
    });
    drop(guard);
    if let Some(child) = app.get_webview_window(LABEL) {
        child
            .emit("ro-monster-context", ())
            .map_err(|e| e.to_string())?;
        if child.is_visible().map_err(|e| e.to_string())? {
            child.set_focus().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if let Err(e) =
        WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::App("monster-window.html".into()))
            .title("敵方編輯器")
            .inner_size(1120., 850.)
            .min_inner_size(810., 640.)
            .visible(false)
            .resizable(true)
            .disable_drag_drop_handler()
            .build()
    {
        closed(&app);
        return Err(e.to_string());
    }
    Ok(())
}
#[tauri::command]
pub fn monster_window_mode(window: WebviewWindow, token: u32, mode: &str) -> Result<(), String> {
    check(&window, token)?;
    match mode {
        "edit" => crate::window_geometry::use_profile(&window, "edit", (800., 440.), (640., 390.)),
        "lookup" => {
            crate::window_geometry::use_profile(&window, "lookup", (1120., 850.), (810., 640.))
        }
        _ => Err("invalid monster window mode".into()),
    }
}
#[tauri::command]
pub fn monster_window_context(window: WebviewWindow) -> Result<View, String> {
    require(&window, LABEL)?;
    let state = window.app_handle().state::<MonsterWindow>();
    let guard = lock(&state.inner)?;
    guard
        .1
        .as_ref()
        .map(|s| s.view.clone())
        .ok_or("monster lookup closed".into())
}
#[derive(Serialize)]
pub struct Results {
    rows: Vec<Hit>,
    navigation: bool,
}
#[tauri::command]
pub async fn monster_window_search(
    window: WebviewWindow,
    token: u32,
    query: String,
) -> Result<Results, String> {
    check(&window, token)?;
    if query.len() > 256 {
        return Err("monster query too long".into());
    }
    let app = window.app_handle().clone();
    let result = worker(move || {
        let state = app.state::<HostState>();
        let p = lock(&state.persistence)?;
        let runtime = p.runtime().ok_or("Select runtime catalog first")?;
        let mut rows = runtime
            .monster_navigation
            .as_ref()
            .map(|n| n.search(&query))
            .unwrap_or_default();
        let mut seen: BTreeSet<_> = rows
            .iter()
            .filter(|r| r.kind == "monster")
            .map(|r| r.id.clone())
            .collect();
        if !query.trim().is_empty() && rows.len() < 160 {
            let page = runtime.search(&SearchRequest {
                kind: SearchKind::Monster,
                eligible_only: false,
                all_items: false,
                query,
                slot: None,
                socket: None,
                host_id: None,
                player: None,
                offset: Some(0),
                limit: Some(100),
            })?;
            for r in page.rows {
                if seen.insert(r.id.clone()) {
                    rows.push(Hit {
                        kind: "monster",
                        id: r.id,
                        name: r.name,
                    });
                }
                if rows.len() >= 160 {
                    break;
                }
            }
        }
        Ok(Results {
            rows,
            navigation: runtime.monster_navigation.is_ok(),
        })
    })
    .await?;
    check(&window, token)?;
    Ok(result)
}
#[tauri::command]
pub async fn monster_window_locations(
    window: WebviewWindow,
    token: u32,
    kind: String,
    id: String,
) -> Result<Vec<Spawn>, String> {
    check(&window, token)?;
    if id.len() > 128 {
        return Err("invalid navigation ID".into());
    }
    let app = window.app_handle().clone();
    let result = worker(move || {
        let state = app.state::<HostState>();
        let p = lock(&state.persistence)?;
        let runtime = p.runtime().ok_or("Select runtime catalog first")?;
        let Ok(nav) = runtime.monster_navigation.as_ref() else {
            return Ok(vec![]);
        };
        match kind.as_str() {
            "monster" => Ok(nav.locations(ro_host_core::monster_api::canonical_id(&id)?)),
            "map" => Ok(nav.map_monsters(&id)),
            _ => Err("invalid navigation kind".into()),
        }
    })
    .await?;
    check(&window, token)?;
    Ok(result)
}
#[tauri::command]
pub async fn monster_window_presets(window: WebviewWindow, token: u32) -> Result<Vec<Hit>, String> {
    check(&window, token)?;
    let app = window.app_handle().clone();
    let result = worker(move || {
        let state = app.state::<HostState>();
        let p = lock(&state.persistence)?;
        let runtime = p.runtime().ok_or("Select runtime catalog first")?;
        let mut rows: BTreeMap<u32, String> = runtime
            .monsters
            .iter()
            .map(|r| (r.id.get(), r.name.clone()))
            .collect();
        drop(p);
        if let Some(root) = lock(&state.data_root)?.clone() {
            let dir = root.join("monster");
            if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir())
                && dir.canonicalize().ok().as_deref() == Some(dir.as_path())
            {
                if let Ok(entries) = std::fs::read_dir(&dir) {
                    for entry in entries.flatten().take(512) {
                        let name = entry.file_name();
                        let Some(id) = name
                            .to_str()
                            .and_then(|s| s.strip_suffix(".json"))
                            .and_then(|s| ro_host_core::monster_api::canonical_id(s).ok())
                        else {
                            continue;
                        };
                        if let Ok(saved) = ro_host_core::monster_api::read_local_monster(&root, id)
                        {
                            rows.insert(id, saved.monster.name);
                        }
                    }
                }
            }
        }
        if let Some(parent) = app
            .path()
            .app_local_data_dir()
            .ok()
            .and_then(|p| std::fs::canonicalize(p).ok())
        {
            let provider = lock(&app.state::<crate::commands::HostState>().monster_apis)?.active();
            let dir = provider.cache_dir(&parent);
            let local = std::fs::symlink_metadata(&dir)
                .ok()
                .is_some_and(|m| m.file_type().is_dir())
                && std::fs::canonicalize(&dir).ok().is_some_and(|p| {
                    p.parent() == Some(parent.as_path()) && p.file_name() == dir.file_name()
                });
            if let Some(entries) = local.then(|| std::fs::read_dir(&dir).ok()).flatten() {
                for entry in entries.flatten().take(512) {
                    let name = entry.file_name();
                    let Some(id) = name
                        .to_str()
                        .and_then(|s| s.strip_suffix(".json"))
                        .and_then(|s| ro_host_core::monster_api::canonical_id(s).ok())
                    else {
                        continue;
                    };
                    if let Ok(cached) = provider.read_cache(&parent, id) {
                        rows.insert(id, cached.monster.name);
                    }
                }
            }
        }
        Ok(rows
            .into_iter()
            .take(512)
            .map(|(id, name)| Hit {
                kind: "monster",
                id: id.to_string(),
                name,
            })
            .collect())
    })
    .await?;
    check(&window, token)?;
    Ok(result)
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookupView {
    #[serde(flatten)]
    result: ro_host_core::monster_api::MonsterLookupOutcome,
    save_status: Option<&'static str>,
    save_token: Option<String>,
    save_error: Option<String>,
}
#[tauri::command]
pub async fn monster_window_lookup(
    window: WebviewWindow,
    token: u32,
    id: String,
    fresh: bool,
) -> Result<LookupView, String> {
    check(&window, token)?;
    let data_root = lock(&window.app_handle().state::<HostState>().data_root)?.clone();
    let revision = {
        let state = window.app_handle().state::<MonsterWindow>();
        let mut guard = lock(&state.inner)?;
        let s = guard
            .1
            .as_mut()
            .filter(|s| s.view.token == token)
            .ok_or("stale monster lookup scope")?;
        if s.pending.is_some() {
            return Err("monster selection pending".into());
        }
        s.revision = s.revision.checked_add(1).ok_or("lookup exhausted")?;
        s.resolved = None;
        s.pending_save = None;
        s.revision
    };
    let result =
        crate::commands::divine_pride_monster(window.app_handle().clone(), id, fresh).await?;
    let state = window.app_handle().state::<MonsterWindow>();
    let mut guard = lock(&state.inner)?;
    let s = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token && s.revision == revision)
        .ok_or("stale monster lookup result")?;
    let mut view = LookupView {
        result,
        save_status: None,
        save_token: None,
        save_error: None,
    };
    let ro_host_core::monster_api::MonsterLookupOutcome::Full(full) = &view.result else {
        return Ok(view);
    };
    s.resolved = Some(full.monster.clone());
    let prepared = match full.source {
        "api_live" => {
            if *lock(&window.app_handle().state::<HostState>().data_root)? != data_root {
                Some(Err("Selected data directory changed".into()))
            } else {
                Some(
                    data_root
                        .as_deref()
                        .ok_or("Data directory unavailable".to_owned())
                        .and_then(|root| {
                            ro_host_core::monster_api::PreparedMonsterJson::prepare(root, full)
                        }),
                )
            }
        }
        "ragnaplace_live" => Some(
            window
                .app_handle()
                .path()
                .app_local_data_dir()
                .map_err(|e| e.to_string())
                .and_then(|root| {
                    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                    ro_host_core::monster_api::PreparedMonsterJson::prepare(&root, full)
                }),
        ),
        _ => None,
    };
    if let Some(prepared) = prepared {
        match prepared {
            Ok(save) if save.requires_confirmation() => {
                let save_token = revision.to_string();
                s.pending_save = Some((save_token.clone(), save));
                view.save_status = Some("confirm");
                view.save_token = Some(save_token);
            }
            Ok(save) => match save.commit() {
                Ok(()) => view.save_status = Some("saved"),
                Err(error) => {
                    view.save_status = Some("error");
                    view.save_error = Some(error);
                }
            },
            Err(error) => {
                view.save_status = Some("error");
                view.save_error = Some(error);
            }
        }
    }
    Ok(view)
}
/// User-initiated lookup of a single monster's drop list. No project
/// mutation, renderer paths/keys, generic URLs, or bulk enumeration.
#[tauri::command]
pub async fn monster_window_drops(
    window: WebviewWindow,
    token: u32,
    id: String,
    fresh: bool,
) -> Result<ro_host_core::monster_api::DropLookup, String> {
    check(&window, token)?;
    let id = ro_host_core::monster_api::canonical_id(&id)?;
    let app = window.app_handle().clone();
    let result = worker(move || {
        let state = app.state::<HostState>();
        let cache = app
            .path()
            .app_local_data_dir()
            .map_err(|_| "Local cache directory unavailable")?;
        let data = lock(&state.data_root)?.clone();
        let mut result = lock(&state.monster_apis)?.drops(&cache, data.as_deref(), id, fresh)?;
        // Prefer current local client item names, without another API request.
        if let Some(runtime) = lock(&state.persistence)?.runtime_snapshot() {
            for row in &mut result.report.rows {
                if let Some(item) = row
                    .item_id
                    .parse::<u64>()
                    .ok()
                    .and_then(|id| runtime.items.get(id))
                {
                    row.name = Some(item.display_name());
                }
            }
        }
        Ok(result)
    })
    .await?;
    check(&window, token)?;
    Ok(result)
}

/// Consumes the exact pending native save once; renderer supplies no path,
/// snapshot bytes or credentials.
#[tauri::command]
pub fn monster_window_save(
    window: WebviewWindow,
    token: u32,
    save_token: String,
    accepted: bool,
) -> Result<(), String> {
    check(&window, token)?;
    let state = window.app_handle().state::<MonsterWindow>();
    let mut guard = lock(&state.inner)?;
    let s = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token)
        .ok_or("stale monster save")?;
    if !s
        .pending_save
        .as_ref()
        .is_some_and(|(t, _)| *t == save_token)
    {
        return Err("stale monster save".into());
    }
    let (_, save) = s.pending_save.take().ok_or("no pending monster save")?;
    if accepted {
        save.commit()?;
    }
    Ok(())
}
#[tauri::command]
pub fn monster_window_link(
    window: WebviewWindow,
    token: u32,
    id: String,
    provider: Option<ro_host_core::monster_api::Provider>,
) -> Result<(), String> {
    check(&window, token)?;
    let provider = match provider {
        Some(p) => p,
        None => lock(&window.app_handle().state::<HostState>().monster_apis)?.active(),
    };
    crate::monster_api::open_entry(provider, "monster", &id)
}

#[tauri::command]
pub fn monster_window_submit(
    window: WebviewWindow,
    token: u32,
    id: Option<String>,
    manual: Option<ManualTarget>,
    detach: Option<bool>,
) -> Result<(), String> {
    check(&window, token)?;
    let detach = detach.unwrap_or(false);
    if detach && (id.is_some() || manual.is_none()) {
        return Err("invalid manual target identity".into());
    }
    if manual.as_ref().is_some_and(|m| !m.valid()) {
        return Err("invalid target editor values".into());
    }
    let state = window.app_handle().state::<MonsterWindow>();
    let mut guard = lock(&state.inner)?;
    let s = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token)
        .ok_or("stale monster lookup scope")?;
    if s.pending.is_some() {
        return Err("monster selection pending".into());
    }
    let monster = match id {
        Some(id) => Some(
            s.resolved
                .as_ref()
                .filter(|m| m.monster_id.to_string() == id)
                .ok_or("monster snapshot not resolved")?
                .clone(),
        ),
        None => None,
    };
    s.pending = Some(PendingSelection {
        monster,
        manual,
        detach,
    });
    s.claimed = false;
    drop(guard);
    if let Err(error) = window
        .app_handle()
        .emit_to("main", "ro-monster-selection", token)
    {
        if let Ok(mut g) = lock(&state.inner) {
            if let Some(s) = g.1.as_mut().filter(|s| s.view.token == token) {
                s.pending = None;
            }
        }
        return Err(error.to_string());
    }
    Ok(())
}
#[tauri::command]
pub fn monster_window_pending(window: WebviewWindow, token: u32) -> Result<Patch, String> {
    require(&window, "main")?;
    let state = window.app_handle().state::<MonsterWindow>();
    let mut guard = lock(&state.inner)?;
    let s = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token && !s.claimed)
        .ok_or("stale monster selection")?;
    let selection = s
        .pending
        .as_ref()
        .ok_or("no pending monster selection")?
        .clone();
    s.claimed = true;
    Ok(Patch {
        token,
        scope: s.view.scope.clone(),
        monster: selection.monster,
        manual: selection.manual,
        detach: selection.detach,
    })
}
#[tauri::command]
pub fn monster_window_finish(
    window: WebviewWindow,
    token: u32,
    accepted: bool,
) -> Result<(), String> {
    require(&window, "main")?;
    let state = window.app_handle().state::<MonsterWindow>();
    let mut guard = lock(&state.inner)?;
    let s = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token && s.claimed)
        .ok_or("stale monster selection")?;
    s.pending = None;
    s.claimed = false;
    drop(guard);
    if let Some(child) = window.app_handle().get_webview_window(LABEL) {
        if accepted {
            child.close().map_err(|e| e.to_string())?;
        } else {
            child
                .emit("ro-monster-rejected", ())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
#[tauri::command]
pub fn monster_window_ready(
    window: WebviewWindow,
    background: [u8; 3],
    locale: String,
) -> Result<(), String> {
    require(&window, LABEL)?;
    window
        .set_title(if locale == "en-US" {
            "Enemy editor"
        } else {
            "敵方編輯器"
        })
        .map_err(|e| e.to_string())?;
    crate::query_windows::reveal_window(&window, background)
}
#[tauri::command]
pub fn monster_window_close(window: WebviewWindow) -> Result<(), String> {
    require(&window, LABEL)?;
    window.close().map_err(|e| e.to_string())
}
pub fn closed(app: &AppHandle) {
    let state = app.state::<MonsterWindow>();
    if let Ok(mut guard) = lock(&state.inner) {
        guard.1 = None;
    };
}

#[cfg(test)]
mod tests {
    use super::ManualTarget;

    #[test]
    fn manual_editor_rejects_invalid_ranges_and_unknown_fields() {
        let base = serde_json::json!({
            "size": 2, "element": 0, "element_lv": 1, "race": 0, "class": 1,
            "defc": 25, "def": 100, "res": 0, "mdefc": 25, "mdef": 100,
            "mres": 0, "monster_luk": 7.5, "monster_attack_element": 0
        });
        let target: ManualTarget = serde_json::from_value(base.clone()).unwrap();
        assert!(target.valid());
        let mut optional = base.clone();
        optional.as_object_mut().unwrap().remove("monster_luk");
        optional["enemy_flee"] = 210.into();
        optional["enemy_required_cri"] = 125.into();
        optional["target_conditions"] = serde_json::json!(["frost"]);
        assert!(serde_json::from_value::<ManualTarget>(optional)
            .unwrap()
            .valid());
        let mut invalid = base.clone();
        invalid["element_lv"] = 5.into();
        assert!(!serde_json::from_value::<ManualTarget>(invalid)
            .unwrap()
            .valid());
        let mut invalid = base.clone();
        invalid["def"] = (-1).into();
        assert!(serde_json::from_value::<ManualTarget>(invalid).is_err());
        let mut invalid = base;
        invalid["target_id"] = 1234.into();
        assert!(serde_json::from_value::<ManualTarget>(invalid).is_err());
    }
}
