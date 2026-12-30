//! Runtime loader compatibility bridge. The calculation layer consumes a
//! borrowed snapshot, not the loader, project JSON, or a filesystem path.
use crate::{
    character::{CharacterCalculation, CharacterError, CharacterRequest},
    combat::{CombatCalculation, CombatError, CombatRequest},
    core::calculation::catalog::{CalculationCatalog, LoadedCalculationSources},
    io::runtime_catalog::RuntimeCatalog,
    legality::Player,
    official_placement::SourceKind,
    skill_allocation::SkillAllocationTree,
    skill_rules::SkillRuleCatalog,
    special::{CharacterExtras, PetSelection, SpecialEffects, SpecialInputError},
    timing::SkillTimingBase,
    Equipment,
};

impl LoadedCalculationSources for RuntimeCatalog {
    fn skill_allocation(&self, job_id: u32) -> Result<&SkillAllocationTree, &str> {
        RuntimeCatalog::skill_allocation(self, job_id)
    }
    fn skill_sp_cost(&self, id: u32, level: u16) -> Result<Option<u32>, &str> {
        self.skill_costs
            .as_ref()
            .map(|source| source.cost(id, level))
            .map_err(String::as_str)
    }
    fn skill_timing(&self, id: u32) -> Result<Option<SkillTimingBase<'_>>, &str> {
        self.skill_timing
            .as_ref()
            .map(|c| c.get(id))
            .map_err(String::as_str)
    }
    fn confirmed_record(
        &self,
        slot: u16,
        socket: u8,
        host: u64,
        item: u64,
    ) -> Option<(&str, bool)> {
        self.legacy_attachments
            .confirmed_record(slot, socket, host, item)
    }
    fn visual_only(&self, item: u64) -> bool {
        self.legacy_attachments.visual_only(item)
    }
    fn item_exists(&self, item: u64) -> bool {
        self.items.get(item).is_some()
    }
    fn is_card(&self, item: u64) -> bool {
        self.placements
            .search_kinds
            .get(&item)
            .is_some_and(|kinds| kinds.contains(&SourceKind::Card))
    }
}

impl RuntimeCatalog {
    pub fn calculation_catalog(&self) -> CalculationCatalog<'_> {
        CalculationCatalog {
            programs: &self.programs,
            placements: &self.placements.catalog,
            pet_requirements: &self.placements.pets,
            jobs: &self.jobs,
            job_status: &self.job_status,
            runes: &self.runes,
            buffs: &self.buffs,
            attacks: &self.attacks,
            skill_triggers: &self.skill_triggers,
            skill_rules: &self.skill_rules,
            combat_tables: &self.combat_tables,
            accuracy_rules: &self.accuracy_rules,
            source: self,
        }
    }
    pub fn calculate_character(
        &self,
        request: CharacterRequest<'_>,
    ) -> Result<CharacterCalculation, CharacterError> {
        self.calculation_catalog().calculate_character(request)
    }
    pub fn calculate_character_with_extras(
        &self,
        request: CharacterRequest<'_>,
        extras: &CharacterExtras,
    ) -> Result<CharacterCalculation, CharacterError> {
        self.calculation_catalog()
            .calculate_character_with_extras(request, extras)
    }
    pub fn calculate_combat(
        &self,
        request: CombatRequest<'_>,
    ) -> Result<CombatCalculation, CombatError> {
        self.calculation_catalog().calculate_combat(request)
    }
    pub fn calculate_combat_with_rules(
        &self,
        request: CombatRequest<'_>,
        rules: &SkillRuleCatalog,
    ) -> Result<CombatCalculation, CombatError> {
        self.calculation_catalog()
            .calculate_combat_with_rules(request, rules)
    }
    pub fn calculate_combat_with_extras(
        &self,
        request: CombatRequest<'_>,
        extras: &CharacterExtras,
        rules: &SkillRuleCatalog,
    ) -> Result<CombatCalculation, CombatError> {
        self.calculation_catalog()
            .calculate_combat_with_extras(request, extras, rules)
    }
    pub fn validate_pet(&self, player: Player, pet: PetSelection) -> Result<(), SpecialInputError> {
        self.calculation_catalog().validate_pet(player, pet)
    }
    pub fn inspect_special_inputs(
        &self,
        player: Player,
        gear: &[Equipment],
        extras: &CharacterExtras,
    ) -> Result<SpecialEffects, SpecialInputError> {
        self.calculation_catalog()
            .inspect_special_inputs(player, gear, extras)
    }
    /// Return exact scoped owner-confirmed attachment provenance only when
    /// the immutable evidence and the current executable source both agree.
    pub fn confirmed_replay_attachment(
        &self,
        slot: u16,
        socket: u8,
        host: u64,
        item: u64,
    ) -> Option<crate::core::io::project_json::StoredConfirmedAttachment> {
        use crate::core::io::project_json::{StoredConfirmedAttachment, StoredId};
        let (ledger, present) = self
            .legacy_attachments
            .confirmed_record(slot, socket, host, item)?;
        if !present || self.programs.item_metadata(item).is_err() {
            return None;
        }
        Some(StoredConfirmedAttachment {
            slot,
            socket,
            host: StoredId::Official(host),
            item: StoredId::Official(item),
            ledger_id: ledger.into(),
            program_status: "present".into(),
            source: "user_confirmed_legacy".into(),
        })
    }

    pub fn is_visual_only_attachment(&self, slot: u16, socket: u8, item: u64) -> bool {
        self.calculation_catalog()
            .is_visual_only_attachment(slot, socket, item)
    }
}
