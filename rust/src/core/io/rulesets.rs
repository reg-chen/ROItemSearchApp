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
    // Distribution metadata is checked by the updater, never by calculation.
    #[serde(default)]
    pub updater: Option<serde_json::Value>,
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

/// The formal ruleset inventory must be complete and verified as one snapshot.
pub const REQUIRED_CATALOGS: [&str; 22] = [
    "combat_tables",
    "jobs",
    "job_status",
    "buff_entries",
    "pet_relations",
    "monster_aliases",
    "skill_tree_profile",
    "placement_profiles",
    "npc_enchants",
    "lapine_refine_tools",
    "legacy_job_names",
    "legacy_confirmed_attachments",
    "roc_job_codes",
    "damage_job_prefixes",
    "movement_rules",
    "physical_hit_rules",
    "skill_critical_rules",
    "skill_rule_corrections",
    "skill_rule_supplements",
    "replay_noncombat_statuses",
    "refinement_budget",
    "exchange_recipes",
];

pub(crate) fn embedded_reviewed_catalog(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "exchange_recipes.json" => include_bytes!("../../../data/json/exchange_recipes.json"),
        "refinement_budget.json" => include_bytes!("../../../data/json/refinement_budget.json"),
        "npc_enchants.json" => include_bytes!("../../../data/json/npc_enchants.json"),
        "lapine_refine_tools.json" => include_bytes!("../../../data/json/lapine_refine_tools.json"),
        "movement_rules.json" => include_bytes!("../../../data/json/movement_rules.json"),
        "physical_hit_rules.json" => include_bytes!("../../../data/json/physical_hit_rules.json"),
        "skill_critical_rules.json" => {
            include_bytes!("../../../data/json/skill_critical_rules.json")
        }
        "skill_rule_corrections.json" => {
            include_bytes!("../../../data/json/skill_rule_corrections.json")
        }
        "skill_rule_supplements.json" => {
            include_bytes!("../../../data/json/skill_rule_supplements.json")
        }
        "replay_noncombat_statuses.json" => {
            include_bytes!("../../../data/json/replay_noncombat_statuses.json")
        }
        _ => return None,
    })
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
            for key in REQUIRED_CATALOGS {
                if !profile.catalogs.contains_key(key) {
                    return Err(format!("profile {} lacks {key}", profile.id));
                }
            }
            if profile.catalogs.len() != REQUIRED_CATALOGS.len() {
                return Err("unknown catalog in ruleset inventory".into());
            }
            let lua_paths: BTreeSet<&str> = profile
                .custom_lua
                .iter()
                .map(|asset| asset.path.as_str())
                .collect();
            let expected_paths: BTreeSet<&str> =
                super::custom_catalogs::CURRENT_FILES.into_iter().collect();
            if lua_paths != expected_paths || lua_paths.len() != profile.custom_lua.len() {
                return Err("unsupported custom Lua inventory".into());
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

/// One verified, immutable external profile snapshot. Read each asset once,
/// verify its bytes against the versioned manifest, and share those exact
/// bytes with all consumers. A partial update is an explicit error.
pub struct RulesetAssets {
    catalogs: BTreeMap<String, Vec<u8>>,
    custom_lua: BTreeMap<String, String>,
}

impl RulesetAssets {
    pub fn load(directory: &Path) -> Result<Self, String> {
        use sha2::{Digest, Sha256};
        const LIMIT: u64 = 64 * 1024 * 1024;
        const TOTAL_LIMIT: usize = 128 * 1024 * 1024;
        let root = std::fs::canonicalize(directory).map_err(|e| e.to_string())?;
        if !std::fs::symlink_metadata(directory)
            .map_err(|e| e.to_string())?
            .file_type()
            .is_dir()
        {
            return Err("ruleset must be a regular directory".into());
        }
        let read = |relative: &str| -> Result<Vec<u8>, String> {
            if !safe_relative(relative) {
                return Err("invalid ruleset asset path".into());
            }
            let path = root.join(relative);
            if std::fs::canonicalize(&path).map_err(|e| e.to_string())? != path {
                return Err(format!(
                    "{relative}: regular contained ruleset file required"
                ));
            }
            super::bounded_file::read_regular_bounded(&path, LIMIT)
                .map_err(|e| format!("{relative}: {e}"))
        };
        let manifest = read("json/rulesets.json")?;
        let registry =
            RulesetRegistry::read(std::str::from_utf8(&manifest).map_err(|e| e.to_string())?)?;
        let profile = registry.select(None)?;
        let mut total = manifest.len();
        let mut verified = |relative: &str, digest: &str| -> Result<Vec<u8>, String> {
            let bytes = read(relative)?;
            total = total
                .checked_add(bytes.len())
                .ok_or("ruleset size overflow")?;
            if total > TOTAL_LIMIT {
                return Err("ruleset exceeds total size limit".into());
            }
            if Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                != digest
            {
                return Err(format!(
                    "{relative}: SHA256 mismatch; replace the matching ruleset assets and manifest"
                ));
            }
            Ok(bytes)
        };
        // Contract: current catalog files have canonical filenames. Do not
        // allow a manifest to accidentally swap unrelated catalog types.
        let mut catalogs = BTreeMap::new();
        for (key, asset) in &profile.catalogs {
            let name = format!("{key}.json");
            if asset.path != name {
                return Err(format!("unexpected catalog path for {key}"));
            }
            let bytes = verified(&format!("json/{name}"), &asset.sha256)?;
            // Transport aliases are shared with the standalone monster parser
            // (including DP). Reject an externally changed mapping instead
            // of claiming a ruleset while silently using the embedded bytes.
            if key == "monster_aliases" && bytes != crate::monster::ALIAS_SOURCE.as_bytes() {
                return Err("monster aliases are embedded transport data; rebuild the executable for a changed mapping".into());
            }
            catalogs.insert(name, bytes);
        }
        let mut custom_lua = BTreeMap::new();
        for asset in &profile.custom_lua {
            let source = String::from_utf8(verified(&asset.path, &asset.sha256)?)
                .map_err(|error| error.to_string())?;
            custom_lua.insert(asset.path.clone(), source);
        }
        Ok(Self {
            catalogs,
            custom_lua,
        })
    }
    pub fn catalog(&self, name: &str) -> Result<&[u8], String> {
        self.catalogs
            .get(name)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("missing ruleset catalog {name}"))
    }
    pub fn custom_sources(&self) -> &BTreeMap<String, String> {
        &self.custom_lua
    }
}
