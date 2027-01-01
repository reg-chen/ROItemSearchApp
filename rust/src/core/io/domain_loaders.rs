//! Filesystem conveniences for domain catalogs; the formula/effect modules
//! accept source bytes or text and do not perform filesystem IO.
use crate::{
    buffs::BuffCatalog,
    combat_tables::CombatTables,
    skill_rules::SkillRuleCatalog,
    stats::JobCatalog,
    status::JobStatusCatalog,
    trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog},
};
use std::path::Path;

impl BuffCatalog {
    pub fn load(selected: impl AsRef<Path>, passive: impl AsRef<Path>) -> Result<Self, String> {
        Self::read(
            &std::fs::read(selected).map_err(|e| e.to_string())?,
            &std::fs::read_to_string(passive).map_err(|e| e.to_string())?,
        )
    }
}

impl SkillTriggerCatalog {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::read(&std::fs::read(path).map_err(|e| e.to_string())?)
    }
}

impl AttackTriggerCatalog {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        Self::read(&std::fs::read(path).map_err(|e| e.to_string())?)
    }
}

impl JobStatusCatalog {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::read(&text).map_err(|error| format!("{}: {error}", path.display()))
    }
}

impl JobCatalog {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::read(&text).map_err(|error| format!("{}: {error}", path.display()))
    }
}

impl SkillRuleCatalog {
    pub fn load_csv(path: impl AsRef<Path>) -> Result<Self, String> {
        let bytes = std::fs::read(path.as_ref())
            .map_err(|e| format!("{}: {e}", path.as_ref().display()))?;
        Self::read_csv(&bytes)
    }
}

impl CombatTables {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Self::read(&text).map_err(|error| format!("{}: {error}", path.display()))
    }
}
