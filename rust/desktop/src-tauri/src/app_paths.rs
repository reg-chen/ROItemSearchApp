//! Resolve platform-owned storage roots at the Tauri boundary.
use ro_host_core::io_paths::AppDataFile;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub fn local_root(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_local_data_dir().map_err(|e| e.to_string())
}
pub fn local_file(app: &AppHandle, file: AppDataFile) -> Result<PathBuf, String> {
    Ok(file.resolve(&local_root(app)?))
}
