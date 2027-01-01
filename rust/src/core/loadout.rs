//! Ordered loadout execution. Stat and skill-tree inputs are supplied by the
//! caller; this pass handles ordinary equipment, attachments and item sets.
mod catalog;
mod character;
mod execute;
mod plan;

pub use catalog::LoadoutCatalog;
pub(crate) use plan::occurrence_owners;

use crate::aggregation::AggregatedEffects;
use crate::buffs::{BuffId, BuffResult};
use crate::eval::ContextInputs;
use crate::execute::Report;
use crate::stats::{CharacterStatInputs, JobCatalog, StatBreakdown};
use crate::trigger_rules::{
    AttackSelection, AttackTriggerCatalog, SkillActivation, SkillTriggerCatalog,
};
use crate::Equipment;
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvocationPosition {
    Equipment,
    Card(usize),
    Enchant(usize),
    Combo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub slot: u16,
    pub item: u64,
    pub combo: bool,
    /// Exact occurrence within the input equipment; presentation metadata.
    pub position: InvocationPosition,
}

/// A validated attachment at its real slot/socket. No invented equipment ID.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExtraAttachment {
    pub slot: u16,
    pub socket: u8,
    pub item: NonZeroU64,
    pub position: crate::legality::Attachment,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pass {
    pub invocations: Vec<Invocation>,
    pub reports: Vec<Report>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LoadoutResult {
    pub prepass: Pass,
    pub effects: Pass,
}

/// Equipment-stage character result, before selected/passive buffs or notes.
#[derive(Debug, PartialEq, Eq)]
pub struct CharacterStatResult {
    pub initial: StatBreakdown,
    pub final_stats: StatBreakdown,
    pub loadout: LoadoutResult,
}

/// Typed stage input used by both desktop and server facades.
pub struct CharacterEvaluation<'a> {
    pub gear: &'a [Equipment],
    pub stats: CharacterStatInputs,
    pub jobs: &'a JobCatalog,
    pub context_inputs: &'a ContextInputs,
    /// Optional original skill-tree insertion order; defaults to ascending ID.
    pub learned_skill_order: Option<&'a [u32]>,
    pub selected_buffs: &'a [BuffId],
    pub traced: bool,
}

/// A numeric Lua note is separate from human-readable notes in project IO.
/// For an empty equipment slot, refine/grade describe that slot explicitly.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SlotNote {
    pub slot: u16,
    pub refine: u8,
    pub grade: u8,
    pub script: String,
}

/// All optional effect sources are request-local, catalogs are readonly.
#[derive(Default)]
pub struct AuxiliaryInputs<'a> {
    pub notes: &'a [SlotNote],
    pub attack_catalog: Option<&'a AttackTriggerCatalog>,
    pub attack_selections: &'a [AttackSelection],
    pub skill_catalog: Option<&'a SkillTriggerCatalog>,
    pub dynamic_skills: &'a [u32],
    /// Includes every occupied or note-only slot exactly once. Otherwise the
    /// legacy caller's gear order is retained, followed by note-only slots.
    pub slot_order: Option<&'a [u16]>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum EquipmentStageEntry {
    Item(usize),
    NoteOrAttack(usize),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct AuxiliaryResult {
    pub skill_note_prepass: Option<Report>,
    pub slot_reports: Vec<Report>,
    /// Source slot of each note/attack report; presentation metadata only.
    pub slot_report_slots: Vec<u16>,
    pub equipment_order: Vec<EquipmentStageEntry>,
    pub active_skill_triggers: Vec<SkillActivation>,
    /// Presentation-only availability, independent of checked trigger choices.
    pub available_skill_triggers: Vec<SkillActivation>,
    /// Positive skill levels after the equipment pass, before trigger/passive effects.
    pub equipment_enabled_skills: Vec<u32>,
    pub skill_reports: Vec<Report>,
}

impl AuxiliaryResult {
    /// Preserve the occurrence order without copying or re-aggregating effects.
    pub fn equipment_reports<'a>(
        &'a self,
        loadout: &'a LoadoutResult,
    ) -> impl Iterator<Item = &'a Report> {
        self.equipment_order.iter().map(|entry| match *entry {
            EquipmentStageEntry::Item(i) => &loadout.effects.reports[i],
            EquipmentStageEntry::NoteOrAttack(i) => &self.slot_reports[i],
        })
    }
}

/// The original equipment result is retained unchanged for existing callers.
#[derive(Debug)]
pub struct CharacterEffectResult {
    pub character: CharacterStatResult,
    pub buffs: BuffResult,
    pub auxiliary: AuxiliaryResult,
    pub effects: AggregatedEffects,
    pub after_equipment: StatBreakdown,
    pub before_deferred: StatBreakdown,
}
