//! Modeless monster lookup, bound to an originating editor target.
//! Only native-verified snapshots may be submitted to the main editor.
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
}
struct Session {
    view: View,
    revision: u64,
    resolved: Option<Monster>,
    pending: Option<Option<Monster>>,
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
            .title("怪物查詢")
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
            .filter_map(|r| {
                runtime
                    .monster_snapshot(r.id.get())
                    .ok()
                    .map(|m| (r.id.get(), m.name.clone()))
            })
            .collect();
        drop(p);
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
#[tauri::command]
pub async fn monster_window_lookup(
    window: WebviewWindow,
    token: u32,
    id: String,
    fresh: bool,
) -> Result<ro_host_core::monster_api::MonsterLookup, String> {
    check(&window, token)?;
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
    s.resolved = Some(result.monster.clone());
    Ok(result)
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
) -> Result<(), String> {
    check(&window, token)?;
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
    s.pending = Some(monster);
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
    let monster = s
        .pending
        .as_ref()
        .ok_or("no pending monster selection")?
        .clone();
    s.claimed = true;
    Ok(Patch {
        token,
        scope: s.view.scope.clone(),
        monster,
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
            "Monster lookup"
        } else {
            "怪物查詢"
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
