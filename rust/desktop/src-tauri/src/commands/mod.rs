//! Native command boundary: application-owned services, lock/worker helpers,
//! and feature-specific IPC handlers. OS paths are never supplied by IPC.
use ro_core::core::io::adapters::plan::Scope;
use ro_host_core::{
    catalog_scope::CatalogOwner,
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
// Snapshot authority and input are captured together while catalog replacement
// and skill-overlay edits are excluded. Calculators own them independently.
type CalculationInput<T> = (
    Arc<ro_core::core::io::runtime_catalog::RuntimeCatalog>,
    Option<Arc<SkillStore>>,
    T,
);

pub struct HostState {
    startup_attempted: Mutex<bool>,
    startup_error: Mutex<Option<String>>,
    pub(crate) catalog: Mutex<CatalogOwner>,
    pub(crate) data_root: Mutex<Option<PathBuf>>,
    skills: Mutex<Option<Arc<SkillStore>>>,
    baseline: Mutex<()>,
    pending_png: Mutex<Option<(u64, ro_host_core::persistence::PreparedPngSave)>>,
    active_calculations: Arc<std::sync::atomic::AtomicUsize>,
    pub(crate) monster_apis: Mutex<crate::monster_api::MonsterApis>,
    pub(crate) persistence: Mutex<Persistence>,
    // Refinement options, preflight and receipts share one immutable window snapshot.
    refinement_runtime: Mutex<Option<Arc<ro_core::core::io::runtime_catalog::RuntimeCatalog>>>,
    eligibility: Option<Arc<EligibilityGate>>,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            startup_attempted: Mutex::new(false),
            startup_error: Mutex::new(None),
            catalog: Mutex::new(CatalogOwner::default()),
            data_root: Mutex::new(None),
            skills: Mutex::new(None),
            baseline: Mutex::new(()),
            pending_png: Mutex::new(None),
            active_calculations: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            monster_apis: Mutex::new(crate::monster_api::MonsterApis::default()),
            persistence: Mutex::new(Persistence::new(None)),
            refinement_runtime: Mutex::new(None),
            eligibility: None,
        }
    }
}

impl HostState {
    // Bound simultaneous expensive requests without queuing unbounded native workers.
    fn calculation_permit(&self) -> Result<CalculationPermit, String> {
        use std::sync::atomic::Ordering;
        let mut active = self.active_calculations.load(Ordering::Acquire);
        loop {
            if active >= 4 {
                return Err("Too many active calculations; retry shortly".to_string());
            }
            match self.active_calculations.compare_exchange_weak(
                active,
                active + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(CalculationPermit(self.active_calculations.clone())),
                Err(actual) => active = actual,
            }
        }
    }
    fn calculation_input<T>(
        &self,
        resolve: impl FnOnce(&Persistence) -> T,
    ) -> Result<CalculationInput<T>, String> {
        let persistence = lock(&self.persistence)?;
        let skills = lock(&self.skills)?;
        let runtime = persistence
            .runtime_snapshot()
            .ok_or("Select runtime catalog first")?;
        let project = resolve(&persistence);
        Ok((runtime, skills.clone(), project))
    }
    fn eligibility(&self) -> Eligibility<'_> {
        self.eligibility
            .as_deref()
            .map(|gate| gate as &dyn Fn(&Scope, u64) -> bool)
    }
}
struct CalculationPermit(Arc<std::sync::atomic::AtomicUsize>);
impl Drop for CalculationPermit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::Release);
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

pub(crate) fn selected(path: Option<FilePath>) -> Result<Option<PathBuf>, String> {
    path.map(|path| path.into_path().map_err(|error| error.to_string()))
        .transpose()
}
