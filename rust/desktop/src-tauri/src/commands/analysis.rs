//! Native live projection, comparison, baseline and rotation operations.
use super::{lock, worker, HostState};
use crate::standalone_windows::{self, Kind};
use ro_host_core::persistence::Draft;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, WebviewWindow};

#[tauri::command]
pub async fn character_stats(
    app: AppHandle,
    draft: Draft,
    id: Option<String>,
) -> Result<ro_host_core::status_projection::CharacterProjection, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        let rules = skills
            .as_ref()
            .map(|s| s.rules())
            .unwrap_or(&runtime.skill_rules);
        let mut projection = ro_host_core::status_projection::project_live(
            &persistence,
            id.as_deref(),
            &draft,
            rules,
        )?;
        if let Some(skills) = skills.as_ref() {
            skills.annotate_damage_choices(&mut projection.damage_skills);
            if let Some(damage) = projection.calculation.damage.as_mut() {
                if let Some(name) = skills.calculation_name(&damage.skill_id) {
                    damage.skill_name = Some(name.to_owned());
                }
            }
        }
        Ok(projection)
    })
    .await
}
fn damage_baseline_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("damage-comparison.json"))
}
#[tauri::command]
pub async fn damage_baseline_restore(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    worker(move || ro_host_core::damage_baseline::restore(&damage_baseline_path(&app)?)).await
}
#[tauri::command]
pub async fn damage_baseline_save(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
) -> Result<serde_json::Value, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::damage_baseline::save(
            &persistence,
            rules,
            &damage_baseline_path(&app)?,
            source,
        )
    })
    .await
}
#[tauri::command]
pub async fn damage_baseline_sync(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
    synchronized: Option<bool>,
) -> Result<serde_json::Value, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        let compare = if synchronized.unwrap_or(true) {
            ro_host_core::damage_baseline::compare_synced
        } else {
            ro_host_core::damage_baseline::compare_frozen
        };
        compare(&persistence, rules, &damage_baseline_path(&app)?, source)
    })
    .await
}

#[tauri::command]
pub async fn project_compare(
    app: AppHandle,
    window: WebviewWindow,
    request: ro_host_core::analysis::CompareRequest,
) -> Result<serde_json::Value, String> {
    let context = standalone_windows::project_context(&window)?;
    worker(move || {
        let child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            for entry in &request.entries {
                c.require_project(entry.source.native_id.as_deref())?;
            }
        }
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::analysis::compare(&persistence, rules, request)
    })
    .await
}

#[tauri::command]
pub async fn rotation_catalog(
    app: AppHandle,
    window: WebviewWindow,
    job_id: u32,
) -> Result<serde_json::Value, String> {
    standalone_windows::context(&window, Some(Kind::Rotation))?;
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let runtime = persistence
            .runtime()
            .ok_or("Select runtime catalog first")?;
        let skills = lock(&state.skills)?;
        Ok(ro_host_core::analysis::rotation_catalog(
            runtime,
            skills.as_ref().ok_or("Skill rules unavailable")?,
            job_id,
        ))
    })
    .await
}
#[tauri::command]
pub async fn project_rotation(
    app: AppHandle,
    window: WebviewWindow,
    request: ro_host_core::analysis::RotationRequest,
) -> Result<serde_json::Value, String> {
    let context = standalone_windows::project_context(&window)?;
    worker(move || {
        let child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            c.require_project(request.source.native_id.as_deref())?;
        }
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        let skills = lock(&state.skills)?;
        let rules = skills.as_ref().ok_or("Skill rules unavailable")?.rules();
        ro_host_core::analysis::rotation(&persistence, rules, request)
    })
    .await
}

#[tauri::command]
pub fn betelgeuse_reduction(stars: u8, souls: u8) -> Result<u8, String> {
    ro_core::damage::betelgeuse_reduction(stars, souls).map_err(str::to_owned)
}
