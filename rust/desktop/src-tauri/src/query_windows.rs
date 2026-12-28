// Dedicated, non-modal native tool windows. The child receives only read-only
// query access and can propose a selection to the main editor; all actual draft
// validation and mutation stay in the main project/portable host boundary.
use crate::commands::{lock, worker, HostState};
use ro_core::core::tools::QueryKind;
use ro_host_core::persistence::{Draft, EnchantApplyContext, EnchantPatch, EnchantSelection};
use serde::Serialize;
use std::{collections::BTreeMap, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[derive(Default)]
pub struct QueryWindows {
    contexts: Mutex<BTreeMap<String, ToolContext>>,
}
struct ToolContext {
    token: String,
    kind: QueryKind,
    scope: Option<EnchantApplyContext>,
    pending: Option<EnchantSelection>,
    patch: Option<EnchantPatch>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicContext {
    token: String,
    kind: QueryKind,
    initial_target_id: Option<String>,
    socket: Option<u8>,
    selected_item_id: Option<String>,
    scoped: bool,
}
impl ToolContext {
    fn public(&self) -> PublicContext {
        PublicContext {
            token: self.token.clone(),
            kind: self.kind,
            initial_target_id: self.scope.as_ref().and_then(|s| s.host_id.clone()),
            socket: self.scope.as_ref().map(|s| s.socket),
            selected_item_id: self.scope.as_ref().and_then(|s| s.expected_item_id.clone()),
            scoped: self.scope.is_some(),
        }
    }
}
fn label(kind: QueryKind) -> &'static str {
    match kind {
        QueryKind::Enchant => "query-enchant",
        QueryKind::Lapine => "query-lapine",
        QueryKind::Reform => "query-reform",
        QueryKind::Rune => "query-rune",
    }
}
fn title(kind: QueryKind) -> &'static str {
    match kind {
        QueryKind::Enchant => "附魔查詢工具",
        QueryKind::Lapine => "附加能力附魔工具",
        QueryKind::Reform => "改造查詢工具",
        QueryKind::Rune => "石碑／符文材料查詢",
    }
}
fn require_main(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("main editor only".into());
    }
    Ok(())
}
fn require_child(window: &WebviewWindow) -> Result<(), String> {
    if ![
        "query-enchant",
        "query-lapine",
        "query-reform",
        "query-rune",
    ]
    .contains(&window.label())
    {
        return Err("query window only".into());
    }
    Ok(())
}
#[tauri::command]
pub async fn query_window_open(
    app: AppHandle,
    window: WebviewWindow,
    kind: QueryKind,
    token: String,
    scope: Option<EnchantApplyContext>,
) -> Result<(), String> {
    require_main(&window)?;
    if token.is_empty() || token.len() > 80 || scope.is_some() && kind != QueryKind::Enchant {
        return Err("invalid query context".into());
    }
    if scope
        .as_ref()
        .is_some_and(|s| s.socket >= 4 || s.host_id.is_none())
    {
        return Err("invalid enchant slot context".into());
    }
    let id = label(kind);
    let state = app.state::<QueryWindows>();
    lock(&state.contexts)?.insert(
        id.into(),
        ToolContext {
            token,
            kind,
            scope,
            pending: None,
            patch: None,
        },
    );
    if let Some(child) = app.get_webview_window(id) {
        child
            .emit("ro-query-context", ())
            .map_err(|e| e.to_string())?;
        child.show().map_err(|e| e.to_string())?;
        child.set_focus().map_err(|e| e.to_string())?;
        return Ok(());
    }
    // Creating from an async command avoids Windows sync-command deadlocks.
    // Show after the child finishes its first render, not during DOM resizing.
    let result = WebviewWindowBuilder::new(&app, id, WebviewUrl::App("query-window.html".into()))
        .title(title(kind))
        .inner_size(1040., 760.)
        .min_inner_size(760., 480.)
        .resizable(true)
        .visible(false)
        .disable_drag_drop_handler()
        .build();
    if let Err(error) = result {
        lock(&state.contexts)?.remove(id);
        return Err(error.to_string());
    }
    Ok(())
}
#[tauri::command]
pub fn query_window_context(
    window: WebviewWindow,
    state: State<'_, QueryWindows>,
) -> Result<PublicContext, String> {
    require_child(&window)?;
    lock(&state.contexts)?
        .get(window.label())
        .map(ToolContext::public)
        .ok_or("query context closed".into())
}
#[tauri::command]
pub fn query_window_ready(window: WebviewWindow) -> Result<(), String> {
    require_child(&window)?;
    if !window.is_visible().map_err(|e| e.to_string())? {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
pub fn query_window_close(window: WebviewWindow) -> Result<(), String> {
    require_child(&window)?;
    window.close().map_err(|e| e.to_string())
}
#[tauri::command]
pub fn query_window_submit(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    selection: EnchantSelection,
) -> Result<(), String> {
    require_child(&window)?;
    if window.label() != "query-enchant" {
        return Err("enchant window only".into());
    }
    let state = app.state::<QueryWindows>();
    {
        let mut contexts = lock(&state.contexts)?;
        let ctx = contexts
            .get_mut(window.label())
            .ok_or("query context closed")?;
        if ctx.token != token || ctx.scope.is_none() || ctx.pending.is_some() {
            return Err("stale or busy enchant context".into());
        }
        ctx.pending = Some(selection);
        ctx.patch = None;
    }
    if let Err(error) = app.emit_to("main", "ro-query-selection", &token) {
        if let Some(ctx) = lock(&state.contexts)?.get_mut(window.label()) {
            if ctx.token == token {
                ctx.pending = None;
            }
        }
        return Err(error.to_string());
    }
    Ok(())
}
#[tauri::command]
pub async fn query_window_apply(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    draft: Draft,
) -> Result<EnchantPatch, String> {
    require_main(&window)?;
    worker(move || {
        let windows = app.state::<QueryWindows>();
        let mut contexts = lock(&windows.contexts)?;
        let ctx = contexts
            .get_mut("query-enchant")
            .ok_or("query context closed")?;
        if ctx.token != token || ctx.patch.is_some() {
            return Err("stale enchant context".into());
        }
        let scope = ctx.scope.as_ref().ok_or("enchant scope absent")?;
        let selection = ctx.pending.as_ref().ok_or("selection absent")?;
        let host = app.state::<HostState>();
        let persistence = lock(&host.persistence)?;
        let catalog = lock(&host.catalog)?;
        let patch = persistence.apply_enchant(
            catalog.as_ref().ok_or("catalog unavailable")?,
            &draft,
            scope,
            selection,
        )?;
        ctx.patch = Some(patch.clone());
        Ok(patch)
    })
    .await
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct AppliedResult {
    token: String,
    success: bool,
    message: String,
    context: PublicContext,
}
#[tauri::command]
pub fn query_window_finish(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    success: bool,
    message: String,
) -> Result<(), String> {
    require_main(&window)?;
    let state = app.state::<QueryWindows>();
    let result = {
        let mut contexts = lock(&state.contexts)?;
        let ctx = contexts
            .get_mut("query-enchant")
            .ok_or("query context closed")?;
        if ctx.token != token || ctx.pending.is_none() {
            return Err("stale enchant context".into());
        }
        if success {
            let patch = ctx.patch.as_ref().ok_or("no validated patch")?;
            ctx.scope.as_mut().ok_or("scope missing")?.expected_item_id =
                Some(patch.item_id.clone());
        }
        ctx.pending = None;
        ctx.patch = None;
        AppliedResult {
            token,
            success,
            message: message.chars().take(512).collect(),
            context: ctx.public(),
        }
    };
    app.emit_to("query-enchant", "ro-query-applied", result)
        .map_err(|e| e.to_string())
}
pub fn closed(app: &AppHandle, id: &str) {
    if let Some(state) = app.try_state::<QueryWindows>() {
        if let Ok(mut contexts) = state.contexts.lock() {
            contexts.remove(id);
        }
    }
    let _ = app.emit_to("main", "ro-query-closed", id.to_owned());
}
