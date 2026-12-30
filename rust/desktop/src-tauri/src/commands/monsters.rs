//! Native monster provider preferences, lookup and snapshot access.
use super::{lock, selected, worker, HostState};
use ro_host_core::monster_api::Provider;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub fn divine_pride_open(
    state: State<'_, HostState>,
    kind: String,
    id: String,
    provider: Option<Provider>,
) -> Result<(), String> {
    let provider = match provider {
        Some(p) => p,
        None => lock(&state.monster_apis)?.active(),
    };
    crate::monster_api::open_entry(provider, &kind, &id)
}
#[tauri::command]
pub async fn divine_pride_preferences(
    window: WebviewWindow,
    action: String,
    key: Option<String>,
    remember: Option<bool>,
    provider: Option<Provider>,
) -> Result<serde_json::Value, String> {
    crate::standalone_windows::context(
        &window,
        Some(crate::standalone_windows::Kind::Preferences),
    )?;
    let app = window.app_handle().clone();
    worker(move || {
        let state = app.state::<HostState>();
        let mut dp = lock(&state.monster_apis)?;
        let provider = provider.unwrap_or_default();
        match action.as_str() {
            "status" => {}
            "save" => dp.save_preference(provider, key, remember.unwrap_or(false))?,
            "select" => dp.select(
                provider,
                &window
                    .app_handle()
                    .path()
                    .app_local_data_dir()
                    .map_err(|_| "Preferences directory unavailable")?,
            )?,
            "clear" => dp.clear_preference(provider)?,
            _ => return Err("invalid preferences action".into()),
        }
        Ok(dp.preference_status())
    })
    .await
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
        let key = ro_host_core::monster_api::key_from_config(&path)?;
        lock(&app.state::<HostState>().monster_apis)?.set_key(Some(key))?;
        Ok(true)
    })
    .await
}
#[tauri::command]
pub async fn divine_pride_monster(
    app: AppHandle,
    id: String,
    fresh: bool,
) -> Result<ro_host_core::monster_api::MonsterLookupOutcome, String> {
    worker(move || {
        let id = ro_host_core::monster_api::canonical_id(&id)?;
        let state = app.state::<HostState>();
        // Cache is separate from committed / chooser-controlled data files.
        let dir = app
            .path()
            .app_local_data_dir()
            .map_err(|_| "Local cache directory unavailable")?;
        let mut service = lock(&state.monster_apis)?;
        let provider = service.active();
        let local = lock(&state.persistence)?
            .runtime_snapshot()
            .and_then(|runtime| runtime.monster_snapshot(id).ok().cloned());
        let root = lock(&state.data_root)?.clone();
        let saved = if provider == ro_host_core::monster_api::Provider::DivinePride && !fresh {
            root.as_deref()
                .and_then(|root| ro_host_core::monster_api::read_local_monster(root, id).ok())
        } else {
            None
        };
        let result = if !fresh {
            if let Some(saved) = saved {
                ro_host_core::monster_api::MonsterLookupOutcome::Full(Box::new(saved))
            } else if let Ok(cached) = provider.read_cache(&dir, id) {
                ro_host_core::monster_api::MonsterLookupOutcome::Full(Box::new(cached))
            } else {
                if let Some(monster) = local.clone() {
                    return Ok(ro_host_core::monster_api::MonsterLookupOutcome::Full(
                        Box::new(ro_host_core::monster_api::MonsterLookup {
                            monster,
                            source: "local",
                            fetched_at: None,
                            class_source: None,
                            native_data: None,
                        }),
                    ));
                }
                service.lookup(&dir, id, false, local.as_ref())?
            }
        } else {
            service.lookup(&dir, id, true, local.as_ref())?
        };
        drop(service);
        if let ro_host_core::monster_api::MonsterLookupOutcome::Full(ref full) = result {
            lock(&state.persistence)?.register_verified_monster(full.monster.clone())?;
        }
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
