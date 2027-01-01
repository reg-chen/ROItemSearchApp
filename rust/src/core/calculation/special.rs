//! Typed non-ordinary effect occurrences and exact legacy compatibility.
//! Ordinary equipment legality remains unchanged. A compatibility tuple
//! never changes the catalog's positive placement rules.
use crate::{
    core::calculation::catalog::CalculationCatalog,
    legality::{Attachment, LegalityError, PlacementMode, Player, Violation},
    loadout::ExtraAttachment,
    trigger_rules::AttackSelection,
    Equipment, Id, ItemId,
};
use std::{collections::HashSet, num::NonZeroU64};

/// Provenance for a preserved legacy visual observation, not an equip grant.
/// Historical exact tuple IDs remain valid for previously saved projects.
pub const COSTUME_VISUAL_LEDGER: &str = "costume_visual_effect";
pub(crate) const fn costume_effect_socket(slot: u16, socket: u8) -> bool {
    matches!(slot, 41..=44) && socket == 3
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetSelection {
    pub item: NonZeroU64,
    /// Frozen ordinal: very unfamiliar = 0, loyal = 4; not a raw intimacy score.
    pub intimacy: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotEnchantSelection {
    pub slot: u16,
    pub socket: u8,
    pub item: NonZeroU64,
}
/// A typed hypothetical attachment in a genuinely empty equipment part.
/// No host identity or effective enhancement is implied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DetachedAttachmentSelection {
    pub slot: u16,
    pub socket: u8,
    pub item: NonZeroU64,
    pub kind: Attachment,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyAttachmentSelection {
    pub slot: u16,
    pub socket: u8,
    pub host: NonZeroU64,
    pub item: NonZeroU64,
    pub ledger_id: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SharedCostumeSlot {
    pub anchor: u16,
    pub occupied: u16,
    pub item: NonZeroU64,
}

#[derive(Clone, Debug, Default)]
pub struct CharacterExtras {
    pub selected_buff_levels: std::collections::BTreeMap<crate::buffs::BuffId, u16>,
    pub placement_mode: PlacementMode,
    pub pet: Option<PetSelection>,
    pub slot_enchants: Vec<SlotEnchantSelection>,
    pub detached_attachments: Vec<DetachedAttachmentSelection>,
    pub confirmed_legacy_attachments: Vec<LegacyAttachmentSelection>,
    pub shared_costume_slots: Vec<SharedCostumeSlot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyAttachmentState {
    /// Positive source and actual host, no execution yet.
    Eligible,
    Applied,
    DormantHost,
    SourceProgramMissing,
    /// Source-confirmed appearance-only identity with no current numerical source.
    VisualOnly,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LegacyAttachmentOutcome {
    pub selection: LegacyAttachmentSelection,
    pub state: LegacyAttachmentState,
}
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SpecialEffects {
    pub placement_mode: PlacementMode,
    pub forced_placement_violations: Vec<LegalityError>,
    pub pet: Option<PetSelection>,
    pub slot_enchants: Vec<SlotEnchantSelection>,
    pub detached_attachments: Vec<DetachedAttachmentSelection>,
    pub legacy_attachments: Vec<LegacyAttachmentOutcome>,
}

#[derive(Debug)]
pub enum SpecialInputError {
    Pet(Violation),
    Placement(LegalityError),
    InvalidSharedSlot(u16),
    UnconfirmedLegacyAttachment(LegacyAttachmentSelection),
    SocketConflict { slot: u16, socket: u8 },
    EffectPlan(String),
    AttackSelection(String),
}
impl std::fmt::Display for SpecialInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for SpecialInputError {}

pub(crate) struct PreparedSpecial {
    pub pet: Option<Equipment>,
    pub attachments: Vec<ExtraAttachment>,
    pub report: SpecialEffects,
}

impl CalculationCatalog<'_> {
    /// Only a source-confirmed visual ID, in a costume effect socket,
    /// and without a current program/set/trigger dependency is non-numerical.
    /// This does not establish that the item can be attached to a host.
    pub(crate) fn is_visual_only_attachment(&self, slot: u16, socket: u8, item: u64) -> bool {
        costume_effect_socket(slot, socket)
            && self.source.visual_only(item)
            && self.source.item_exists(item)
            && !self.programs.has_item_effect_source(item)
            && !self.attacks.references_item(item)
            && !self.skill_triggers.references_item(item)
    }

    /// Positive source pet classification, a valid ordinal and an executable
    /// program; never treat intimacy as an armor grade in the public Build.
    pub fn validate_pet(&self, player: Player, pet: PetSelection) -> Result<(), SpecialInputError> {
        use SpecialInputError::Pet;
        if self.jobs.get(player.job_id).is_none() {
            return Err(Pet(Violation::UnknownJob(player.job_id)));
        }
        if player.base_level == 0 {
            return Err(Pet(Violation::InvalidBaseLevel));
        }
        let requirement = self
            .pet_requirements
            .get(&pet.item.get())
            .ok_or(Pet(Violation::UnknownEquipment))?;
        requirement.check(player).map_err(Pet)?;
        if pet.intimacy > 4 {
            return Err(Pet(Violation::Grade {
                actual: pet.intimacy,
                maximum: 4,
            }));
        }
        self.programs
            .item_metadata(pet.item.get())
            .map_err(|e| Pet(Violation::MissingProgram(e)))?;
        Ok(())
    }

    /// Preflight only (no Lua execution). Also verifies ordinary loadout
    /// legality; result states describe eligibility to execute, not calculated
    /// effects. The calculation facade uses the identical preparation.
    pub fn inspect_special_inputs(
        &self,
        player: Player,
        gear: &[Equipment],
        extras: &CharacterExtras,
    ) -> Result<SpecialEffects, SpecialInputError> {
        let validated = self
            .placements
            .validate_loadout_with_mode(self.programs, player, gear, extras.placement_mode)
            .map_err(SpecialInputError::Placement)?;
        let mut report = self.prepare_special(player, gear, extras)?.report;
        report
            .forced_placement_violations
            .extend(validated.forced_violations);
        Ok(report)
    }

    /// Host preflight for available and already-selected attack triggers.
    /// Pass an empty selection slice to enumerate; otherwise verify each
    /// selected owner and requirement in the same plan used by calculation.
    pub fn inspect_attack_triggers(
        &self,
        player: Player,
        gear: &[Equipment],
        extras: &CharacterExtras,
        selections: &[AttackSelection],
    ) -> Result<Vec<AttackSelection>, SpecialInputError> {
        use SpecialInputError as E;
        self.placements
            .validate_loadout_with_mode(self.programs, player, gear, extras.placement_mode)
            .map_err(E::Placement)?;
        let special = self.prepare_special(player, gear, extras)?;
        let mut gear = gear.to_vec();
        gear.extend(special.pet);
        let plan = self
            .programs
            .prepare_plan_with_attachments(
                &gear,
                &mut crate::eval::Context::default(),
                None,
                &special.attachments,
            )
            .map_err(E::EffectPlan)?;
        self.attacks
            .validate_occurrences(&plan, selections)
            .map_err(E::AttackSelection)?;
        Ok(self.attacks.available_occurrences(&plan))
    }

    /// Called only after the ordinary gear has passed full placement checks.
    pub(crate) fn prepare_special(
        &self,
        player: Player,
        gear: &[Equipment],
        extras: &CharacterExtras,
    ) -> Result<PreparedSpecial, SpecialInputError> {
        use SpecialInputError as E;
        let pet = extras
            .pet
            .map(|pet| {
                self.validate_pet(player, pet)?;
                Ok(Equipment {
                    slot: 101,
                    item: ItemId(Id::Official(pet.item)),
                    refine: 0,
                    grade: pet.intimacy,
                    cards: vec![],
                    enchants: vec![],
                })
            })
            .transpose()?;
        let mut report = SpecialEffects {
            placement_mode: extras.placement_mode,
            pet: extras.pet,
            ..Default::default()
        };
        let mut attachments = Vec::new();
        let mut shared_slots = HashSet::new();
        for shared in &extras.shared_costume_slots {
            let item = ItemId(Id::Official(shared.item));
            if !shared_slots.insert(shared.occupied)
                || gear.iter().any(|p| p.slot == shared.occupied)
                || !gear
                    .iter()
                    .any(|p| p.slot == shared.anchor && p.item == item)
                || !self.placements.shared_costume_occupancy(
                    player,
                    shared.anchor,
                    shared.occupied,
                    &item,
                )
            {
                return Err(E::InvalidSharedSlot(shared.occupied));
            }
        }

        let mut occupied = HashSet::new();
        for piece in gear {
            for (i, _) in piece
                .cards
                .iter()
                .enumerate()
                .filter(|(_, v)| v.is_some())
                .chain(
                    piece
                        .enchants
                        .iter()
                        .enumerate()
                        .filter(|(_, v)| v.is_some()),
                )
            {
                occupied.insert((piece.slot, i as u8));
            }
        }
        for selected in &extras.slot_enchants {
            let item = ItemId(Id::Official(selected.item));
            report.forced_placement_violations.extend(
                self.placements
                    .validate_slot_enchant_with_mode(
                        self.programs,
                        player,
                        selected.slot,
                        selected.socket,
                        &item,
                        extras.placement_mode,
                    )
                    .map_err(E::Placement)?,
            );
            if !occupied.insert((selected.slot, selected.socket)) {
                return Err(E::SocketConflict {
                    slot: selected.slot,
                    socket: selected.socket,
                });
            }
            attachments.push(ExtraAttachment {
                slot: selected.slot,
                socket: selected.socket,
                item: selected.item,
                position: Attachment::Enchant,
            });
            report.slot_enchants.push(*selected);
        }

        for selected in &extras.detached_attachments {
            let item = ItemId(Id::Official(selected.item));
            // Never execute a detached occurrence alongside a host, even if
            // the host has free sockets. The caller must transfer its ownership.
            if gear.iter().any(|p| p.slot == selected.slot) || shared_slots.contains(&selected.slot)
            {
                return Err(E::SocketConflict {
                    slot: selected.slot,
                    socket: selected.socket,
                });
            }
            report.forced_placement_violations.extend(
                self.placements
                    .validate_detached_attachment(
                        self.programs,
                        player,
                        selected.slot,
                        selected.socket,
                        selected.kind,
                        &item,
                        extras.placement_mode,
                    )
                    .map_err(E::Placement)?,
            );
            if !occupied.insert((selected.slot, selected.socket)) {
                return Err(E::SocketConflict {
                    slot: selected.slot,
                    socket: selected.socket,
                });
            }
            attachments.push(ExtraAttachment {
                slot: selected.slot,
                socket: selected.socket,
                item: selected.item,
                position: selected.kind,
            });
            report.detached_attachments.push(*selected);
        }

        // A stored ledger entry is not positive evidence by itself. The
        // immutable ruleset must independently confirm the entire tuple.
        let mut legacy_positions = HashSet::new();
        for selected in &extras.confirmed_legacy_attachments {
            let source_has_program = if selected.ledger_id == COSTUME_VISUAL_LEDGER {
                if !costume_effect_socket(selected.slot, selected.socket)
                    || !self.source.visual_only(selected.item.get())
                {
                    return Err(E::UnconfirmedLegacyAttachment(selected.clone()));
                }
                false
            } else {
                let (ledger, source_has_program) = self
                    .source
                    .confirmed_record(
                        selected.slot,
                        selected.socket,
                        selected.host.get(),
                        selected.item.get(),
                    )
                    .ok_or_else(|| E::UnconfirmedLegacyAttachment(selected.clone()))?;
                if ledger != selected.ledger_id {
                    return Err(E::UnconfirmedLegacyAttachment(selected.clone()));
                }
                source_has_program
            };
            if !legacy_positions.insert((selected.slot, selected.socket))
                || extras
                    .detached_attachments
                    .iter()
                    .any(|entry| entry.slot == selected.slot && entry.socket == selected.socket)
            {
                return Err(E::SocketConflict {
                    slot: selected.slot,
                    socket: selected.socket,
                });
            }
            let host = ItemId(Id::Official(selected.host));
            let host_matches = gear
                .iter()
                .any(|p| p.slot == selected.slot && p.item == host)
                || extras
                    .shared_costume_slots
                    .iter()
                    .any(|s| s.occupied == selected.slot && s.item == selected.host);
            if host_matches && !occupied.insert((selected.slot, selected.socket)) {
                return Err(E::SocketConflict {
                    slot: selected.slot,
                    socket: selected.socket,
                });
            }
            let state = if !host_matches {
                LegacyAttachmentState::DormantHost
            } else if !source_has_program
                && self.is_visual_only_attachment(
                    selected.slot,
                    selected.socket,
                    selected.item.get(),
                )
            {
                LegacyAttachmentState::VisualOnly
            } else if !source_has_program
                || self.programs.item_metadata(selected.item.get()).is_err()
            {
                LegacyAttachmentState::SourceProgramMissing
            } else {
                // Use the registered source category, never the localized old
                // name. Exact confirmed route authorizes only this occurrence.
                let card = self.source.is_card(selected.item.get());
                attachments.push(ExtraAttachment {
                    slot: selected.slot,
                    socket: selected.socket,
                    item: selected.item,
                    position: if card {
                        Attachment::Card
                    } else {
                        Attachment::Enchant
                    },
                });
                LegacyAttachmentState::Eligible
            };
            report.legacy_attachments.push(LegacyAttachmentOutcome {
                selection: selected.clone(),
                state,
            });
        }
        Ok(PreparedSpecial {
            pet,
            attachments,
            report,
        })
    }
}
