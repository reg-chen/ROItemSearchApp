//! Scoped native Lapine probability profile and roll operations.
use super::{
    catalog::{with_catalog, with_catalog_mut},
    worker,
};
use ro_host_core::io_paths::AppDataFile;
use std::path::PathBuf;
use tauri::AppHandle;

fn probability_path(app: &AppHandle) -> Result<PathBuf, String> {
    crate::app_paths::local_file(app, AppDataFile::LapineProbabilities)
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
        with_catalog(&app, |catalog| {
            catalog.lapine_profile(&target_id, &route_id)
        })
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
        with_catalog(&app, |catalog| {
            catalog.roll_lapine(&target_id, &route_id, &key)
        })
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
        with_catalog_mut(&app, |catalog| {
            catalog.update_probability_profile(
                &path,
                &target_id,
                &route_id,
                &key,
                profile,
                confirm_overflow,
            )
        })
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
        with_catalog_mut(&app, |catalog| catalog.load_probability_overlay(&path))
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
        with_catalog(&app, |catalog| {
            if catalog.lapine_profile(&target_id, &route_id)?.key != key {
                return Err("probability route has changed".into());
            }
            catalog.probability_preview(&profile)
        })
    })
    .await
}
