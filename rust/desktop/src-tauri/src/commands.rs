// Native entry adapter only: file/folder paths come from OS dialogs, never IPC.
use crate::standalone_windows::{self, Kind};
use ro_core::core::io::adapters::plan::Scope;
use ro_core::core::io::catalog_search::{SearchPage, SearchRequest};
use ro_core::core::io::runtime_catalog::JobTreeView;
use ro_core::core::tools::{
    replay::viewer::{Metadata, Query, View},
    Detail, QueryKind, Route, Target,
};
use ro_core::legality::Player;
use ro_core::skill_rules::SkillRuleSpec;
use ro_host_core::{
    catalog::CatalogService,
    persistence::{
        Draft, EffectiveEnhancementView, Eligibility, EquipmentDraft, LegacyDiagnostic,
        Persistence, ProjectSession,
    },
    skill_store::{SkillRow, SkillStore},
    startup::{portable_data_dir, LoadedData},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath, MessageDialogButtons, MessageDialogKind};

type EligibilityGate = dyn Fn(&Scope, u64) -> bool + Send + Sync;

pub struct HostState {
    startup_attempted: Mutex<bool>,
    startup_error: Mutex<Option<String>>,
    pub(crate) catalog: Mutex<Option<CatalogService>>,
    skills: Mutex<Option<SkillStore>>,
    divine_pride: Mutex<crate::divine_pride::DivinePride>,
    pub(crate) persistence: Mutex<Persistence>,
    eligibility: Option<Arc<EligibilityGate>>,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            startup_attempted: Mutex::new(false),
            startup_error: Mutex::new(None),
            catalog: Mutex::new(None),
            skills: Mutex::new(None),
            divine_pride: Mutex::new(crate::divine_pride::DivinePride::default()),
            persistence: Mutex::new(Persistence::new(None)),
            eligibility: None,
        }
    }
}

impl HostState {
    fn eligibility(&self) -> Eligibility<'_> {
        self.eligibility
            .as_deref()
            .map(|gate| gate as &dyn Fn(&Scope, u64) -> bool)
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    startup_error: Option<String>,
    catalog_ready: bool,
    skills_ready: bool,
    replay_ready: bool,
    equipment_ready: bool,
    legacy_catalog_ready: bool,
}

pub(crate) fn lock<T>(value: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    value
        .lock()
        .map_err(|_| "Desktop service unavailable".into())
}

fn status(state: &HostState) -> Result<HostStatus, String> {
    let persistence = lock(&state.persistence)?;
    let has_catalogs = persistence.has_catalogs();
    let runtime_ready = persistence.runtime().is_some();
    drop(persistence);
    Ok(HostStatus {
        startup_error: lock(&state.startup_error)?.clone(),
        catalog_ready: lock(&state.catalog)?.is_some(),
        skills_ready: lock(&state.skills)?.is_some(),
        replay_ready: true,
        // Equipment IO and previews require the selected runtime's actual
        // placement policy and identity catalog; the renderer never infers legality.
        equipment_ready: runtime_ready && has_catalogs,
        legacy_catalog_ready: has_catalogs,
    })
}

pub(crate) async fn worker<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|_| "Desktop worker failed".to_string())?
}

fn selected(path: Option<FilePath>) -> Result<Option<PathBuf>, String> {
    path.map(|path| path.into_path().map_err(|error| error.to_string()))
        .transpose()
}

fn load_data(
    app: &AppHandle,
    state: &HostState,
    path: &std::path::Path,
    portable: bool,
) -> Result<(), String> {
    let overlay = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("skill-rules.json");
    let mut data = if portable {
        LoadedData::load_portable(path, overlay)?
    } else {
        LoadedData::load(path, overlay)?
    };
    if let Err(error) = data
        .catalog
        .load_probability_overlay(&probability_path(app)?)
    {
        data.legacy_error = Some(format!("Lapine probability overlay: {error}"));
    }
    // Acquire all service locks before committing the fully loaded snapshot.
    let mut persistence = lock(&state.persistence)?;
    let mut catalog = lock(&state.catalog)?;
    let mut skills = lock(&state.skills)?;
    persistence.replace_catalogs(data.persistence_catalogs);
    persistence.replace_runtime(Some(data.runtime));
    *catalog = Some(data.catalog);
    *skills = Some(data.skills);
    *lock(&state.startup_error)? = data.legacy_error;
    Ok(())
}

