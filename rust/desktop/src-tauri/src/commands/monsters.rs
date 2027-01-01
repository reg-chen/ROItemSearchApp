//! Native Divine Pride preferences, lookup and monster snapshot access.
use super::{lock, selected, worker, HostState};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub fn divine_pride_open(kind: String, id: String) -> Result<(), String> {
    crate::divine_pride::open_entry(&kind, &id)
}
#[tauri::command]
pub fn divine_pride_preferences(
    window: WebviewWindow,
    state: State<'_, HostState>,
    action: String,
    key: Option<String>,
    remember: Option<bool>,
) -> Result<serde_json::Value, String> {
    crate::standalone_windows::context(
        &window,
        Some(crate::standalone_windows::Kind::Preferences),
    )?;
    let mut dp = lock(&state.divine_pride)?;
    match action.as_str() {
        "status" => {}
        "save" => dp.save_preference(key, remember.unwrap_or(false))?,
        "clear" => dp.clear_preference()?,
        _ => return Err("invalid preferences action".into()),
    }
    Ok(dp.preference_status())
}
#[tauri::command]
pub async fn divine_pride_config(app: AppHandle, window: WebviewWindow) -> Result<bool, String> {
    crate::standalone_windows::context(
        &window,
        Some(crate::standalone_windows::Kind::Preferences),
    )?;
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter("JSON", &["json"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(false);
        };
        let key = ro_host_core::divine_pride::key_from_config(&path)?;
        lock(&app.state::<HostState>().divine_pride)?.set_key(Some(key))?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn divine_pride_monster(
    app: AppHandle,
    id: String,
    fresh: bool,
) -> Result<ro_host_core::divine_pride::MonsterLookup, String> {
    worker(move || {
        let id = ro_host_core::divine_pride::canonical_id(&id)?;
        let state = app.state::<HostState>();
        // Cache is separate from committed / chooser-controlled data files.
        let dir = app
            .path()
            .app_local_data_dir()
            .map_err(|_| "Local cache directory unavailable")?
            .join("monster-cache");
        let result = if !fresh {
            if let Ok(cached) = ro_host_core::divine_pride::read_cache(&dir, id) {
                cached
            } else {
                let local = lock(&state.persistence)?
                    .runtime()
                    .ok_or("Select runtime catalog first")?
                    .monster_snapshot(id)
                    .ok()
                    .cloned();
                if let Some(monster) = local {
                    return Ok(ro_host_core::divine_pride::MonsterLookup {
                        monster,
                        source: "local",
                        fetched_at: None,
                    });
                }
                lock(&state.divine_pride)?.lookup(&dir, id, false)?
            }
        } else {
            lock(&state.divine_pride)?.lookup(&dir, id, true)?
        };
        lock(&state.persistence)?.register_verified_monster(result.monster.clone())?;
        Ok(result)
    })
    .await
}

#[tauri::command]
pub fn monster_snapshot(
    state: State<'_, HostState>,
    id: String,
) -> Result<ro_core::monster::Monster, String> {
    let persistence = lock(&state.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    let id: u32 = id.parse().map_err(|_| "Invalid monster ID")?;
    runtime.monster_snapshot(id).cloned().map_err(str::to_owned)
}
