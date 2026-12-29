//! Read-only lookup of already composed catalog data.
use super::RuntimeCatalog;
use crate::skill_allocation::SkillAllocationTree;

impl RuntimeCatalog {
    /// Fingerprint of the immutable raw official source bundle.
    pub fn source_fingerprint(&self) -> &str {
        &self.source_fingerprint
    }

    /// Explicit offline source snapshot; never represents a live API query.
    pub fn monster_snapshot(&self, id: u32) -> Result<&crate::monster::Monster, &str> {
        self.monster_snapshots
            .get(&id)
            .ok_or("no local monster snapshot")?
            .as_ref()
            .map_err(String::as_str)
    }

    /// Shared immutable allocation graph. Unknown/incomplete job data is an
    /// explicit failure, not a permissive empty tree.
    pub fn skill_allocation(&self, job_id: u32) -> Result<&SkillAllocationTree, &str> {
        self.skill_allocations
            .get(&job_id)
            .ok_or("unknown job tree ID")?
            .as_ref()
            .map_err(String::as_str)
    }
}
