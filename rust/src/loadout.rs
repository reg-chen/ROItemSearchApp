//! Ordered loadout execution. Stat and skill-tree inputs are supplied by the
//! caller; this pass handles ordinary equipment, attachments and item sets.
use crate::aggregation::aggregate;
use crate::effects::{lower_equipment, EquipmentInstruction};
use crate::equipment::{equip_script, Sets};
use crate::eval::{Context, ContextInputs, GradeInput, Value};
use crate::execute::{execute_equipment, execute_equipment_traced, Report};
use crate::item_metadata::{ItemField, ItemKind, ItemMetadata, MetadataError};
use crate::stats::{CharacterStatInputs, JobCatalog, StatBreakdown, StatVector};
use crate::status::{Hands, OffHand};
use crate::{Equipment, Id, ItemId};
use std::collections::{HashMap, HashSet};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub slot: u16,
    pub item: u64,
    pub combo: bool,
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

struct ItemProgram {
    instructions: Vec<EquipmentInstruction>,
    metadata: Result<ItemMetadata, MetadataError>,
}

pub struct LoadoutCatalog {
    sets: Sets,
    programs: HashMap<u64, ItemProgram>,
}

fn official(id: &ItemId) -> Result<u64, String> {
    match &id.0 {
        Id::Official(id) => Ok(id.get()),
        Id::Custom(_) => Err("custom item requires a registered program".into()),
    }
}

impl LoadoutCatalog {
    pub fn read(blocks: &HashMap<u64, String>) -> Result<Self, String> {
        let mut programs = HashMap::new();
        for (&id, block) in blocks {
            let item = NonZeroU64::new(id).ok_or("zero item ID")?;
            programs.insert(
                id,
                ItemProgram {
                    instructions: lower_equipment(item, equip_script(block)?),
                    metadata: ItemMetadata::parse(block),
                },
            );
        }
        Ok(Self {
            sets: Sets::read(blocks)?,
            programs,
        })
    }

    fn program(&self, id: u64) -> Result<&ItemProgram, String> {
        self.programs
            .get(&id)
            .ok_or_else(|| format!("missing item {id}"))
    }

    /// Readonly metadata for all calculation stages; malformed item data is
    /// reported when the item is referenced, never silently replaced by zero.
    pub fn item_metadata(&self, id: u64) -> Result<&ItemMetadata, String> {
        self.program(id)?
            .metadata
            .as_ref()
            .map_err(|err| format!("item {id}: {err}"))
    }

    fn run(
        &self,
        pass: &mut Pass,
        invocation: Invocation,
        context: &mut Context,
        traced: bool,
    ) -> Result<(), String> {
        self.item_metadata(invocation.item)?;
        let program = &self.program(invocation.item)?.instructions;
        context.current_slot = Some(u32::from(invocation.slot));
        let report = if traced {
            execute_equipment_traced(program, context)
        } else {
            execute_equipment(program, context)
        };
        pass.invocations.push(invocation);
        pass.reports.push(report);
        Ok(())
    }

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

    /// Initial stat snapshot, using only primary equipped items, before Lua.
    pub fn initial_character_stats(
        &self,
        gear: &[Equipment],
        inputs: CharacterStatInputs,
        jobs: &JobCatalog,
    ) -> Result<StatBreakdown, String> {
        let job = jobs
            .get(inputs.job_id)
            .ok_or_else(|| format!("unknown job {}", inputs.job_id))?;
        let job_bonus = if inputs.include_job_bonus {
            job.bonus
        } else {
            StatVector::default()
        };
        let mut base_equip = StatVector::default();
        let mut slots = HashSet::new();
        for piece in gear {
            if !slots.insert(piece.slot) {
                return Err(format!("duplicate slot {}", piece.slot));
            }
            let item = official(&piece.item)?;
            let stats = self.item_metadata(item)?.static_stats();
            base_equip = base_equip.checked_add(stats.values)?;
        }
        StatBreakdown::new(inputs.base, job_bonus, base_equip, base_equip)
    }

