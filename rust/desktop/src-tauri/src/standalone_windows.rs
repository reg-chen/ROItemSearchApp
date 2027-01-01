//! Native standalone tools. Only fixed labels and bundled entry page are allowed.
//! Child-owned project snapshots are duplicated by Rust, never aliases of editor sessions.
use crate::commands::{lock, HostState};
use ro_host_core::{batch_migration::BatchService, persistence::Draft, replay::ReplayService};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Compare,
    Rotation,
    Replay,
    Skills,
    Batch,
    Log,
    Trace,
    About,
    Preferences,
    Diagnostic,
    ProjectImage,
    Pet,
    Refinement,
    EnchantBudget,
    Updater,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Compare => "tool-compare",
            Self::Rotation => "tool-rotation",
            Self::Replay => "tool-replay",
            Self::Skills => "tool-skills",
            Self::Batch => "tool-batch",
            Self::Log => "tool-log",
            Self::Trace => "tool-trace",
            Self::About => "tool-about",
            Self::Preferences => "tool-preferences",
            Self::Diagnostic => "tool-diagnostic",
            Self::ProjectImage => "tool-project-image",
            Self::Pet => "tool-pet",
            Self::Refinement => "tool-refinement",
            Self::EnchantBudget => "tool-enchant-budget",
            Self::Updater => "tool-updater",
        }
    }
    fn title(self, english: bool) -> &'static str {
        if english {
            return match self {
                Self::Compare => "Equipment comparison",
                Self::Rotation => "Skill rotation",
                Self::Replay => "RRF Replay",
                Self::Skills => "Custom skill formula",
                Self::Batch => "Batch migration",
                Self::Log => "Log",
                Self::Trace => "Calculation history",
                Self::About => "About",
                Self::Preferences => "Preferences",
                Self::Diagnostic => "Legacy project diagnostics",
                Self::ProjectImage => "Project image preview",
                Self::Pet => "Pet lookup",
                Self::Refinement => "Refinement budget",
                Self::EnchantBudget => "Enchantment budget",
                Self::Updater => "Updater",
            };
        }
        match self {
            Self::Compare => "多裝備比對",
            Self::Rotation => "多技能連段",
            Self::Replay => "RRF Replay",
            Self::Skills => "自訂技能公式",
            Self::Batch => "批次轉換",
            Self::Log => "Log",
            Self::Trace => "傷害計算歷程",
            Self::About => "關於",
            Self::Preferences => "偏好設定",
            Self::Diagnostic => "舊版專案診斷",
            Self::ProjectImage => "專案圖片預覽",
            Self::Pet => "寵物查詢工具",
            Self::Refinement => "精煉與升階試算",
            Self::EnchantBudget => "附魔消耗試算",
            Self::Updater => "更新工具",
        }
    }
    fn has_projects(self) -> bool {
        matches!(self, Self::Compare | Self::Rotation)
    }
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProjectInput {
    pub id: u64,
    pub name: serde_json::Value,
    pub native_id: Option<String>,
    pub draft: Draft,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkspaceInput {
    pub active: u64,
    pub projects: Vec<ProjectInput>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlayerInput {
    pub job_id: u32,
    pub base_level: u16,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogSnapshot {
    revision: u64,
    project_id: u64,
    project_name: String,
    snapshot_current: bool,
    metadata: serde_json::Value,
    calculation_complete: Option<bool>,
    warnings: Vec<String>,
    #[serde(default)]
    issues: Vec<serde_json::Value>,
    status: String,
    history: Vec<LogHistory>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LogHistory {
    time: String,
    project: String,
    message: String,
}
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnchantBudgetContext {
    target_id: String,
    target_label: String,
    routes: Vec<ro_core::core::tools::Route>,
    selected_route: String,
    selected_row: Option<ro_core::core::tools::Row>,
    mode_options: ro_core::core::tools::enchant_budget::ModeOptions,
    context: Option<crate::query_windows::PublicContext>,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicContext {
    pub kind: Kind,
    pub workspace: Option<WorkspaceInput>,
    pub player: Option<PlayerInput>,
    pub log: Option<LogSnapshot>,
    pub trace: Option<serde_json::Value>,
    pub about: Option<crate::query_windows::DesktopAbout>,
    // Immutable read-only native report. The source session is released as
    // soon as this projection is produced; no raw legacy project is shared.
    pub diagnostic: Option<serde_json::Value>,
    pub project_image: Option<serde_json::Value>,
    pub pet_id: Option<String>,
    pub enchant_budget: Option<EnchantBudgetContext>,
}
pub struct Context {
    public: PublicContext,
    owned: BTreeSet<String>,
    closed: bool,
    pub replay: ReplayService,
    pub batch: BatchService,
}
impl Context {
    pub fn check(&self) -> Result<(), String> {
        if self.closed {
            Err("tool window closed".into())
        } else {
            Ok(())
        }
    }
    pub fn require_project(&self, id: Option<&str>) -> Result<(), String> {
        self.check()?;
        if !self.public.kind.has_projects() || id.is_none_or(|id| !self.owned.contains(id)) {
            return Err("project snapshot is not owned by this tool".into());
        }
        Ok(())
    }
    pub fn remember(&mut self, id: String) {
        self.owned.insert(id);
    }
    pub fn forget(&mut self, id: &str) {
        self.owned.remove(id);
    }
}
#[derive(Default)]
pub struct StandaloneWindows {
    contexts: Mutex<BTreeMap<String, Arc<Mutex<Context>>>>,
}
pub fn context(window: &WebviewWindow, kind: Option<Kind>) -> Result<Arc<Mutex<Context>>, String> {
    let state = window.app_handle().state::<StandaloneWindows>();
    let ctx = lock(&state.contexts)?
        .get(window.label())
        .cloned()
        .ok_or("tool window context closed")?;
    {
        let c = lock(&ctx)?;
        c.check()?;
        if kind.is_some_and(|kind| kind != c.public.kind) {
            return Err("wrong tool window".into());
        }
    }
    Ok(ctx)
}
pub fn require_enchant_budget(
    window: &WebviewWindow,
    target: &str,
    table: &str,
) -> Result<(), String> {
    let ctx = context(window, Some(Kind::EnchantBudget))?;
    let c = lock(&ctx)?;
    let budget = c
        .public
        .enchant_budget
        .as_ref()
        .ok_or("missing enchant budget context")?;
    if budget.target_id != target
        || !budget
            .routes
            .iter()
            .any(|route| route.group_id.as_deref() == Some(table))
    {
        return Err("enchant budget scope mismatch".into());
    }
    Ok(())
}
pub fn project_context(window: &WebviewWindow) -> Result<Option<Arc<Mutex<Context>>>, String> {
    if window.label() == "main" {
        return Ok(None);
    }
    let ctx = context(window, None)?;
    if !lock(&ctx)?.public.kind.has_projects() {
        return Err("analysis window only".into());
    }
    Ok(Some(ctx))
}
fn duplicate_sources(
    app: &AppHandle,
    workspace: &mut Option<WorkspaceInput>,
) -> Result<BTreeSet<String>, String> {
    let mut owned = BTreeSet::new();

    if let Some(ws) = workspace.as_mut() {
        let mut ids = BTreeSet::new();
        if ws.projects.is_empty()
            || ws.projects.len() > 32
            || !ws.projects.iter().any(|p| p.id == ws.active)
            || ws.projects.iter().any(|p| {
                p.id == 0
                    || !ids.insert(p.id)
                    || !matches!(&p.name,serde_json::Value::String(s) if s.len()<=1024)
                        && !p.name.is_u64()
            })
        {
            return Err("invalid tool workspace".into());
        }
        let host = app.state::<HostState>();
        let mut persistence = lock(&host.persistence)?;
        for p in &mut ws.projects {
            let result = match p.native_id.as_deref() {
                Some(id) => persistence.duplicate(id),
                None => persistence.new_project(),
            };
            match result {
                Ok(snapshot) => {
                    owned.insert(snapshot.id.clone());
                    p.native_id = Some(snapshot.id);
                }
                Err(error) => {
                    for id in &owned {
                        persistence.release(id);
                    }
                    return Err(error);
                }
            }
        }
    }
    Ok(owned)
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CoverPreview {
    mime: String,
    base64: String,
}

#[tauri::command]
pub async fn tool_window_open(
    app: AppHandle,
    window: WebviewWindow,
    kind: Kind,
    workspace: Option<WorkspaceInput>,
    player: Option<PlayerInput>,
    refresh_only: Option<bool>,
    cover_preview: Option<CoverPreview>,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("main editor only".into());
    }
    open_tool_inner(
        app,
        window,
        kind,
        workspace,
        player,
        refresh_only.unwrap_or(false),
        cover_preview,
        None,
        None,
    )
    .await
}
/// Internal only: item-reference navigation carries a verified catalog pet ID,
/// never a new project/session or arbitrary window label.
pub async fn open_pet_reference(app: AppHandle, target_id: String) -> Result<bool, String> {
    let id = target_id.parse::<u64>().map_err(|_| "invalid pet ID")?;
    {
        let host = app.state::<HostState>();
        let runtime = lock(&host.persistence)?
            .runtime_snapshot()
            .ok_or("Select runtime catalog first")?;
        if !runtime.is_reference_pet(id) {
            return Err("not a catalog pet".into());
        }
    }
    let main = app
        .get_webview_window("main")
        .ok_or("main editor unavailable")?;
    open_tool_inner(
        app,
        main,
        Kind::Pet,
        None,
        None,
        false,
        None,
        Some(target_id),
        None,
    )
    .await
}
/// Read-only budget context resolved from the existing catalog and query
/// scope. Renderer sends only stable target, route and optional row IDs.
#[tauri::command]
pub async fn enchant_budget_open(
    app: AppHandle,
    window: WebviewWindow,
    target_id: String,
    route_id: String,
    row_id: Option<String>,
) -> Result<bool, String> {
    use ro_core::core::tools::QueryKind;
    if !matches!(window.label(), "main" | "query-enchant") {
        return Err("enchant query window only".into());
    }
    let context = if window.label() == "query-enchant" {
        Some(crate::query_windows::query_window_context(
            window.clone(),
            app.state::<crate::query_windows::QueryWindows>(),
        )?)
    } else {
        None
    };
    if ro_core::core::entities::build::parse_official_id(&target_id).is_none() {
        return Err("unresolved enchant host ID".into());
    }
    let lookup_app = app.clone();
    let budget = crate::commands::worker(move || {
        let (target_label, routes, selected_row, group) =
            crate::commands::catalog::with_catalog(&lookup_app, |catalog| {
                let target_label = catalog
                    .targets(QueryKind::Enchant, &target_id, false)?
                    .into_iter()
                    .find(|target| target.id == target_id)
                    .ok_or("unknown enchant host")?
                    .label;
                let routes = catalog.routes(QueryKind::Enchant, &target_id, false)?;
                let group = routes
                    .iter()
                    .find(|route| route.id == route_id)
                    .and_then(|route| route.group_id.clone())
                    .ok_or("unknown enchant route")?;
                let routes = routes
                    .into_iter()
                    .filter(|route| route.group_id.as_deref() == Some(group.as_str()))
                    .collect();
                let selected_row = if let Some(row_id) = row_id {
                    Some(
                        catalog
                            .detail(QueryKind::Enchant, &target_id, &route_id)?
                            .rows
                            .into_iter()
                            .find(|row| row.id == row_id)
                            .ok_or("unknown enchant row")?,
                    )
                } else {
                    None
                };
                Ok((target_label, routes, selected_row, group))
            })?;
        let runtime = lock(&lookup_app.state::<HostState>().persistence)?
            .runtime_snapshot()
            .ok_or("Select runtime catalog first")?;
        let mode_options =
            ro_core::core::tools::enchant_budget::available_modes(&runtime, &target_id, &group)?;
        Ok(EnchantBudgetContext {
            target_id,
            target_label,
            routes,
            selected_route: route_id,
            selected_row,
            mode_options,
            context,
        })
    })
    .await?;
    open_tool_inner(
        app,
        window,
        Kind::EnchantBudget,
        None,
        None,
        false,
        None,
        None,
        Some(budget),
    )
    .await
}
#[allow(clippy::too_many_arguments)]
async fn open_tool_inner(
    app: AppHandle,
    window: WebviewWindow,
    kind: Kind,
    workspace: Option<WorkspaceInput>,
    player: Option<PlayerInput>,
    refresh_only: bool,
    cover_preview: Option<CoverPreview>,
    pet_id: Option<String>,
    enchant_budget: Option<EnchantBudgetContext>,
) -> Result<bool, String> {
    if (kind == Kind::EnchantBudget) != enchant_budget.is_some() {
        return Err("enchant budget context required".into());
    }
    if refresh_only && kind != Kind::Rotation {
        return Err("rotation refresh only".into());
    }
    if cover_preview.is_some() && kind != Kind::ProjectImage {
        return Err("custom cover is only available for project image preview".into());
    }
    let id = kind.label();
    if (kind.has_projects() || kind == Kind::ProjectImage) != workspace.is_some()
        || (kind == Kind::Batch) != player.is_some()
    {
        return Err("invalid tool context".into());
    }
    let mut workspace = workspace;
    let project_image = if kind == Kind::ProjectImage {
        let ws = workspace.take().ok_or("missing preview input")?;
        if ws.projects.len() != 1 || ws.projects[0].id != ws.active {
            return Err("invalid project image preview input".into());
        }
        let project = ws
            .projects
            .into_iter()
            .next()
            .ok_or("missing preview project")?;
        if let Some(cover) = cover_preview {
            ro_host_core::persistence::validate_cover_preview(&cover.mime, &cover.base64)?;
            Some(serde_json::json!({"customCover": cover, "title": project.name}))
        } else {
            Some(crate::commands::projects::project_image_report(app.clone(), project).await?)
        }
    } else {
        None
    };
    // The diagnostic chooser is native and main-only, and cannot receive an
    // arbitrary path or project session from either renderer. Release its
    // raw legacy input immediately after producing the immutable report.
    let diagnostic = if kind == Kind::Diagnostic {
        let Some(report) = crate::commands::project_diagnose(app.clone()).await? else {
            return Ok(false);
        };
        let host = app.state::<HostState>();
        lock(&host.persistence)?.release(&report.id);
        let mut projection = serde_json::to_value(report).map_err(|e| e.to_string())?;
        if let Some(object) = projection.as_object_mut() {
            object.remove("id");
        }
        Some(projection)
    } else {
        None
    };
    if let Some(child) = app.get_webview_window(id) {
        if let Some(budget) = enchant_budget {
            let ctx = context(&child, Some(Kind::EnchantBudget))?;
            let mut c = lock(&ctx)?;
            c.check()?;
            if c.public.enchant_budget.as_ref() != Some(&budget) {
                c.public.enchant_budget = Some(budget);
                drop(c);
                app.state::<ro_host_core::budget_trial::BudgetTrials>()
                    .cancel(id, None);
                child
                    .emit("ro-tool-context", ())
                    .map_err(|e| e.to_string())?;
            }
        }
        if kind == Kind::Pet && pet_id.is_some() {
            let ctx = context(&child, Some(Kind::Pet))?;
            let mut c = lock(&ctx)?;
            c.check()?;
            c.public.pet_id = pet_id;
            drop(c);
            child
                .emit("ro-tool-context", ())
                .map_err(|e| e.to_string())?;
        }
        if let Some(report) = diagnostic {
            let ctx = context(&child, Some(Kind::Diagnostic))?;
            let mut c = lock(&ctx)?;
            c.check()?;
            c.public.diagnostic = Some(report);
            drop(c);
            child
                .emit("ro-tool-context", ())
                .map_err(|e| e.to_string())?;
        }

        if let Some(report) = project_image {
            let ctx = context(&child, Some(Kind::ProjectImage))?;
            let mut c = lock(&ctx)?;
            c.check()?;
            c.public.project_image = Some(report);
            drop(c);
            child
                .emit("ro-tool-context", ())
                .map_err(|e| e.to_string())?;
        }
        if kind.has_projects() {
            let ctx = context(&child, Some(kind))?;
            let mut c = lock(&ctx)?;
            c.check()?;
            let new_ids = duplicate_sources(&app, &mut workspace)?;
            let old_ids = c
                .public
                .workspace
                .take()
                .map(|ws| {
                    ws.projects
                        .into_iter()
                        .filter_map(|p| p.native_id)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let host = app.state::<HostState>();
            let mut persistence = lock(&host.persistence)?;
            for id in old_ids {
                c.forget(&id);
                persistence.release(&id);
            }
            drop(persistence);
            c.owned.extend(new_ids);
            c.public.workspace = workspace;
            drop(c);
            child
                .emit("ro-tool-context", ())
                .map_err(|e| e.to_string())?;
        }
        if !refresh_only {
            crate::window_shell::focus_visible(&child)?;
        }
        return Ok(true);
    }
    if refresh_only {
        return Ok(false);
    }
    let about = if kind == Kind::About {
        Some(crate::query_windows::desktop_about(window)?)
    } else {
        None
    };
    let state = app.state::<StandaloneWindows>();
    let mut contexts = lock(&state.contexts)?;
    if contexts.contains_key(id) {
        return Err("tool window is opening".into());
    }
    let owned = duplicate_sources(&app, &mut workspace)?;
    let ctx = Arc::new(Mutex::new(Context {
        public: PublicContext {
            kind,
            workspace,
            player,
            log: None,
            trace: None,
            about,
            diagnostic,
            project_image,
            pet_id,
            enchant_budget,
        },
        owned,
        closed: false,
        replay: ReplayService::default(),
        batch: BatchService::default(),
    }));
    contexts.insert(id.into(), ctx);
    drop(contexts);
    let size = match kind {
        Kind::Rotation => (1210., 840.),
        Kind::Preferences => (700., 500.),
        Kind::Updater => (720., 600.),
        Kind::About => (780., 600.),
        Kind::Skills => (820., 850.),
        _ => (1120., 780.),
    };
    let minimum = match kind {
        Kind::Rotation => (880., 620.),
        Kind::Updater => (480., 360.),
        _ => (680., 460.),
    };
    if let Err(e) = crate::window_shell::create_hidden(
        &app,
        id,
        "tool-window.html",
        kind.title(false),
        size,
        minimum,
    ) {
        closed(&app, id);
        return Err(e.to_string());
    }
    Ok(true)
}
#[tauri::command]
pub fn tool_window_log_update(
    app: AppHandle,
    window: WebviewWindow,
    log: LogSnapshot,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("main editor only".into());
    }
    if log.project_id == 0
        || log.project_name.len() > 1024
        || log.status.len() > 4096
        || log.warnings.len() > 1024
        || log.issues.len() > 1024
        || log.history.len() > 64
        || log.history.iter().any(|entry| {
            entry.time.len() > 128 || entry.project.len() > 1024 || entry.message.len() > 4096
        })
        || serde_json::to_vec(&log).map_err(|e| e.to_string())?.len() > 2 * 1024 * 1024
    {
        return Err("log snapshot exceeds bounds".into());
    }
    let Some(child) = app.get_webview_window(Kind::Log.label()) else {
        return Ok(false);
    };
    let ctx = context(&child, Some(Kind::Log))?;
    let mut c = lock(&ctx)?;
    c.check()?;
    if c.public
        .log
        .as_ref()
        .is_some_and(|previous| previous.revision >= log.revision)
    {
        return Ok(true);
    }
    c.public.log = Some(log);
    drop(c);
    child.emit("ro-tool-log", ()).map_err(|e| e.to_string())?;
    Ok(true)
}
#[tauri::command]
pub fn tool_window_trace_update(
    app: AppHandle,
    window: WebviewWindow,
    trace: serde_json::Value,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("main editor only".into());
    }
    if !trace["calculation"]["damage"].is_object()
        || serde_json::to_vec(&trace).map_err(|e| e.to_string())?.len() > 2 * 1024 * 1024
    {
        return Err("invalid calculation trace".into());
    }
    let Some(child) = app.get_webview_window(Kind::Trace.label()) else {
        return Ok(false);
    };
    let ctx = context(&child, Some(Kind::Trace))?;
    let mut c = lock(&ctx)?;
    c.check()?;
    c.public.trace = Some(trace);
    drop(c);
    child.emit("ro-tool-trace", ()).map_err(|e| e.to_string())?;
    Ok(true)
}
#[tauri::command]
pub fn tool_window_context(window: WebviewWindow) -> Result<PublicContext, String> {
    let ctx = context(&window, None)?;
    let c = lock(&ctx)?;
    Ok(c.public.clone())
}
#[tauri::command]
pub fn tool_window_request_refresh(window: WebviewWindow) -> Result<(), String> {
    let ctx = context(&window, None)?;
    let c = lock(&ctx)?;
    if !c.public.kind.has_projects() {
        return Err("analysis window only".into());
    }
    window
        .app_handle()
        .emit_to("main", "ro-tool-refresh", c.public.kind)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn tool_window_ready(
    window: WebviewWindow,
    background: [u8; 3],
    locale: Option<String>,
) -> Result<(), String> {
    let ctx = context(&window, None)?;
    let kind = lock(&ctx)?.public.kind;
    let english = match locale.as_deref() {
        Some("en-US") => true,
        None | Some("zh-TW") => false,
        _ => return Err("unsupported desktop locale".into()),
    };
    window
        .set_title(kind.title(english))
        .map_err(|e| e.to_string())?;
    crate::window_shell::reveal_window(&window, background)
}
#[tauri::command]
pub fn tool_window_close(window: WebviewWindow) -> Result<(), String> {
    context(&window, None)?;
    window.close().map_err(|e| e.to_string())
}
pub fn closed(app: &AppHandle, label: &str) {
    let state = app.state::<StandaloneWindows>();
    let ctx = lock(&state.contexts)
        .ok()
        .and_then(|mut contexts| contexts.remove(label));
    if let Some(ctx) = ctx {
        if let Ok(mut c) = lock(&ctx) {
            c.closed = true;
            let host = app.state::<HostState>();
            if let Ok(mut p) = lock(&host.persistence) {
                for id in std::mem::take(&mut c.owned) {
                    p.release(&id);
                }
            };
        };
    }
}
