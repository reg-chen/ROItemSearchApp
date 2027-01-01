//! Scoped native Lapine probability profile and roll operations.
use super::{lock, worker, HostState};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub(super) fn probability_path(app: &AppHandle) -> Result<PathBuf, String> {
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
