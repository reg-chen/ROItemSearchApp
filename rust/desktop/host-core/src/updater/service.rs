//! One checked update session owns a native immutable release and selection.
//! Only explicit open/check operations create network traffic.
use super::{
    download::{
        branch_manifest, download_asset, ensure_active, latest_manifest, verify_file, Transport,
    },
    manifest::{
        checked_install_path, Asset, AssetGroup, ReleaseManifest, MANIFEST_PATH, MAX_MANIFEST,
    },
    transaction::{self, Fingerprint, Plan, Replacement},
};
use crate::updater_selection::{FileChange, UpdateChoice, UpdateKind, UpdateNode, UpdateSelection};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    pub status: &'static str,
    pub installed_release: Option<String>,
    pub latest_release: Option<String>,
    pub reason: Option<String>,
    pub choices: Vec<UpdateChoice>,
    pub selected_count: usize,
}

pub enum CheckResult {
    Disabled(UpdateView),
    Offline(UpdateView),
    Ready(Box<UpdateSession>),
}
struct Candidate {
    before: Option<Fingerprint>,
    after: Option<Asset>,
    group: AssetGroup,
    change: FileChange,
    urls: Vec<String>,
}

pub struct UpdateSession {
    root: PathBuf,
    installed_release: String,
    release: ReleaseManifest,
    candidates: BTreeMap<String, Candidate>,
    selection: UpdateSelection,
    program_only: bool,
}
fn simple(
    status: &'static str,
    installed_release: Option<String>,
    reason: Option<String>,
) -> UpdateView {
    UpdateView {
        status,
        installed_release,
        latest_release: None,
        reason,
        choices: vec![],
        selected_count: 0,
    }
}
fn group(id: &str, label: &str, atomic: bool, children: Vec<UpdateNode>) -> UpdateNode {
    UpdateNode {
        id: id.into(),
        label: label.into(),
        kind: UpdateKind::Group { atomic, children },
    }
}
fn leaf(path: &str, change: FileChange) -> UpdateNode {
    UpdateNode {
        id: path.into(),
        label: path.into(),
        kind: UpdateKind::File(change),
    }
}

pub fn check(
    root: &Path,
    http: &mut impl Transport,
    program_only: bool,
    cancel: &AtomicBool,
) -> Result<CheckResult, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let path = checked_install_path(&root, MANIFEST_PATH)?;
    if fs::symlink_metadata(&path).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Ok(CheckResult::Disabled(simple("disabled", None, None)));
    }
    let bytes = ro_core::core::io::bounded_file::read_regular_bounded(&path, MAX_MANIFEST)?;
    let Some(installed) = ReleaseManifest::parse(bytes)? else {
        return Ok(CheckResult::Disabled(simple("disabled", None, None)));
    };
    let remote = match (&installed.branch, program_only) {
        (Some(branch), false) => branch_manifest(http, &installed.repository, branch, cancel),
        _ => latest_manifest(http, &installed.repository, cancel),
    };
    let release = match remote {
        Ok(release) => release,
        Err(error) => {
            ensure_active(cancel)?;
            return Ok(CheckResult::Offline(simple(
                "offline",
                Some(installed.release),
                Some(error),
            )));
        }
    };
    // A test branch supplies data only. A separately published stable
    // release may supply the program group in the same manually opened list.
    let program_release = if release.branch.is_some() && !program_only {
        let result = latest_manifest(http, &installed.repository, cancel).ok();
        ensure_active(cancel)?;
        result
    } else {
        None
    };
    let mut candidates = BTreeMap::new();
    let data_assets = release
        .assets
        .iter()
        .map(|(path, asset)| (path, asset, &release));
    let program_assets = program_release.iter().flat_map(|r| {
        r.assets
            .iter()
            .filter(|(_, a)| a.group == AssetGroup::Program)
            .map(move |(path, a)| (path, a, r))
    });
    for (path, asset, source) in data_assets.chain(program_assets) {
        if program_only && asset.group != AssetGroup::Program {
            continue;
        }
        ensure_active(cancel)?;
        let before = Fingerprint::capture(&checked_install_path(&root, path)?)?;
        let change = match &before {
            Some(f) if *f == Fingerprint::from(asset) => FileChange::Current,
            Some(_) => FileChange::Changed,
            None => FileChange::Missing,
        };
        candidates.insert(
            path.clone(),
            Candidate {
                before,
                after: Some(asset.clone()),
                group: asset.group,
                change,
                urls: source.urls(asset),
            },
        );
    }
    for (path, asset) in &installed.assets {
        if (program_only && asset.group != AssetGroup::Program)
            || (release.branch.is_some() && asset.group == AssetGroup::Program)
            || release.assets.contains_key(path)
        {
            continue;
        }
        let before = Fingerprint::capture(&checked_install_path(&root, path)?)?;
        // Never remove user-modified or unowned files.
        if before.as_ref() == Some(&Fingerprint::from(asset)) {
            candidates.insert(
                path.clone(),
                Candidate {
                    before,
                    after: None,
                    group: asset.group,
                    change: FileChange::Removed,
                    urls: vec![],
                },
            );
        }
    }
    let (mut program, mut official, mut rules, mut monsters) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (path, c) in &candidates {
        let row = leaf(path, c.change);
        match c.group {
            AssetGroup::Program => program.push(row),
            AssetGroup::Data if path.starts_with("data/ruleset/") => rules.push(row),
            AssetGroup::Data => official.push(row),
            AssetGroup::Monster => monsters.push(row),
        }
    }
    let mut roots = vec![group(
        "group:program",
        "workspace.updateGroup.program",
        true,
        program,
    )];
    if !program_only {
        roots.push(group(
            "group:data",
            "workspace.updateGroup.data",
            true,
            vec![
                group(
                    "group:official",
                    "workspace.updateGroup.official",
                    false,
                    official,
                ),
                group(
                    "group:ruleset",
                    "workspace.updateGroup.ruleset",
                    false,
                    rules,
                ),
            ],
        ));
        roots.push(group(
            "group:monsters",
            "workspace.updateGroup.monsters",
            false,
            monsters,
        ));
    }
    let selection = UpdateSelection::new(roots)?;
    Ok(CheckResult::Ready(Box::new(UpdateSession {
        root,
        installed_release: installed.release,
        release,
        candidates,
        selection,
        program_only,
    })))
}

