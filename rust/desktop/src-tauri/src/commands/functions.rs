//! Native function catalog, generation and preview.
use super::{lock, worker, HostState};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub async fn function_catalog(
    app: AppHandle,
) -> Result<ro_host_core::function_catalog::FunctionCatalog, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        ro_host_core::function_catalog::catalog(persistence.runtime().map(|r| &r.skills))
    })
    .await
}
#[tauri::command]
pub async fn function_generate(
    app: AppHandle,
    id: String,
    args: Vec<ro_host_core::function_catalog::ArgumentInput>,
) -> Result<ro_host_core::function_catalog::GeneratedFunction, String> {
    worker(move || {
        let state = app.state::<HostState>();
        let persistence = lock(&state.persistence)?;
        ro_host_core::function_catalog::generate(
            persistence.runtime().map(|r| &r.skills),
            &id,
            &args,
        )
    })
    .await
}
#[tauri::command]
pub async fn function_preview(
    source: String,
) -> Result<ro_host_core::function_catalog::Preview, String> {
    worker(move || Ok(ro_host_core::function_catalog::preview(&source))).await
}