#[tauri::command]
pub async fn host_status(app: AppHandle) -> Result<HostStatus, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let mut attempted = lock(&state.startup_attempted)?;
        if !*attempted {
            *attempted = true;
            lock(&state.divine_pride)?.restore_remembered();
            let result = std::env::current_exe()
                .map_err(|e| e.to_string())
                .and_then(|exe| portable_data_dir(&exe))
                .and_then(|path| match path {
                    Some(path) => load_data(&app, &state, &path, true),
                    None => Ok(()),
                });
            if let Err(e) = result {
                *lock(&state.startup_error)? = Some(e);
            }
        }
        status(&state)
    })
    .await
}

#[tauri::command]
pub async fn catalog_search(app: AppHandle, request: SearchRequest) -> Result<SearchPage, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        runtime.search(&request)
    })
    .await
}
#[tauri::command]
pub async fn character_stats(
    app: AppHandle,
    draft: Draft,
    id: Option<String>,
) -> Result<ro_host_core::status_projection::CharacterProjection, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        let rules = skills
            .as_ref()
            .map(|s| s.rules())
            .unwrap_or(&runtime.skill_rules);
        let mut projection = ro_host_core::status_projection::project_live(
            &persistence,
            id.as_deref(),
            &draft,
            rules,
        )?;
        if let Some(skills) = skills.as_ref() {
            skills.annotate_damage_choices(&mut projection.damage_skills);
            if let Some(damage) = projection.calculation.damage.as_mut() {
                if let Some(name) = skills.calculation_name(&damage.skill_id) {
                    damage.skill_name = Some(name.to_owned());
                }
            }
        }
        Ok(projection)
    })
    .await
}
#[tauri::command]
pub async fn catalog_choices(app: AppHandle, request: SearchRequest) -> Result<SearchPage, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        persistence
            .runtime()
            .ok_or("Select runtime catalog first")?
            .search_choices(&request)
    })
    .await
}
#[tauri::command]
pub async fn item_sources(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<ro_core::core::io::item_sources::ItemSources, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        persistence
            .runtime()
            .ok_or("Select runtime catalog first")?
            .item_sources(&ids)
    })
    .await
}
#[tauri::command]
pub async fn catalog_select(app: AppHandle) -> Result<Option<HostStatus>, String> {
    worker(move || {
        let Some(path) = selected(app.dialog().file().blocking_pick_folder())? else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let mut attempted = lock(&state.startup_attempted)?;
        load_data(&app, &state, &path, false)?;
        *attempted = true;
        status(&state).map(Some)
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetRequest {
    kind: QueryKind,
    query: String,
    show_all: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RouteRequest {
    kind: QueryKind,
    target_id: String,
    show_all: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DetailRequest {
    kind: QueryKind,
    target_id: String,
    route_id: String,
}
fn with_catalog<T>(
    app: &AppHandle,
    query: impl FnOnce(&CatalogService) -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<HostState>();
    let catalog = lock(&state.catalog)?;
    query(
        catalog
            .as_ref()
            .ok_or("Select a game data directory first")?,
    )
}
#[tauri::command]
pub async fn enchant_slots(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, Vec<u8>>, String> {
    if ids.len() > 64 {
        return Err("too many item IDs".into());
    }
    worker(move || {
        with_catalog(&app, |c| {
            let mut out = std::collections::BTreeMap::new();
            for id in ids {
                if !id
                    .parse::<u64>()
                    .is_ok_and(|n| n > 0 && n.to_string() == id)
                {
                    return Err("invalid item identity".into());
                }
                let slots = c
                    .routes(QueryKind::Enchant, &id, false)?
                    .iter()
                    .filter_map(|row| row.id.rsplit_once(':')?.1.parse::<u8>().ok())
                    .filter(|s| *s < 4)
                    .collect::<std::collections::BTreeSet<_>>();
                out.insert(id, slots.into_iter().collect());
            }
            Ok(out)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_targets(
    app: AppHandle,
    request: TargetRequest,
) -> Result<Vec<Target>, String> {
    worker(move || {
        with_catalog(&app, |c| {
            c.targets(request.kind, &request.query, request.show_all)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_routes(app: AppHandle, request: RouteRequest) -> Result<Vec<Route>, String> {
    worker(move || {
        with_catalog(&app, |c| {
            c.routes(request.kind, &request.target_id, request.show_all)
        })
    })
    .await
}
#[tauri::command]
pub async fn catalog_detail(app: AppHandle, request: DetailRequest) -> Result<Detail, String> {
    worker(move || {
        with_catalog(&app, |c| {
            c.detail(request.kind, &request.target_id, &request.route_id)
        })
    })
    .await
}

fn workspace_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("workspace-session.json"))
}

// A WebView2 script confirm/alert can be suppressed by the host. These
// fixed-purpose, parented native dialogs do not depend on renderer dialogs.
#[tauri::command]
pub async fn workspace_prompt(
    app: AppHandle,
    window: WebviewWindow,
    kind: String,
    locale: String,
) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("main editor only".into());
    }
    let english = match locale.as_str() {
        "en-US" => true,
        "zh-TW" => false,
        _ => return Err("unsupported desktop locale".into()),
    };
    let (title, message, inform) = match (kind.as_str(), english) {
        ("workspace_close_dirty", false) => ("關閉應用程式", "仍有未儲存的專案。確定要關閉嗎？目前工作空間及未儲存修改會暫存，下次啟動時還原，不會覆寫原始專案。", false),
        ("workspace_close_dirty", true) => ("Close application", "There are unsaved projects. Close now? Workspace and unsaved edits will be recovered next time; original files will not be overwritten.", false),
        ("workspace_close", false) => ("關閉應用程式", "確定要關閉應用程式嗎？工作空間將暫存，下次啟動還原。", false),
        ("workspace_close", true) => ("Close application", "Close now? The workspace will be recovered next time.", false),
        ("workspace_close_unrecovered", false) => ("關閉應用程式", "工作空間尚未完成還原。確定要關閉且保留原有暫存紀錄嗎？本次未儲存修改不會寫入。", false),
        ("workspace_close_unrecovered", true) => ("Close application", "Recovery is unavailable. Close without overwriting the prior recovery record? Unsaved changes in this session will not be retained.", false),
        ("close_tab", false) => ("關閉專案", "關閉此工作空間分頁？此分頁的未儲存修改將不再保留於下次啟動的工作階段。", false),
        ("close_tab", true) => ("Close project", "Close this workspace tab? Unsaved changes in this tab will not be recovered next time.", false),
        ("save_baseline", false) => ("儲存比對基準", "儲存比對基準將啟用魔法省悟及武器值最大化，並重新計算。確定繼續？", false),
        ("save_baseline", true) => ("Save comparison baseline", "Saving the comparison baseline will enable Magic Comprehension and Weapon Perfection and recalculate. Continue?", false),
        ("baseline_saved", false) => ("儲存成功", "已儲存目前數據作為比對基準，並自動啟用魔法省悟、武器值最大化。", true),
        ("baseline_saved", true) => ("Saved", "Comparison baseline saved; Magic Comprehension and Weapon Perfection enabled.", true),
        _ => return Err("unsupported workspace prompt".into()),
    };
    worker(move || {
        Ok(app
            .dialog()
            .message(message)
            .title(title)
            .parent(&window)
            .kind(if inform {
                MessageDialogKind::Info
            } else {
                MessageDialogKind::Warning
            })
            .buttons(if inform {
                MessageDialogButtons::Ok
            } else {
                MessageDialogButtons::OkCancel
            })
            .blocking_show())
    })
    .await
}

#[tauri::command]
pub async fn workspace_restore(
    app: AppHandle,
) -> Result<Option<ro_host_core::persistence::WorkspaceRestored>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let path = workspace_path(&app)?;
        let mut persistence = lock(&state.persistence)?;
        persistence.restore_workspace(&path)
    })
    .await
}

#[tauri::command]
pub async fn workspace_close(
    app: AppHandle,
    request: Option<ro_host_core::persistence::WorkspaceRequest>,
) -> Result<(), String> {
    // When recovery failed, the main renderer may explicitly choose to close
    // without overwriting the previous session. Ordinary closes always save.
    if let Some(request) = request {
        let handle = app.clone();
        worker(move || {
            let state = handle.state::<HostState>();
            let path = workspace_path(&handle)?;
            let persistence = lock(&state.persistence)?;
            persistence.save_workspace(&path, request)
        })
        .await?;
    }
    app.get_webview_window("main")
        .ok_or("main window unavailable")?
        .destroy()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn project_review_rrf(
    state: State<'_, HostState>,
    window: WebviewWindow,
    id: String,
    draft: Draft,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("RRF review is only available in the main project window".into());
    }
    lock(&state.persistence)?.acknowledge_rrf_review(&id, &draft)
}
#[tauri::command]
pub async fn project_import_rrf(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<ro_host_core::persistence::ReplayImport>, String> {
    if window.label() != "main" {
        return Err("RRF import is only available in the main project window".into());
    }
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter("RO replay", &["rrf"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.import_replay(&path).map(Some);
        result
    })
    .await
}
#[tauri::command]
pub fn project_new(state: State<'_, HostState>) -> Result<ProjectSession, String> {
    lock(&state.persistence)?.new_project()
}
#[tauri::command]
pub async fn project_save_current(
    app: AppHandle,
    id: String,
    draft: Draft,
) -> Result<ProjectSession, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.save_current(&id, &draft, state.eligibility())?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn catalog_names(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.item_names(&ids)?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn monster_names(
    app: AppHandle,
    ids: Vec<String>,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.monster_names(&ids)?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn rune_choices(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.rune_choices()?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn buff_choices(app: AppHandle) -> Result<Vec<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.buff_choices()?;
        Ok(result)
    })
    .await
}
#[tauri::command]
pub async fn available_attack_triggers(
    app: AppHandle,
    draft: Draft,
) -> Result<Vec<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.available_attack_triggers(&draft)?;
        Ok(result)
    })
    .await
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RocExportResult {
    has_unexportable_formula: bool,
}

#[tauri::command]
pub async fn project_export_roc(
    app: AppHandle,
    id: Option<String>,
    draft: Draft,
) -> Result<Option<RocExportResult>, String> {
    worker(move || {
        let prepared = {
            let state = app.state::<HostState>();
            let persistence = lock(&state.persistence)?;
            let skills = lock(&state.skills)?;
            let rules = skills
                .as_ref()
                .ok_or("Select runtime catalog first")?
                .rules();
            ro_host_core::roc_export::prepare(&persistence, id.as_deref(), &draft, rules)?
        };
        let Some(output) = selected(
            app.dialog()
                .file()
                .add_filter("ROCalculator ROC", &["roc"])
                .set_file_name("character.roc")
                .blocking_save_file(),
        )?
        else {
            return Ok(None);
        };
        prepared.write(&output)?;
        Ok(Some(RocExportResult {
            has_unexportable_formula: prepared.has_unexportable_formula,
        }))
    })
    .await
}

#[tauri::command]
pub async fn project_export_png(app: AppHandle, id: String) -> Result<Option<()>, String> {
    worker(move || {
        let Some(cover) = selected(
            app.dialog()
                .file()
                .add_filter("PNG cover", &["png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let Some(output) = selected(
            app.dialog()
                .file()
                .add_filter("RO project PNG", &["png"])
                .set_file_name("character.png")
                .blocking_save_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        lock(&state.persistence)?.export_png(&id, &cover, &output)?;
        Ok(Some(()))
    })
    .await
}

#[tauri::command]
pub async fn project_open(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<ProjectSession>, String> {
    let context = standalone_windows::project_context(&window)?;
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter("RO project", &["json", "png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let mut child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            c.check()?;
        }
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.open_project(&path, state.eligibility())?;
        if let Some(c) = child.as_mut() {
            c.remember(result.id.clone());
        }
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn project_save(
    app: AppHandle,
    id: Option<String>,
    draft: Draft,
    preferred_name: Option<String>,
) -> Result<Option<ProjectSession>, String> {
    worker(move || {
        let filename = ro_host_core::persistence::project_save_filename(preferred_name.as_deref());
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("RO project JSON", &["json"])
                .set_file_name(&filename)
                .blocking_save_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.save_project(
            &path,
            id.as_deref(),
            &draft,
            state.eligibility(),
        )?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub fn project_duplicate(
    state: State<'_, HostState>,
    window: WebviewWindow,
    id: String,
) -> Result<ProjectSession, String> {
    let ctx = standalone_windows::project_context(&window)?;
    let mut child = ctx.as_ref().map(|c| lock(c)).transpose()?;
    if let Some(c) = child.as_ref() {
        c.require_project(Some(&id))?;
    }
    let duplicate = lock(&state.persistence)?.duplicate(&id)?;
    if let Some(c) = child.as_mut() {
        c.remember(duplicate.id.clone());
    }
    Ok(duplicate)
}
#[tauri::command]
pub fn project_close(
    state: State<'_, HostState>,
    window: WebviewWindow,
    id: String,
) -> Result<(), String> {
    let ctx = standalone_windows::project_context(&window)?;
    let mut child = ctx.as_ref().map(|c| lock(c)).transpose()?;
    if let Some(c) = child.as_ref() {
        c.require_project(Some(&id))?;
    }
    lock(&state.persistence)?.release(&id);
    if let Some(c) = child.as_mut() {
        c.forget(&id);
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlayerRequest {
    job_id: u32,
    base_level: u16,
}
impl From<PlayerRequest> for Player {
    fn from(value: PlayerRequest) -> Self {
        Self {
            job_id: value.job_id,
            base_level: value.base_level,
        }
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EnhancementPreviewRequest {
    slot: u16,
    item_id: String,
    refine: u8,
    grade: u8,
    player: PlayerRequest,
}
#[tauri::command]
pub fn equipment_enhancement_preview(
    state: State<'_, HostState>,
    request: EnhancementPreviewRequest,
) -> Result<EffectiveEnhancementView, String> {
    lock(&state.persistence)?.preview_enhancement(
        request.slot,
        &request.item_id,
        request.refine,
        request.grade,
        request.player.into(),
    )
}
fn preset_store() -> Result<ro_host_core::preset_store::PresetStore, String> {
    ro_host_core::preset_store::PresetStore::beside_executable(
        &std::env::current_exe().map_err(|e| e.to_string())?,
    )
}
fn category_slot(kind: ro_core::core::io::category_preset::PresetKind) -> u16 {
    use ro_core::core::io::category_preset::PresetKind;
    match kind {
        PresetKind::Rune => 100,
        PresetKind::Pet => 101,
        PresetKind::Skill => 102,
    }
}
#[tauri::command]
pub async fn preset_list(slot: u16) -> Result<Vec<String>, String> {
    worker(move || preset_store()?.list(slot)).await
}
#[tauri::command]
pub async fn preset_delete(slot: u16, name: String) -> Result<(), String> {
    worker(move || preset_store()?.delete(slot, &name)).await
}
#[tauri::command]
pub async fn equipment_open(
    app: AppHandle,
    slot: u16,
    player: PlayerRequest,
    name: String,
) -> Result<Option<ro_host_core::preset_store::NamedEquipmentPreset>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let result = preset_store()?.open_equipment(&persistence, slot, &name, player.into())?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn category_preset_open(
    app: AppHandle,
    kind: ro_core::core::io::category_preset::PresetKind,
    name: String,
) -> Result<Option<ro_host_core::preset_store::NamedCategoryPreset>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let result =
            preset_store()?.open_category(&persistence, category_slot(kind), &name, kind)?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn category_preset_save(
    app: AppHandle,
    preset: ro_host_core::persistence::CategoryPresetDraft,
    suggested_name: Option<String>,
    replace: Option<bool>,
    legacy_name: Option<String>,
) -> Result<bool, String> {
    worker(move || {
        let state = app.state::<HostState>();
        use ro_host_core::persistence::CategoryPresetDraft;
        let slot = match &preset {
            CategoryPresetDraft::Rune(_) => 100,
            CategoryPresetDraft::Pet(_) => 101,
            CategoryPresetDraft::Skill(_) => 102,
        };
        preset_store()?.save_migrating(
            slot,
            suggested_name.as_deref().unwrap_or(""),
            replace.unwrap_or(false),
            legacy_name.as_deref(),
            |path| lock(&state.persistence)?.save_category_preset(path, &preset),
        )?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn equipment_save(
    app: AppHandle,
    slot: u16,
    piece: EquipmentDraft,
    player: PlayerRequest,
    suggested_name: Option<String>,
    replace: Option<bool>,
    legacy_name: Option<String>,
) -> Result<bool, String> {
    worker(move || {
        let state = app.state::<HostState>();
        preset_store()?.save_migrating(
            slot,
            suggested_name.as_deref().unwrap_or(""),
            replace.unwrap_or(false),
            legacy_name.as_deref(),
            |path| {
                lock(&state.persistence)?.save_equipment_for_player(
                    path,
                    slot,
                    &piece,
                    player.into(),
                )
            },
        )?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub fn divine_pride_open(kind: String, id: String) -> Result<(), String> {
    crate::divine_pride::open_entry(&kind, &id)
}
#[tauri::command]
pub fn divine_pride_preferences(
    window: WebviewWindow,
    state: State<'_, HostState>,
    action: String,
    key: Option<String>,
    remember: Option<bool>,
) -> Result<serde_json::Value, String> {
    crate::standalone_windows::context(
        &window,
        Some(crate::standalone_windows::Kind::Preferences),
    )?;
    let mut dp = lock(&state.divine_pride)?;
    match action.as_str() {
        "status" => {}
        "save" => dp.save_preference(key, remember.unwrap_or(false))?,
        "clear" => dp.clear_preference()?,
        _ => return Err("invalid preferences action".into()),
    }
    Ok(dp.preference_status())
}
#[tauri::command]
pub async fn divine_pride_config(app: AppHandle, window: WebviewWindow) -> Result<bool, String> {
    crate::standalone_windows::context(
        &window,
        Some(crate::standalone_windows::Kind::Preferences),
    )?;
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter("JSON", &["json"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(false);
        };
        let key = ro_host_core::divine_pride::key_from_config(&path)?;
        lock(&app.state::<HostState>().divine_pride)?.set_key(Some(key))?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn divine_pride_monster(
    app: AppHandle,
    id: String,
    fresh: bool,
) -> Result<ro_host_core::divine_pride::MonsterLookup, String> {
    worker(move || {
        let id = ro_host_core::divine_pride::canonical_id(&id)?;
        let state = app.state::<HostState>();
        // Cache is separate from committed / chooser-controlled data files.
        let dir = app
            .path()
            .app_local_data_dir()
            .map_err(|_| "Local cache directory unavailable")?
            .join("monster-cache");
        let result = if !fresh {
            if let Ok(cached) = ro_host_core::divine_pride::read_cache(&dir, id) {
                cached
            } else {
                let local = lock(&state.persistence)?
                    .runtime()
                    .ok_or("Select runtime catalog first")?
                    .monster_snapshot(id)
                    .ok()
                    .cloned();
                if let Some(monster) = local {
                    return Ok(ro_host_core::divine_pride::MonsterLookup {
                        monster,
                        source: "local",
                        fetched_at: None,
                    });
                }
                lock(&state.divine_pride)?.lookup(&dir, id, false)?
            }
        } else {
            lock(&state.divine_pride)?.lookup(&dir, id, true)?
        };
        lock(&state.persistence)?.register_verified_monster(result.monster.clone())?;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub fn monster_snapshot(
    state: State<'_, HostState>,
    id: String,
) -> Result<ro_core::monster::Monster, String> {
    let persistence = lock(&state.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    let id: u32 = id.parse().map_err(|_| "Invalid monster ID")?;
    runtime.monster_snapshot(id).cloned().map_err(str::to_owned)
}

#[tauri::command]
pub fn skill_allocation_view(
    state: State<'_, HostState>,
    job_id: u32,
    levels: Vec<ro_host_core::persistence::LearnedSkillDraft>,
    id: Option<u32>,
    desired: Option<u16>,
) -> Result<ro_host_core::skill_allocation_view::AllocationView, String> {
    let persistence = lock(&state.persistence)?;
    let edit = match (id, desired) {
        (Some(id), Some(level)) => Some((id, level)),
        (None, None) => None,
        _ => return Err("Incomplete skill edit".into()),
    };
    ro_host_core::skill_allocation_view::apply(
        persistence
            .runtime()
            .ok_or("Select runtime catalog first")?,
        job_id,
        levels,
        edit,
    )
}

#[tauri::command]
pub fn job_tree(state: State<'_, HostState>, job_id: u32) -> Result<JobTreeView, String> {
    let persistence = lock(&state.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    runtime.trees.for_job(job_id, &runtime.skills)
}

#[tauri::command]
pub async fn replay_open(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Metadata>, String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Replay))?;
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter("RO replay", &["rrf"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let mut context = lock(&ctx)?;
        context.check()?;
        context.replay.open(&path).map(Some)
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayRefreshRequest {
    file: String,
    latest: bool,
}
#[tauri::command]
pub async fn replay_refresh(
    window: WebviewWindow,
    request: ReplayRefreshRequest,
) -> Result<Metadata, String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Replay))?;
    worker(move || {
        let mut c = lock(&ctx)?;
        c.check()?;
        c.replay.refresh(&request.file, request.latest)
    })
    .await
}
#[tauri::command]
pub async fn replay_query(window: WebviewWindow, request: Query) -> Result<View, String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Replay))?;
    worker(move || {
        let c = lock(&ctx)?;
        c.check()?;
        c.replay.query(&request)
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PacketRequest {
    file: String,
    id: String,
}
#[tauri::command]
pub fn replay_packet(window: WebviewWindow, request: PacketRequest) -> Result<View, String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Replay))?;
    let c = lock(&ctx)?;
    c.check()?;
    c.replay.packet_detail(&request.file, &request.id)
}
#[tauri::command]
pub fn replay_close(window: WebviewWindow, id: String) -> Result<(), String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Replay))?;
    let mut c = lock(&ctx)?;
    c.check()?;
    c.replay.close(&id)
}

#[tauri::command]
pub fn skill_rows(state: State<'_, HostState>) -> Result<Vec<SkillRow>, String> {
    Ok(lock(&state.skills)?
        .as_ref()
        .ok_or("Select skill data directory first")?
        .rows())
}
#[tauri::command]
pub fn skill_official(state: State<'_, HostState>, id: String) -> Result<SkillRuleSpec, String> {
    lock(&state.skills)?
        .as_ref()
        .ok_or("Select skill data directory first")?
        .official(&id)
}
#[tauri::command]
pub fn skill_set(
    app: AppHandle,
    state: State<'_, HostState>,
    id: String,
    name: String,
    spec: SkillRuleSpec,
) -> Result<(), String> {
    lock(&state.skills)?
        .as_mut()
        .ok_or("Select skill data directory first")?
        .set(id, name, spec)?;
    let _ = app.emit_to("main", "ro-skills-changed", ());
    Ok(())
}
#[tauri::command]
pub fn skill_remove(app: AppHandle, state: State<'_, HostState>, id: String) -> Result<(), String> {
    lock(&state.skills)?
        .as_mut()
        .ok_or("Select skill data directory first")?
        .remove(&id)?;
    let _ = app.emit_to("main", "ro-skills-changed", ());
    Ok(())
}
#[tauri::command]
pub fn skill_restore(
    app: AppHandle,
    state: State<'_, HostState>,
    id: String,
) -> Result<(), String> {
    lock(&state.skills)?
        .as_mut()
        .ok_or("Select skill data directory first")?
        .restore(&id)?;
    let _ = app.emit_to("main", "ro-skills-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn project_diagnose(app: AppHandle) -> Result<Option<LegacyDiagnostic>, String> {
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("Legacy project", &["json", "png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.diagnose_legacy(&path)?;
        Ok(Some(result))
    })
    .await
}

#[tauri::command]
pub async fn function_catalog(
    app: AppHandle,
) -> Result<ro_host_core::function_catalog::FunctionCatalog, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        ro_host_core::function_catalog::catalog(persistence.runtime().map(|r| &r.skills))
    })
    .await
}
#[tauri::command]
pub async fn function_generate(
    app: AppHandle,
    id: String,
    args: Vec<ro_host_core::function_catalog::ArgumentInput>,
) -> Result<ro_host_core::function_catalog::GeneratedFunction, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        ro_host_core::function_catalog::generate(
            persistence.runtime().map(|r| &r.skills),
            &id,
            &args,
        )
    })
    .await
}
#[tauri::command]
pub async fn function_preview(
    source: String,
) -> Result<ro_host_core::function_catalog::Preview, String> {
    worker(move || Ok(ro_host_core::function_catalog::preview(&source))).await
}

fn probability_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("lapine-probabilities.json"))
}
fn require_lapine(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "query-lapine" {
        Ok(())
    } else {
        Err("Lapine tool window only".into())
    }
}
#[tauri::command]
pub async fn lapine_profile(
    app: AppHandle,
    window: tauri::WebviewWindow,
    target_id: String,
    route_id: String,
) -> Result<ro_host_core::catalog::LapineProfileView, String> {
    require_lapine(&window)?;
    worker(move || {
        let state = app.state::<HostState>();
        let catalog = lock(&state.catalog)?;
        catalog
            .as_ref()
            .ok_or("catalog unavailable")?
            .lapine_profile(&target_id, &route_id)
    })
    .await
}
#[tauri::command]
pub async fn lapine_roll(
    app: AppHandle,
    window: tauri::WebviewWindow,
    target_id: String,
    route_id: String,
    key: String,
) -> Result<ro_host_core::catalog::LapineOutcome, String> {
    require_lapine(&window)?;
    worker(move || {
        let state = app.state::<HostState>();
        let catalog = lock(&state.catalog)?;
        catalog
            .as_ref()
            .ok_or("catalog unavailable")?
            .roll_lapine(&target_id, &route_id, &key)
    })
    .await
}
#[tauri::command]
pub async fn lapine_profile_save(
    app: AppHandle,
    window: tauri::WebviewWindow,
    target_id: String,
    route_id: String,
    key: String,
    profile: ro_core::core::tools::lapine::Profile,
    confirm_overflow: bool,
) -> Result<ro_host_core::catalog::LapineProfileView, String> {
    require_lapine(&window)?;
    worker(move || {
        let path = probability_path(&app)?;
        let state = app.state::<HostState>();
        let mut catalog = lock(&state.catalog)?;
        catalog
            .as_mut()
            .ok_or("catalog unavailable")?
            .update_probability_profile(
                &path,
                &target_id,
                &route_id,
                &key,
                profile,
                confirm_overflow,
            )
    })
    .await
}
#[tauri::command]
pub async fn lapine_profile_reload(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    require_lapine(&window)?;
    worker(move || {
        let path = probability_path(&app)?;
        let state = app.state::<HostState>();
        let mut catalog = lock(&state.catalog)?;
        catalog
            .as_mut()
            .ok_or("catalog unavailable")?
            .load_probability_overlay(&path)
    })
    .await
}

#[tauri::command]
pub async fn lapine_profile_preview(
    app: AppHandle,
    window: tauri::WebviewWindow,
    target_id: String,
    route_id: String,
    key: String,
    profile: ro_core::core::tools::lapine::Profile,
) -> Result<ro_host_core::catalog::ProbabilityPreview, String> {
    require_lapine(&window)?;
    worker(move || {
        let state = app.state::<HostState>();
        let catalog = lock(&state.catalog)?;
        let catalog = catalog.as_ref().ok_or("catalog unavailable")?;
        if catalog.lapine_profile(&target_id, &route_id)?.key != key {
            return Err("probability route has changed".into());
        }
        catalog.probability_preview(&profile)
    })
    .await
}

#[tauri::command]
pub async fn batch_scan(
    app: AppHandle,
    window: WebviewWindow,
    mode: ro_host_core::batch_migration::BatchMode,
    player: PlayerRequest,
) -> Result<Option<ro_host_core::batch_migration::BatchReport>, String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Batch))?;
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .blocking_pick_folder(),
        )?
        else {
            return Ok(None);
        };
        let mut c = lock(&ctx)?;
        c.check()?;
        let state = app.state::<HostState>();
        let mut persistence = lock(&state.persistence)?;
        c.batch
            .scan(
                &mut persistence,
                &path,
                mode,
                player.into(),
                state.eligibility(),
            )
            .map(Some)
    })
    .await
}
#[tauri::command]
pub async fn batch_execute(
    app: AppHandle,
    window: WebviewWindow,
    id: u32,
) -> Result<ro_host_core::batch_migration::BatchReport, String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Batch))?;
    worker(move || {
        let mut c = lock(&ctx)?;
        c.check()?;
        let state = app.state::<HostState>();
        let mut persistence = lock(&state.persistence)?;
        c.batch.execute(&mut persistence, id, state.eligibility())
    })
    .await
}
#[tauri::command]
pub fn batch_cancel(window: WebviewWindow, id: u32) -> Result<(), String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Batch))?;
    let mut c = lock(&ctx)?;
    c.check()?;
    c.batch.cancel(id);
    Ok(())
}

fn damage_baseline_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("damage-comparison.json"))
}
#[tauri::command]
pub async fn damage_baseline_restore(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    worker(move || ro_host_core::damage_baseline::restore(&damage_baseline_path(&app)?)).await
}
#[tauri::command]
pub async fn damage_baseline_save(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
) -> Result<serde_json::Value, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::damage_baseline::save(
            &persistence,
            rules,
            &damage_baseline_path(&app)?,
            source,
        )
    })
    .await
}
#[tauri::command]
pub async fn damage_baseline_sync(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
) -> Result<serde_json::Value, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::damage_baseline::compare_synced(
            &persistence,
            rules,
            &damage_baseline_path(&app)?,
            source,
        )
    })
    .await
}

