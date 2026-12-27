//! Versioned catalog selection. IO selects the data profile before constructing
//! a Core calculation context; no region fallback is allowed for an explicit ID.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogAsset {
    pub path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientSource {
    pub repository_path: String,
    pub runtime_path: String,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesetProfile {
    pub id: String,
    pub region: String,
    pub revision: String,
    pub catalogs: BTreeMap<String, CatalogAsset>,
    pub migration_sources: Vec<CatalogAsset>,
    pub custom_lua: Vec<CatalogAsset>,
    pub original_client_sources: Vec<ClientSource>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RulesetRegistry {
    pub schema_version: u32,
    pub default_ruleset_id: String,
    pub profiles: Vec<RulesetProfile>,
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
fn safe_relative(value: &str) -> bool {
    !value.is_empty()
        && !value.contains(['\\', ':'])
        && Path::new(value)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}
fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl RulesetRegistry {
    pub fn read(text: &str) -> Result<Self, String> {
        let registry: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if registry.schema_version != 1 || registry.profiles.is_empty() {
            return Err("unsupported or empty ruleset registry".into());
        }
        let mut ids = BTreeSet::new();
        for profile in &registry.profiles {
            if !valid_key(&profile.id)
                || !valid_key(&profile.region)
                || !valid_key(&profile.revision)
                || !ids.insert(&profile.id)
            {
                return Err(format!("invalid or duplicate profile: {}", profile.id));
            }
            for key in [
                "combat_tables",
                "jobs",
                "job_status",
                "skill_triggers",
                "buff_entries",
                "attack_triggers",
                "equipment_overrides",
            ] {
                if !profile.catalogs.contains_key(key) {
                    return Err(format!("profile {} lacks {key}", profile.id));
                }
            }
            for (key, asset) in &profile.catalogs {
                if !valid_key(key)
                    || !safe_relative(&asset.path)
                    || Path::new(&asset.path).extension().and_then(|s| s.to_str()) != Some("json")
                    || !valid_digest(&asset.sha256)
                {
                    return Err(format!("invalid catalog {key} for {}", profile.id));
                }
            }
            for asset in profile.migration_sources.iter().chain(&profile.custom_lua) {
                if !safe_relative(&asset.path) || !valid_digest(&asset.sha256) {
                    return Err(format!("invalid source reference for {}", profile.id));
                }
            }
            if profile
                .custom_lua
                .iter()
                .any(|x| !x.path.starts_with("lua/custom/"))
            {
                return Err("custom Lua must be under lua/custom".into());
            }
            for asset in &profile.original_client_sources {
                if !safe_relative(&asset.repository_path)
                    || !safe_relative(&asset.runtime_path)
                    || !asset.runtime_path.starts_with("lua/official/")
                    || !valid_digest(&asset.sha256)
                {
                    return Err(format!("invalid client source for {}", profile.id));
                }
            }
        }
        registry.select(Some(&registry.default_ruleset_id))?;
        Ok(registry)
    }

    pub fn select(&self, explicit_id: Option<&str>) -> Result<&RulesetProfile, String> {
        let id = explicit_id.unwrap_or(&self.default_ruleset_id);
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| format!("unknown ruleset: {id}"))
    }
}

impl RulesetProfile {
    pub fn catalog_path(&self, registry_directory: &Path, key: &str) -> Result<PathBuf, String> {
        let asset = self
            .catalogs
            .get(key)
            .ok_or_else(|| format!("unknown catalog {key}"))?;
        if !safe_relative(&asset.path) {
            return Err(format!("invalid catalog path: {key}"));
        }
        Ok(registry_directory.join(&asset.path))
    }
}
