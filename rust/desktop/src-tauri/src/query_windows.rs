// Dedicated, non-modal native tool windows. The child receives only read-only
// query access and can propose a selection to the main editor; all actual draft
// validation and mutation stay in the main project/portable host boundary.
use crate::commands::{lock, worker, HostState};
use ro_core::core::tools::QueryKind;
use ro_host_core::persistence::{
    Draft, EnchantApplyContext, EnchantPatch, EnchantSelection, LapineApplyContext, LapinePatch,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

#[derive(Default)]
pub struct QueryWindows {
    contexts: Mutex<BTreeMap<String, ToolContext>>,
    open: Mutex<()>,
}
struct ToolContext {
    token: String,
    kind: QueryKind,
    related: Option<(String, String)>,
    scope: Option<EnchantApplyContext>,
    menu_scopes: Vec<EnchantApplyContext>,
    lapine_scope: Option<LapineApplyContext>,
    lapine_patch: Option<LapinePatch>,
    pending: Option<QuerySelection>,
    completed: bool,
    patch: Option<EnchantPatch>,
}
#[derive(Deserialize)]
#[serde(untagged)]
pub enum QuerySelection {
    Direct(EnchantSelection),
    Random(RandomSelection),
    Lapine(LapineSelection),
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RandomSelection {
    kind: RandomKind,
    target_id: String,
    route_id: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RandomKind {
    Random,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LapineSelection {
    kind: LapineKind,
    target_id: String,
    route_id: String,
    key: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LapineKind {
    Lapine,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryApplyResult {
    patch: Option<EnchantPatch>,
    lapine_patch: Option<LapinePatch>,
    outcome: Option<serde_json::Value>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicContext {
    token: String,
    kind: QueryKind,
    initial_target_id: Option<String>,
    initial_route_id: Option<String>,
    socket: Option<u8>,
    slot: Option<u16>,
    selected_item_id: Option<String>,
    scoped: bool,
}
impl ToolContext {
    fn public(&self) -> PublicContext {
        PublicContext {
            token: self.token.clone(),
            kind: self.kind,
            initial_target_id: self
                .scope
                .as_ref()
                .or_else(|| self.menu_scopes.first())
                .and_then(|s| s.host_id.clone())
                .or_else(|| self.lapine_scope.as_ref().map(|s| s.host_id.clone()))
                .or_else(|| self.related.as_ref().map(|(target, _)| target.clone())),
            initial_route_id: self.related.as_ref().map(|(_, route)| route.clone()),
            socket: self.scope.as_ref().map(|s| s.socket),
            slot: self
                .scope
                .as_ref()
                .or_else(|| self.menu_scopes.first())
                .map(|s| s.slot)
                .or_else(|| self.lapine_scope.as_ref().map(|s| s.slot)),
            selected_item_id: self.scope.as_ref().and_then(|s| s.expected_item_id.clone()),
            scoped: self.scope.is_some()
                || self.lapine_scope.is_some()
                || !self.menu_scopes.is_empty(),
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
fn title(kind: QueryKind, english: bool) -> &'static str {
    if english {
        return match kind {
            QueryKind::Enchant => "Enchantment lookup",
            QueryKind::Lapine => "Random option enchantment",
            QueryKind::Reform => "Reform lookup",
            QueryKind::Rune => "Runestone / rune materials",
        };
    }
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
    lapine_scope: Option<LapineApplyContext>,
    menu_scopes: Option<Vec<EnchantApplyContext>>,
) -> Result<(), String> {
    require_main(&window)?;
    if token.is_empty()
        || token.len() > 80
        || scope.is_some() && kind != QueryKind::Enchant
        || lapine_scope.is_some() && kind != QueryKind::Lapine
    {
        return Err("invalid query context".into());
    }
    if scope
        .as_ref()
        .is_some_and(|s| s.socket >= 4 || s.host_id.is_none())
    {
        return Err("invalid enchant slot context".into());
    }
    let menu_scopes = menu_scopes.unwrap_or_default();
    if !menu_scopes.is_empty() {
        let first = &menu_scopes[0];
        if kind != QueryKind::Enchant
            || scope.is_some()
            || menu_scopes.len() > 4
            || menu_scopes.iter().any(|s| {
                s.socket >= 4
                    || s.host_id.is_none()
                    || s.host_id != first.host_id
                    || s.slot != first.slot
                    || s.session_id != first.session_id
            })
            || menu_scopes
                .iter()
                .map(|s| s.socket)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != menu_scopes.len()
        {
            return Err("invalid enchant menu context".into());
        }
    }
    open_context(
        &app,
        ToolContext {
            token,
            kind,
            related: None,
            scope,
            menu_scopes,
            lapine_scope,
            lapine_patch: None,
            pending: None,
            completed: false,
            patch: None,
        },
    )
}
/// Called only after native validation of a related-item edge. This context
/// deliberately carries no project scope or mutation authority.
pub(crate) fn open_related_query(
    app: &AppHandle,
    kind: QueryKind,
    target: String,
    route: String,
) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    open_context(
        app,
        ToolContext {
            token: format!(
                "native-item-reference-{}",
                NEXT.fetch_add(1, Ordering::Relaxed)
            ),
            kind,
            related: Some((target, route)),
            scope: None,
            menu_scopes: vec![],
            lapine_scope: None,
            lapine_patch: None,
            pending: None,
            completed: false,
            patch: None,
        },
    )
}
fn open_context(app: &AppHandle, context: ToolContext) -> Result<(), String> {
    let kind = context.kind;
    let id = label(kind);
    let state = app.state::<QueryWindows>();
    let _open = lock(&state.open)?;
    {
        let mut contexts = lock(&state.contexts)?;
        if contexts.get(id).is_some_and(|old| old.pending.is_some()) {
            return Err("query selection pending".into());
        }
        contexts.insert(id.into(), context);
    }
    if let Some(child) = app.get_webview_window(id) {
        child
            .emit("ro-query-context", ())
            .map_err(|e| e.to_string())?;
        if child.is_visible().map_err(|e| e.to_string())? {
            child.set_focus().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    // Creating from an async command avoids Windows sync-command deadlocks.
    // Show after the child finishes its first render, not during DOM resizing.
    let result = WebviewWindowBuilder::new(app, id, WebviewUrl::App("query-window.html".into()))
        .title(title(kind, false))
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
pub(crate) fn reveal_window(window: &WebviewWindow, background: [u8; 3]) -> Result<(), String> {
    if !window.is_visible().map_err(|e| e.to_string())? {
        let [r, g, b] = background;
        // Set the native window and WebView2 backing color before revealing
        // the themed document, including custom and system-mode palettes.
        if let Err(error) = window.set_background_color(Some(tauri::window::Color(r, g, b, 255))) {
            // A platform backing-color failure must not strand a hidden window.
            eprintln!("Unable to set initial window background: {error}");
        }
        crate::window_geometry::restore(window);
        window.show().map_err(|e| e.to_string())?;
        crate::window_geometry::remember_normal(window);
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
pub fn main_window_title(window: WebviewWindow, locale: &str) -> Result<(), String> {
    require_main(&window)?;
    let title = match locale {
        "zh-TW" => "RO物品查詢計算工具",
        "en-US" => "RO Item Search & Calculation Tool",
        _ => return Err("unsupported desktop locale".into()),
    };
    window.set_title(title).map_err(|e| e.to_string())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopAbout {
    version: String,
    project_license: &'static str,
    third_party_licenses: Option<String>,
    third_party_error: Option<String>,
}
#[tauri::command]
pub fn desktop_about(window: WebviewWindow) -> Result<DesktopAbout, String> {
    require_main(&window)?;
    use std::io::Read;
    // This path is application-owned and cannot be chosen by the renderer.
    let path = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("executable parent unavailable")?
        .join("THIRD_PARTY_LICENSES.txt");
    let result: Result<Option<String>, String> = (|| {
        Ok(match std::fs::symlink_metadata(&path) {
            Ok(metadata)
                if metadata.is_file()
                    && !metadata.file_type().is_symlink()
                    && metadata.len() <= 8 * 1024 * 1024 =>
            {
                let mut text = String::new();
                std::fs::File::open(&path)
                    .map_err(|e| e.to_string())?
                    .take(8 * 1024 * 1024 + 1)
                    .read_to_string(&mut text)
                    .map_err(|e| e.to_string())?;
                if text.len() > 8 * 1024 * 1024 {
                    return Err("third-party notices exceed size limit".into());
                }
                Some(text)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            _ => return Err("invalid packaged third-party notices".into()),
        })
    })();
    Ok(DesktopAbout {
        version: window.app_handle().package_info().version.to_string(),
        project_license: include_str!("../../../../LICENSE"),
        third_party_error: result.as_ref().err().cloned(),
        third_party_licenses: result.ok().flatten(),
    })
}

#[tauri::command]
pub fn main_window_ready(window: WebviewWindow, background: [u8; 3]) -> Result<(), String> {
    require_main(&window)?;
    reveal_window(&window, background)
}
#[tauri::command]
pub fn query_window_ready(
    window: WebviewWindow,
    background: [u8; 3],
    locale: Option<String>,
) -> Result<(), String> {
    require_child(&window)?;
    let kind = match window.label() {
        "query-enchant" => QueryKind::Enchant,
        "query-lapine" => QueryKind::Lapine,
        "query-reform" => QueryKind::Reform,
        "query-rune" => QueryKind::Rune,
        _ => return Err("invalid query window".into()),
    };
    let english = match locale.as_deref() {
        Some("en-US") => true,
        None | Some("zh-TW") => false,
        _ => return Err("unsupported desktop locale".into()),
    };
    window
        .set_title(title(kind, english))
        .map_err(|e| e.to_string())?;
    reveal_window(&window, background)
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
    selection: QuerySelection,
) -> Result<(), String> {
    require_child(&window)?;
    if !["query-enchant", "query-lapine"].contains(&window.label()) {
        return Err("linked query tool only".into());
    }
    let state = app.state::<QueryWindows>();
    {
        let mut contexts = lock(&state.contexts)?;
        let ctx = contexts
            .get_mut(window.label())
            .ok_or("query context closed")?;
        if ctx.token != token
            || (ctx.scope.is_none() && ctx.lapine_scope.is_none() && ctx.menu_scopes.is_empty())
            || ctx.pending.is_some()
        {
            return Err("stale or busy enchant context".into());
        }
        ctx.pending = Some(selection);
        ctx.patch = None;
        ctx.lapine_patch = None;
        ctx.completed = false;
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
fn enchant_scope<'a>(
    context: &'a ToolContext,
    route: Option<&str>,
) -> Result<&'a EnchantApplyContext, String> {
    if let Some(scope) = context.scope.as_ref() {
        return Ok(scope);
    }
    let socket = route
        .and_then(|route| route.rsplit_once(':'))
        .and_then(|(_, s)| s.parse::<u8>().ok())
        .ok_or("missing menu route socket")?;
    context
        .menu_scopes
        .iter()
        .find(|s| s.socket == socket)
        .ok_or("route outside original equipment context".into())
}
#[tauri::command]
pub async fn query_window_apply(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    draft: Draft,
) -> Result<QueryApplyResult, String> {
    require_main(&window)?;
    worker(move || {
        let windows = app.state::<QueryWindows>();
        let mut contexts = lock(&windows.contexts)?;
        let ctx = contexts
            .values_mut()
            .find(|ctx| ctx.token == token)
            .ok_or("query context closed")?;
        if ctx.token != token || ctx.completed {
            return Err("stale enchant context".into());
        }
        let selection = ctx.pending.as_ref().ok_or("selection absent")?;
        let host = app.state::<HostState>();
        let persistence = lock(&host.persistence)?;
        let catalog = lock(&host.catalog)?;
        let catalog = catalog.as_ref().ok_or("catalog unavailable")?;
        let result = match selection {
            QuerySelection::Direct(selection) => QueryApplyResult {
                patch: Some(persistence.apply_enchant(
                    catalog,
                    &draft,
                    enchant_scope(
                        ctx,
                        match selection {
                            EnchantSelection::Route { route_id, .. } => Some(route_id),
                            _ => None,
                        },
                    )?,
                    selection,
                )?),
                lapine_patch: None,
                outcome: None,
            },
            QuerySelection::Random(selection) => {
                let RandomKind::Random = selection.kind;
                let result = persistence.random_enchant(
                    catalog,
                    &draft,
                    enchant_scope(ctx, Some(&selection.route_id))?,
                    &selection.target_id,
                    &selection.route_id,
                )?;
                QueryApplyResult {
                    patch: result.patch,
                    lapine_patch: None,
                    outcome: Some(serde_json::to_value(result.outcome).map_err(|e| e.to_string())?),
                }
            }
            QuerySelection::Lapine(selection) => {
                let LapineKind::Lapine = selection.kind;
                let result = persistence.random_lapine(
                    catalog,
                    &draft,
                    ctx.lapine_scope.as_ref().ok_or("Lapine scope absent")?,
                    &selection.target_id,
                    &selection.route_id,
                    &selection.key,
                )?;
                QueryApplyResult {
                    patch: None,
                    lapine_patch: result.patch,
                    outcome: Some(serde_json::to_value(result.outcome).map_err(|e| e.to_string())?),
                }
            }
        };
        ctx.patch = result.patch.clone();
        ctx.lapine_patch = result.lapine_patch.clone();
        ctx.completed = true;
        Ok(result)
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
    let (destination, result) = {
        let mut contexts = lock(&state.contexts)?;
        let ctx = contexts
            .values_mut()
            .find(|ctx| ctx.token == token)
            .ok_or("query context closed")?;
        if ctx.token != token || ctx.pending.is_none() {
            return Err("stale enchant context".into());
        }
        if success {
            if !ctx.completed {
                return Err("no validated result".into());
            }
            if let Some(patch) = ctx.patch.as_ref() {
                let scope = if let Some(scope) = ctx.scope.as_mut() {
                    scope
                } else {
                    ctx.menu_scopes
                        .iter_mut()
                        .find(|s| s.socket == patch.socket)
                        .ok_or("menu scope missing")?
                };
                scope.expected_item_id = Some(patch.item_id.clone());
            }
            if let Some(patch) = ctx.lapine_patch.as_ref() {
                let scope = ctx.lapine_scope.as_mut().ok_or("Lapine scope missing")?;
                scope.expected_note = patch
                    .draft
                    .equipment
                    .get(&patch.slot)
                    .ok_or("Lapine origin missing")?
                    .note
                    .clone();
                scope.previous_lines = patch.generated_lines.clone();
            }
        }
        ctx.pending = None;
        ctx.patch = None;
        ctx.lapine_patch = None;
        ctx.completed = false;
        (
            label(ctx.kind),
            AppliedResult {
                token,
                success,
                message: message.chars().take(4096).collect(),
                context: ctx.public(),
            },
        )
    };
    app.emit_to(destination, "ro-query-applied", result)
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
