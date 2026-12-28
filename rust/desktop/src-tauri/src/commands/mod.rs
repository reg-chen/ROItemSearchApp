//! Native command boundary: application-owned services, lock/worker helpers,
//! and feature-specific IPC handlers. OS paths are never supplied by IPC.
use ro_core::core::io::adapters::plan::Scope;
use ro_host_core::{
    catalog::CatalogService,
    persistence::{Eligibility, Persistence},
    skill_store::SkillStore,
};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};
use tauri_plugin_dialog::FilePath;

pub mod analysis;
pub mod batch;
pub mod catalog;
pub mod functions;
pub mod lapine;
pub mod monsters;
pub mod presets;
pub mod projects;
pub mod replay;
pub mod skills;
pub mod startup;
pub mod workspace;

// These two native callers already use the command facade. The actual IPC
// registration uses the defining feature module to preserve Tauri command names.
pub use monsters::divine_pride_monster;
pub use projects::project_diagnose;

type EligibilityGate = dyn Fn(&Scope, u64) -> bool + Send + Sync;

pub struct HostState {
    startup_attempted: Mutex<bool>,
    startup_error: Mutex<Option<String>>,
    pub(crate) catalog: Mutex<Option<CatalogService>>,
    skills: Mutex<Option<SkillStore>>,
    divine_pride: Mutex<crate::divine_pride::DivinePride>,
    pub(crate) persistence: Mutex<Persistence>,
    eligibility: Option<Arc<EligibilityGate>>,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            startup_attempted: Mutex::new(false),
            startup_error: Mutex::new(None),
            catalog: Mutex::new(None),
            skills: Mutex::new(None),
            divine_pride: Mutex::new(crate::divine_pride::DivinePride::default()),
            persistence: Mutex::new(Persistence::new(None)),
            eligibility: None,
        }
    }
}

impl HostState {
    fn eligibility(&self) -> Eligibility<'_> {
        self.eligibility
            .as_deref()
            .map(|gate| gate as &dyn Fn(&Scope, u64) -> bool)
    }
}
pub(crate) fn lock<T>(value: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    value
        .lock()
        .map_err(|_| "Desktop service unavailable".into())
}
pub(crate) async fn worker<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|_| "Desktop worker failed".to_string())?
}

fn selected(path: Option<FilePath>) -> Result<Option<PathBuf>, String> {
    path.map(|path| path.into_path().map_err(|error| error.to_string()))
        .transpose()
}
