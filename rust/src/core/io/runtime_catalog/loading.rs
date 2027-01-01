//! Capture immutable sources and select the packaged or supplied ruleset.
use super::RuntimeCatalog;
use crate::io::{rulesets::RulesetAssets, source_snapshot::SourceSnapshot};
use std::path::Path;

impl RuntimeCatalog {
    pub fn load(raw_dir: &Path, profile_dir: &Path) -> Result<Self, String> {
        let assets = RulesetAssets::load(profile_dir)?;
        Self::load_from_assets(raw_dir, &assets)
    }
    pub fn load_from_assets(raw_dir: &Path, assets: &RulesetAssets) -> Result<Self, String> {
        Self::load_from_snapshot(&SourceSnapshot::capture(raw_dir)?, assets)
    }
    pub fn load_from_snapshot(
        source: &SourceSnapshot,
        assets: &RulesetAssets,
    ) -> Result<Self, String> {
        Self::assemble(
            source,
            |name| assets.catalog(name).map(<[u8]>::to_vec),
            assets.custom_lua(),
        )
    }
    /// Packaged default TWRO profile; the native host supplies only the
    /// explicitly selected official source directory. No parent probing.
    pub fn load_with_embedded_profiles(raw_dir: &Path) -> Result<Self, String> {
        Self::load_snapshot_with_embedded_profiles(&SourceSnapshot::capture(raw_dir)?)
    }
    pub fn load_snapshot_with_embedded_profiles(source: &SourceSnapshot) -> Result<Self, String> {
        Self::assemble(
            source,
            |name| {
                let bytes: &[u8] = match name {
                    "attack_triggers.json" => {
                        include_bytes!("../../../../data/json/attack_triggers.json")
                    }
                    "equipment_overrides.json" => {
                        include_bytes!("../../../../data/json/equipment_overrides.json")
                    }
                    "legacy_confirmed_attachments.json" => {
                        include_bytes!("../../../../data/json/legacy_confirmed_attachments.json")
                    }
                    "combat_tables.json" => {
                        include_bytes!("../../../../data/json/combat_tables.json")
                    }
                    "roc_job_codes.json" => {
                        include_bytes!("../../../../data/json/roc_job_codes.json")
                    }
                    "jobs.json" => include_bytes!("../../../../data/json/jobs.json"),
                    "job_status.json" => include_bytes!("../../../../data/json/job_status.json"),
                    "placement_profiles.json" => {
                        include_bytes!("../../../../data/json/placement_profiles.json")
                    }
                    "legacy_job_names.json" => {
                        include_bytes!("../../../../data/json/legacy_job_names.json")
                    }
                    "buff_entries.json" => {
                        include_bytes!("../../../../data/json/buff_entries.json")
                    }
                    "npc_buffs.json" => include_bytes!("../../../../data/json/npc_buffs.json"),
                    "skill_triggers.json" => {
                        include_bytes!("../../../../data/json/skill_triggers.json")
                    }
                    "skill_tree_profile.json" => {
                        include_bytes!("../../../../data/json/skill_tree_profile.json")
                    }
                    _ => return Err("unknown embedded runtime catalog asset".into()),
                };
                Ok(bytes.to_vec())
            },
            include_str!("../../../../data/lua/custom/equipment_overrides.lua"),
        )
    }
}
