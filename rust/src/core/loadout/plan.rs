//! Resolve occurrence order and prepare request-local slot and auxiliary state.
use super::{AuxiliaryInputs, ExtraAttachment, Invocation, InvocationPosition, LoadoutCatalog};
use crate::effects::{lower_program, EffectOrigin, EquipmentInstruction};
use crate::eval::Context;
use crate::item_metadata::{ItemField, ItemKind};
use crate::rune_rules::RuneSelection;
use crate::script::parse_lines;
use crate::status::{Hands, OffHand};
use crate::trigger_rules::{AttackSelection, AttackTriggerCatalog};
use crate::{Equipment, Id, ItemId};
use std::collections::{HashMap, HashSet};

/// Common owner order for sets and triggers. A duplicate source ID uses
/// the right weapon first and then the lowest stable slot number.
pub(crate) fn occurrence_owners(plan: &[Invocation]) -> HashMap<u64, u16> {
    let mut owners = HashMap::new();
    for occurrence in plan {
        owners
            .entry(occurrence.item)
            .and_modify(|slot: &mut u16| {
                if (occurrence.slot != 4, occurrence.slot) < (*slot != 4, *slot) {
                    *slot = occurrence.slot;
                }
            })
            .or_insert(occurrence.slot);
    }
    owners
}

pub(super) fn official(id: &ItemId) -> Result<u64, String> {
    match &id.0 {
        Id::Official(id) => Ok(id.get()),
        Id::Custom(_) => Err("custom item requires a registered program".into()),
    }
}

pub(super) struct PreparedAux<'a> {
    pub(super) slots: Vec<u16>,
    pub(super) notes: HashMap<u16, Vec<EquipmentInstruction>>,
    pub(super) attack_catalog: Option<&'a AttackTriggerCatalog>,
    pub(super) attack_selections: &'a [AttackSelection],
}

impl<'a> PreparedAux<'a> {
    fn prepare(
        gear: &[Equipment],
        aux: &'a AuxiliaryInputs<'a>,
        context: &mut Context,
        rune: Option<RuneSelection>,
        plan: &[Invocation],
    ) -> Result<Self, String> {
        let mut slots: Vec<_> = gear.iter().map(|p| p.slot).collect();
        for occurrence in plan {
            if !slots.contains(&occurrence.slot) {
                slots.push(occurrence.slot);
            }
        }
        let mut notes = HashMap::new();
        for note in aux.notes {
            let rune_note =
                rune.is_some_and(|selected| note.slot == 100 && note.grade == selected.groups);
            if note.refine > 20 || (note.grade > 4 && !rune_note) || note.script.trim().is_empty() {
                return Err(format!("invalid numeric note at slot {}", note.slot));
            }
            if notes
                .insert(
                    note.slot,
                    lower_program(
                        EffectOrigin::SlotNote(note.slot),
                        parse_lines(&note.script, 1),
                    ),
                )
                .is_some()
            {
                return Err(format!("duplicate note at slot {}", note.slot));
            }
            let slot = u32::from(note.slot);
            if slots.contains(&note.slot) {
                if context.refine[&slot] != i128::from(note.refine)
                    || context.slot_grades[&slot] != i128::from(note.grade)
                {
                    return Err(format!("note grade/refine mismatch at slot {}", note.slot));
                }
            } else {
                slots.push(note.slot);
                context.refine.insert(slot, i128::from(note.refine));
                context.slot_grades.insert(slot, i128::from(note.grade));
                context.slot_items.insert(slot, 0);
            }
        }
        if let Some(order) = aux.slot_order {
            let set: HashSet<_> = order.iter().copied().collect();
            if set.len() != order.len() || set != slots.iter().copied().collect() {
                return Err("invalid effect slot order".into());
            }
            slots = order.to_vec();
        }
        if let Some(catalog) = aux.attack_catalog {
            catalog.validate_occurrences(plan, aux.attack_selections)?;
        } else if !aux.attack_selections.is_empty() {
            return Err("attack trigger catalog required".into());
        }
        if aux.skill_catalog.is_none() && !aux.dynamic_skills.is_empty() {
            return Err("skill trigger catalog required".into());
        }
        Ok(Self {
            slots,
            notes,
            attack_catalog: aux.attack_catalog,
            attack_selections: aux.attack_selections,
        })
    }
}
impl LoadoutCatalog {
    /// Resolve the two primary hand slots from the same readonly item catalog.
    /// No attachment or prior request may replace the equipped weapon kind.
    pub fn hands(&self, gear: &[Equipment]) -> Result<Hands, String> {
        let mut hands = Hands::default();
        let mut seen = HashSet::new();
        for piece in gear.iter().filter(|piece| matches!(piece.slot, 3 | 4)) {
            if !seen.insert(piece.slot) {
                return Err(format!("duplicate hand slot {}", piece.slot));
            }
            let metadata = self.item_metadata(official(&piece.item)?)?;
            if metadata.stats.is_none() {
                continue;
            }
            let weapon_type = || {
                u32::try_from(metadata.value_or_zero(ItemField::WeaponClass))
                    .map_err(|_| "invalid weapon type".to_owned())
            };
            match (piece.slot, &metadata.kind) {
                (4, ItemKind::MeleeWeapon | ItemKind::RangedWeapon) => hands.right = weapon_type()?,
                (3, ItemKind::MeleeWeapon | ItemKind::RangedWeapon) => {
                    hands.left = OffHand::Weapon(weapon_type()?)
                }
                (3, ItemKind::Armor) => hands.left = OffHand::Shield,
                _ => {}
            }
        }
        Ok(hands)
    }

