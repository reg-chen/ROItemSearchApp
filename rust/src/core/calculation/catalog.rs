//! Borrowed, read-only calculation dependencies. No paths, persistence DTOs,
//! loader operations or mutable per-user state are part of this contract.
use crate::{
    buffs::BuffCatalog,
    combat_tables::CombatTables,
    legality::{PlacementCatalog, Requirements},
    loadout::LoadoutCatalog,
    rune_rules::RuneCatalog,
    skill_allocation::SkillAllocationTree,
    skill_rules::SkillRuleCatalog,
    stats::JobCatalog,
    status::JobStatusCatalog,
    timing::SkillTimingBase,
    trigger_rules::{AttackTriggerCatalog, SkillTriggerCatalog},
};
use std::collections::BTreeMap;

/// Lookups in already-loaded evidence; implementations must not resolve
/// localized names, read files, fetch data or mutate shared user state.
pub trait LoadedCalculationSources: Sync {
    fn skill_allocation(&self, job_id: u32) -> Result<&SkillAllocationTree, &str>;
    fn skill_sp_cost(&self, _id: u32, _level: u16) -> Result<Option<u32>, &str> {
        Err("skill SP cost source unavailable")
    }
    fn skill_timing(&self, id: u32) -> Result<Option<SkillTimingBase<'_>>, &str>;
    fn confirmed_record(&self, slot: u16, socket: u8, host: u64, item: u64)
        -> Option<(&str, bool)>;
    fn visual_only(&self, item: u64) -> bool;
    fn item_exists(&self, item: u64) -> bool;
    fn is_card(&self, item: u64) -> bool;
}

/// A cheap borrowed view of one coherent, previously loaded ruleset.
/// Calculation creates a new Context on each request. An optional caller-owned
/// immutable SkillRuleCatalog overlay replaces only the default skill rules.
pub struct CalculationCatalog<'a> {
    pub programs: &'a LoadoutCatalog,
    pub placements: &'a PlacementCatalog,
    pub pet_requirements: &'a BTreeMap<u64, Requirements>,
    pub jobs: &'a JobCatalog,
    pub job_status: &'a JobStatusCatalog,
    pub runes: &'a RuneCatalog,
    pub buffs: &'a BuffCatalog,
    pub attacks: &'a AttackTriggerCatalog,
    pub skill_triggers: &'a SkillTriggerCatalog,
    pub skill_rules: &'a SkillRuleCatalog,
    pub combat_tables: &'a CombatTables,
    pub accuracy_rules: &'a super::accuracy::AccuracyRules,
    pub source: &'a dyn LoadedCalculationSources,
}
