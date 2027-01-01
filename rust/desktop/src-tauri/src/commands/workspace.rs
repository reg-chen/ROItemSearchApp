//! Native workspace recovery and close.
use super::{lock, worker, HostState};
use ro_host_core::{io_paths::AppDataFile, updater_shutdown::ShutdownCoordinator};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

fn workspace_path(app: &AppHandle) -> Result<PathBuf, String> {
    crate::app_paths::local_file(app, AppDataFile::WorkspaceSession)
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
    update_id: Option<String>,
) -> Result<(), String> {
    let updater = app.state::<ShutdownCoordinator>();
    if let Some(id) = &update_id {
        if request.is_none() || updater.pending_id().as_ref() != Some(id) {
            updater.cancel(id);
            return Err("updater requires an active request and a recovered workspace".into());
        }
    } else {
        updater.cancel_current();
    }
    // When recovery failed, the main renderer may explicitly choose to close
    // without overwriting the previous session. Ordinary closes always save.
    if let Some(request) = request {
        let handle = app.clone();
        if let Err(error) = worker(move || {
            let state = handle.state::<HostState>();
            let path = workspace_path(&handle)?;
            let persistence = lock(&state.persistence)?;
            persistence.save_workspace(&path, request)
        })
        .await
        {
            if let Some(id) = &update_id {
                updater.cancel(id);
            }
            return Err(error);
        }
    }
    if let Some(id) = &update_id {
        updater.mark_closing(id)?;
    }
    let closed = app
        .get_webview_window("main")
        .ok_or_else(|| "main window unavailable".to_string())
        .and_then(|window| window.destroy().map_err(|e| e.to_string()));
    if let Err(error) = closed {
        if let Some(id) = &update_id {
            updater.cancel(id);
        }
        return Err(error);
    }
    // The native Destroyed event sends approval; a successful command does
    // not by itself authorize the helper to replace any files.
    Ok(())
}

#[tauri::command]
pub fn workspace_close_cancel(app: AppHandle, update_id: String) {
    app.state::<ShutdownCoordinator>().cancel(&update_id);
}
