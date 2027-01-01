//! Capture immutable sources and select the packaged or supplied ruleset.
use super::RuntimeCatalog;
use crate::{
    io::{custom_catalogs, rulesets::RulesetAssets, source_snapshot::SourceSnapshot},
    skills::SkillIndex,
};
use std::collections::BTreeMap;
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
        if assets.custom_sources().len() == 1 {
            return Self::assemble(
                source,
                |name| assets.catalog(name).map(<[u8]>::to_vec),
                assets.custom_lua(),
                false,
                None,
            );
        }
        Self::load_lua_catalogs(source, assets.custom_sources(), |name| {
            assets.catalog(name).map(<[u8]>::to_vec)
        })
    }
    fn load_lua_catalogs(
        source: &SourceSnapshot,
        sources: &BTreeMap<String, String>,
        json: impl Fn(&str) -> Result<Vec<u8>, String> + Sync,
    ) -> Result<Self, String> {
        let index = SkillIndex::read(source.bytes("skillneme.csv")?)?;
        let compiled = custom_catalogs::compile(sources, &json("buff_entries.json")?, &index)?;
        Self::assemble(
            source,
            |name| match compiled.get(name) {
                Some(bytes) => Ok(bytes.clone()),
                None => json(name),
            },
            &sources[custom_catalogs::FILES[0]],
            true,
            Some(index),
        )
    }
    /// Packaged default TWRO profile; the native host supplies only the
    /// explicitly selected official source directory. No parent probing.
    pub fn load_with_embedded_profiles(raw_dir: &Path) -> Result<Self, String> {
        Self::load_snapshot_with_embedded_profiles(&SourceSnapshot::capture(raw_dir)?)
    }
    pub fn load_snapshot_with_embedded_profiles(source: &SourceSnapshot) -> Result<Self, String> {
        let sources = [
            (
                custom_catalogs::FILES[0],
                include_str!("../../../../data/lua/custom/equipment_overrides.lua"),
            ),
            (
                custom_catalogs::FILES[1],
                include_str!("../../../../data/lua/custom/skill_triggers.lua"),
            ),
            (
                custom_catalogs::FILES[2],
                include_str!("../../../../data/lua/custom/attack_triggers.lua"),
            ),
            (
                custom_catalogs::FILES[3],
                include_str!("../../../../data/lua/custom/skill_buffs.lua"),
            ),
        ]
        .into_iter()
        .map(|(key, text)| (key.to_owned(), text.to_owned()))
        .collect();
        Self::load_lua_catalogs(source, &sources, |name| {
            let bytes: &[u8] = match name {
                "legacy_confirmed_attachments.json" => {
                    include_bytes!("../../../../data/json/legacy_confirmed_attachments.json")
                }
                "combat_tables.json" => {
                    include_bytes!("../../../../data/json/combat_tables.json")
                }
                "roc_job_codes.json" => {
                    include_bytes!("../../../../data/json/roc_job_codes.json")
                }
                "pet_relations.json" => include_bytes!("../../../../data/json/pet_relations.json"),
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
                "skill_tree_profile.json" => {
                    include_bytes!("../../../../data/json/skill_tree_profile.json")
                }
                _ => return Err("unknown embedded runtime catalog asset".into()),
            };
            Ok(bytes.to_vec())
        })
    }
}
