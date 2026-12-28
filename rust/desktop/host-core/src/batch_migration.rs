//! Native-selected, nonrecursive migration plan. Preview never writes files.
//! Execution consumes the plan and uses the existing checked save paths.
use crate::{
    persistence::{Eligibility, Persistence},
    preset_store::PresetStore,
};
use ro_core::{
    core::io::{read_project, ReadProject},
    legality::Player,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_FILES: usize = 512;
const MAX_PLAN_BYTES: usize = 64 * 1024 * 1024;
const PROJECT_LIMIT: u64 = 32 * 1024 * 1024;
const PRESET_LIMIT: u64 = 256 * 1024;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BatchMode {
    Projects,
    Presets,
}
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BatchStatus {
    Ready,
    Skipped,
    Blocked,
    Converted,
    Failed,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchRow {
    pub name: String,
    pub status: BatchStatus,
    pub detail: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReport {
    pub id: u32,
    pub mode: BatchMode,
    pub rows: Vec<BatchRow>,
    pub ready: usize,
}
enum Candidate {
    Project(PathBuf),
    Preset {
        slot: u16,
        name: String,
        path: PathBuf,
    },
}
impl Candidate {
    fn path(&self) -> &Path {
        match self {
            Self::Project(p) | Self::Preset { path: p, .. } => p,
        }
    }
}
struct Prepared {
    row: usize,
    candidate: Candidate,
    expected: Vec<u8>,
}
struct Plan {
    report: BatchReport,
    root: PathBuf,
    player: Player,
    prepared: Vec<Prepared>,
}
#[derive(Default)]
pub struct BatchService {
    next: u32,
    plan: Option<Plan>,
}
fn selected_directory(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("absolute native-selected folder required".into());
    }
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if m.file_type().is_symlink() || !m.is_dir() {
        return Err("regular directory required".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err("reparse-point folder not supported for batch".into());
        }
    }
    path.canonicalize().map_err(|e| e.to_string())
}
fn project_candidates(root: &Path) -> Result<Vec<Candidate>, String> {
    let mut list = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        {
            list.push(Candidate::Project(path));
            if list.len() > MAX_FILES {
                return Err(format!(
                    "batch exceeds {MAX_FILES} JSON files; select a smaller folder"
                ));
            }
        }
    }
    Ok(list)
}
fn read_source(path: &Path, root: &Path, limit: u64) -> Result<Vec<u8>, String> {
    if path.parent() != Some(root) {
        return Err("file is outside selected folder".into());
    }
    let m = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if m.file_type().is_symlink() || !m.is_file() {
        return Err("regular file required".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err("reparse-point file not supported for batch".into());
        }
    }
    crate::files::read_regular_bounded(path, limit)
}
impl BatchService {
    pub fn scan(
        &mut self,
        persistence: &mut Persistence,
        root: &Path,
        mode: BatchMode,
        player: Player,
        eligibility: Eligibility<'_>,
    ) -> Result<BatchReport, String> {
        self.plan = None;
        let root = selected_directory(root)?;
        if persistence.runtime().is_none() {
            return Err("select runtime catalog first".into());
        }
        let store = if mode == BatchMode::Presets {
            Some(PresetStore::existing(&root)?)
        } else {
            None
        };
        let mut candidates = if let Some(store) = store.as_ref() {
            store
                .batch_candidates()?
                .into_iter()
                .map(|(slot, name, path)| Candidate::Preset { slot, name, path })
                .collect()
        } else {
            project_candidates(&root)?
        };
        candidates.sort_by(|a, b| a.path().cmp(b.path()));
        if candidates.len() > MAX_FILES {
            return Err(format!("batch exceeds {MAX_FILES} candidates"));
        }
        self.next = self.next.checked_add(1).ok_or("batch sequence exhausted")?;
        let mut plan = Plan {
            report: BatchReport {
                id: self.next,
                mode,
                rows: vec![],
                ready: 0,
            },
            root,
            player,
            prepared: vec![],
        };
        let mut retained = 0usize;
        for candidate in candidates {
            let name = candidate
                .path()
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let row = plan.report.rows.len();
            let mut summary = BatchRow {
                name,
                status: BatchStatus::Blocked,
                detail: String::new(),
            };
            let result = (|| -> Result<Option<Vec<u8>>, String> {
                let limit = match mode {
                    BatchMode::Projects => PROJECT_LIMIT,
                    BatchMode::Presets => PRESET_LIMIT,
                };
                let bytes = read_source(candidate.path(), &plan.root, limit)?;
                if let Candidate::Project(path) = &candidate {
                    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                        summary.status = BatchStatus::Skipped;
                        summary.detail = "PNG source".into();
                        return Ok(None);
                    }
                    if matches!(read_project(&bytes)?, ReadProject::Native(_)) {
                        summary.status = BatchStatus::Skipped;
                        summary.detail = "Already V3".into();
                        return Ok(None);
                    }
                    persistence.batch_check_legacy_project(path, &bytes, eligibility)?;
                } else if let Candidate::Preset { slot, name, .. } = &candidate {
                    store
                        .as_ref()
                        .ok_or("preset store unavailable")?
                        .batch_check(persistence, *slot, name, player, &bytes)?;
                }
                if retained
                    .checked_add(bytes.len())
                    .is_none_or(|n| n > MAX_PLAN_BYTES)
                {
                    return Err("batch snapshot limit reached; select a smaller folder".into());
                }
                Ok(Some(bytes))
            })();
            match result {
                Ok(Some(expected)) => {
                    retained += expected.len();
                    summary.status = BatchStatus::Ready;
                    plan.report.ready += 1;
                    plan.prepared.push(Prepared {
                        row,
                        candidate,
                        expected,
                    });
                }
                Ok(None) => {}
                Err(error) => summary.detail = error,
            }
            plan.report.rows.push(summary);
        }
        let result = plan.report.clone();
        self.plan = Some(plan);
        Ok(result)
    }
    pub fn cancel(&mut self, id: u32) {
        if self.plan.as_ref().is_some_and(|p| p.report.id == id) {
            self.plan = None;
        }
    }
    pub fn execute(
        &mut self,
        persistence: &mut Persistence,
        id: u32,
        eligibility: Eligibility<'_>,
    ) -> Result<BatchReport, String> {
        if self.plan.as_ref().is_none_or(|p| p.report.id != id) {
            return Err("batch preview expired; scan again".into());
        }
        let mut plan = self.plan.take().unwrap();
        let store = if plan.report.mode == BatchMode::Presets {
            Some(PresetStore::existing(&plan.root)?)
        } else {
            None
        };
        for prepared in plan.prepared {
            let result = match prepared.candidate {
                Candidate::Project(path) => {
                    persistence.batch_convert_legacy_project(&path, &prepared.expected, eligibility)
                }
                Candidate::Preset { slot, name, .. } => store
                    .as_ref()
                    .ok_or("preset store unavailable")?
                    .batch_convert(persistence, slot, &name, plan.player, &prepared.expected),
            };
            let row = &mut plan.report.rows[prepared.row];
            match result {
                Ok(()) => {
                    row.status = BatchStatus::Converted;
                    row.detail.clear()
                }
                Err(error) => {
                    row.status = BatchStatus::Failed;
                    row.detail = error
                }
            }
        }
        plan.report.ready = 0;
        Ok(plan.report)
    }
}
