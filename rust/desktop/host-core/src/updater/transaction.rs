//! Crash-recoverable publication of an explicitly selected, verified candidate.
//! The running main process is never terminated here. The native helper may
//! call apply only after the private approval and exact parent process exit.
use super::{
    download::{file_digest, verify_file},
    manifest::{checked_install_path, managed_group, valid_digest, Asset, MAX_FILE},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
};

const WORK: &str = ".ro-update";
const JOURNAL: &str = "journal.json";
const PLAN: &str = "plan.json";
const PLAN_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fingerprint {
    pub size: u64,
    pub sha256: String,
}
impl Fingerprint {
    pub fn capture(path: &Path) -> Result<Option<Self>, String> {
        Ok(file_digest(path, MAX_FILE)?.map(|(size, sha256)| Self { size, sha256 }))
    }
    fn valid(&self) -> bool {
        self.size <= MAX_FILE && valid_digest(&self.sha256)
    }
}
impl From<&Asset> for Fingerprint {
    fn from(a: &Asset) -> Self {
        Self {
            size: a.size,
            sha256: a.sha256.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Replacement {
    pub path: String,
    pub before: Option<Fingerprint>,
    // None means a previously owned, unmodified obsolete file may be removed.
    pub after: Option<Asset>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub schema: u32,
    pub stage_id: String,
    pub entries: Vec<Replacement>,
    pub retained: BTreeMap<String, Option<Fingerprint>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    plan: Plan,
    committed: bool,
}

fn valid_stage(id: &str) -> bool {
    id.strip_prefix("stage-")
        .is_some_and(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn existing_dir(path: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_dir()
        || path.canonicalize().map_err(|e| e.to_string())? != path
    {
        return Err("update directory must be contained and regular".into());
    }
    Ok(())
}
fn child_dir(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    match fs::create_dir(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.to_string()),
    }
    existing_dir(&path)?;
    Ok(path)
}
fn work_root(root: &Path) -> Result<PathBuf, String> {
    existing_dir(root)?;
    child_dir(root, WORK)
}
fn lock_installation(work: &Path) -> Result<File, String> {
    let p = work.join("update.lock");
    if let Ok(m) = fs::symlink_metadata(&p) {
        if !m.file_type().is_file() || p.canonicalize().map_err(|e| e.to_string())? != p {
            return Err("invalid update lock".into());
        }
    }
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(p)
        .map_err(|e| e.to_string())?;
    file.try_lock()
        .map_err(|_| "another updater is working".to_string())?;
    Ok(file)
}
fn stage_path(work: &Path, id: &str) -> Result<PathBuf, String> {
    if !valid_stage(id) {
        return Err("invalid update stage id".into());
    }
    let dir = work.join(id);
    existing_dir(&dir)?;
    Ok(dir)
}
pub fn create_stage(root: &Path) -> Result<(String, PathBuf), String> {
    let work = work_root(root)?;
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| e.to_string())?;
    let id = format!("stage-{:032x}", u128::from_be_bytes(random));
    let dir = work.join(&id);
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    child_dir(&dir, "candidate")?;
    child_dir(&dir, "backup")?;
    Ok((id, dir))
}
pub fn stage_dir(root: &Path, id: &str) -> Result<PathBuf, String> {
    stage_path(&work_root(root)?, id)
}
pub fn candidate_dir(stage: &Path) -> Result<PathBuf, String> {
    let candidate = stage.join("candidate");
    existing_dir(&candidate)?;
    Ok(candidate)
}
fn backup_dir(stage: &Path) -> Result<PathBuf, String> {
    let backup = stage.join("backup");
    existing_dir(&backup)?;
    Ok(backup)
}
fn parents(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Plan {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema != 1
            || !valid_stage(&self.stage_id)
            || self.entries.is_empty()
            || self.entries.len() > 10_000
        {
            return Err("invalid update plan".into());
        }
        let mut paths = BTreeSet::new();
        for entry in &self.entries {
            let group = managed_group(&entry.path).ok_or("unmanaged update path")?;
            if !paths.insert(&entry.path)
                || entry.before.as_ref().is_some_and(|f| !f.valid())
                || entry.before.is_none() && entry.after.is_none()
            {
                return Err("invalid update replacement".into());
            }
            if let Some(after) = &entry.after {
                if after.path != entry.path
                    || after.group != group
                    || after.size == 0
                    || !Fingerprint::from(after).valid()
                {
                    return Err("invalid staged asset".into());
                }
            }
        }
        for (path, before) in &self.retained {
            if managed_group(path).is_none()
                || !paths.insert(path)
                || before.as_ref().is_some_and(|f| !f.valid())
            {
                return Err("invalid retained update file".into());
            }
        }
        if paths.len() > 10_000 {
            return Err("too many update files".into());
        }
        Ok(())
    }
}
pub fn write_plan(stage: &Path, plan: &Plan) -> Result<(), String> {
    plan.validate()?;
    if stage.file_name().and_then(|s| s.to_str()) != Some(plan.stage_id.as_str()) {
        return Err("plan stage mismatch".into());
    }
    crate::files::write_application_json(&stage.join(PLAN), plan, PLAN_LIMIT)
}
pub fn read_plan(stage: &Path) -> Result<Plan, String> {
    let plan: Plan = crate::files::read_optional_json(&stage.join(PLAN), PLAN_LIMIT)?
        .ok_or("update plan missing")?;
    plan.validate()?;
    if stage.file_name().and_then(|s| s.to_str()) != Some(plan.stage_id.as_str()) {
        return Err("plan stage mismatch".into());
    }
    Ok(plan)
}
/// Recheck the exact candidate bytes and the current installed identities
/// immediately before modifying any live file. A competing update fails closed.
pub fn verify_plan(root: &Path, stage: &Path, plan: &Plan) -> Result<(), String> {
    plan.validate()?;
    let candidate = candidate_dir(stage)?;
    for entry in &plan.entries {
        let live = checked_install_path(root, &entry.path)?;
        if Fingerprint::capture(&live)? != entry.before {
            return Err(format!("{} changed since update preparation", entry.path));
        }
        if let Some(after) = &entry.after {
            verify_file(&checked_install_path(&candidate, &entry.path)?, after)?;
        }
    }
    for (path, before) in &plan.retained {
        if Fingerprint::capture(&checked_install_path(root, path)?)? != *before {
            return Err(format!("{path} changed since candidate validation"));
        }
    }
    Ok(())
}

fn rollback(root: &Path, stage: &Path, plan: &Plan) -> Result<(), String> {
    let backup = backup_dir(stage)?;
    for entry in plan.entries.iter().rev() {
        let live = checked_install_path(root, &entry.path)?;
        let saved = checked_install_path(&backup, &entry.path)?;
        let live_fp = Fingerprint::capture(&live)?;
        let saved_fp = Fingerprint::capture(&saved)?;
        let after = entry.after.as_ref().map(Fingerprint::from);
        match (&entry.before, saved_fp) {
            (Some(before), Some(s)) if *before == s => {
                if live_fp.is_some() {
                    if live_fp != after {
                        return Err(format!(
                            "{}: unexpected live file during rollback",
                            entry.path
                        ));
                    }
                    fs::remove_file(&live).map_err(|e| e.to_string())?;
                }
                parents(&live)?;
                fs::rename(&saved, &live).map_err(|e| e.to_string())?;
            }
            (Some(before), None) if live_fp.as_ref() == Some(before) => {}
            (None, None) if live_fp.is_none() => {}
            (None, None) if live_fp == after => {
                fs::remove_file(&live).map_err(|e| e.to_string())?;
            }
            _ => {
                return Err(format!(
                    "{}: inconsistent backup; retained for recovery",
                    entry.path
                ))
            }
        }
    }
    Ok(())
}

fn finish_stage(work: &Path, stage: &Path) -> Result<(), String> {
    // The helper executable may still be running from the stage. Mark only
    // this owned directory for cleanup at the next successful local startup.
    fs::write(stage.join("cleanup"), b"").map_err(|e| e.to_string())?;
    fs::remove_file(work.join(JOURNAL)).map_err(|e| e.to_string())?;
    Ok(())
}

fn recover_locked(root: &Path, work: &Path) -> Result<(), String> {
    if let Some(journal) =
        crate::files::read_optional_json::<Journal>(&work.join(JOURNAL), PLAN_LIMIT)?
    {
        journal.plan.validate()?;
        let stage = stage_path(work, &journal.plan.stage_id)?;
        if !journal.committed {
            rollback(root, &stage, &journal.plan)?;
        } else {
            for entry in &journal.plan.entries {
                let live = checked_install_path(root, &entry.path)?;
                if Fingerprint::capture(&live)? != entry.after.as_ref().map(Fingerprint::from) {
                    return Err(
                        "committed update files do not match the journal; backup retained".into(),
                    );
                }
            }
        }
        finish_stage(work, &stage)?;
    }
    // Completed/cancelled stages are collected immediately. An unmarked stage
    // from a crashed preparer is collected after a conservative grace period;
    // a journal is always recovered above before any stage can be deleted.
    for entry in fs::read_dir(work).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if valid_stage(&name) && entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            let stage = stage_path(work, &name)?;
            let abandoned = fs::symlink_metadata(&stage)
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|v| v.elapsed().ok())
                .is_some_and(|age| age > std::time::Duration::from_secs(48 * 60 * 60));
            if abandoned
                || fs::symlink_metadata(stage.join("cleanup"))
                    .is_ok_and(|m| m.file_type().is_file())
            {
                let _ = fs::remove_dir_all(&stage);
            }
        }
    }
    Ok(())
}

