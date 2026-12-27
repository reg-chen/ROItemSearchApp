// Native entry adapter only: file/folder paths come from OS dialogs, never IPC.
use ro_core::core::io::adapters::plan::Scope;
use ro_core::core::tools::{
    replay::viewer::{Metadata, Query, View},
    Detail, QueryKind, Route, Target,
};
use ro_host_core::{
    catalog::CatalogService,
    persistence::{
        Draft, Eligibility, EquipmentDraft, Persistence, PersistenceCatalogs, ProjectSession,
    },
    replay::ReplayService,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

pub struct HostState {
    catalog: Mutex<Option<CatalogService>>,
    persistence: Mutex<Persistence>,
    replay: Mutex<ReplayService>,
    eligibility: Option<Arc<dyn Fn(&Scope, u64) -> bool + Send + Sync>>,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            catalog: Mutex::new(None),
            persistence: Mutex::new(Persistence::new(None)),
            replay: Mutex::new(ReplayService::default()),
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
    catalog_ready: bool,
    replay_ready: bool,
    equipment_ready: bool,
    legacy_catalog_ready: bool,
}

fn lock<T>(value: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    value
        .lock()
        .map_err(|_| "Desktop service unavailable".into())
}

fn status(state: &HostState) -> Result<HostStatus, String> {
    let has_catalogs = lock(&state.persistence)?.has_catalogs();
    Ok(HostStatus {
        catalog_ready: lock(&state.catalog)?.is_some(),
        replay_ready: true,
        // Core does not yet expose the real placement policy. Neither the host
        // nor WebView may infer legality or substitute an always-true predicate.
        equipment_ready: state.eligibility().is_some() && has_catalogs,
        legacy_catalog_ready: has_catalogs,
    })
}

async fn worker<T: Send + 'static>(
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

#[tauri::command]
pub fn host_status(state: State<'_, HostState>) -> Result<HostStatus, String> {
    status(&state)
}

#[tauri::command]
pub async fn catalog_select(app: AppHandle) -> Result<Option<HostStatus>, String> {
    worker(move || {
        let Some(path) = selected(app.dialog().file().blocking_pick_folder())? else {
            return Ok(None);
        };
        let catalog = CatalogService::load(&path)?;
        // Legacy name migration is independent of read-only tools. A missing
        // optional legacy source does not make the read-only catalog unusable.
        let persistence_catalogs = PersistenceCatalogs::load_embedded_jobs(&path).ok();
        let state = app.state::<HostState>();
        lock(&state.persistence)?.replace_catalogs(persistence_catalogs);
        *lock(&state.catalog)? = Some(catalog);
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

#[tauri::command]
pub async fn project_open(app: AppHandle) -> Result<Option<ProjectSession>, String> {
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("RO project", &["json", "png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.open_project(&path, state.eligibility())?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn project_save(
    app: AppHandle,
    id: Option<String>,
    draft: Draft,
) -> Result<Option<ProjectSession>, String> {
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("RO project JSON", &["json"])
                .set_file_name("character.json")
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
    id: String,
) -> Result<ProjectSession, String> {
    lock(&state.persistence)?.duplicate(&id)
}
#[tauri::command]
pub fn project_close(state: State<'_, HostState>, id: String) -> Result<(), String> {
    lock(&state.persistence)?.release(&id);
    Ok(())
}

#[tauri::command]
pub async fn equipment_open(app: AppHandle, slot: u16) -> Result<Option<EquipmentDraft>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let gate = state
            .eligibility()
            .ok_or("Equipment placement policy is not connected")?;
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("Equipment JSON", &["json"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let result = lock(&state.persistence)?.open_equipment(&path, slot, Some(gate))?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn equipment_save(
    app: AppHandle,
    slot: u16,
    piece: EquipmentDraft,
) -> Result<bool, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let gate = state
            .eligibility()
            .ok_or("Equipment placement policy is not connected")?;
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("Equipment JSON", &["json"])
                .set_file_name(format!("equipment-slot-{slot}.json"))
                .blocking_save_file(),
        )?
        else {
            return Ok(false);
        };
        lock(&state.persistence)?.save_equipment(&path, slot, &piece, Some(gate))?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn replay_open(app: AppHandle) -> Result<Option<Metadata>, String> {
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("RO replay", &["rrf"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.replay)?.open(&path)?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn replay_query(app: AppHandle, request: Query) -> Result<View, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.replay)?.query(&request)?;
        Ok(result)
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
pub fn replay_packet(state: State<'_, HostState>, request: PacketRequest) -> Result<View, String> {
    lock(&state.replay)?.packet_detail(&request.file, &request.id)
}
#[tauri::command]
pub fn replay_close(state: State<'_, HostState>, id: String) -> Result<(), String> {
    lock(&state.replay)?.close(&id)
}
