//! Native data startup and catalog selection.
use super::{lock, selected, worker, HostState};
use ro_host_core::io_paths::AppDataFile;
use ro_host_core::startup::{portable_data_dir, LoadedData};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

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
fn status(state: &HostState) -> Result<HostStatus, String> {
    let persistence = lock(&state.persistence)?;
    let has_catalogs = persistence.has_catalogs();
    let runtime_ready = persistence.runtime().is_some();
    drop(persistence);
    Ok(HostStatus {
        startup_error: lock(&state.startup_error)?.clone(),
        catalog_ready: runtime_ready,
        skills_ready: lock(&state.skills)?.is_some(),
        replay_ready: true,
        // Equipment IO and previews require the selected runtime's actual
        // placement policy and identity catalog; the renderer never infers legality.
        equipment_ready: runtime_ready && has_catalogs,
        legacy_catalog_ready: has_catalogs,
    })
}
fn load_data(
    app: &AppHandle,
    state: &HostState,
    path: &std::path::Path,
    portable: bool,
) -> Result<(), String> {
    let canonical_root = path.canonicalize().map_err(|e| e.to_string())?;
    let overlay = crate::app_paths::local_file(app, AppDataFile::SkillRules)?;
    let mut data = if portable {
        LoadedData::load_portable(path, overlay)?
    } else {
        LoadedData::load(path, overlay)?
    };
    let lapine_overlay = crate::app_paths::local_file(app, AppDataFile::LapineProbabilities)?;
    // Validate existing user overlay without constructing optional catalog.
    if let Err(error) =
        ro_host_core::catalog::CatalogService::read_probability_overlay(&lapine_overlay)
    {
        data.legacy_error = Some(format!("Lapine probability overlay: {error}"));
    }
    // Acquire all service locks before committing the fully loaded snapshot.
    let mut persistence = lock(&state.persistence)?;
    let mut catalog = lock(&state.catalog)?;
    let mut skills = lock(&state.skills)?;
    persistence.replace_catalogs(data.persistence_catalogs);
    persistence.replace_runtime(Some(data.runtime.clone()));
    catalog.replace(canonical_root.clone(), data.runtime, lapine_overlay);
    *lock(&state.data_root)? = Some(canonical_root);
    *skills = Some(std::sync::Arc::new(data.skills));
    *lock(&state.startup_error)? = data.legacy_error;
    Ok(())
}

// Both setup and the first renderer request enter this same serialized gate.
fn with_initialized<T>(
    app: &AppHandle,
    state: &HostState,
    after: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let mut attempted = lock(&state.startup_attempted)?;
    if !*attempted {
        lock(&state.monster_apis)?
            .restore_remembered(crate::app_paths::local_root(app).ok().as_deref());
        *attempted = true;
        let result = std::env::current_exe()
            .map_err(|e| e.to_string())
            .and_then(|exe| {
                let root = exe
                    .parent()
                    .ok_or("application directory unavailable")?
                    .canonicalize()
                    .map_err(|e| e.to_string())?;
                ro_host_core::updater::transaction::recover(&root)?;
                portable_data_dir(&exe)
            })
            .and_then(|path| match path {
                Some(path) => load_data(app, state, &path, true),
                None => Ok(()),
            });
        if let Err(e) = result {
            *lock(&state.startup_error)? = Some(e);
        }
    }
    after()
}

/// Start native data preparation while the renderer initializes. Never block
/// the UI thread; host_status waits for this same gate before reporting ready.
pub(crate) fn start_background(app: AppHandle) {
    std::mem::drop(tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<HostState>();
        with_initialized(&app, &state, || Ok(()))
    }));
}

#[tauri::command]
pub async fn host_status(app: AppHandle) -> Result<HostStatus, String> {
    worker(move || {
        let state = app.state::<HostState>();
        with_initialized(&app, &state, || status(&state))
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
