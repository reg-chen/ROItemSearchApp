//! Native integration point for the verified updater launcher.
use ro_host_core::updater_shutdown::ShutdownCoordinator;
use std::{process::Child, time::Duration};
use tauri::{AppHandle, Manager};

/// The caller must verify the helper and candidate before spawning the helper
/// with piped stdin/stdout. This is deliberately not a Tauri IPC command.
pub async fn request_verified_shutdown(app: &AppHandle, child: Child) -> Result<String, String> {
    let handle = app.clone();
    let id = tauri::async_runtime::spawn_blocking(move || {
        handle.state::<ShutdownCoordinator>().begin(
            child,
            Duration::from_secs(30),
            Duration::from_secs(120),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    let state = app.state::<ShutdownCoordinator>();
    let result = app
        .get_webview_window("main")
        .ok_or_else(|| "main window unavailable".to_string())
        .and_then(|w| w.close().map_err(|e| e.to_string()));
    if let Err(e) = result {
        state.cancel(&id);
        return Err(e);
    }
    Ok(id)
}
