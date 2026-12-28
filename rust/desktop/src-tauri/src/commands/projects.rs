//! Native project lifecycle, import/export and legacy diagnostics.
use super::{lock, selected, worker, HostState};
use crate::standalone_windows;
use ro_host_core::persistence::{Draft, LegacyDiagnostic, ProjectSession};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
pub fn project_review_rrf(
    state: State<'_, HostState>,
    window: WebviewWindow,
    id: String,
    draft: Draft,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("RRF review is only available in the main project window".into());
    }
    lock(&state.persistence)?.acknowledge_rrf_review(&id, &draft)
}
#[tauri::command]
pub async fn project_import_rrf(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<ro_host_core::persistence::ReplayImport>, String> {
    if window.label() != "main" {
        return Err("RRF import is only available in the main project window".into());
    }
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
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.import_replay(&path).map(Some);
        result
    })
    .await
}
#[tauri::command]
pub fn project_new(state: State<'_, HostState>) -> Result<ProjectSession, String> {
    lock(&state.persistence)?.new_project()
}
#[tauri::command]
pub async fn project_save_current(
    app: AppHandle,
    id: String,
    draft: Draft,
) -> Result<ProjectSession, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.save_current(&id, &draft, state.eligibility())?;
        Ok(result)
    })
    .await
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RocExportResult {
    has_unexportable_formula: bool,
    issues: Vec<ro_core::core::calculation::diagnostics::Issue>,
}

#[tauri::command]
pub async fn project_export_roc(
    app: AppHandle,
    id: Option<String>,
    draft: Draft,
) -> Result<Option<RocExportResult>, ro_host_core::roc_export::RocFailure> {
    let permit = app.state::<HostState>().calculation_permit()?;
    worker(move || {
        Ok((|| {
            let prepared = {
                let state = app.state::<HostState>();
                let _permit = permit;
                let (runtime, skills, project) =
                    state.calculation_input(|p| p.resolve_draft(id.as_deref(), &draft))?;
                let skills = skills.ok_or("Select runtime catalog first")?;
                ro_host_core::roc_export::prepare_resolved(
                    &runtime,
                    project,
                    &draft,
                    skills.rules(),
                )?
            };
            let Some(output) = selected(
                app.dialog()
                    .file()
                    .add_filter("ROCalculator ROC", &["roc"])
                    .set_file_name("character.roc")
                    .blocking_save_file(),
            )?
            else {
                return Ok(None);
            };
            prepared.write(&output)?;
            Ok(Some(RocExportResult {
                has_unexportable_formula: prepared.has_unexportable_formula,
                issues: prepared.issues,
            }))
        })())
    })
    .await
    .map_err(ro_host_core::roc_export::RocFailure::native)?
}

#[tauri::command]
pub async fn project_export_png(app: AppHandle, id: String) -> Result<Option<()>, String> {
    worker(move || {
        let Some(cover) = selected(
            app.dialog()
                .file()
                .add_filter("PNG cover", &["png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let Some(output) = selected(
            app.dialog()
                .file()
                .add_filter("RO project PNG", &["png"])
                .set_file_name("character.png")
                .blocking_save_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        lock(&state.persistence)?.export_png(&id, &cover, &output)?;
        Ok(Some(()))
    })
    .await
}

#[tauri::command]
pub async fn project_open(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<ProjectSession>, String> {
    let context = standalone_windows::project_context(&window)?;
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter("RO project", &["json", "png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let mut child = context.as_ref().map(|c| lock(c)).transpose()?;
        if let Some(c) = child.as_ref() {
            c.check()?;
        }
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.open_project(&path, state.eligibility())?;
        if let Some(c) = child.as_mut() {
            c.remember(result.id.clone());
        }
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub async fn project_save(
    app: AppHandle,
    id: Option<String>,
    draft: Draft,
    preferred_name: Option<String>,
) -> Result<Option<ProjectSession>, String> {
    worker(move || {
        let filename = ro_host_core::persistence::project_save_filename(preferred_name.as_deref());
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("RO project JSON", &["json"])
                .set_file_name(&filename)
                .blocking_save_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.save_project(
            &path,
            id.as_deref(),
            &draft,
            state.eligibility(),
        )?;
        Ok(Some(result))
    })
    .await
}
#[tauri::command]
pub fn project_duplicate(
    state: State<'_, HostState>,
    window: WebviewWindow,
    id: String,
) -> Result<ProjectSession, String> {
    let ctx = standalone_windows::project_context(&window)?;
    let mut child = ctx.as_ref().map(|c| lock(c)).transpose()?;
    if let Some(c) = child.as_ref() {
        c.require_project(Some(&id))?;
    }
    let duplicate = lock(&state.persistence)?.duplicate(&id)?;
    if let Some(c) = child.as_mut() {
        c.remember(duplicate.id.clone());
    }
    Ok(duplicate)
}
#[tauri::command]
pub fn project_close(
    state: State<'_, HostState>,
    window: WebviewWindow,
    id: String,
) -> Result<(), String> {
    let ctx = standalone_windows::project_context(&window)?;
    let mut child = ctx.as_ref().map(|c| lock(c)).transpose()?;
    if let Some(c) = child.as_ref() {
        c.require_project(Some(&id))?;
    }
    lock(&state.persistence)?.release(&id);
    if let Some(c) = child.as_mut() {
        c.forget(&id);
    }
    Ok(())
}
#[tauri::command]
pub async fn project_diagnose(app: AppHandle) -> Result<Option<LegacyDiagnostic>, String> {
    worker(move || {
        let Some(path) = selected(
            app.dialog()
                .file()
                .add_filter("Legacy project", &["json", "png"])
                .blocking_pick_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.diagnose_legacy(&path)?;
        Ok(Some(result))
    })
    .await
}
