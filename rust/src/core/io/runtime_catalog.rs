//! Runtime data composition and immutable catalog interface.
mod assembly;
mod loading;
mod queries;
mod skill_tree;

use crate::{
    buffs::BuffCatalog,
    combat_tables::CombatTables,
    io::skill_timing_source::SkillTimingCatalog,
    item_info::ItemInfoCatalog,
    loadout::LoadoutCatalog,
    official_placement::OfficialPlacements,
    rune_rules::RuneCatalog,
    skill_allocation::SkillAllocationTree,
    skill_rules::SkillRuleCatalog,
    skills::SkillIndex,
    stats::JobCatalog,
    status::JobStatusCatalog,
    trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog},
};
pub use assembly::read_skill_descriptions;
use serde::Serialize;
pub use skill_tree::{
    ExternalSkillKind, JobTreeView, SkillNeed, SkillNode, SkillPosition, SkillTreeCatalog,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GapState {
    Incomplete,
    Ambiguous,
    Invalid,
}
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Gap {
    pub domain: String,
    pub reason: String,
    pub state: GapState,
    pub ids: Vec<String>,
}
pub struct RuntimeCatalog {
    source_fingerprint: String,
    pub items: ItemInfoCatalog,
    pub(crate) pet_relations: Result<crate::core::tools::pet::PetRelations, String>,
    pub programs: LoadoutCatalog,
    pub placements: OfficialPlacements,
    pub jobs: JobCatalog,
    pub job_status: JobStatusCatalog,
    pub runes: RuneCatalog,
    pub buffs: BuffCatalog,
    pub attacks: AttackTriggerCatalog,
    pub skill_triggers: SkillTriggerCatalog,
    pub skills: SkillIndex,
    pub skill_rules: SkillRuleCatalog,
    /// ROC external-code mapping for the same selected skill source.
    pub roc_codes: Result<crate::io::roc::RocCodes, String>,
    /// Parsed ROC template captured with the other selected original sources.
    roc_template: Result<serde_json::Map<String, serde_json::Value>, String>,
    /// Source-derived RRF option templates; missing optional source stays explicit.
    pub(crate) rrf_noncombat_statuses:
        crate::io::adapters::rrf_project::noncombat::NoncombatStatuses,
    pub rrf_random_options: Result<crate::io::rrf::random_options::RandomOptionTemplates, String>,
    pub(crate) legacy_attachments:
        crate::io::adapters::legacy_attachment_evidence::LegacyAttachmentEvidence,
    pub combat_tables: CombatTables,
    pub accuracy_rules: crate::core::calculation::accuracy::AccuracyRules,
    pub movement_rules: crate::core::calculation::movement::MovementRules,
    pub skill_timing: Result<SkillTimingCatalog, String>,
    pub skill_costs: Result<crate::io::skill_cost_source::SkillCostCatalog, String>,
    pub monsters: Vec<crate::monster::Preset>,
    pub monster_navigation: Result<super::monster_navigation::Navigation, String>,
    monster_snapshots: BTreeMap<u32, Result<crate::monster::Monster, String>>,
    pub trees: SkillTreeCatalog,
    /// Official display-only descriptions keyed by exact client Skill code.
    pub skill_descriptions: Result<BTreeMap<String, Vec<String>>, String>,
    skill_allocations: BTreeMap<u32, Result<SkillAllocationTree, String>>,
    pub gaps: Vec<Gap>,
    pub item_codes: BTreeMap<String, BTreeSet<u64>>,
    pub(crate) lapine_refine_only: BTreeSet<u64>,
    enchant_slot_hints: BTreeMap<u64, Vec<u8>>,
    lapine_target_hints: Result<BTreeSet<u64>, String>,
    pub enchant_occurrences: Vec<crate::enchant_source::EnchantTable>,
    pub exchange: crate::core::tools::exchange::ExchangeCatalog,
    pub refinement: crate::core::tools::refinement_budget::RefinementCatalog,
}

impl RuntimeCatalog {
    /// Compact main-editor projection; does not instantiate optional tool catalogs.
    pub fn enchant_slot_hints(&self, id: u64) -> &[u8] {
        self.enchant_slot_hints
            .get(&id)
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
    pub fn lapine_target_hint(&self, id: u64) -> Result<bool, String> {
        self.lapine_target_hints
            .as_ref()
            .map(|ids| ids.contains(&id))
            .map_err(Clone::clone)
    }
    pub fn roc_template(&self) -> Result<&serde_json::Map<String, serde_json::Value>, &str> {
        self.roc_template.as_ref().map_err(String::as_str)
    }
}
