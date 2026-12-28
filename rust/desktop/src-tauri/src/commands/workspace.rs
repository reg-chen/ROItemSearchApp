//! Native workspace recovery, close and fixed-purpose prompts.
use super::{lock, worker, HostState};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewWindow};

fn workspace_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("workspace-session.json"))
}

// Fixed-purpose confirmation is rendered by a separately themed owned
// WebView, not the main renderer or an OS message box.
#[tauri::command]
pub async fn workspace_prompt(
    app: AppHandle,
    window: WebviewWindow,
    kind: String,
    locale: String,
) -> Result<bool, String> {
    crate::prompt_window::open(app, window, &kind, &locale).await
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