#[derive(Debug)]
pub struct PreparedUpdate {
    pub stage: PathBuf,
    pub plan: Plan,
}

impl UpdateSession {
    pub fn view(&self) -> UpdateView {
        UpdateView {
            status: "ready",
            installed_release: Some(self.installed_release.clone()),
            latest_release: Some(
                self.release
                    .revision
                    .as_ref()
                    .map(|sha| format!("{} ({})", self.release.release, &sha[..8]))
                    .unwrap_or_else(|| self.release.release.clone()),
            ),
            reason: None,
            choices: self.selection.choices(),
            selected_count: self.selection.selected().len(),
        }
    }
    pub fn toggle(&mut self, id: &str, checked: bool) -> Result<UpdateView, String> {
        self.selection.toggle(id, checked)?;
        Ok(self.view())
    }
    pub fn selected(&self) -> &BTreeSet<String> {
        self.selection.selected()
    }
    pub fn prepare(
        &self,
        http: &mut impl Transport,
        cancel: &AtomicBool,
        mut progress: impl FnMut(&str, u64, u64),
        validate: impl FnOnce(&Path, &Plan) -> Result<(), String>,
    ) -> Result<PreparedUpdate, String> {
        if self.program_only || self.selection.selected().is_empty() {
            return Err("no complete manually selected update plan".into());
        }
        let (stage_id, stage) = transaction::create_stage(&self.root)?;
        let result = (|| {
            let root = transaction::candidate_dir(&stage)?;
            let mut plan = Plan {
                schema: 1,
                stage_id,
                entries: vec![],
                retained: BTreeMap::new(),
            };
            for (path, c) in &self.candidates {
                ensure_active(cancel)?;
                let live = checked_install_path(&self.root, path)?;
                if Fingerprint::capture(&live)? != c.before {
                    return Err(format!("{path} changed since checking"));
                }
                let destination = checked_install_path(&root, path)?;
                if let Some(parent) = destination.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                if self.selection.selected().contains(path) {
                    if let Some(asset) = &c.after {
                        if path == MANIFEST_PATH {
                            let mut f = OpenOptions::new()
                                .write(true)
                                .create_new(true)
                                .open(&destination)
                                .map_err(|e| e.to_string())?;
                            f.write_all(&self.release.bytes)
                                .map_err(|e| e.to_string())?;
                            f.sync_all().map_err(|e| e.to_string())?;
                            verify_file(&destination, asset)?;
                            progress(path, asset.size, asset.size);
                        } else {
                            download_asset(
                                http,
                                &c.urls,
                                asset,
                                &destination,
                                cancel,
                                |n, total| progress(path, n, total),
                            )?;
                        }
                    }
                    plan.entries.push(Replacement {
                        path: path.clone(),
                        before: c.before.clone(),
                        after: c.after.clone(),
                    });
                } else {
                    if let Some(before) = &c.before {
                        fs::copy(&live, &destination).map_err(|e| e.to_string())?;
                        if Fingerprint::capture(&destination)?.as_ref() != Some(before) {
                            return Err(format!("{path} changed while staging"));
                        }
                    }
                    plan.retained.insert(path.clone(), c.before.clone());
                }
            }
            ensure_active(cancel)?;
            transaction::write_plan(&stage, &plan)?;
            transaction::verify_plan(&self.root, &stage, &plan)?;
            validate(&root, &plan)?;
            ensure_active(cancel)?;
            Ok(PreparedUpdate {
                stage: stage.clone(),
                plan,
            })
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&stage);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updater::{
        download::Response,
        manifest::{digest, APP_EXE},
    };
    use ro_core::core::io::{rulesets::RulesetRegistry, source_snapshot::OFFICIAL_FILES};
    use std::io::Cursor;

    struct Offline;
    impl Transport for Offline {
        fn get(&mut self, _: &str, _: Option<(u64, u64)>) -> Result<Response, String> {
            Err("offline".into())
        }
    }
    struct NoNetwork;
    impl Transport for NoNetwork {
        fn get(&mut self, _: &str, _: Option<(u64, u64)>) -> Result<Response, String> {
            panic!("disabled updater attempted networking")
        }
    }
    fn write(root: &Path, path: &str, bytes: &[u8]) {
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, bytes).unwrap();
    }
    fn release_bytes(
        mut value: serde_json::Value,
        tag: &str,
        files: &[serde_json::Value],
    ) -> Vec<u8> {
        value["updater"] = serde_json::json!({"repository":"owner/repo","release":tag,"platform":"windows-x64","sources":[{"base":"https://example.com/{tag}/","layout":"portable"}],"files":files});
        serde_json::to_vec(&value).unwrap()
    }
    struct FakeRelease {
        manifest: Vec<u8>,
        monster: Vec<u8>,
    }
    impl Transport for FakeRelease {
        fn get(&mut self, url: &str, range: Option<(u64, u64)>) -> Result<Response, String> {
            let manifest_url = "https://github.com/owner/repo/releases/download/v2/rulesets.json";
            let bytes=match url{
                "https://api.github.com/repos/owner/repo/releases/latest"=>serde_json::to_vec(&serde_json::json!({"tag_name":"v2","draft":false,"prerelease":false,"assets":[{"name":"rulesets.json","size":self.manifest.len(),"digest":format!("sha256:{}",digest(&self.manifest)),"browser_download_url":manifest_url}]})).unwrap(),
                url if url==manifest_url=>self.manifest.clone(),
                "https://example.com/v2/data/monster/21981.json"=>self.monster.clone(),
                _=>return Err(format!("unexpected network request: {url}")),
            };
            if let Some((from, to)) = range {
                Ok(Response {
                    status: 206,
                    content_range: Some(format!("bytes {from}-{to}/{}", bytes.len())),
                    body: Box::new(Cursor::new(bytes[from as usize..=to as usize].to_vec())),
                })
            } else {
                Ok(Response {
                    status: 200,
                    content_range: None,
                    body: Box::new(Cursor::new(bytes)),
                })
            }
        }
    }
    #[test]
    fn branch_data_remains_checkable_without_a_stable_program_release() {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
        struct Branch;
        impl Transport for Branch {
            fn get(&mut self, url: &str, _: Option<(u64, u64)>) -> Result<Response, String> {
                let bytes = if url.ends_with("/git/ref/heads/refactor%2Frust-baseline") {
                    serde_json::to_vec(&serde_json::json!({
                        "ref": "refs/heads/refactor/rust-baseline",
                        "object": {"type": "commit", "sha": SHA}
                    }))
                    .unwrap()
                } else if url.ends_with(&format!("rulesets.json?ref={SHA}")) {
                    let data = include_bytes!("../../../../data/json/rulesets.json");
                    serde_json::to_vec(&serde_json::json!({
                        "path": "rust/data/json/rulesets.json", "encoding": "base64",
                        "size": data.len(), "content": STANDARD.encode(data)
                    }))
                    .unwrap()
                } else {
                    return Err("HTTP 404: no stable release".into());
                };
                Ok(Response {
                    status: 200,
                    content_range: None,
                    body: Box::new(Cursor::new(bytes)),
                })
            }
        }
        let root = crate::files::test_dir("updater-branch-no-release")
            .canonicalize()
            .unwrap();
        write(
            &root,
            MANIFEST_PATH,
            include_bytes!("../../../../data/json/rulesets.json"),
        );
        let cancel = AtomicBool::new(false);
        let CheckResult::Ready(session) = check(&root, &mut Branch, false, &cancel).unwrap() else {
            panic!("branch data unavailable");
        };
        assert_eq!(session.view().status, "ready");
        assert!(session.view().selected_count > 0);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn updater_checks_disabled_offline_and_validates_real_portable_candidate() {
        let root = crate::files::test_dir("updater-service")
            .canonicalize()
            .unwrap();
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .canonicalize()
            .unwrap();
        let original = include_bytes!("../../../../data/json/rulesets.json");
        let mut disabled: serde_json::Value = serde_json::from_slice(original).unwrap();
        disabled.as_object_mut().unwrap().remove("updater");
        write(
            &root,
            MANIFEST_PATH,
            &serde_json::to_vec(&disabled).unwrap(),
        );
        let cancel = AtomicBool::new(false);
        assert!(matches!(
            check(&root, &mut NoNetwork, false, &cancel).unwrap(),
            CheckResult::Disabled(_)
        ));
        let registry = RulesetRegistry::read(std::str::from_utf8(original).unwrap()).unwrap();
        let profile = registry.select(None).unwrap();
        let mut files = Vec::new();
        let mut add = |path: &str, bytes: &[u8]| {
            write(&root, path, bytes);
            files.push(serde_json::json!({"path":path,"size":bytes.len(),"sha256":digest(bytes)}));
        };
        for name in OFFICIAL_FILES
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let path = format!("data/{name}");
            add(&path, &fs::read(repo.join(&path)).unwrap());
        }
        for a in profile.catalogs.values() {
            add(
                &format!("data/ruleset/json/{}", a.path),
                &fs::read(repo.join("rust/data/json").join(&a.path)).unwrap(),
            );
        }
        for a in &profile.custom_lua {
            let source = if let Some(name) = a.path.strip_prefix("lua/custom/USER_") {
                repo.join(format!("data/USER_{name}"))
            } else {
                repo.join("rust/data").join(&a.path)
            };
            add(
                &format!("data/ruleset/{}", a.path),
                &fs::read(source).unwrap(),
            );
        }
        add(APP_EXE, b"unchanged program");
        let monster = fs::read(repo.join("data/monster/21981.json")).unwrap();
        add("data/monster/21981.json", &monster);
        let value: serde_json::Value = serde_json::from_slice(original).unwrap();
        let installed = release_bytes(value.clone(), "v1", &files);
        write(&root, MANIFEST_PATH, &installed);
        assert!(matches!(
            check(&root, &mut Offline, false, &cancel).unwrap(),
            CheckResult::Offline(_)
        ));
        let mut newer = monster.clone();
        newer.push(b'\n');
        let row = files
            .iter_mut()
            .find(|v| v["path"] == "data/monster/21981.json")
            .unwrap();
        row["size"] = serde_json::json!(newer.len());
        row["sha256"] = serde_json::json!(digest(&newer));
        let latest = release_bytes(value, "v2", &files);
        let mut http = FakeRelease {
            manifest: latest.clone(),
            monster: newer.clone(),
        };
        let CheckResult::Ready(session) = check(&root, &mut http, false, &cancel).unwrap() else {
            panic!("expected verified release")
        };
        assert_eq!(session.selected().len(), 2);
        let prepared = session
            .prepare(
                &mut http,
                &cancel,
                |_, _, _| {},
                |candidate, _| {
                    let data = crate::startup::LoadedData::load_portable(
                        &candidate.join("data"),
                        candidate.join("no-overlay.json"),
                    )?;
                    assert!(data.persistence_catalogs.is_some());
                    assert!(data.legacy_error.is_none());
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(fs::read(root.join(MANIFEST_PATH)).unwrap(), installed);
        transaction::apply(&root, &prepared.stage, &prepared.plan).unwrap();
        assert_eq!(fs::read(root.join(MANIFEST_PATH)).unwrap(), latest);
        assert_eq!(
            fs::read(root.join("data/monster/21981.json")).unwrap(),
            newer
        );
        transaction::recover(&root).unwrap();
        assert!(!prepared.stage.exists());
        fs::remove_dir_all(root).unwrap();
    }
}
