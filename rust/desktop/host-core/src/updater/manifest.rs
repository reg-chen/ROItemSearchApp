use ro_core::core::io::{rulesets::RulesetRegistry, source_snapshot::OFFICIAL_FILES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

pub const MANIFEST_PATH: &str = "data/ruleset/json/rulesets.json";
pub const MANIFEST_ASSET: &str = "rulesets.json";
pub const MAX_MANIFEST: u64 = 4 * 1024 * 1024;
pub const MAX_FILE: u64 = 128 * 1024 * 1024;
pub const MAX_TOTAL: u64 = 512 * 1024 * 1024;
pub const APP_EXE: &str = "ROItemSearchApp.exe";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Portable,
    Repository,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mirror {
    pub base: String,
    pub layout: Layout,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Distribution {
    repository: String,
    release: String,
    #[serde(default)]
    branch: Option<String>,
    platform: String,
    sources: Vec<Mirror>,
    files: Vec<DistributionFile>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DistributionFile {
    path: String,
    size: u64,
    // Known ruleset/official source digests are taken from the existing profile.
    // Only program and files absent from that inventory need a new digest.
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetGroup {
    Program,
    Data,
    Monster,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    pub group: AssetGroup,
    #[serde(skip)]
    pub repository_path: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ReleaseManifest {
    pub repository: String,
    pub release: String,
    pub branch: Option<String>,
    pub revision: Option<String>,
    pub platform: String,
    pub sources: Vec<Mirror>,
    pub assets: BTreeMap<String, Asset>,
    pub bytes: Vec<u8>,
}

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn safe_piece(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value.len() <= 128
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn valid_repository(value: &str) -> bool {
    let mut parts = value.split('/');
    parts.next().is_some_and(safe_piece)
        && parts.next().is_some_and(safe_piece)
        && parts.next().is_none()
}

pub fn valid_branch(value: &str) -> bool {
    value.len() <= 128 && !value.is_empty() && value.split('/').all(safe_piece)
}
pub fn valid_commit(value: &str) -> bool {
    value.len() == 40
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
pub fn valid_release(value: &str) -> bool {
    safe_piece(value)
}

pub fn https_base(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    !authority.is_empty()
        && !authority.contains(['@', '\\', '{', '}', '#', '?'])
        && value.len() <= 2048
        && value.ends_with('/')
        && !value.contains(['\\', '#', '?', '@'])
        && value.bytes().all(|b| b.is_ascii_graphic())
        && !rest.split('/').any(|p| p == ".." || p == ".")
        && value.replace("{tag}", "").find(['{', '}']).is_none()
}

fn program_path(path: &str) -> bool {
    matches!(
        path,
        APP_EXE
            | "WebView2Loader.dll"
            | "LICENSE"
            | "SOURCE-README.md"
            | "THIRD_PARTY_LICENSES.txt"
    )
}

fn monster_path(path: &str) -> bool {
    path.strip_prefix("data/monster/")
        .and_then(|name| name.strip_suffix(".json"))
        .is_some_and(|id| {
            id.parse::<u32>()
                .is_ok_and(|v| v != 0 && v.to_string() == id)
        })
}

pub fn managed_group(path: &str) -> Option<AssetGroup> {
    if path.split('/').any(|part| !safe_piece(part)) {
        return None;
    }
    if program_path(path) {
        return Some(AssetGroup::Program);
    }
    if monster_path(path) {
        return Some(AssetGroup::Monster);
    }
    if path == MANIFEST_PATH
        || path
            .strip_prefix("data/")
            .is_some_and(|f| OFFICIAL_FILES.lines().any(|n| n.trim() == f))
    {
        return Some(AssetGroup::Data);
    }
    if let Some(name) = path.strip_prefix("data/ruleset/json/") {
        if ro_core::core::io::rulesets::REQUIRED_CATALOGS
            .iter()
            .any(|k| name == format!("{k}.json"))
        {
            return Some(AssetGroup::Data);
        }
    }
    if path.strip_prefix("data/ruleset/").is_some_and(|relative| {
        ro_core::core::io::custom_catalogs::CURRENT_FILES.contains(&relative)
    }) {
        return Some(AssetGroup::Data);
    }
    None
}

impl ReleaseManifest {
    /// Source absence is a disabled updater, never a default external endpoint.
    /// The same ruleset that validates Core supplies existing asset digests.
    pub fn parse(bytes: Vec<u8>) -> Result<Option<Self>, String> {
        if bytes.len() as u64 > MAX_MANIFEST {
            return Err("update manifest too large".into());
        }
        let registry =
            RulesetRegistry::read(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
        let Some(value) = registry.updater.clone() else {
            return Ok(None);
        };
        let distribution: Distribution =
            serde_json::from_value(value).map_err(|e| e.to_string())?;
        if !valid_repository(&distribution.repository)
            || !valid_release(&distribution.release)
            || distribution
                .branch
                .as_deref()
                .is_some_and(|branch| !valid_branch(branch))
            || distribution.platform != "windows-x64"
            || distribution.sources.is_empty()
            || distribution.sources.len() > 8
            || distribution.sources.iter().any(|m| !https_base(&m.base))
        {
            return Err("invalid update distribution identity or ordered sources".into());
        }
        let profile = registry.select(None)?;
        let mut known = BTreeMap::new();
        for a in profile.catalogs.values() {
            known.insert(
                format!("data/ruleset/json/{}", a.path),
                (a.sha256.clone(), format!("rust/data/json/{}", a.path)),
            );
        }
        for a in &profile.custom_lua {
            let rp = if let Some(name) = a.path.strip_prefix("lua/custom/USER_") {
                format!("data/USER_{name}")
            } else {
                format!("rust/data/{}", a.path)
            };
            known.insert(format!("data/ruleset/{}", a.path), (a.sha256.clone(), rp));
        }
        // original_client_sources is frozen migration evidence, not the
        // live distribution inventory. Current official data has its own SHA.
        let mut required: BTreeSet<String> = OFFICIAL_FILES
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("data/{s}"))
            .collect();
        required.extend(
            known
                .keys()
                .filter(|p| p.starts_with("data/ruleset/"))
                .cloned(),
        );
        if distribution.branch.is_none() {
            required.insert(APP_EXE.into());
        }
        let mut assets = BTreeMap::new();
        let mut total = bytes.len() as u64;
        for file in distribution.files {
            let group = managed_group(&file.path).ok_or("unmanaged update path")?;
            if distribution.branch.is_some() && group == AssetGroup::Program {
                return Err("branch cannot publish executable assets".into());
            }
            if file.path == MANIFEST_PATH || file.size == 0 || file.size > MAX_FILE {
                return Err("invalid update file size or self-referential manifest".into());
            }
            total = total
                .checked_add(file.size)
                .filter(|n| *n <= MAX_TOTAL)
                .ok_or("update package exceeds limit")?;
            let (sha256, repository_path) = if let Some((sha, repo)) = known.get(&file.path) {
                if file.sha256.as_ref().is_some_and(|v| v != sha) {
                    return Err("conflicting ruleset update digest".into());
                }
                (sha.clone(), Some(repo.clone()))
            } else {
                let sha = file.sha256.ok_or("update asset missing digest")?;
                let rp = (group != AssetGroup::Program).then(|| file.path.clone());
                (sha, rp)
            };
            if !valid_digest(&sha256) {
                return Err("invalid asset SHA256".into());
            }
            required.remove(&file.path);
            let asset = Asset {
                path: file.path.clone(),
                size: file.size,
                sha256,
                group,
                repository_path,
            };
            if assets.insert(file.path, asset).is_some() {
                return Err("duplicate update asset".into());
            }
        }
        if !required.is_empty() {
            return Err(format!(
                "update manifest lacks required files: {required:?}"
            ));
        }
        let manifest = Asset {
            path: MANIFEST_PATH.into(),
            size: bytes.len() as u64,
            sha256: digest(&bytes),
            group: AssetGroup::Data,
            repository_path: None,
        };
        assets.insert(manifest.path.clone(), manifest);
        Ok(Some(Self {
            repository: distribution.repository,
            release: distribution.release,
            branch: distribution.branch,
            revision: None,
            platform: distribution.platform,
            sources: distribution.sources,
            assets,
            bytes,
        }))
    }
    pub fn urls(&self, asset: &Asset) -> Vec<String> {
        let mut urls = self
            .sources
            .iter()
            .filter_map(|mirror| {
                let path = match mirror.layout {
                    Layout::Portable => &asset.path,
                    Layout::Repository => asset.repository_path.as_ref()?,
                };
                Some(format!(
                    "{}{}",
                    mirror
                        .base
                        .replace("{tag}", self.revision.as_deref().unwrap_or(&self.release)),
                    path
                ))
            })
            .collect::<Vec<_>>();
        if asset.group == AssetGroup::Program && self.branch.is_none() {
            let url = format!(
                "https://github.com/{}/releases/download/{}/{}",
                self.repository, self.release, asset.path
            );
            if !urls.contains(&url) {
                urls.push(url);
            }
        }
        urls
    }
}

pub fn checked_install_path(root: &Path, relative: &str) -> Result<std::path::PathBuf, String> {
    managed_group(relative).ok_or("unmanaged update path")?;
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        match std::fs::symlink_metadata(&path) {
            Ok(m) => {
                if !m.file_type().is_file() && !m.file_type().is_dir() {
                    return Err("update path is not regular".into());
                }
                if path.canonicalize().map_err(|e| e.to_string())? != path {
                    return Err("update path resolves outside its expected location".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn updater_source_disabled_by_default_and_inventory_is_validated() {
        let original = include_bytes!("../../../../data/json/rulesets.json");
        let mut value: serde_json::Value = serde_json::from_slice(original).unwrap();
        value.as_object_mut().unwrap().remove("updater");
        assert!(ReleaseManifest::parse(serde_json::to_vec(&value).unwrap())
            .unwrap()
            .is_none());
        let registry = RulesetRegistry::read(std::str::from_utf8(original).unwrap()).unwrap();
        let profile = registry.select(None).unwrap();
        let mut files = BTreeMap::new();
        for name in OFFICIAL_FILES
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let path = format!("data/{name}");
            let sha = profile
                .original_client_sources
                .iter()
                .find(|a| a.repository_path == path)
                .map(|a| a.sha256.clone())
                .unwrap_or_else(|| digest(b"x"));
            files.insert(
                path.clone(),
                serde_json::json!({"path":path,"size":1,"sha256":sha}),
            );
        }
        for a in profile.catalogs.values() {
            let path = format!("data/ruleset/json/{}", a.path);
            files.insert(path.clone(), serde_json::json!({"path":path,"size":1}));
        }
        for a in &profile.custom_lua {
            let path = format!("data/ruleset/{}", a.path);
            files.insert(path.clone(), serde_json::json!({"path":path,"size":1}));
        }
        files.insert(
            APP_EXE.into(),
            serde_json::json!({"path":APP_EXE,"size":1,"sha256":digest(b"x")}),
        );
        value["updater"] = serde_json::json!({"repository":"owner/repo","release":"v1","platform":"windows-x64","sources":[{"base":"https://example.com/{tag}/","layout":"portable"},{"base":"https://raw.githubusercontent.com/owner/repo/{tag}/","layout":"repository"}],"files":files.values().collect::<Vec<_>>()});
        let release = ReleaseManifest::parse(serde_json::to_vec(&value).unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(release.assets.len(), files.len() + 1);
        assert_eq!(
            release.urls(&release.assets["data/monsters.json"])[0],
            "https://example.com/v1/data/monsters.json"
        );
        let rows = value["updater"]["files"].as_array_mut().unwrap();
        rows.push(
            serde_json::json!({"path":"data/skill-icons/1.png","size":1,"sha256":digest(b"x")}),
        );
        assert!(ReleaseManifest::parse(serde_json::to_vec(&value).unwrap()).is_err());
    }
}
