//! Native project lifecycle, import/export and legacy diagnostics.
use super::{lock, selected, worker, HostState};
use crate::standalone_windows;
use ro_host_core::persistence::{Draft, LegacyDiagnostic, PngReport, ProjectSession};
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
#[derive(Serialize)]
#[serde(untagged)]
pub enum SaveResult {
    Saved(Box<ProjectSession>),
    Png {
        token: String,
        report: Option<Box<PngReport>>,
        report_error: Option<String>,
        custom_cover: bool,
    },
}

/// Build the same authoritative image report as PNG saving, with no file
/// selection, write reservation, save token or mutation of the source session.
pub(crate) async fn project_image_report(
    app: AppHandle,
    project: standalone_windows::ProjectInput,
) -> Result<serde_json::Value, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let _permit = state.calculation_permit()?;
        let title = match project.name {
            serde_json::Value::String(s) => s,
            serde_json::Value::Number(n) if n.is_u64() => n.to_string(),
            _ => return Err("invalid project preview name".into()),
        };
        let (runtime, skills, staged) = state.calculation_input(|p| {
            p.stage_image_preview(project.native_id.as_deref(), &project.draft, title)
        })?;
        let skills = skills.ok_or("Select runtime catalog first")?;
        let report = staged?.calculate(&runtime, skills.rules())?;
        serde_json::to_value(report).map_err(|e| e.to_string())
    })
    .await
}

fn prepare_report(
    state: &HostState,
    path: &std::path::Path,
    id: Option<&str>,
    draft: &Draft,
    current: bool,
    custom_cover: bool,
) -> Result<SaveResult, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let _permit = state.calculation_permit()?;
    let (runtime, skills, staged) =
        state.calculation_input(|p| p.stage_png_save(path, id, draft, current))?;
    let skills = skills.ok_or("Select runtime catalog first")?;
    let (save, result) = staged?.try_calculate(&runtime, skills.rules());
    let (report, report_error) = match result {
        Ok(report) => (Some(Box::new(report)), None),
        Err(error) if custom_cover => (None, Some(error)),
        Err(error) => return Err(error),
    };
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    *lock(&state.pending_png)? = Some((token, save));
    Ok(SaveResult::Png {
        token: token.to_string(),
        report,
        report_error,
        custom_cover,
    })
}

#[tauri::command]
pub async fn project_save_current(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    draft: Draft,
    custom_cover: Option<bool>,
) -> Result<SaveResult, String> {
    if window.label() != "main" {
        return Err("Project save is only available in the main window".into());
    }
    worker(move || {
        let state = app.state::<HostState>();
        let path = lock(&state.persistence)?.current_png_path(&id)?;
        if let Some(path) = path {
            return prepare_report(
                &state,
                &path,
                Some(&id),
                &draft,
                true,
                custom_cover.unwrap_or(false),
            );
        }
        let result = lock(&state.persistence)?.save_current(&id, &draft, state.eligibility())?;
        Ok(SaveResult::Saved(Box::new(result)))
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

/// Get the optional original normalized custom cover from the exact open
/// project session, never from an arbitrary renderer-provided path.
#[tauri::command]
pub async fn project_custom_cover(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
) -> Result<Option<String>, String> {
    if window.label() != "main" {
        return Err("Project image is only available in the main window".into());
    }
    worker(move || {
        let state = app.state::<HostState>();
        let result = lock(&state.persistence)?.custom_cover_base64(&id);
        result
    })
    .await
}

/// Complete (or cancel) the one native-selected PNG save. The renderer only
/// provides the bounded raster, never the path, title or embedded V3 data.
#[tauri::command]
pub async fn project_finish_png(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    image: Option<String>,
    custom_only: Option<bool>,
    original_cover: Option<String>,
) -> Result<Option<ProjectSession>, String> {
    if window.label() != "main" {
        return Err("Project save is only available in the main window".into());
    }
    worker(move || {
        let state = app.state::<HostState>();
        let pending = {
            let mut pending = lock(&state.pending_png)?;
            if !pending
                .as_ref()
                .is_some_and(|(expected, _)| expected.to_string() == token)
            {
                return Err("unknown or expired project image save".into());
            }
            pending.take().unwrap().1
        };
        let Some(image) = image else {
            return Ok(None);
        };
        let result = lock(&state.persistence)?.commit_png_base64_mode(
            pending,
            &image,
            custom_only,
            original_cover.as_deref(),
        )?;
        Ok(Some(result))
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
    window: WebviewWindow,
    id: Option<String>,
    draft: Draft,
    preferred_name: Option<String>,
    custom_cover: Option<bool>,
    format: Option<String>,
) -> Result<Option<SaveResult>, String> {
    if window.label() != "main" {
        return Err("Project save is only available in the main window".into());
    }
    worker(move || {
        let filename = ro_host_core::persistence::project_save_filename(preferred_name.as_deref());
        let extension = match format.as_deref() {
            None | Some("json") => "json",
            Some("png") => "png",
            Some(_) => return Err("unsupported project format".into()),
        };
        let filename = std::path::Path::new(&filename).with_extension(extension);
        let Some(path) = selected(
            app.dialog()
                .file()
                .set_parent(&window)
                .add_filter(
                    if extension == "png" {
                        "RO project PNG"
                    } else {
                        "RO project JSON"
                    },
                    &[extension],
                )
                .set_file_name(filename.to_string_lossy())
                .blocking_save_file(),
        )?
        else {
            return Ok(None);
        };
        let state = app.state::<HostState>();
        let path = ro_host_core::persistence::project_save_path(&path, extension)?;
        if extension == "png" {
            return prepare_report(
                &state,
                &path,
                id.as_deref(),
                &draft,
                false,
                custom_cover.unwrap_or(false),
            )
            .map(Some);
        }
        let result = lock(&state.persistence)?.save_project(
            &path,
            id.as_deref(),
            &draft,
            state.eligibility(),
        )?;
        Ok(Some(SaveResult::Saved(Box::new(result))))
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
