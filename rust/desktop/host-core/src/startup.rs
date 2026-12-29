//! Single native data startup composition, also used for user-chosen overrides.
//! No current-directory probing and no paths accepted from renderer input.
use crate::{catalog::CatalogService, persistence::PersistenceCatalogs, skill_store::SkillStore};
use ro_core::core::io::runtime_catalog::RuntimeCatalog;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Only the executable-adjacent portable data directory is considered by default.
/// Missing data is not a fatal program startup failure; native picker can supply it.
pub fn portable_data_dir(executable: &Path) -> Result<Option<PathBuf>, String> {
    if !executable.is_absolute() {
        return Err("absolute executable path required".into());
    }
    let parent = executable.parent().ok_or("executable parent unavailable")?;
    let path = parent.join("data");
    match fs::symlink_metadata(&path) {
        Ok(m) if m.file_type().is_dir() => {
            // Resolve both sides so directory junctions/reparse points cannot
            // redirect the default data lookup outside the executable folder.
            let parent = fs::canonicalize(parent).map_err(|e| e.to_string())?;
            let resolved = fs::canonicalize(&path).map_err(|e| e.to_string())?;
            if resolved.parent() != Some(parent.as_path())
                || resolved.file_name().and_then(|v| v.to_str()) != Some("data")
            {
                return Err("portable data must remain adjacent to executable".into());
            }
            Ok(Some(resolved))
        }
        Ok(_) => Err("portable data must be a regular directory".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("portable data directory: {e}")),
    }
}

/// Fully constructed services; native host installs them only after successful
/// loading. Existing runtime is retained if an override is invalid.
pub struct LoadedData {
    pub runtime: Arc<RuntimeCatalog>,
    pub catalog: CatalogService,
    pub skills: SkillStore,
    pub persistence_catalogs: Option<PersistenceCatalogs>,
    pub legacy_error: Option<String>,
}
impl LoadedData {
    pub fn load(path: &Path, overlay: PathBuf) -> Result<Self, String> {
        Self::load_inner(path, overlay, false)
    }
    /// Packaged desktop data must provide its matched versioned ruleset.
    /// Raw source checkout / explicitly selected legacy data may use embedded defaults.
    pub fn load_portable(path: &Path, overlay: PathBuf) -> Result<Self, String> {
        Self::load_inner(path, overlay, true)
    }
    fn load_inner(path: &Path, overlay: PathBuf, require_external: bool) -> Result<Self, String> {
        if !path.is_absolute()
            || !fs::symlink_metadata(path)
                .map_err(|e| e.to_string())?
                .file_type()
                .is_dir()
        {
            return Err("select a regular absolute data directory".into());
        }
        let profile = path.join("ruleset");
        let assets = match fs::symlink_metadata(&profile) {
            Ok(_) => {
                let data = fs::canonicalize(path).map_err(|e| e.to_string())?;
                let resolved = fs::canonicalize(&profile).map_err(|e| e.to_string())?;
                if resolved.parent() != Some(data.as_path())
                    || resolved.file_name().and_then(|v| v.to_str()) != Some("ruleset")
                {
                    return Err(
                        "portable ruleset must remain inside the selected data directory".into(),
                    );
                }
                Some(ro_core::core::io::rulesets::RulesetAssets::load(&profile)?)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !require_external => None,
            Err(e) => return Err(format!("portable ruleset unavailable: {e}")),
        };
        let source = ro_core::io::source_snapshot::SourceSnapshot::capture(path)?;
        let runtime = Arc::new(match &assets {
            Some(assets) => RuntimeCatalog::load_from_snapshot(&source, assets)?,
            None => RuntimeCatalog::load_snapshot_with_embedded_profiles(&source)?,
        });
        let catalog = CatalogService::from_snapshot(&source, Some(&runtime))?;
        let skills = SkillStore::from_runtime(&runtime, overlay)?;
        let jobs = match &assets {
            Some(assets) => assets.catalog("legacy_job_names.json")?,
            None => include_bytes!("../../../data/json/legacy_job_names.json").as_slice(),
        };
        let (persistence_catalogs, legacy_error) =
            match PersistenceCatalogs::from_runtime(&source, &runtime, jobs) {
                Ok(c) => (Some(c), None),
                Err(e) => (None, Some(e)),
            };
        Ok(Self {
            runtime,
            catalog,
            skills,
            persistence_catalogs,
            legacy_error,
        })
    }
}