/// Recovery is local only. No updater directory means no writes or connection.
pub fn recover(root: &Path) -> Result<(), String> {
    if !root.join(WORK).exists() {
        return Ok(());
    }
    let work = work_root(root)?;
    // A freshly launched main process can race the helper's final cleanup.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let _lock = loop {
        match lock_installation(&work) {
            Ok(lock) => break lock,
            Err(e) if e == "another updater is working" && std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            Err(e) => return Err(e),
        }
    };
    recover_locked(root, &work)
}

/// Mark an abandoned owned stage for cleanup, without touching any live file.
pub fn abandon(stage: &Path) {
    if stage
        .file_name()
        .and_then(|v| v.to_str())
        .is_some_and(valid_stage)
    {
        let _ = fs::write(stage.join("cleanup"), b"");
    }
}

pub fn apply(root: &Path, stage: &Path, plan: &Plan) -> Result<(), String> {
    apply_and_launch(root, stage, plan, || Ok(()))
}
pub fn apply_and_launch(
    root: &Path,
    stage: &Path,
    plan: &Plan,
    launch: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let work = work_root(root)?;
    let _lock = lock_installation(&work)?;
    recover_locked(root, &work)?;
    if stage_path(&work, &plan.stage_id)? != stage {
        return Err("update stage escaped installation".into());
    }
    verify_plan(root, stage, plan)?;
    let candidate = candidate_dir(stage)?;
    let backup = backup_dir(stage)?;
    crate::files::write_application_json(
        &work.join(JOURNAL),
        &Journal {
            plan: plan.clone(),
            committed: false,
        },
        PLAN_LIMIT,
    )?;
    let result = (|| {
        for entry in &plan.entries {
            let live = checked_install_path(root, &entry.path)?;
            let saved = checked_install_path(&backup, &entry.path)?;
            if entry.before.is_some() {
                parents(&saved)?;
                fs::rename(&live, &saved).map_err(|e| e.to_string())?;
            }
            if entry.after.is_some() {
                let next = checked_install_path(&candidate, &entry.path)?;
                parents(&live)?;
                fs::rename(next, &live).map_err(|e| e.to_string())?;
            }
        }
        for entry in &plan.entries {
            if Fingerprint::capture(&checked_install_path(root, &entry.path)?)?
                != entry.after.as_ref().map(Fingerprint::from)
            {
                return Err("installed update verification failed".to_string());
            }
        }
        // Commit the journal before launch so an abrupt helper exit cannot
        // roll back while the newly launched app is using the files.
        crate::files::write_application_json(
            &work.join(JOURNAL),
            &Journal {
                plan: plan.clone(),
                committed: true,
            },
            PLAN_LIMIT,
        )?;
        if let Err(error) = launch() {
            crate::files::write_application_json(
                &work.join(JOURNAL),
                &Journal {
                    plan: plan.clone(),
                    committed: false,
                },
                PLAN_LIMIT,
            )?;
            return Err(error);
        }
        Ok(())
    })();
    if let Err(e) = result {
        rollback(root, stage, plan)
            .map_err(|rollback| format!("{e}; rollback pending: {rollback}"))?;
        finish_stage(&work, stage)?;
        return Err(format!("{e}; previous files restored"));
    }
    // Launch already succeeded; if cleanup fails, the committed journal is
    // recovered by the new app. Do not signal an installation failure and
    // launch a second application.
    let _ = finish_stage(&work, stage);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::manifest::{digest, AssetGroup};
    fn fixture() -> (PathBuf, PathBuf, Plan) {
        let root = crate::files::test_dir("updater-transaction")
            .canonicalize()
            .unwrap();
        fs::create_dir(root.join("data")).unwrap();
        let path = "data/monsters.json";
        fs::write(root.join(path), b"old").unwrap();
        fs::write(root.join("my-project.json"), b"personal").unwrap();
        let (stage_id, stage) = create_stage(&root).unwrap();
        let candidate = candidate_dir(&stage).unwrap().join(path);
        parents(&candidate).unwrap();
        fs::write(&candidate, b"new").unwrap();
        let plan = Plan {
            schema: 1,
            stage_id,
            entries: vec![Replacement {
                path: path.into(),
                before: Fingerprint::capture(&root.join(path)).unwrap(),
                after: Some(Asset {
                    path: path.into(),
                    size: 3,
                    sha256: digest(b"new"),
                    group: AssetGroup::Data,
                    repository_path: None,
                }),
            }],
            retained: BTreeMap::new(),
        };
        write_plan(&stage, &plan).unwrap();
        (root, stage, plan)
    }
    #[test]
    fn updater_publication_preserves_personal_files_and_cleans_stage() {
        let (root, stage, plan) = fixture();
        apply(&root, &stage, &plan).unwrap();
        assert_eq!(fs::read(root.join("data/monsters.json")).unwrap(), b"new");
        assert_eq!(fs::read(root.join("my-project.json")).unwrap(), b"personal");
        recover(&root).unwrap();
        assert!(!stage.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn updater_launch_failure_rolls_back() {
        let (root, stage, plan) = fixture();
        assert!(apply_and_launch(&root, &stage, &plan, || Err("launch failure".into())).is_err());
        assert_eq!(fs::read(root.join("data/monsters.json")).unwrap(), b"old");
        recover(&root).unwrap();
        assert!(!stage.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn updater_interrupted_publication_recovers_old_bytes() {
        let (root, stage, plan) = fixture();
        let saved = backup_dir(&stage).unwrap().join("data/monsters.json");
        parents(&saved).unwrap();
        crate::files::write_application_json(
            &root.join(WORK).join(JOURNAL),
            &Journal {
                plan: plan.clone(),
                committed: false,
            },
            PLAN_LIMIT,
        )
        .unwrap();
        fs::rename(root.join("data/monsters.json"), &saved).unwrap();
        fs::rename(
            candidate_dir(&stage).unwrap().join("data/monsters.json"),
            root.join("data/monsters.json"),
        )
        .unwrap();
        recover(&root).unwrap();
        assert_eq!(fs::read(root.join("data/monsters.json")).unwrap(), b"old");
        assert!(!stage.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn updater_conflict_never_overwrites_recent_local_change() {
        let (root, stage, plan) = fixture();
        fs::write(root.join("data/monsters.json"), b"manual").unwrap();
        assert!(apply(&root, &stage, &plan).is_err());
        assert_eq!(
            fs::read(root.join("data/monsters.json")).unwrap(),
            b"manual"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