    pub(super) fn prepare_plan(
        &self,
        gear: &[Equipment],
        context: &mut Context,
        rune: Option<RuneSelection>,
    ) -> Result<Vec<Invocation>, String> {
        let mut slots = HashSet::new();
        let mut plan = Vec::new();
        for piece in gear {
            if !slots.insert(piece.slot) {
                return Err(format!("duplicate slot {}", piece.slot));
            }
            let validated_rune = rune.is_some_and(|selection| {
                piece.slot == 100
                    && piece.item == ItemId(Id::Official(selection.item))
                    && piece.refine == selection.refine
                    && piece.grade == selection.groups
            });
            if piece.refine > 20 || (piece.grade > 4 && !validated_rune) {
                return Err(format!("invalid refine/grade at slot {}", piece.slot));
            }
            let id = official(&piece.item)?;
            let meta = self.item_metadata(id)?;
            let slot = u32::from(piece.slot);
            context.refine.insert(slot, i128::from(piece.refine));
            context.slot_grades.insert(slot, i128::from(piece.grade));
            context.slot_items.insert(slot, id);
            context
                .weapon_levels
                .insert(slot, meta.value_or_zero(ItemField::WeaponLevel));
            context
                .armor_levels
                .insert(slot, meta.value_or_zero(ItemField::ArmorLevel));
            context
                .weapon_classes
                .insert(slot, meta.value_or_zero(ItemField::WeaponClass));
            context
                .weapon_atk
                .insert(slot, meta.value_or_zero(ItemField::WeaponAtk));
            context
                .weapon_matk
                .insert(slot, meta.value_or_zero(ItemField::WeaponMatk));
            for (position, item) in std::iter::once((InvocationPosition::Equipment, &piece.item))
                .chain(piece.cards.iter().enumerate().filter_map(|(i, item)| {
                    item.as_ref()
                        .map(|item| (InvocationPosition::Card(i), item))
                }))
                .chain(piece.enchants.iter().enumerate().filter_map(|(i, item)| {
                    item.as_ref()
                        .map(|item| (InvocationPosition::Enchant(i), item))
                }))
            {
                let item = official(item)?;
                self.item_metadata(item)?;
                plan.push(Invocation {
                    slot: piece.slot,
                    item,
                    combo: false,
                    position,
                });
            }
        }
        Ok(plan)
    }

    /// Shared source occurrence plan for full evaluation and trigger preflight.
    pub(crate) fn prepare_plan_with_attachments(
        &self,
        gear: &[Equipment],
        context: &mut Context,
        rune: Option<RuneSelection>,
        attachments: &[ExtraAttachment],
    ) -> Result<Vec<Invocation>, String> {
        let mut plan = self.prepare_plan(gear, context, rune)?;
        for attachment in attachments {
            let slot = u32::from(attachment.slot);
            // A hostless attachment has no primary equipment Stat or ID.
            // A separate slot note must agree with the effective zero grade.
            context.refine.entry(slot).or_insert(0);
            context.slot_grades.entry(slot).or_insert(0);
            context.slot_items.entry(slot).or_insert(0);
            self.item_metadata(attachment.item.get())?;
            plan.push(Invocation {
                slot: attachment.slot,
                item: attachment.item.get(),
                combo: false,
                position: match attachment.position {
                    crate::legality::Attachment::Card => {
                        InvocationPosition::Card(usize::from(attachment.socket))
                    }
                    crate::legality::Attachment::Enchant => {
                        InvocationPosition::Enchant(usize::from(attachment.socket))
                    }
                },
            });
        }
        Ok(plan)
    }

    pub(super) fn prepare_character_plan<'a>(
        &self,
        gear: &[Equipment],
        aux: &'a AuxiliaryInputs<'a>,
        context: &mut Context,
        rune: Option<RuneSelection>,
        attachments: &[ExtraAttachment],
    ) -> Result<(Vec<Invocation>, PreparedAux<'a>), String> {
        let mut plan = self.prepare_plan_with_attachments(gear, context, rune, attachments)?;
        let prepared = PreparedAux::prepare(gear, aux, context, rune, &plan)?;
        if aux.slot_order.is_some() {
            let indices: HashMap<_, _> = prepared
                .slots
                .iter()
                .enumerate()
                .map(|(i, &s)| (s, i))
                .collect();
            // Frozen slots visit equipment, then card1..card4 regardless of
            // whether each physical position stores a card or an enchant.
            plan.sort_by_key(|invocation| {
                (
                    indices[&invocation.slot],
                    match invocation.position {
                        InvocationPosition::Equipment => 0,
                        InvocationPosition::Card(i) | InvocationPosition::Enchant(i) => i + 1,
                        InvocationPosition::Combo => usize::MAX,
                    },
                )
            });
        }
        Ok((plan, prepared))
    }
}
