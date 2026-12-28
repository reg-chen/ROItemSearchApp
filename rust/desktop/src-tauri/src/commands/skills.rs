//! Native skill allocation, tree and custom formula management.
use super::{lock, HostState};
use ro_core::core::io::runtime_catalog::JobTreeView;
use ro_core::skill_rules::SkillRuleSpec;
use ro_host_core::skill_store::SkillRow;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn skill_allocation_view(
    state: State<'_, HostState>,
    job_id: u32,
    levels: Vec<ro_host_core::persistence::LearnedSkillDraft>,
    id: Option<u32>,
    desired: Option<u16>,
) -> Result<ro_host_core::skill_allocation_view::AllocationView, String> {
    let persistence = lock(&state.persistence)?;
    let edit = match (id, desired) {
        (Some(id), Some(level)) => Some((id, level)),
        (None, None) => None,
        _ => return Err("Incomplete skill edit".into()),
    };
    ro_host_core::skill_allocation_view::apply(
        persistence
            .runtime()
            .ok_or("Select runtime catalog first")?,
        job_id,
        levels,
        edit,
    )
}

#[tauri::command]
pub fn job_tree(state: State<'_, HostState>, job_id: u32) -> Result<JobTreeView, String> {
    let persistence = lock(&state.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    runtime.trees.for_job(job_id, &runtime.skills)
}
#[tauri::command]
pub fn skill_rows(state: State<'_, HostState>) -> Result<Vec<SkillRow>, String> {
    Ok(lock(&state.skills)?
        .as_ref()
        .ok_or("Select skill data directory first")?
        .rows())
}
#[tauri::command]
pub fn skill_labels(
    state: State<'_, HostState>,
) -> Result<Vec<ro_host_core::skill_store::SkillLabelView>, String> {
    let persistence = lock(&state.persistence)?;
    let runtime = persistence
        .runtime()
        .ok_or("Select runtime catalog first")?;
    Ok(ro_host_core::skill_store::skill_labels(&runtime.skills))
}

#[tauri::command]
pub fn skill_official(state: State<'_, HostState>, id: String) -> Result<SkillRuleSpec, String> {
    lock(&state.skills)?
        .as_ref()
        .ok_or("Select skill data directory first")?
        .official(&id)
}
#[tauri::command]
pub fn skill_set(
    app: AppHandle,
    state: State<'_, HostState>,
    id: String,
    name: String,
    spec: SkillRuleSpec,
) -> Result<(), String> {
    std::sync::Arc::make_mut(
        lock(&state.skills)?
            .as_mut()
            .ok_or("Select skill data directory first")?,
    )
    .set(id, name, spec)?;
    let _ = app.emit_to("main", "ro-skills-changed", ());
    Ok(())
}
#[tauri::command]
pub fn skill_remove(app: AppHandle, state: State<'_, HostState>, id: String) -> Result<(), String> {
    std::sync::Arc::make_mut(
        lock(&state.skills)?
            .as_mut()
            .ok_or("Select skill data directory first")?,
    )
    .remove(&id)?;
    let _ = app.emit_to("main", "ro-skills-changed", ());
    Ok(())
}
#[tauri::command]
pub fn skill_restore(
    app: AppHandle,
    state: State<'_, HostState>,
    id: String,
) -> Result<(), String> {
    std::sync::Arc::make_mut(
        lock(&state.skills)?
            .as_mut()
            .ok_or("Select skill data directory first")?,
    )
    .restore(&id)?;
    let _ = app.emit_to("main", "ro-skills-changed", ());
    Ok(())
}