    /// Precompute main-item Stat values, run the existing two-pass Lua evaluator,
    /// then aggregate base Stat and dynamic stat effects in formal occurrence order.
    /// Seed learned/selected skills from the player input, not a previous result.
    /// Raw HP/SP, DEF/MDEF and projectile ATK participate as typed effects. Weapon data stays
    /// metadata; notes, skill buffs and attack triggers are not yet emitted.
    pub fn evaluate_character_stats(
        &self,
        gear: &[Equipment],
        inputs: CharacterStatInputs,
        jobs: &JobCatalog,
        context_inputs: &ContextInputs,
        context: &mut Context,
        traced: bool,
    ) -> Result<CharacterStatResult, String> {
        context.reset(context_inputs);
        let initial = self.initial_character_stats(gear, inputs, jobs)?;
        let job = jobs
            .get(inputs.job_id)
            .ok_or_else(|| format!("unknown job {}", inputs.job_id))?;
        initial.sync(context);
        context
            .get_values
            .insert(19, Value::Int(i128::from(inputs.job_id)));
        context.pure_jobs = job.pure_jobs.iter().copied().collect();
        context.job_group2 = None;

        let mut loadout = self.evaluate_passes(gear, context, traced)?;
        for (invocation, report) in loadout
            .effects
            .invocations
            .iter()
            .zip(&mut loadout.effects.reports)
        {
            let source = NonZeroU64::new(invocation.item).ok_or("zero item ID")?;
            let metadata = self.item_metadata(invocation.item)?;
            report.events.splice(0..0, metadata.static_effects(source));
        }
        let effects = aggregate(&loadout.effects.reports)?;
        let final_stats = initial.with_effects(&effects)?;
        final_stats.sync(context);
        Ok(CharacterStatResult {
            initial,
            final_stats,
            loadout,
        })
    }

    /// Preload every slot before any cross-slot query, resolve grants in a
    /// single deduplicated prepass, then execute each equipped occurrence.
    /// Combo execution order/owner is resolved separately by Sets.
    pub fn evaluate(
        &self,
        gear: &[Equipment],
        inputs: &ContextInputs,
        context: &mut Context,
        traced: bool,
    ) -> Result<LoadoutResult, String> {
        context.reset(inputs);
        self.evaluate_passes(gear, context, traced)
    }

    /// Only called within one calculation, after input/stat seeding.
    fn evaluate_passes(
        &self,
        gear: &[Equipment],
        context: &mut Context,
        traced: bool,
    ) -> Result<LoadoutResult, String> {
        let mut slots = HashSet::new();
        let mut plan = Vec::new();
        for piece in gear {
            if !slots.insert(piece.slot) {
                return Err(format!("duplicate slot {}", piece.slot));
            }
            if piece.refine > 20 || piece.grade > 4 {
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
            for item in std::iter::once(&piece.item)
                .chain(piece.cards.iter().chain(&piece.enchants).flatten())
            {
                let item = official(item)?;
                self.item_metadata(item)?;
                plan.push(Invocation {
                    slot: piece.slot,
                    item,
                    combo: false,
                });
            }
        }
        let mut prepass = Pass::default();
        let mut seen = HashSet::new();
        for &invocation in &plan {
            if seen.insert((invocation.slot, invocation.item)) {
                context.grade =
                    GradeInput::Scalar(context.slot_grades[&u32::from(invocation.slot)]);
                self.run(&mut prepass, invocation, context, traced)?;
            }
        }
        let mut effects = Pass::default();
        for invocation in plan {
            context.grade = GradeInput::Scalar(context.slot_grades[&u32::from(invocation.slot)]);
            self.run(&mut effects, invocation, context, traced)?;
        }
        context.grade = GradeInput::Slots(context.slot_grades.clone());
        for activation in self.sets.active(gear) {
            self.run(
                &mut effects,
                Invocation {
                    slot: activation.owner.slot,
                    item: activation.combo,
                    combo: true,
                },
                context,
                traced,
            )?;
        }
        context.current_slot = None;
        Ok(LoadoutResult { prepass, effects })
    }
}
