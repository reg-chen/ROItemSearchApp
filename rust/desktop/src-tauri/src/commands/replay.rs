//! Scoped native replay viewer operations.
use super::{lock, selected, worker, HostState};
use crate::standalone_windows::{self, Kind};
use ro_core::core::tools::replay::viewer::{Metadata, Query, View};
use serde::Deserialize;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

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
    let app = window.app_handle().clone();
    worker(move || {
        let state = app.state::<HostState>();
        let runtime = lock(&state.persistence)?.runtime_snapshot();
        let c = lock(&ctx)?;
        c.check()?;
        c.replay
            .query_with_skills(&request, runtime.as_ref().map(|r| &r.skills))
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
    let state = window.app_handle().state::<HostState>();
    let runtime = lock(&state.persistence)?.runtime_snapshot();
    let c = lock(&ctx)?;
    c.check()?;
    c.replay.packet_detail_with_skills(
        &request.file,
        &request.id,
        runtime.as_ref().map(|r| &r.skills),
    )
}
#[tauri::command]
pub fn replay_close(window: WebviewWindow, id: String) -> Result<(), String> {
    let ctx = standalone_windows::context(&window, Some(Kind::Replay))?;
    let mut c = lock(&ctx)?;
    c.check()?;
    c.replay.close(&id)
}
