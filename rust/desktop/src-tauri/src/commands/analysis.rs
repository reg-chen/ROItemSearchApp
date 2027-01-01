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
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let state = app.state::<HostState>();
        let (runtime, skills, native) =
            state.calculation_input(|p| p.resolve_draft(id.as_deref(), &draft))?;
        let rules = skills
            .as_ref()
            .map(|s| s.rules())
            .unwrap_or(&runtime.skill_rules);
        let mut projection =
            ro_host_core::status_projection::project_resolved(&runtime, native, &draft, rules)?;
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
    worker(move || {
        let state = app.state::<HostState>();
        let _baseline = lock(&state.baseline)?;
        ro_host_core::damage_baseline::restore(&damage_baseline_path(&app)?)
    })
    .await
}
#[tauri::command]
pub async fn damage_baseline_save(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
) -> Result<serde_json::Value, String> {
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let state = app.state::<HostState>();
        let _baseline = lock(&state.baseline)?;
        let (runtime, skills, project) = state
            .calculation_input(|p| p.resolve_draft(source.native_id.as_deref(), &source.draft))?;
        let skills = skills.ok_or("Skill rules unavailable")?;
        ro_host_core::damage_baseline::save_resolved(
            &runtime,
            skills.rules(),
            &damage_baseline_path(&app)?,
            project?,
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
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let state = app.state::<HostState>();
        let _baseline = lock(&state.baseline)?;
        let (runtime, skills, project) = state
            .calculation_input(|p| p.resolve_draft(source.native_id.as_deref(), &source.draft))?;
        let skills = skills.ok_or("Skill rules unavailable")?;
        let compare = if synchronized.unwrap_or(true) {
            ro_host_core::damage_baseline::compare_synced_resolved
        } else {
            ro_host_core::damage_baseline::compare_frozen_resolved
        };
        compare(
            &runtime,
            skills.rules(),
            &damage_baseline_path(&app)?,
            project?,
        )
    })
    .await
}

// Defense has its own snapshot and never mutates the outgoing-damage benchmark.
fn defense_baseline_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("defense-comparison.json"))
}

#[tauri::command]
pub async fn defense_baseline_restore(app: AppHandle) -> Result<Option<serde_json::Value>, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let _baseline = lock(&state.baseline)?;
        ro_host_core::defense_baseline::restore(&defense_baseline_path(&app)?)
    })
    .await
}

#[tauri::command]
pub async fn defense_baseline_save(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
) -> Result<serde_json::Value, String> {
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let state = app.state::<HostState>();
        let _baseline = lock(&state.baseline)?;
        let (runtime, skills, project) = state
            .calculation_input(|p| p.resolve_draft(source.native_id.as_deref(), &source.draft))?;
        let skills = skills.ok_or("Skill rules unavailable")?;
        ro_host_core::defense_baseline::save_resolved(
            &runtime,
            skills.rules(),
            &defense_baseline_path(&app)?,
            project?,
        )
    })
    .await
}

#[tauri::command]
pub async fn defense_baseline_compare(
    app: AppHandle,
    source: ro_host_core::analysis::Source,
) -> Result<serde_json::Value, String> {
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let state = app.state::<HostState>();
        let _baseline = lock(&state.baseline)?;
        let (runtime, skills, project) = state
            .calculation_input(|p| p.resolve_draft(source.native_id.as_deref(), &source.draft))?;
        let skills = skills.ok_or("Skill rules unavailable")?;
        ro_host_core::defense_baseline::compare_resolved(
            &runtime,
            skills.rules(),
            &defense_baseline_path(&app)?,
            project?,
        )
    })
    .await
}

#[tauri::command]
pub async fn project_compare(
    app: AppHandle,
    window: WebviewWindow,
    request: ro_host_core::analysis::CompareRequest,
) -> Result<serde_json::Value, String> {
    ro_host_core::analysis::comparison_index(&request)?;
    let context = standalone_windows::project_context(&window)?;
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            for entry in &request.entries {
                c.require_project(entry.source.native_id.as_deref())?;
            }
        }
        let state = app.state::<HostState>();
        let (runtime, skills, projects) =
            state.calculation_input(|p| ro_host_core::analysis::resolve_comparison(p, &request))?;
        drop(child);
        let skills = skills.ok_or("Skill rules unavailable")?;
        ro_host_core::analysis::compare_resolved(&runtime, skills.rules(), request, projects?)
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
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let state = app.state::<HostState>();
        let (runtime, skills, ()) = state.calculation_input(|_| ())?;
        let skills = skills.ok_or("Skill rules unavailable")?;
        Ok(ro_host_core::analysis::rotation_catalog(
            &runtime, &skills, job_id,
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
    ro_host_core::analysis::validate_rotation(&request)?;
    let context = standalone_windows::project_context(&window)?;
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        let _permit = permit;
        let child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            c.require_project(request.source.native_id.as_deref())?;
        }
        let state = app.state::<HostState>();
        let (runtime, skills, project) = state.calculation_input(|p| {
            p.resolve_draft(request.source.native_id.as_deref(), &request.source.draft)
        })?;
        drop(child);
        let skills = skills.ok_or("Skill rules unavailable")?;
        ro_host_core::analysis::rotation_resolved(&runtime, skills.rules(), request, project?)
    })
    .await
}

#[tauri::command]
pub fn betelgeuse_reduction(stars: u8, souls: u8) -> Result<u8, String> {
    ro_core::damage::betelgeuse_reduction(stars, souls).map_err(str::to_owned)
}