#[tauri::command]
pub async fn project_compare(
    app: AppHandle,
    window: WebviewWindow,
    request: ro_host_core::analysis::CompareRequest,
) -> Result<serde_json::Value, String> {
    let context = standalone_windows::project_context(&window)?;
    worker(move || {
        let child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            for entry in &request.entries {
                c.require_project(entry.source.native_id.as_deref())?;
            }
        }
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::analysis::compare(&persistence, rules, request)
    })
    .await
}

#[tauri::command]
pub async fn rotation_catalog(
    app: AppHandle,
    window: WebviewWindow,
    job_id: u32,
) -> Result<serde_json::Value, String> {
    standalone_windows::context(&window, Some(Kind::Rotation))?;
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        let skills = lock(&state.skills)?;
        Ok(ro_host_core::analysis::rotation_catalog(
            runtime,
            skills.as_ref().ok_or("Skill rules unavailable")?,
            job_id,
        ))
    })
    .await
}
#[tauri::command]
pub async fn project_rotation(
    app: AppHandle,
    window: WebviewWindow,
    request: ro_host_core::analysis::RotationRequest,
) -> Result<serde_json::Value, String> {
    let context = standalone_windows::project_context(&window)?;
    worker(move || {
        let child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            c.require_project(request.source.native_id.as_deref())?;
        }
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::analysis::rotation(&persistence, rules, request)
    })
    .await
}

#[tauri::command]
pub fn betelgeuse_reduction(stars: u8, souls: u8) -> Result<u8, String> {
    ro_core::damage::betelgeuse_reduction(stars, souls).map_err(str::to_owned)
}
