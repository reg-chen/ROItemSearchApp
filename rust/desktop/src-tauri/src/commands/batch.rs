//! Scoped native batch migration preview and execution.
use super::{lock, presets::PlayerRequest, selected, worker, HostState};
use crate::standalone_windows::{self, Kind};
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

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
