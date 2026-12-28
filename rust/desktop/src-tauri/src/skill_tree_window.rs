//! Modeless skill-tree window. Child may request one stable skill ID +/- 1;
//! only the main editor may commit the Core-produced patch to its bound draft.
use crate::commands::{lock, HostState};
use ro_core::core::io::runtime_catalog::JobTreeView;
use ro_host_core::{
    persistence::LearnedSkillDraft,
    skill_allocation_view::{self, AllocationView},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const LABEL: &str = "tool-skill-tree";
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scope {
    project_id: u64,
    native_id: Option<String>,
    job_id: u32,
    levels: Vec<LearnedSkillDraft>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    token: u32,
    scope: Scope,
    tree: JobTreeView,
    names: BTreeMap<String, String>,
    descriptions: BTreeMap<String, Vec<String>>,
    result: serde_json::Value,
    message: Option<String>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    token: u32,
    scope: Scope,
    levels: Vec<LearnedSkillDraft>,
}
struct Pending {
    result: AllocationView,
    claimed: bool,
}
struct Session {
    view: View,
    pending: Option<Pending>,
}
#[derive(Default)]
pub struct SkillTreeWindow {
    inner: Mutex<(u32, Option<Session>)>,
}
fn require(window: &WebviewWindow, label: &str) -> Result<(), String> {
    if window.label() != label {
        return Err("wrong skill-tree window".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn skill_tree_window_open(
    app: AppHandle,
    window: WebviewWindow,
    scope: Scope,
) -> Result<(), String> {
    require(&window, "main")?;
    if scope.project_id == 0 || scope.job_id == 0 || scope.levels.len() > 512 {
        return Err("invalid skill-tree scope".into());
    }
    let state = app.state::<SkillTreeWindow>();
    let mut guard = lock(&state.inner)?;
    if guard.1.as_ref().is_some_and(|s| s.pending.is_some()) {
        return Err("skill-tree edit pending".into());
    }
    if guard.1.is_some() && app.get_webview_window(LABEL).is_none() {
        return Err("skill-tree window is opening".into());
    }
    let host = app.state::<HostState>();
    let persistence = lock(&host.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    let tree = runtime.trees.for_job(scope.job_id, &runtime.skills)?;
    let result = skill_allocation_view::apply(runtime, scope.job_id, scope.levels.clone(), None)?;
    let names = result
        .outside
        .iter()
        .filter_map(|row| {
            let id = row.id.parse::<u32>().ok()?;
            let name = runtime.skills.name_by_id(id)?;
            Some((row.id.clone(), name.to_string()))
        })
        .collect();
    let descriptions = runtime
        .skill_descriptions
        .as_ref()
        .ok()
        .map(|catalog| {
            tree.nodes
                .iter()
                .filter_map(|row| {
                    catalog.get(&row.code).map(|lines| {
                        (
                            row.code.clone(),
                            lines
                                .iter()
                                .take(128)
                                .map(|line| line.chars().take(1024).collect())
                                .collect(),
                        )
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let result = serde_json::to_value(result).map_err(|e| e.to_string())?;
    drop(persistence);
    guard.0 = guard.0.checked_add(1).ok_or("skill-tree token exhausted")?;
    let token = guard.0;
    guard.1 = Some(Session {
        view: View {
            token,
            scope,
            tree,
            names,
            descriptions,
            result,
            message: None,
        },
        pending: None,
    });
    drop(guard);
    if let Some(child) = app.get_webview_window(LABEL) {
        child
            .emit("ro-skill-tree-context", ())
            .map_err(|e| e.to_string())?;
        if child.is_visible().map_err(|e| e.to_string())? {
            child.set_focus().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if let Err(error) = WebviewWindowBuilder::new(
        &app,
        LABEL,
        WebviewUrl::App("skill-tree-window.html".into()),
    )
    .title("技能表")
    .inner_size(980., 650.)
    .min_inner_size(680., 460.)
    .visible(false)
    .resizable(true)
    .disable_drag_drop_handler()
    .build()
    {
        closed(&app);
        return Err(error.to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn skill_tree_window_context(window: WebviewWindow) -> Result<serde_json::Value, String> {
    require(&window, LABEL)?;
    let state = window.app_handle().state::<SkillTreeWindow>();
    let guard = lock(&state.inner)?;
    let session = guard.1.as_ref().ok_or("skill-tree closed")?;
    serde_json::to_value(&session.view).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn skill_tree_window_edit(
    window: WebviewWindow,
    token: u32,
    id: u32,
    delta: i8,
) -> Result<(), String> {
    require(&window, LABEL)?;
    if !matches!(delta, -1 | 1) {
        return Err("invalid skill-tree edit".into());
    }
    let state = window.app_handle().state::<SkillTreeWindow>();
    let mut guard = lock(&state.inner)?;
    let session = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token)
        .ok_or("stale skill-tree scope")?;
    if session.pending.is_some() {
        return Err("skill-tree edit pending".into());
    }
    if session.view.message.is_some() {
        return Err("stale skill-tree scope".into());
    }
    let scope = &session.view.scope;
    let row = session
        .view
        .tree
        .nodes
        .iter()
        .find(|row| row.id.as_deref() == Some(id.to_string().as_str()) && !row.quest)
        .ok_or("skill not editable")?;
    let current = scope
        .levels
        .iter()
        .find(|r| r.id == id.to_string())
        .map(|r| r.level)
        .unwrap_or(0);
    let desired = i32::from(current) + i32::from(delta);
    if desired < 0 || desired > i32::from(row.maximum) {
        return Err("skill level out of range".into());
    }
    let host = window.app_handle().state::<HostState>();
    let persistence = lock(&host.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    let result = skill_allocation_view::apply_draft(
        runtime,
        scope.job_id,
        scope.levels.clone(),
        Some((id, desired as u16)),
    )?;
    // Even rejected Core edits report their native diagnostics, but no draft
    // is edited until the main editor confirms this exact originating scope.
    session.pending = Some(Pending {
        result,
        claimed: false,
    });
    drop(persistence);
    drop(guard);
    if let Err(error) = window
        .app_handle()
        .emit_to("main", "ro-skill-tree-edit", token)
    {
        if let Ok(mut guard) = lock(&state.inner) {
            if let Some(session) = guard.1.as_mut().filter(|s| s.view.token == token) {
                session.pending = None;
            }
        }
        return Err(error.to_string());
    }
    Ok(())
}

/// Only IDs present in the currently bound native tree (or resolved imported
/// extra skills) can be read. No directory path or URL is accepted from JS.
#[tauri::command]
pub async fn skill_tree_window_icons(
    window: WebviewWindow,
    token: u32,
    ids: Vec<u32>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    require(&window, LABEL)?;
    if ids.len() > 32 {
        return Err("too many icon IDs".into());
    }
    {
        let state = window.app_handle().state::<SkillTreeWindow>();
        let guard = lock(&state.inner)?;
        let session = guard
            .1
            .as_ref()
            .filter(|s| s.view.token == token)
            .ok_or("stale skill-tree scope")?;
        if ids.iter().any(|id| {
            let key = id.to_string();
            *id == 0
                || (!session
                    .view
                    .tree
                    .nodes
                    .iter()
                    .any(|row| row.id.as_deref() == Some(key.as_str()))
                    && !session.view.names.contains_key(&key))
        }) {
            return Err("icon ID outside skill-tree scope".into());
        }
    }
    let icons = tauri::async_runtime::spawn_blocking(move || {
        let Some(data) = std::env::current_exe().ok().and_then(|exe| {
            ro_host_core::startup::portable_data_dir(&exe)
                .ok()
                .flatten()
        }) else {
            return BTreeMap::new();
        };
        let Some(directory) = crate::skill_icons::directory(&data) else {
            return BTreeMap::new();
        };
        ids.into_iter()
            .filter_map(|id| {
                crate::skill_icons::read(&directory, id).map(|bytes| (id.to_string(), bytes))
            })
            .collect::<BTreeMap<_, _>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    let state = window.app_handle().state::<SkillTreeWindow>();
    let guard = lock(&state.inner)?;
    if !guard.1.as_ref().is_some_and(|s| s.view.token == token) {
        return Err("stale skill-tree scope".into());
    }
    Ok(icons)
}

#[tauri::command]
pub fn skill_tree_window_pending(window: WebviewWindow, token: u32) -> Result<Patch, String> {
    require(&window, "main")?;
    let state = window.app_handle().state::<SkillTreeWindow>();
    let mut guard = lock(&state.inner)?;
    let session = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token)
        .ok_or("stale skill-tree scope")?;
    let pending = session
        .pending
        .as_mut()
        .filter(|p| !p.claimed)
        .ok_or("no pending skill edit")?;
    pending.claimed = true;
    Ok(Patch {
        token,
        scope: session.view.scope.clone(),
        levels: pending.result.levels.clone(),
    })
}

#[tauri::command]
pub fn skill_tree_window_finish(
    window: WebviewWindow,
    token: u32,
    accepted: bool,
) -> Result<(), String> {
    require(&window, "main")?;
    let state = window.app_handle().state::<SkillTreeWindow>();
    let mut guard = lock(&state.inner)?;
    let session = guard
        .1
        .as_mut()
        .filter(|s| s.view.token == token)
        .ok_or("stale skill-tree scope")?;
    if !session.pending.as_ref().is_some_and(|p| p.claimed) {
        return Err("no claimed edit".into());
    }
    let pending = session.pending.take().ok_or("no pending skill edit")?;
    if accepted {
        session.view.scope.levels = pending.result.levels.clone();
        session.view.result = serde_json::to_value(pending.result).map_err(|e| e.to_string())?;
        session.view.message = None;
    } else {
        session.view.message = Some("q.scopeMismatch".into());
    }
    drop(guard);
    if let Some(child) = window.app_handle().get_webview_window(LABEL) {
        child
            .emit("ro-skill-tree-context", ())
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn skill_tree_window_ready(
    window: WebviewWindow,
    background: [u8; 3],
    locale: &str,
) -> Result<(), String> {
    require(&window, LABEL)?;
    let title = match locale {
        "zh-TW" => "技能表",
        "en-US" => "Skill tree",
        _ => return Err("unsupported desktop locale".into()),
    };
    window.set_title(title).map_err(|e| e.to_string())?;
    crate::query_windows::reveal_window(&window, background)
}
#[tauri::command]
pub fn skill_tree_window_close(window: WebviewWindow) -> Result<(), String> {
    require(&window, LABEL)?;
    window.close().map_err(|e| e.to_string())
}
pub fn closed(app: &AppHandle) {
    let state = app.state::<SkillTreeWindow>();
    if let Ok(mut guard) = lock(&state.inner) {
        guard.1 = None;
    };
}
